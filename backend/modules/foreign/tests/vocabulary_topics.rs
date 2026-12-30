//! DB-backed tests for word/phrase topic and level (task T-62 / s1).
//!
//! Needs a disposable PostgreSQL: set `TEST_DATABASE_URL` (or `DATABASE_URL`).
//! Every test creates its own schema, so tests are isolated and run in parallel.
//!
//! ASSUMED STORAGE (the brief does not name it; adjust `word_data` / `phrase_data`
//! if the real implementation differs):
//! - `topic` / `level` are keys of the effective JSON: for words
//!   `COALESCE(foreign_vocabularies.entry_override, foreign_dictionary_entries.payload)`,
//!   for phrases `foreign_phrases.payload`. A missing key and JSON null are equal.
//! - `id` in the unclassified/classify APIs is `foreign_vocabularies.id` for
//!   `kind = "word"` and `foreign_phrases.id` for `kind = "phrase"`.
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};
use identity::{
    IdentityState,
    application::{
        config::IdentityConfig,
        models::{AccessClaims, GoogleIdentity},
        ports::{GoogleIdentityProvider, PortFuture},
    },
    infrastructure::{crypto::JwtCrypto, postgres::IdentityStore},
};
use serde_json::{Value, json};
use sqlx::{Executor, PgPool, postgres::PgPoolOptions};
use std::{path::Path, sync::Arc};
use tower::ServiceExt;
use uuid::Uuid;

const CLIENT_ID: &str = "foreign-test";

struct NoGoogle;
impl GoogleIdentityProvider for NoGoogle {
    fn authenticate<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        _: &'a str,
    ) -> PortFuture<'a, GoogleIdentity> {
        unreachable!("google login is not used in these tests")
    }
}

struct Ctx {
    admin: PgPool,
    schema: String,
    pool: PgPool,
    app: Router,
    crypto: Arc<JwtCrypto>,
    client: Uuid,
    owner: Uuid,
    other: Uuid,
}

fn database_url() -> String {
    std::env::var("TEST_DATABASE_URL")
        .or_else(|_| std::env::var("DATABASE_URL"))
        .expect("set TEST_DATABASE_URL to a disposable database")
}

fn sorted_sql(dir: &str, suffix: &str) -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(dir);
    let mut files: Vec<_> = std::fs::read_dir(root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(suffix))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|p| {
            (
                p.file_name().unwrap().to_string_lossy().into_owned(),
                std::fs::read_to_string(p).unwrap(),
            )
        })
        .collect()
}

async fn connect_schema(url: &str, schema: &str) -> PgPool {
    let search = schema.to_owned();
    PgPoolOptions::new()
        .max_connections(4)
        .after_connect(move |conn, _| {
            let search = search.clone();
            Box::pin(async move {
                sqlx::query("SELECT set_config('search_path',$1,false)")
                    .bind(search)
                    .execute(conn)
                    .await?;
                Ok(())
            })
        })
        .connect(url)
        .await
        .unwrap()
}

