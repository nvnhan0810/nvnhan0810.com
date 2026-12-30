//! Integration tests for topic based learning: steps, flashcards, quiz, unlocking,
//! points, strength decay and streak.
//!
//! Requires PostgreSQL via `TEST_DATABASE_URL` (or `DATABASE_URL`); every test runs
//! in its own schema. The router is exercised without the `/foreign` prefix that
//! api-gateway adds.
//!
//! Assumptions where the specification does not name the shape:
//! - answers send `question`/`option` as zero based indexes, and `options` are strings;
//! - a `meaning` question prompts a term and offers `definition_vi` values, a `word`
//!   question prompts a `definition_vi` and offers terms;
//! - total points are exposed by `GET /topics` under key(s) containing `points`;
//! - time is simulated only through `foreign_topic_attempts.completed_at`.

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};
use chrono::{DateTime, Days, FixedOffset, NaiveDate, TimeDelta, Utc};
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
use std::{collections::BTreeSet, path::Path, sync::Arc};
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
        unreachable!("topic learning never calls Google")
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
        .expect("TEST_DATABASE_URL or DATABASE_URL must point to PostgreSQL")
}

fn sorted_sql(dir: &str, suffix: &str) -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(dir);
    let mut paths: Vec<_> = std::fs::read_dir(&root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.to_string_lossy().ends_with(suffix))
        .collect();
    paths.sort();
    paths
        .into_iter()
        .map(|path| std::fs::read_to_string(path).unwrap())
        .collect()
}