async fn setup() -> Ctx {
    let url = database_url();
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .unwrap();
    let schema = format!("topic_test_{}", Uuid::new_v4().simple());
    admin
        .execute(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
        .await
        .unwrap();
    let pool = connect_schema(&url, &schema).await;
    for (_, sql) in sorted_sql("../identity/migrations", ".up.sql") {
        pool.execute(sqlx::raw_sql(sqlx::AssertSqlSafe(sql)))
            .await
            .unwrap();
    }
    for (_, sql) in sorted_sql("migrations", ".up.sql") {
        pool.execute(sqlx::raw_sql(sqlx::AssertSqlSafe(sql)))
            .await
            .unwrap();
    }
    let config = IdentityConfig {
        app_url: "https://sso.example".into(),
        google_client_id: "g".into(),
        google_client_secret: "fixture".into(),
        key_id: "test-key".into(),
        access_ttl: 900,
        refresh_ttl: 86400,
    };
    let crypto = Arc::new(
        JwtCrypto::new(
            &config,
            include_bytes!("../../identity/tests/fixtures/private.pem"),
            include_bytes!("../../identity/tests/fixtures/public.pem"),
        )
        .unwrap(),
    );
    let identity = IdentityState {
        config: Arc::new(config),
        store: Arc::new(IdentityStore(pool.clone())),
        google: Arc::new(NoGoogle),
        crypto: crypto.clone(),
    };
    let client = Uuid::new_v4();
    sqlx::query("INSERT INTO sso_clients(id,client_id,name,client_type,redirect_uris,scopes) VALUES($1,$2,'t','public',ARRAY['https://x.example/cb'],ARRAY['profile'])")
        .bind(client).bind(CLIENT_ID).execute(&pool).await.unwrap();
    let (owner, other) = (Uuid::new_v4(), Uuid::new_v4());
    for id in [owner, other] {
        sqlx::query(
            "INSERT INTO identity_users(id,google_subject,email,name) VALUES($1,$2,$3,'u')",
        )
        .bind(id)
        .bind(id.to_string())
        .bind(format!("{id}@example.com"))
        .execute(&pool)
        .await
        .unwrap();
    }
    let app = foreign::foreign_routes(identity, pool.clone()).expect("routes");
    Ctx {
        admin,
        schema,
        pool,
        app,
        crypto,
        client,
        owner,
        other,
    }
}

impl Ctx {
    async fn finish(self) {
        self.pool.close().await;
        self.admin
            .execute(sqlx::AssertSqlSafe(format!(
                "DROP SCHEMA {} CASCADE",
                self.schema
            )))
            .await
            .unwrap();
    }

    async fn token(&self, user: Uuid) -> String {
        let grant = Uuid::new_v4();
        sqlx::query("INSERT INTO identity_grants(id,user_id,sso_client_id,scopes,expires_at) VALUES($1,$2,$3,ARRAY['profile'],now()+interval '1 hour')")
            .bind(grant).bind(user).bind(self.client).execute(&self.pool).await.unwrap();
        let now = chrono::Utc::now().timestamp();
        use identity::application::ports::TokenCrypto;
        self.crypto
            .sign(&AccessClaims {
                iss: "https://sso.example".into(),
                sub: user,
                aud: "https://sso.example".into(),
                client_id: CLIENT_ID.into(),
                scope: "profile".into(),
                iat: now,
                exp: now + 900,
                jti: Uuid::new_v4(),
                grant_id: grant,
                is_system_root: false,
            })
            .unwrap()
    }

    async fn request(
        &self,
        user: Option<Uuid>,
        method: &str,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder().method(method).uri(uri);
        if let Some(user) = user {
            let token = self.token(user).await;
            request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        let request = match body {
            Some(body) => request
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string())),
            None => request.body(Body::empty()),
        }
        .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), 4 << 20)
            .await
            .unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    /// `POST /actions` on `/home/lookup/save`.
    async fn save(&self, user: Uuid, data: Value) -> (StatusCode, Value) {
        let body = json!({"path":"/home/lookup/save","method":"POST","data":data});
        self.request(Some(user), "POST", "/actions", Some(body))
            .await
    }

    async fn save_ok(&self, user: Uuid, data: Value) {
        let (status, body) = self.save(user, data.clone()).await;
        assert_eq!(status, StatusCode::OK, "save {data}: {body}");
    }

    async fn unclassified(&self, user: Uuid, query: &str) -> Value {
        let uri = format!("/vocabularies/unclassified{query}");
        let (status, body) = self.request(Some(user), "GET", &uri, None).await;
        assert_eq!(status, StatusCode::OK, "GET {uri}: {body}");
        body
    }

    /// Unclassified items as sorted `(kind, id, word)`, checking the exact item shape.
    async fn unclassified_items(&self, user: Uuid) -> Vec<(String, i64, String)> {
        let body = self.unclassified(user, "?limit=100").await;
        let mut items: Vec<_> = body["items"]
            .as_array()
            .unwrap_or_else(|| panic!("items must be an array: {body}"))
            .iter()
            .map(|item| {
                let kind = item["kind"].as_str().expect("kind").to_owned();
                let id = item["id"].as_i64().expect("numeric id");
                let word = item["word"].as_str().expect("word").to_owned();
                assert_eq!(item, &json!({"kind":kind,"id":id,"word":word}));
                (kind, id, word)
            })
            .collect();
        items.sort();
        assert_eq!(body["total"], json!(items.len()), "{body}");
        items
    }

    async fn classify(&self, user: Uuid, items: Value) -> (StatusCode, Value) {
        self.request(
            Some(user),
            "POST",
            "/vocabularies/classify",
            Some(json!({"items":items})),
        )
        .await
    }

    async fn word_id(&self, user: Uuid, word: &str) -> i64 {
        sqlx::query_scalar("SELECT v.id FROM foreign_vocabularies v JOIN foreign_dictionary_entries e ON e.id=v.dictionary_entry_id WHERE v.user_id=$1 AND e.word=$2")
            .bind(user).bind(word).fetch_one(&self.pool).await.unwrap()
    }

    async fn phrase_id(&self, user: Uuid, phrase: &str) -> i64 {
        sqlx::query_scalar("SELECT id FROM foreign_phrases WHERE user_id=$1 AND phrase=$2")
            .bind(user)
            .bind(phrase)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    /// Effective data of a user's saved word.
    async fn word_data(&self, user: Uuid, word: &str) -> Value {
        sqlx::query_scalar("SELECT COALESCE(v.entry_override,e.payload) FROM foreign_vocabularies v JOIN foreign_dictionary_entries e ON e.id=v.dictionary_entry_id WHERE v.user_id=$1 AND e.word=$2")
            .bind(user).bind(word).fetch_one(&self.pool).await.unwrap()
    }

    /// Effective data of a user's saved phrase.
    async fn phrase_data(&self, user: Uuid, phrase: &str) -> Value {
        sqlx::query_scalar("SELECT payload FROM foreign_phrases WHERE user_id=$1 AND phrase=$2")
            .bind(user)
            .bind(phrase)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn data(&self, user: Uuid, kind: &str, term: &str) -> Value {
        match kind {
            "word" => self.word_data(user, term).await,
            _ => self.phrase_data(user, term).await,
        }
    }

    /// Rows that predate topics: shared dictionary entry, no override, no topic/level keys.
    async fn legacy_word(&self, user: Uuid, word: &str) -> i64 {
        let dictionary: i64 = sqlx::query_scalar("INSERT INTO foreign_dictionary_entries(word,payload) VALUES($1,$2) ON CONFLICT(word) DO UPDATE SET word=EXCLUDED.word RETURNING id")
            .bind(word).bind(legacy_payload(word)).fetch_one(&self.pool).await.unwrap();
        sqlx::query_scalar("INSERT INTO foreign_vocabularies(user_id,dictionary_entry_id) VALUES($1,$2) RETURNING id")
            .bind(user).bind(dictionary).fetch_one(&self.pool).await.unwrap()
    }

    async fn legacy_phrase(&self, user: Uuid, phrase: &str) -> i64 {
        sqlx::query_scalar(
            "INSERT INTO foreign_phrases(user_id,phrase,payload) VALUES($1,$2,$3) RETURNING id",
        )
        .bind(user)
        .bind(phrase)
        .bind(legacy_payload(phrase))
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

fn legacy_payload(term: &str) -> Value {
    json!({"word":term,"phonetic":"","meanings":[{"partOfSpeech":"noun","definitions":[{"definition":"old meaning"}]}]})
}

/// Save payload for one word or phrase, without topic/level.
fn term(word: &str, definition: &str) -> Value {
    json!({"word":word,"phonetic":"","meanings":[{"part_of_speech":"noun","definition":definition}]})
}

fn with(mut data: Value, extra: Value) -> Value {
    for (key, value) in extra.as_object().unwrap() {
        data[key] = value.clone();
    }
    data
}

/// Where the classified term lives in a save request.
#[derive(Clone, Copy, Debug)]
enum Shape {
    Word,
    Phrase,
    NestedPhrase,
}

const PARENT: &str = "ice";

impl Shape {
    fn term(self) -> &'static str {
        match self {
            Shape::Word => "bread",
            _ => "break the ice",
        }
    }

    fn kind(self) -> &'static str {
        match self {
            Shape::Word => "word",
            _ => "phrase",
        }
    }

    /// `extra` is merged into the term under test (the nested phrase for `NestedPhrase`).
    fn payload(self, definition: &str, extra: Value) -> Value {
        let item = with(term(self.term(), definition), extra);
        match self {
            Shape::Word => with(item, json!({"kind":"word"})),
            Shape::Phrase => with(item, json!({"kind":"phrase"})),
            Shape::NestedPhrase => with(
                term(PARENT, definition),
                json!({"kind":"word","phrases":[item]}),
            ),
        }
    }
}

#[track_caller]
fn assert_class(data: &Value, topic: Option<&str>, level: Option<&str>) {
    assert_eq!(data["topic"].as_str(), topic, "topic of {data}");
    assert_eq!(data["level"].as_str(), level, "level of {data}");
}

#[track_caller]
fn assert_error(response: (StatusCode, Value), status: StatusCode, code: &str) {
    assert_eq!(response.0, status, "body: {}", response.1);
    assert_eq!(response.1["error"], code, "body: {}", response.1);
}

// ---------------------------------------------------------------------------
// Saving through POST /actions
// ---------------------------------------------------------------------------

async fn check_save_keeps_and_merges(shape: Shape) {
    let ctx = setup().await;
    let (owner, kind, name) = (ctx.owner, shape.kind(), shape.term());

    let extra = json!({"topic":"food","level":"easy"});
    ctx.save_ok(owner, shape.payload("first", extra)).await;
    let data = ctx.data(owner, kind, name).await;
    assert_class(&data, Some("food"), Some("easy"));

    ctx.save_ok(owner, shape.payload("second", json!({}))).await;
    let data = ctx.data(owner, kind, name).await;
    assert_class(&data, Some("food"), Some("easy"));
    assert_eq!(
        data["meanings"][0]["definitions"][0]["definition"],
        "second"
    );

    let extra = json!({"topic":null,"level":null});
    ctx.save_ok(owner, shape.payload("third", extra)).await;
    let data = ctx.data(owner, kind, name).await;
    assert_class(&data, Some("food"), Some("easy"));

    let extra = json!({"level":"hard"});
    ctx.save_ok(owner, shape.payload("fourth", extra)).await;
    let data = ctx.data(owner, kind, name).await;
    assert_class(&data, Some("food"), Some("hard"));

    let extra = json!({"topic":"travel","level":null});
    ctx.save_ok(owner, shape.payload("fifth", extra)).await;
    let data = ctx.data(owner, kind, name).await;
    assert_class(&data, Some("travel"), Some("hard"));
    ctx.finish().await;
}

#[tokio::test]
async fn word_save_keeps_and_merges_topic_and_level() {
    check_save_keeps_and_merges(Shape::Word).await;
}

#[tokio::test]
async fn phrase_save_keeps_and_merges_topic_and_level() {
    check_save_keeps_and_merges(Shape::Phrase).await;
}

#[tokio::test]
async fn nested_phrase_save_keeps_and_merges_topic_and_level() {
    check_save_keeps_and_merges(Shape::NestedPhrase).await;
}

async fn check_save_rejects_unknown_values(shape: Shape) {
    let ctx = setup().await;
    let (owner, kind, name) = (ctx.owner, shape.kind(), shape.term());
    let extra = json!({"topic":"food","level":"easy"});
    ctx.save_ok(owner, shape.payload("first", extra)).await;
    let before = ctx.data(owner, kind, name).await;
    assert_class(&before, Some("food"), Some("easy"));

    for (extra, code) in [
        (json!({"topic":"sports","level":"hard"}), "invalid_topic"),
        (json!({"topic":"travel","level":"expert"}), "invalid_level"),
    ] {
        let response = ctx.save(owner, shape.payload("changed", extra)).await;
        assert_error(response, StatusCode::BAD_REQUEST, code);
        assert_eq!(ctx.data(owner, kind, name).await, before);
        if matches!(shape, Shape::NestedPhrase) {
            let parent = ctx.word_data(owner, PARENT).await;
            assert_eq!(
                parent["meanings"][0]["definitions"][0]["definition"],
                "first"
            );
        }
    }
    ctx.finish().await;
}

#[tokio::test]
async fn word_save_rejects_unknown_topic_and_level() {
    check_save_rejects_unknown_values(Shape::Word).await;
}

#[tokio::test]
async fn phrase_save_rejects_unknown_topic_and_level() {
    check_save_rejects_unknown_values(Shape::Phrase).await;
}

#[tokio::test]
async fn nested_phrase_save_rejects_unknown_topic_and_level() {
    check_save_rejects_unknown_values(Shape::NestedPhrase).await;
}

#[tokio::test]
async fn null_topic_and_level_on_new_items_count_as_not_sent() {
    let ctx = setup().await;
    for shape in [Shape::Word, Shape::Phrase] {
        let extra = json!({"topic":null,"level":null});
        ctx.save_ok(ctx.owner, shape.payload("first", extra)).await;
        let data = ctx.data(ctx.owner, shape.kind(), shape.term()).await;
        assert_class(&data, None, None);
    }
    assert_eq!(ctx.unclassified_items(ctx.owner).await.len(), 2);
    ctx.finish().await;
}

#[tokio::test]
async fn legacy_payloads_without_topic_and_level_stay_readable() {
    let ctx = setup().await;
    let word = ctx.legacy_word(ctx.owner, "bread").await;
    let phrase = ctx.legacy_phrase(ctx.owner, "break the ice").await;

    for (uri, expected) in [
        ("/pages?path=/home/vocab", "bread"),
        ("/pages?path=/home/phrases", "break the ice"),
        ("/vocabularies", "bread"),
    ] {
        let (status, body) = ctx.request(Some(ctx.owner), "GET", uri, None).await;
        assert_eq!(status, StatusCode::OK, "GET {uri}: {body}");
        assert_eq!(body["items"][0]["word"], expected, "GET {uri}: {body}");
    }
    assert_eq!(
        ctx.unclassified_items(ctx.owner).await,
        vec![
            ("phrase".into(), phrase, "break the ice".into()),
            ("word".into(), word, "bread".into()),
        ]
    );
    ctx.finish().await;
}

// ---------------------------------------------------------------------------
// GET /vocabularies/unclassified
// ---------------------------------------------------------------------------

#[tokio::test]
async fn unclassified_lists_only_own_items_without_topic() {
    let ctx = setup().await;
    let word = ctx.legacy_word(ctx.owner, "bread").await;
    let phrase = ctx.legacy_phrase(ctx.owner, "break the ice").await;
    ctx.legacy_word(ctx.other, "river").await;
    ctx.legacy_phrase(ctx.other, "piece of cake").await;
    for (kind, name, extra) in [
        ("word", "rice", json!({"topic":"food","level":"easy"})),
        ("word", "train", json!({"topic":"travel"})),
        ("word", "cloud", json!({"level":"hard"})),
        (
            "phrase",
            "hit the road",
            json!({"topic":"travel","level":"medium"}),
        ),
    ] {
        let data = with(term(name, "meaning"), extra);
        ctx.save_ok(ctx.owner, with(data, json!({"kind":kind})))
            .await;
    }
    // A level alone does not classify an item: only the topic does.
    let level_only = ctx.word_id(ctx.owner, "cloud").await;

    assert_eq!(
        ctx.unclassified_items(ctx.owner).await,
        vec![
            ("phrase".into(), phrase, "break the ice".into()),
            ("word".into(), word, "bread".into()),
            ("word".into(), level_only, "cloud".into()),
        ]
    );
    ctx.finish().await;
}

#[tokio::test]
async fn unclassified_limit_caps_items_but_not_total() {
    let ctx = setup().await;
    ctx.legacy_word(ctx.owner, "bread").await;
    ctx.legacy_word(ctx.owner, "river").await;
    ctx.legacy_phrase(ctx.owner, "break the ice").await;

    let body = ctx.unclassified(ctx.owner, "?limit=1").await;
    assert_eq!(body["items"].as_array().map(Vec::len), Some(1), "{body}");
    assert_eq!(body["total"], 3, "{body}");

    let body = ctx.unclassified(ctx.owner, "").await;
    assert_eq!(body["items"].as_array().map(Vec::len), Some(3), "{body}");
    assert_eq!(body["total"], 3, "{body}");
    ctx.finish().await;
}

// ---------------------------------------------------------------------------
// POST /vocabularies/classify
// ---------------------------------------------------------------------------

#[tokio::test]
async fn classify_updates_words_and_phrases() {
    let ctx = setup().await;
    let word = ctx.legacy_word(ctx.owner, "bread").await;
    ctx.save_ok(ctx.owner, Shape::Phrase.payload("kept meaning", json!({})))
        .await;
    let phrase = ctx.phrase_id(ctx.owner, "break the ice").await;
    let left = ctx.legacy_word(ctx.owner, "river").await;

    let (status, body) = ctx
        .classify(
            ctx.owner,
            json!([
                {"kind":"word","id":word,"topic":"food","level":"easy"},
                {"kind":"phrase","id":phrase,"topic":"people","level":"hard"}
            ]),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, json!({"updated":2}));

    let data = ctx.word_data(ctx.owner, "bread").await;
    assert_class(&data, Some("food"), Some("easy"));
    assert_eq!(
        data["meanings"][0]["definitions"][0]["definition"],
        "old meaning"
    );
    let data = ctx.phrase_data(ctx.owner, "break the ice").await;
    assert_class(&data, Some("people"), Some("hard"));
    assert_eq!(
        data["meanings"][0]["definitions"][0]["definition"],
        "kept meaning"
    );

    assert_eq!(
        ctx.unclassified_items(ctx.owner).await,
        vec![("word".into(), left, "river".into())]
    );
    ctx.finish().await;
}

#[tokio::test]
async fn classify_accepts_every_listed_topic_and_level() {
    let ctx = setup().await;
    let id = ctx.legacy_word(ctx.owner, "bread").await;
    let topics = [
        "daily-life",
        "food",
        "travel",
        "work",
        "technology",
        "education",
        "health",
        "nature",
        "people",
        "entertainment",
        "society",
        "other",
    ];
    for (topic, level) in topics
        .into_iter()
        .zip(["easy", "medium", "hard"].into_iter().cycle())
    {
        let (status, body) = ctx
            .classify(
                ctx.owner,
                json!([{"kind":"word","id":id,"topic":topic,"level":level}]),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{topic}/{level}: {body}");
        let data = ctx.word_data(ctx.owner, "bread").await;
        assert_class(&data, Some(topic), Some(level));
    }
    ctx.finish().await;
}

#[tokio::test]
async fn classify_does_not_touch_another_user_with_the_same_term() {
    let ctx = setup().await;
    // Both users share one dictionary entry and neither has a private override.
    let word = ctx.legacy_word(ctx.owner, "bread").await;
    let other_word = ctx.legacy_word(ctx.other, "bread").await;
    let phrase = ctx.legacy_phrase(ctx.owner, "break the ice").await;
    let other_phrase = ctx.legacy_phrase(ctx.other, "break the ice").await;
    let before_word = ctx.word_data(ctx.other, "bread").await;
    let before_phrase = ctx.phrase_data(ctx.other, "break the ice").await;

    let (status, body) = ctx
        .classify(
            ctx.owner,
            json!([
                {"kind":"word","id":word,"topic":"food","level":"easy"},
                {"kind":"phrase","id":phrase,"topic":"people","level":"hard"}
            ]),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    assert_eq!(ctx.word_data(ctx.other, "bread").await, before_word);
    assert_eq!(
        ctx.phrase_data(ctx.other, "break the ice").await,
        before_phrase
    );
    assert_eq!(
        ctx.unclassified_items(ctx.other).await,
        vec![
            ("phrase".into(), other_phrase, "break the ice".into()),
            ("word".into(), other_word, "bread".into()),
        ]
    );
    ctx.finish().await;
}

#[tokio::test]
async fn classify_rejects_bad_batches_without_updating() {
    let ctx = setup().await;
    let id = ctx.legacy_word(ctx.owner, "bread").await;
    let good = json!({"kind":"word","id":id,"topic":"food","level":"easy"});
    let before = ctx.word_data(ctx.owner, "bread").await;

    for (items, code) in [
        (json!([]), "invalid_items"),
        (
            json!([good, {"kind":"sentence","id":id,"topic":"food","level":"easy"}]),
            "invalid_items",
        ),
        (
            json!([good, {"kind":"word","id":id,"topic":"sports","level":"easy"}]),
            "invalid_topic",
        ),
        (
            json!([good, {"kind":"word","id":id,"topic":"food","level":"expert"}]),
            "invalid_level",
        ),
    ] {
        let response = ctx.classify(ctx.owner, items).await;
        assert_error(response, StatusCode::BAD_REQUEST, code);
        assert_eq!(ctx.word_data(ctx.owner, "bread").await, before);
    }
    ctx.finish().await;
}

#[tokio::test]
async fn classify_allows_100_items_and_rejects_101() {
    let ctx = setup().await;
    let mut items = Vec::new();
    for n in 0u8..101 {
        let name = format!(
            "phrase {}{}",
            char::from(b'a' + n / 26),
            char::from(b'a' + n % 26)
        );
        let id = ctx.legacy_phrase(ctx.owner, &name).await;
        items.push(json!({"kind":"phrase","id":id,"topic":"other","level":"medium"}));
    }

    let response = ctx.classify(ctx.owner, json!(items)).await;
    assert_error(response, StatusCode::BAD_REQUEST, "invalid_items");
    assert_eq!(ctx.unclassified(ctx.owner, "?limit=1").await["total"], 101);

    let (status, body) = ctx.classify(ctx.owner, json!(items[..100])).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, json!({"updated":100}));
    assert_eq!(ctx.unclassified(ctx.owner, "?limit=1").await["total"], 1);
    ctx.finish().await;
}

#[tokio::test]
async fn classify_with_missing_or_foreign_id_updates_nothing() {
    let ctx = setup().await;
    let word = ctx.legacy_word(ctx.owner, "bread").await;
    let phrase = ctx.legacy_phrase(ctx.owner, "break the ice").await;
    let other_word = ctx.legacy_word(ctx.other, "river").await;
    let other_phrase = ctx.legacy_phrase(ctx.other, "piece of cake").await;

    for (kind, id) in [
        ("word", i64::MAX),
        ("phrase", i64::MAX),
        ("word", other_word),
        ("phrase", other_phrase),
    ] {
        let response = ctx
            .classify(
                ctx.owner,
                json!([
                    {"kind":"word","id":word,"topic":"food","level":"easy"},
                    {"kind":"phrase","id":phrase,"topic":"food","level":"easy"},
                    {"kind":kind,"id":id,"topic":"food","level":"easy"}
                ]),
            )
            .await;
        assert_error(response, StatusCode::NOT_FOUND, "not_found");
        for (user, kind, name) in [
            (ctx.owner, "word", "bread"),
            (ctx.owner, "phrase", "break the ice"),
            (ctx.other, "word", "river"),
            (ctx.other, "phrase", "piece of cake"),
        ] {
            assert_class(&ctx.data(user, kind, name).await, None, None);
        }
    }
    ctx.finish().await;
}

#[tokio::test]
async fn unclassified_and_classify_require_a_token() {
    let ctx = setup().await;
    let id = ctx.legacy_word(ctx.owner, "bread").await;

    let (status, body) = ctx
        .request(None, "GET", "/vocabularies/unclassified?limit=10", None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");

    let items = json!({"items":[{"kind":"word","id":id,"topic":"food","level":"easy"}]});
    let (status, body) = ctx
        .request(None, "POST", "/vocabularies/classify", Some(items))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    assert_class(&ctx.word_data(ctx.owner, "bread").await, None, None);
    ctx.finish().await;
}