async fn connect_schema(url: &str, schema: &str) -> PgPool {
    let schema = schema.to_owned();
    PgPoolOptions::new()
        .max_connections(4)
        .after_connect(move |connection, _| {
            let schema = schema.clone();
            Box::pin(async move {
                sqlx::query("SELECT set_config('search_path',$1,false)")
                    .bind(schema)
                    .execute(connection)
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
    let schema = format!("topic_learning_test_{}", Uuid::new_v4().simple());
    admin
        .execute(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
        .await
        .unwrap();
    let pool = connect_schema(&url, &schema).await;
    for dir in ["../identity/migrations", "migrations"] {
        for sql in sorted_sql(dir, ".up.sql") {
            pool.execute(sqlx::raw_sql(sqlx::AssertSqlSafe(sql)))
                .await
                .unwrap();
        }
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

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

const WORDS: [&str; 12] = [
    "apple", "bread", "cherry", "dumpling", "eggplant", "fennel", "ginger", "honey", "kumquat",
    "lentil", "mango", "noodle",
];
const PHRASES: [&str; 3] = ["piece of cake", "spill the beans", "in a nutshell"];

/// A saved word or phrase; `vi` is unique so answers can be derived from it.
#[derive(Clone, Debug)]
struct Item {
    kind: &'static str,
    id: i64,
    term: &'static str,
    vi: String,
}

impl Item {
    fn key(&self) -> (String, i64) {
        (self.kind.to_owned(), self.id)
    }
}

fn keys(items: &[Item]) -> BTreeSet<(String, i64)> {
    items.iter().map(Item::key).collect()
}

fn vi_of(term: &str) -> String {
    let number = WORDS
        .iter()
        .chain(PHRASES.iter())
        .position(|candidate| *candidate == term)
        .expect("fixture term");
    format!("nghĩa riêng số {number:02}")
}

/// A flashcard list item as `(kind, id)`.
fn card_key(card: &Value) -> (String, i64) {
    (
        card["kind"].as_str().expect("kind").to_owned(),
        card["id"].as_i64().expect("numeric item id"),
    )
}

/// Step and attempt identifiers may be numbers or strings.
fn id_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        other => panic!("expected an identifier, got {other}"),
    }
}

/// The fixture a quiz question asks about, and the index of its right option.
fn solve(items: &[Item], question: &Value) -> (Item, usize) {
    let prompt = question["prompt"].as_str().expect("prompt");
    let kind = question["type"].as_str().expect("type");
    let asked = |item: &Item| match kind {
        "meaning" => item.term.to_owned(),
        "word" => item.vi.clone(),
        other => panic!("unknown question type {other}"),
    };
    let item = items
        .iter()
        .find(|item| prompt == asked(item))
        .or_else(|| items.iter().find(|item| prompt.contains(&asked(item))))
        .unwrap_or_else(|| panic!("no fixture matches prompt: {question}"));
    let answer = match kind {
        "meaning" => item.vi.clone(),
        _ => item.term.to_owned(),
    };
    let options = question["options"].as_array().expect("options");
    let index = options
        .iter()
        .position(|option| option.as_str() == Some(answer.as_str()))
        .unwrap_or_else(|| panic!("right answer {answer:?} missing: {question}"));
    (item.clone(), index)
}

#[track_caller]
fn assert_error(response: (StatusCode, Value), status: StatusCode, code: &str) {
    assert_eq!(response.0, status, "body: {}", response.1);
    assert_eq!(response.1["error"], code, "body: {}", response.1);
}

#[track_caller]
fn assert_statuses(steps: &[Value], expected: &[&str]) {
    let actual: Vec<_> = steps.iter().map(|s| s["status"].as_str()).collect();
    let expected: Vec<_> = expected.iter().map(|s| Some(*s)).collect();
    assert_eq!(actual, expected, "{steps:?}");
}

struct Quiz {
    attempt: String,
    questions: Vec<Value>,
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
        let now = Utc::now().timestamp();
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

    async fn get_ok(&self, user: Uuid, uri: &str) -> Value {
        let (status, body) = self.request(Some(user), "GET", uri, None).await;
        assert_eq!(status, StatusCode::OK, "GET {uri}: {body}");
        body
    }

    async fn save_word(
        &self,
        user: Uuid,
        term: &'static str,
        topic: Option<&str>,
        level: Option<&str>,
    ) -> Item {
        let vi = vi_of(term);
        let mut body = json!({"word":term,"phonetic":"","meanings":[{"partOfSpeech":"noun",
            "definitions":[{"definition":format!("english sense of {term}"),"definition_vi":vi}]}]});
        if let Some(topic) = topic {
            body["topic"] = json!(topic);
        }
        if let Some(level) = level {
            body["level"] = json!(level);
        }
        let (status, response) = self
            .request(Some(user), "POST", "/vocabularies", Some(body))
            .await;
        assert_eq!(status, StatusCode::CREATED, "save {term}: {response}");
        Item {
            kind: "word",
            id: response["id"].as_i64().expect("word id"),
            term,
            vi,
        }
    }

    async fn save_phrase(
        &self,
        user: Uuid,
        term: &'static str,
        topic: Option<&str>,
        level: Option<&str>,
    ) -> Item {
        let vi = vi_of(term);
        let mut data = json!({"kind":"phrase","word":term,"meanings":[{"part_of_speech":"phrase",
            "definition":format!("english sense of {term}"),"definition_vi":vi}]});
        if let Some(topic) = topic {
            data["topic"] = json!(topic);
        }
        if let Some(level) = level {
            data["level"] = json!(level);
        }
        let body = json!({"path":"/home/lookup/save","method":"POST","data":data});
        let (status, response) = self
            .request(Some(user), "POST", "/actions", Some(body))
            .await;
        assert_eq!(status, StatusCode::OK, "save {term}: {response}");
        let id =
            sqlx::query_scalar("SELECT id FROM foreign_phrases WHERE user_id=$1 AND phrase=$2")
                .bind(user)
                .bind(term)
                .fetch_one(&self.pool)
                .await
                .unwrap();
        Item {
            kind: "phrase",
            id,
            term,
            vi,
        }
    }

    /// Saves `WORDS[range]` for the owner under one topic and level.
    async fn words(&self, range: std::ops::Range<usize>, topic: &str, level: &str) -> Vec<Item> {
        let mut items = Vec::new();
        for term in &WORDS[range] {
            items.push(
                self.save_word(self.owner, term, Some(topic), Some(level))
                    .await,
            );
        }
        items
    }

    async fn steps(&self, user: Uuid, topic: &str) -> Vec<Value> {
        let body = self.get_ok(user, &format!("/topics/{topic}")).await;
        body["steps"]
            .as_array()
            .unwrap_or_else(|| panic!("steps must be an array: {body}"))
            .clone()
    }

    async fn cards(&self, user: Uuid, topic: &str, step: &str) -> Vec<Value> {
        let body = self
            .get_ok(user, &format!("/topics/{topic}/steps/{step}"))
            .await;
        body["items"]
            .as_array()
            .unwrap_or_else(|| panic!("items must be an array: {body}"))
            .clone()
    }

    async fn card_keys(&self, user: Uuid, topic: &str, step: &str) -> BTreeSet<(String, i64)> {
        let cards = self.cards(user, topic, step).await;
        let keys: BTreeSet<_> = cards.iter().map(card_key).collect();
        assert_eq!(keys.len(), cards.len(), "duplicated cards: {cards:?}");
        keys
    }

    async fn start(&self, user: Uuid, topic: &str, step: &str) -> (StatusCode, Value) {
        let uri = format!("/topics/{topic}/steps/{step}/attempts");
        self.request(Some(user), "POST", &uri, None).await
    }

    async fn quiz(&self, user: Uuid, topic: &str, step: &str) -> Quiz {
        let (status, body) = self.start(user, topic, step).await;
        assert_eq!(status, StatusCode::CREATED, "start quiz: {body}");
        let questions = body["questions"]
            .as_array()
            .unwrap_or_else(|| panic!("questions must be an array: {body}"))
            .clone();
        assert_eq!(body["total"], json!(questions.len()), "{body}");
        Quiz {
            attempt: id_text(&body["attempt_id"]),
            questions,
        }
    }

    async fn answer(
        &self,
        user: Uuid,
        attempt: &str,
        question: usize,
        option: usize,
    ) -> (StatusCode, Value) {
        let uri = format!("/topic-attempts/{attempt}/answers");
        let body = json!({"question":question,"option":option});
        self.request(Some(user), "POST", &uri, Some(body)).await
    }

    /// Answers every question, missing those whose fixture satisfies `miss`, and
    /// returns the final `result`.
    async fn play(
        &self,
        items: &[Item],
        quiz: &Quiz,
        miss: impl Fn(usize, &Item) -> bool,
    ) -> Value {
        let total = quiz.questions.len();
        let mut result = Value::Null;
        for (position, question) in quiz.questions.iter().enumerate() {
            let index = question["index"].as_u64().expect("index") as usize;
            let (item, right) = solve(items, question);
            let wrong = miss(position, &item);
            let option = if wrong { (right + 1) % 4 } else { right };
            let (status, body) = self.answer(self.owner, &quiz.attempt, index, option).await;
            assert_eq!(status, StatusCode::OK, "answer {question}: {body}");
            assert_eq!(body["correct"], json!(!wrong), "{body}");
            assert_eq!(body["correct_option"], json!(right), "{body}");
            assert_eq!(body["answered"], json!(position + 1), "{body}");
            assert_eq!(body["total"], json!(total), "{body}");
            let reveal = body["reveal"].to_string();
            assert!(
                reveal.contains(item.term) && reveal.contains(&item.vi),
                "reveal of {}: {body}",
                item.term
            );
            if position + 1 < total {
                assert!(body["result"].is_null(), "early result: {body}");
            } else {
                assert!(body["result"].is_object(), "missing result: {body}");
                result = body["result"].clone();
            }
        }
        result
    }

    /// One full quiz on a step with the first `mistakes` questions answered wrongly.
    async fn study(
        &self,
        items: &[Item],
        topic: &str,
        step: &str,
        mistakes: usize,
    ) -> (Quiz, Value) {
        let quiz = self.quiz(self.owner, topic, step).await;
        let result = self
            .play(items, &quiz, |position, _| position < mistakes)
            .await;
        (quiz, result)
    }

    async fn set_completed_at(&self, attempt: &str, at: DateTime<Utc>) {
        let updated =
            sqlx::query("UPDATE foreign_topic_attempts SET completed_at=$1 WHERE id::text=$2")
                .bind(at)
                .bind(attempt)
                .execute(&self.pool)
                .await
                .unwrap();
        assert_eq!(updated.rows_affected(), 1, "attempt {attempt}");
    }

    async fn overview(&self, user: Uuid) -> Value {
        self.get_ok(user, "/topics").await
    }

    async fn assert_streak(&self, current: u64, longest: u64, active_today: bool) {
        let body = self.overview(self.owner).await;
        assert_eq!(
            body["streak"],
            json!({"current":current,"longest":longest,"active_today":active_today}),
            "{body}"
        );
    }

    async fn memory_level(&self, vocabulary: i64) -> Option<i16> {
        sqlx::query_scalar::<_, Option<i16>>(
            "SELECT level FROM foreign_vocabulary_memory WHERE vocabulary_id=$1",
        )
        .bind(vocabulary)
        .fetch_optional(&self.pool)
        .await
        .unwrap()
        .flatten()
    }
}

/// Every value stored under a key containing `points`, anywhere in `value`.
fn point_fields(value: &Value, path: &str, found: &mut Vec<(String, Value)>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                let path = format!("{path}/{key}");
                if key.contains("points") {
                    found.push((path.clone(), child.clone()));
                }
                point_fields(child, &path, found);
            }
        }
        Value::Array(list) => {
            for (index, child) in list.iter().enumerate() {
                point_fields(child, &format!("{path}/{index}"), found);
            }
        }
        _ => {}
    }
}

#[track_caller]
fn points_of(overview: &Value, expected_total: u64) -> Vec<(String, Value)> {
    let mut found = Vec::new();
    point_fields(overview, "", &mut found);
    assert!(
        found
            .iter()
            .any(|(_, v)| v.as_u64() == Some(expected_total)),
        "total points {expected_total} not exposed: {overview}"
    );
    found
}

// ---------------------------------------------------------------------------
// Authentication
// ---------------------------------------------------------------------------

#[tokio::test]
async fn every_topic_api_requires_a_token() {
    let ctx = setup().await;
    for (method, uri, body) in [
        ("GET", "/topics", None),
        ("GET", "/topics/food", None),
        ("GET", "/topics/food/steps/1", None),
        ("POST", "/topics/food/steps/1/attempts", None),
        (
            "POST",
            "/topic-attempts/1/answers",
            Some(json!({"question":0,"option":0})),
        ),
    ] {
        let (status, response) = ctx.request(None, method, uri, body).await;
        assert_eq!(
            status,
            StatusCode::UNAUTHORIZED,
            "{method} {uri}: {response}"
        );
    }
    ctx.finish().await;
}

// ---------------------------------------------------------------------------
// Steps
// ---------------------------------------------------------------------------

#[tokio::test]
async fn steps_are_chunked_by_level_and_unlock_in_order() {
    let ctx = setup().await;
    let owner = ctx.owner;
    // Hard words are saved first: order must come from the level, not insertion.
    let hard = ctx.words(7..9, "food", "hard").await;
    let easy = ctx.words(0..7, "food", "easy").await;
    let all: Vec<_> = easy.iter().chain(&hard).cloned().collect();

    let steps = ctx.steps(owner, "food").await;
    let shape: Vec<_> = steps
        .iter()
        .map(|s| {
            (
                s["number"].as_u64(),
                s["level"].as_str(),
                s["item_count"].as_u64(),
            )
        })
        .collect();
    assert_eq!(
        shape,
        [
            (Some(1), Some("easy"), Some(6)),
            (Some(2), Some("easy"), Some(1)),
            (Some(3), Some("hard"), Some(2)),
        ]
    );
    assert_statuses(&steps, &["available", "locked", "locked"]);
    for step in &steps {
        assert_eq!(step["attempts"], 0, "{step}");
        assert_eq!(step["needs_review"], false, "{step}");
    }
    let ids: Vec<_> = steps.iter().map(|s| id_text(&s["id"])).collect();
    let first = ctx.card_keys(owner, "food", &ids[0]).await;

    for _ in 0..3 {
        assert_eq!(ctx.steps(owner, "food").await, steps);
        assert_eq!(ctx.card_keys(owner, "food", &ids[0]).await, first);
    }

    ctx.study(&all, "food", &ids[0], 0).await;
    let second = ctx.card_keys(owner, "food", &ids[1]).await;
    assert_eq!(first.len(), 6);
    assert_eq!(second.len(), 1);
    assert_eq!(
        first.union(&second).cloned().collect::<BTreeSet<_>>(),
        keys(&easy)
    );
    let (quiz, result) = ctx.study(&all, "food", &ids[1], 0).await;
    assert_eq!(quiz.questions.len(), 1);
    assert_eq!(result["passed"], true, "{result}");
    assert_eq!(ctx.card_keys(owner, "food", &ids[2]).await, keys(&hard));
    let after: Vec<_> = ctx
        .steps(owner, "food")
        .await
        .iter()
        .map(|s| id_text(&s["id"]))
        .collect();
    assert_eq!(after, ids);
    ctx.finish().await;
}

#[tokio::test]
async fn enrichment_supplies_missing_topics_without_replacing_manual_classification() {
    let ctx = setup().await;
    let owner = ctx.owner;
    let enriched = ctx.save_word(owner, WORDS[0], None, None).await;
    let manual = ctx
        .save_word(owner, WORDS[1], Some("travel"), Some("hard"))
        .await;
    ctx.save_word(owner, WORDS[2], None, None).await;
    ctx.save_phrase(owner, PHRASES[0], None, None).await;
    assert_eq!(ctx.overview(owner).await["unclassified_count"], 3);

    sqlx::query("UPDATE foreign_dictionary_entries SET metadata=$1 WHERE word IN ($2,$3)")
        .bind(json!({"group":"Food","level":"A2"}))
        .bind(WORDS[0])
        .bind(WORDS[1])
        .execute(&ctx.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE foreign_dictionary_entries SET metadata=$1 WHERE word=$2")
        .bind(json!({"group":"Unknown","level":"C1"}))
        .bind(WORDS[2])
        .execute(&ctx.pool)
        .await
        .unwrap();

    let overview = ctx.overview(owner).await;
    assert_eq!(overview["unclassified_count"], 2, "{overview}");
    let remaining = ctx
        .get_ok(owner, "/vocabularies/unclassified?limit=100")
        .await;
    assert_eq!(remaining["total"], 2, "{remaining}");
    assert_eq!(remaining["items"][0]["word"], WORDS[2]);
    assert_eq!(remaining["items"][1]["word"], PHRASES[0]);

    let food = ctx.steps(owner, "food").await;
    assert_eq!(food.len(), 1);
    assert_eq!(food[0]["level"], "easy");
    assert_eq!(
        ctx.card_keys(owner, "food", &id_text(&food[0]["id"])).await,
        keys(&[enriched])
    );
    let travel = ctx.steps(owner, "travel").await;
    assert_eq!(travel.len(), 1);
    assert_eq!(travel[0]["level"], "hard");
    assert_eq!(
        ctx.card_keys(owner, "travel", &id_text(&travel[0]["id"]))
            .await,
        keys(&[manual])
    );
    assert_eq!(ctx.overview(ctx.other).await["unclassified_count"], 0);
    ctx.finish().await;
}

#[tokio::test]
async fn missing_level_is_medium_and_missing_topic_is_unclassified() {
    let ctx = setup().await;
    let owner = ctx.owner;
    let no_level = ctx.save_word(owner, WORDS[0], Some("travel"), None).await;
    let phrase = ctx
        .save_phrase(owner, PHRASES[0], Some("travel"), None)
        .await;
    ctx.save_word(owner, WORDS[1], None, None).await;
    ctx.save_word(owner, WORDS[2], None, Some("easy")).await;
    ctx.save_phrase(owner, PHRASES[1], None, None).await;

    let steps = ctx.steps(owner, "travel").await;
    assert_eq!(steps.len(), 1, "{steps:?}");
    assert_eq!(steps[0]["level"], "medium");
    assert_eq!(steps[0]["item_count"], 2);
    let step = id_text(&steps[0]["id"]);
    assert_eq!(
        ctx.card_keys(owner, "travel", &step).await,
        keys(&[no_level, phrase])
    );
    let body = ctx.overview(owner).await;
    assert_eq!(body["unclassified_count"], 3, "{body}");
    let body = ctx.overview(ctx.other).await;
    assert_eq!(body["unclassified_count"], 0, "{body}");
    ctx.finish().await;
}

#[tokio::test]
async fn passed_step_is_frozen_when_words_are_added() {
    let ctx = setup().await;
    let owner = ctx.owner;
    let mut all = ctx.words(0..4, "food", "easy").await;
    let step = id_text(&ctx.steps(owner, "food").await[0]["id"]);
    let before = ctx.card_keys(owner, "food", &step).await;
    ctx.study(&all, "food", &step, 0).await;

    all.extend(ctx.words(4..7, "food", "easy").await);
    let steps = ctx.steps(owner, "food").await;
    assert_eq!(id_text(&steps[0]["id"]), step);
    assert_eq!(steps[0]["item_count"], 4, "{steps:?}");
    assert_eq!(steps[0]["status"], "passed", "{steps:?}");
    assert_eq!(ctx.card_keys(owner, "food", &step).await, before);
    let count: u64 = steps.iter().filter_map(|s| s["item_count"].as_u64()).sum();
    assert_eq!(count, 7, "new words must reach a later step: {steps:?}");
    ctx.finish().await;
}

#[tokio::test]
async fn empty_topic_has_no_steps_and_unknown_slug_is_not_found() {
    let ctx = setup().await;
    assert!(ctx.steps(ctx.owner, "health").await.is_empty());
    assert_error(
        ctx.request(Some(ctx.owner), "GET", "/topics/astrology", None)
            .await,
        StatusCode::NOT_FOUND,
        "topic_not_found",
    );
    ctx.finish().await;
}

// ---------------------------------------------------------------------------
// Flashcards
// ---------------------------------------------------------------------------

#[tokio::test]
async fn flashcards_reveal_items_and_guard_access() {
    let ctx = setup().await;
    let owner = ctx.owner;
    let mut items = ctx.words(0..5, "food", "easy").await;
    items.push(
        ctx.save_phrase(owner, PHRASES[0], Some("food"), Some("easy"))
            .await,
    );
    ctx.words(5..6, "food", "hard").await;
    let steps = ctx.steps(owner, "food").await;
    let (first, locked) = (id_text(&steps[0]["id"]), id_text(&steps[1]["id"]));

    let cards = ctx.cards(owner, "food", &first).await;
    assert_eq!(cards.len(), items.len(), "{cards:?}");
    for item in &items {
        let card = cards
            .iter()
            .find(|card| card_key(card) == item.key())
            .unwrap_or_else(|| panic!("missing {item:?}: {cards:?}"));
        let reveal = card["reveal"].to_string();
        assert!(
            reveal.contains(item.term) && reveal.contains(&item.vi),
            "{card}"
        );
    }

    let get = |user, uri: String| {
        let ctx = &ctx;
        async move { ctx.request(Some(user), "GET", &uri, None).await }
    };
    assert_error(
        get(owner, format!("/topics/food/steps/{locked}")).await,
        StatusCode::FORBIDDEN,
        "step_locked",
    );
    for (user, uri) in [
        (ctx.other, format!("/topics/food/steps/{first}")),
        (owner, format!("/topics/travel/steps/{first}")),
        (owner, "/topics/food/steps/999999999".to_owned()),
    ] {
        assert_error(
            get(user, uri).await,
            StatusCode::NOT_FOUND,
            "step_not_found",
        );
    }
    ctx.finish().await;
}

// ---------------------------------------------------------------------------
// Quiz
// ---------------------------------------------------------------------------

#[tokio::test]
async fn quiz_asks_each_item_once_without_leaking_answers() {
    let ctx = setup().await;
    let owner = ctx.owner;
    let mut items = ctx.words(0..4, "food", "easy").await;
    for term in &PHRASES[..2] {
        items.push(
            ctx.save_phrase(owner, term, Some("food"), Some("easy"))
                .await,
        );
    }
    let step = id_text(&ctx.steps(owner, "food").await[0]["id"]);
    let (status, body) = ctx.start(owner, "food", &step).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let fields = |value: &Value| -> BTreeSet<String> {
        value.as_object().unwrap().keys().cloned().collect()
    };
    let expected =
        |names: &[&str]| -> BTreeSet<String> { names.iter().map(|n| n.to_string()).collect() };
    assert_eq!(
        fields(&body),
        expected(&["attempt_id", "total", "questions"])
    );
    assert_eq!(body["total"], 6);
    let questions = body["questions"].as_array().unwrap();
    assert_eq!(questions.len(), 6);
    let mut asked = BTreeSet::new();
    for (index, question) in questions.iter().enumerate() {
        assert_eq!(
            fields(question),
            expected(&["index", "type", "prompt", "options"])
        );
        assert_eq!(question["index"], json!(index));
        assert_eq!(
            question["type"],
            if index % 2 == 0 { "meaning" } else { "word" }
        );
        let options = question["options"].as_array().unwrap();
        let distinct: BTreeSet<_> = options.iter().filter_map(Value::as_str).collect();
        assert_eq!((options.len(), distinct.len()), (4, 4), "{question}");
        asked.insert(solve(&items, question).0.key());
    }
    assert_eq!(asked, keys(&items));
    ctx.finish().await;
}

#[tokio::test]
async fn quiz_needs_four_items_and_an_unlocked_step() {
    let ctx = setup().await;
    let owner = ctx.owner;
    ctx.words(0..3, "food", "easy").await;
    let step = id_text(&ctx.steps(owner, "food").await[0]["id"]);
    assert_error(
        ctx.start(owner, "food", &step).await,
        StatusCode::CONFLICT,
        "not_enough_words",
    );
    ctx.words(3..5, "travel", "easy").await;
    ctx.words(5..6, "travel", "hard").await;
    let locked = id_text(&ctx.steps(owner, "travel").await[1]["id"]);
    assert_error(
        ctx.start(owner, "travel", &locked).await,
        StatusCode::FORBIDDEN,
        "step_locked",
    );
    ctx.finish().await;
}

// ---------------------------------------------------------------------------
// Answering, unlocking and points
// ---------------------------------------------------------------------------

/// First attempt on a six item step followed by a locked one item step.
async fn check_first_attempt(mistakes: usize, score: u64, passed: bool, points: u64) {
    let ctx = setup().await;
    let owner = ctx.owner;
    let items = ctx.words(0..7, "food", "easy").await;
    let steps = ctx.steps(owner, "food").await;
    let (first, next) = (id_text(&steps[0]["id"]), id_text(&steps[1]["id"]));

    let (_, result) = ctx.study(&items, "food", &first, mistakes).await;
    assert_eq!(result["score"], score, "{result}");
    assert_eq!(result["passed"], passed, "{result}");
    assert_eq!(result["points"], points, "{result}");
    let steps = ctx.steps(owner, "food").await;
    assert_eq!(steps[0]["best_score"], score, "{steps:?}");
    assert_eq!(steps[0]["attempts"], 1, "{steps:?}");
    if passed {
        assert_eq!(id_text(&result["next_step_id"]), next, "{result}");
        assert_statuses(&steps, &["passed", "available"]);
        ctx.cards(owner, "food", &next).await;
    } else {
        assert!(result["next_step_id"].is_null(), "{result}");
        assert_statuses(&steps, &["available", "locked"]);
        assert_error(
            ctx.start(owner, "food", &next).await,
            StatusCode::FORBIDDEN,
            "step_locked",
        );
    }
    ctx.finish().await;
}

#[tokio::test]
async fn six_of_six_passes_and_unlocks_the_next_step() {
    check_first_attempt(0, 100, true, 70).await;
}

#[tokio::test]
async fn five_of_six_passes() {
    check_first_attempt(1, 83, true, 50).await;
}

#[tokio::test]
async fn four_of_six_fails_and_keeps_the_next_step_locked() {
    check_first_attempt(2, 66, false, 40).await;
}

#[tokio::test]
async fn repeated_attempts_earn_fewer_points() {
    let ctx = setup().await;
    let items = ctx.words(0..6, "food", "easy").await;
    let step = id_text(&ctx.steps(ctx.owner, "food").await[0]["id"]);
    for points in [70, 58, 40] {
        let (_, result) = ctx.study(&items, "food", &step, 0).await;
        assert_eq!(result["score"], 100, "{result}");
        assert_eq!(result["points"], points, "{result}");
    }
    let steps = ctx.steps(ctx.owner, "food").await;
    assert_eq!(steps[0]["attempts"], 3, "{steps:?}");
    ctx.finish().await;
}

#[tokio::test]
async fn wrong_word_is_rated_forgotten_and_right_word_is_untouched() {
    let ctx = setup().await;
    let items = ctx.words(0..6, "food", "easy").await;
    let (missed_rated, missed_new, kept_rated) = (items[0].id, items[1].id, items[2].id);
    for id in [missed_rated, kept_rated] {
        sqlx::query("INSERT INTO foreign_vocabulary_memory(vocabulary_id,level,rated_at) VALUES($1,3,now())")
            .bind(id)
            .execute(&ctx.pool)
            .await
            .unwrap();
    }
    let step = id_text(&ctx.steps(ctx.owner, "food").await[0]["id"]);
    let quiz = ctx.quiz(ctx.owner, "food", &step).await;
    ctx.play(&items, &quiz, |_, item| {
        item.id == missed_rated || item.id == missed_new
    })
    .await;
    assert_eq!(ctx.memory_level(missed_rated).await, Some(1));
    assert_eq!(ctx.memory_level(missed_new).await, Some(1));
    assert_eq!(ctx.memory_level(kept_rated).await, Some(3));
    for item in &items[3..] {
        assert_eq!(ctx.memory_level(item.id).await, None, "{item:?}");
    }
    ctx.finish().await;
}

#[tokio::test]
async fn wrong_phrase_is_accepted_and_rates_no_word() {
    let ctx = setup().await;
    let owner = ctx.owner;
    let mut items = ctx.words(0..3, "food", "easy").await;
    for term in PHRASES {
        items.push(
            ctx.save_phrase(owner, term, Some("food"), Some("easy"))
                .await,
        );
    }
    let step = id_text(&ctx.steps(owner, "food").await[0]["id"]);
    let quiz = ctx.quiz(owner, "food", &step).await;
    let result = ctx
        .play(&items, &quiz, |_, item| item.kind == "phrase")
        .await;
    assert_eq!(result["score"], 50, "{result}");
    // Phrase and vocabulary ids overlap; a phrase must never rate a word.
    for item in &items[..3] {
        assert_eq!(ctx.memory_level(item.id).await, None, "{item:?}");
    }
    ctx.finish().await;
}

#[tokio::test]
async fn invalid_repeated_and_foreign_answers_are_rejected() {
    let ctx = setup().await;
    let owner = ctx.owner;
    let items = ctx.words(0..6, "food", "easy").await;
    let step = id_text(&ctx.steps(owner, "food").await[0]["id"]);
    let quiz = ctx.quiz(owner, "food", &step).await;

    for (question, option) in [(6, 0), (99, 0), (0, 4), (0, 99)] {
        assert_error(
            ctx.answer(owner, &quiz.attempt, question, option).await,
            StatusCode::BAD_REQUEST,
            "invalid_answer",
        );
    }
    assert_error(
        ctx.answer(ctx.other, &quiz.attempt, 0, 0).await,
        StatusCode::NOT_FOUND,
        "attempt_not_found",
    );
    let right = solve(&items, &quiz.questions[0]).1;
    let (status, body) = ctx.answer(owner, &quiz.attempt, 0, right).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["answered"], 1,
        "rejected answers must not count: {body}"
    );
    for option in [right, (right + 1) % 4] {
        assert_error(
            ctx.answer(owner, &quiz.attempt, 0, option).await,
            StatusCode::CONFLICT,
            "already_answered",
        );
    }
    for index in 1..6 {
        let right = solve(&items, &quiz.questions[index]).1;
        let (status, body) = ctx.answer(owner, &quiz.attempt, index, right).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    assert_error(
        ctx.answer(owner, &quiz.attempt, 0, 0).await,
        StatusCode::CONFLICT,
        "attempt_completed",
    );
    ctx.finish().await;
}

#[tokio::test]
async fn concurrent_answers_count_only_once() {
    let ctx = setup().await;
    let owner = ctx.owner;
    let items = ctx.words(0..6, "food", "easy").await;
    let step = id_text(&ctx.steps(owner, "food").await[0]["id"]);
    let quiz = ctx.quiz(owner, "food", &step).await;

    for index in 0..5 {
        let right = solve(&items, &quiz.questions[index]).1;
        let (first, second) = tokio::join!(
            ctx.answer(owner, &quiz.attempt, index, right),
            ctx.answer(owner, &quiz.attempt, index, right),
        );
        let (accepted, rejected) = if first.0 == StatusCode::OK {
            (first, second)
        } else {
            (second, first)
        };
        assert_eq!(accepted.0, StatusCode::OK, "{}", accepted.1);
        assert_eq!(accepted.1["answered"], json!(index + 1), "{}", accepted.1);
        assert_error(rejected, StatusCode::CONFLICT, "already_answered");
    }
    let right = solve(&items, &quiz.questions[5]).1;
    let (status, body) = ctx.answer(owner, &quiz.attempt, 5, right).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["answered"], 6, "{body}");
    assert_eq!(body["result"]["score"], 100, "{body}");
    assert_eq!(body["result"]["points"], 70, "{body}");
    ctx.finish().await;
}

// ---------------------------------------------------------------------------
// Strength decay
// ---------------------------------------------------------------------------

#[tokio::test]
async fn strength_decays_without_study_but_progress_is_kept() {
    let ctx = setup().await;
    let owner = ctx.owner;
    let items = ctx.words(0..7, "food", "easy").await;
    let step = id_text(&ctx.steps(owner, "food").await[0]["id"]);
    let (quiz, _) = ctx.study(&items, "food", &step, 0).await;
    let fresh = ctx.steps(owner, "food").await;
    assert_eq!(fresh[0]["strength"], 100, "{fresh:?}");
    assert_eq!(fresh[0]["needs_review"], false, "{fresh:?}");
    let points = points_of(&ctx.overview(owner).await, 70);

    for (days, strength) in [(7, 100), (8, 90), (10, 90), (11, 80), (60, 0)] {
        ctx.set_completed_at(&quiz.attempt, Utc::now() - TimeDelta::days(days))
            .await;
        let steps = ctx.steps(owner, "food").await;
        assert_eq!(steps[0]["strength"], strength, "{days} days: {steps:?}");
        assert_eq!(
            steps[0]["needs_review"],
            strength < 60,
            "{days} days: {steps:?}"
        );
        assert_eq!(steps[0]["best_score"], 100, "{days} days: {steps:?}");
        assert_statuses(&steps, &["passed", "available"]);
        assert_eq!(points_of(&ctx.overview(owner).await, 70), points);
    }
    ctx.finish().await;
}

// ---------------------------------------------------------------------------
// Streak
// ---------------------------------------------------------------------------

fn vietnam_today() -> NaiveDate {
    let offset = FixedOffset::east_opt(7 * 3600).unwrap();
    Utc::now().with_timezone(&offset).date_naive()
}

/// An instant on the Vietnam day `days` ago: now for today, otherwise noon.
fn days_ago(days: u64) -> DateTime<Utc> {
    if days == 0 {
        Utc::now()
    } else {
        utc(vietnam_today() - Days::new(days), 5, 0)
    }
}

fn utc(date: NaiveDate, hour: u32, minute: u32) -> DateTime<Utc> {
    date.and_hms_opt(hour, minute, 0).unwrap().and_utc()
}

/// A user with one six item step and `count` completed attempts on it.
async fn studied(count: usize) -> (Ctx, Vec<Item>, Vec<String>) {
    let ctx = setup().await;
    let items = ctx.words(0..6, "food", "easy").await;
    let step = id_text(&ctx.steps(ctx.owner, "food").await[0]["id"]);
    let mut attempts = Vec::new();
    for _ in 0..count {
        attempts.push(ctx.study(&items, "food", &step, 0).await.0.attempt);
    }
    (ctx, items, attempts)
}

#[tokio::test]
async fn streak_counts_consecutive_days_and_breaks_after_two_idle_days() {
    let (ctx, _, attempts) = studied(3).await;
    for (ages, current, active_today) in [
        ([2, 1, 0], 3, true),
        ([3, 2, 1], 3, false),
        ([4, 3, 2], 0, false),
        ([12, 11, 10], 0, false),
    ] {
        for (attempt, age) in attempts.iter().zip(ages) {
            ctx.set_completed_at(attempt, days_ago(age)).await;
        }
        ctx.assert_streak(current, 3, active_today).await;
    }
    ctx.finish().await;
}

#[tokio::test]
async fn streak_counts_a_day_once() {
    let ctx = setup().await;
    ctx.assert_streak(0, 0, false).await;
    ctx.finish().await;

    let (ctx, _, _) = studied(2).await;
    ctx.assert_streak(1, 1, true).await;
    ctx.finish().await;
}

#[tokio::test]
async fn failed_attempt_still_counts_for_the_streak() {
    let ctx = setup().await;
    let items = ctx.words(0..6, "food", "easy").await;
    let step = id_text(&ctx.steps(ctx.owner, "food").await[0]["id"]);
    let (_, result) = ctx.study(&items, "food", &step, 6).await;
    assert_eq!(result["passed"], false, "{result}");
    ctx.assert_streak(1, 1, true).await;
    ctx.finish().await;
}

#[tokio::test]
async fn streak_days_follow_vietnam_time() {
    let (ctx, _, attempts) = studied(2).await;
    let yesterday = vietnam_today() - Days::new(1);
    let before = yesterday - Days::new(1);
    // 16:59 and 17:00 UTC are 23:59 and 00:00 in Vietnam: two different days.
    ctx.set_completed_at(&attempts[0], utc(before, 16, 59))
        .await;
    ctx.set_completed_at(&attempts[1], utc(before, 17, 0)).await;
    ctx.assert_streak(2, 2, false).await;
    // Two UTC dates, one Vietnam day.
    ctx.set_completed_at(&attempts[0], utc(before, 17, 0)).await;
    ctx.set_completed_at(&attempts[1], utc(yesterday, 16, 59))
        .await;
    ctx.assert_streak(1, 1, false).await;
    ctx.finish().await;
}

#[tokio::test]
async fn points_and_streak_survive_deleting_every_word() {
    let (ctx, items, _) = studied(1).await;
    let owner = ctx.owner;
    let points = points_of(&ctx.overview(owner).await, 70);
    for item in &items {
        let body = json!({"path":format!("/home/vocab/{}", item.id),"method":"DELETE","data":{}});
        let (status, response) = ctx
            .request(Some(owner), "POST", "/actions", Some(body))
            .await;
        assert_eq!(status, StatusCode::OK, "delete {item:?}: {response}");
    }
    assert_eq!(points_of(&ctx.overview(owner).await, 70), points);
    ctx.assert_streak(1, 1, true).await;
    ctx.finish().await;
}
