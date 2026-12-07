//! DB-backed tests for transcript verification and media exams (task T-35 / s1).
//!
//! Needs a disposable PostgreSQL: set `TEST_DATABASE_URL` (or `DATABASE_URL`).
//! Every test creates its own schema, so tests are isolated and run in parallel.
//!
//! ASSUMED SCHEMA (the migration was not available when these were written; adjust
//! the constants below if the real names differ):
//! - `foreign_media.transcript_verified_at TIMESTAMPTZ NULL`
//! - `foreign_media_exams(id, media_id, user_id, level, questions JSONB, created_at)`
//! - `foreign_exam_requests(id, media_id, user_id, level, status, created_at)`
//!   status in pending | running | done | failed
//! - `foreign_exam_generator_state` single row with id = 1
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

const EXAMS: &str = "foreign_media_exams";
const REQUESTS: &str = "foreign_exam_requests";
const STATE: &str = "foreign_exam_generator_state";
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
    let schema = format!("exam_test_{}", Uuid::new_v4().simple());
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

    async fn send(&self, user: Uuid, request: Request<Body>) -> (StatusCode, Value) {
        let token = self.token(user).await;
        let (mut parts, body) = request.into_parts();
        parts.headers.insert(
            header::AUTHORIZATION,
            format!("Bearer {token}").parse().unwrap(),
        );
        let response = self
            .app
            .clone()
            .oneshot(Request::from_parts(parts, body))
            .await
            .unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), 4 << 20)
            .await
            .unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn get(&self, user: Uuid, path: &str) -> (StatusCode, Value) {
        let uri = format!("/pages?path={path}");
        self.send(user, Request::get(uri).body(Body::empty()).unwrap())
            .await
    }

    async fn act(&self, user: Uuid, method: &str, path: &str, data: Value) -> (StatusCode, Value) {
        let body = json!({"path":path,"method":method,"data":data});
        self.send(
            user,
            Request::post("/actions")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
    }

    async fn media(&self, user: Uuid, transcript: &str) -> i64 {
        let payload = json!({"type":"youtube","title":"t","transcript":transcript});
        sqlx::query_scalar("INSERT INTO foreign_media(user_id,payload) VALUES($1,$2) RETURNING id")
            .bind(user)
            .bind(payload)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn verified_media(&self, user: Uuid) -> i64 {
        let id = self.media(user, "hello world").await;
        sqlx::query("UPDATE foreign_media SET transcript_verified_at=now() WHERE id=$1")
            .bind(id)
            .execute(&self.pool)
            .await
            .unwrap();
        id
    }

    async fn exam(&self, media: i64, user: Uuid, questions: Value, age_minutes: i32) -> i64 {
        let sql = format!(
            "INSERT INTO {EXAMS}(media_id,user_id,level,source,questions,created_at) VALUES($1,$2,'medium','manual',$3,now()-make_interval(mins=>$4)) RETURNING id"
        );
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(media)
            .bind(user)
            .bind(questions)
            .bind(age_minutes)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn request(&self, media: i64, user: Uuid, status: &str, age_minutes: i32) -> i64 {
        let sql = format!(
            "INSERT INTO {REQUESTS}(media_id,user_id,level,status,created_at) VALUES($1,$2,'medium',$3,now()-make_interval(mins=>$4)) RETURNING id"
        );
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(media)
            .bind(user)
            .bind(status)
            .bind(age_minutes)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn count(&self, table: &str, media: i64) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM {table} WHERE media_id=$1"
        )))
        .bind(media)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn verified_at(&self, id: i64) -> Option<chrono::DateTime<chrono::Utc>> {
        sqlx::query_scalar("SELECT transcript_verified_at FROM foreign_media WHERE id=$1")
            .bind(id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

fn error(body: &Value) -> &str {
    body["error"].as_str().unwrap_or_default()
}

// 1. Migration -----------------------------------------------------------------

#[tokio::test]
async fn migration_applies_generator_state_single_row_and_down_reverts() {
    let ctx = setup().await;
    let rows: Vec<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT id::bigint FROM {STATE}"
    )))
    .fetch_all(&ctx.pool)
    .await
    .unwrap();
    assert_eq!(rows, vec![1], "exactly one state row with id=1");

    // Down: the newest migration that introduced the exam schema.
    let ups = sorted_sql("migrations", ".up.sql");
    let (name, _) = ups
        .iter()
        .rev()
        .find(|(_, sql)| sql.contains("transcript_verified_at"))
        .expect("an up migration adding transcript_verified_at");
    let down = name.replace(".up.sql", ".down.sql");
    let sql = sorted_sql("migrations", ".down.sql")
        .into_iter()
        .find(|(n, _)| *n == down)
        .expect("matching down migration")
        .1;
    ctx.pool
        .execute(sqlx::raw_sql(sqlx::AssertSqlSafe(sql)))
        .await
        .unwrap();
    for table in [EXAMS, REQUESTS, STATE] {
        let exists: bool = sqlx::query_scalar("SELECT to_regclass($1) IS NOT NULL")
            .bind(table)
            .fetch_one(&ctx.pool)
            .await
            .unwrap();
        assert!(!exists, "{table} dropped by down migration");
    }
    let column: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM information_schema.columns WHERE table_schema=current_schema() AND table_name='foreign_media' AND column_name='transcript_verified_at')")
        .fetch_one(&ctx.pool).await.unwrap();
    assert!(!column, "column dropped by down migration");
    ctx.finish().await;
}

// 2. Transcript verification ----------------------------------------------------

#[tokio::test]
async fn verify_transcript_sets_timestamp_once_and_delete_clears_it() {
    let ctx = setup().await;
    let id = ctx.media(ctx.owner, "some words").await;
    let path = format!("/home/media/{id}/verify-transcript");
    let (status, body) = ctx.act(ctx.owner, "POST", &path, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"redirect":format!("/home/media/{id}")}));
    let first = ctx.verified_at(id).await.expect("timestamp set");

    let (status, _) = ctx.act(ctx.owner, "POST", &path, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        ctx.verified_at(id).await,
        Some(first),
        "first timestamp kept"
    );

    let (status, _) = ctx.act(ctx.owner, "DELETE", &path, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ctx.verified_at(id).await, None);
    ctx.finish().await;
}

#[tokio::test]
async fn verify_transcript_rejects_empty_and_whitespace() {
    let ctx = setup().await;
    for transcript in ["", "  \n\t "] {
        let id = ctx.media(ctx.owner, transcript).await;
        let path = format!("/home/media/{id}/verify-transcript");
        let (status, body) = ctx.act(ctx.owner, "POST", &path, json!({})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(error(&body), "Transcript is empty");
        assert_eq!(ctx.verified_at(id).await, None);
    }
    ctx.finish().await;
}

#[tokio::test]
async fn verify_transcript_on_other_users_media_is_404() {
    let ctx = setup().await;
    let id = ctx.media(ctx.other, "words").await;
    let path = format!("/home/media/{id}/verify-transcript");
    let (status, _) = ctx.act(ctx.owner, "POST", &path, json!({})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = ctx.act(ctx.owner, "DELETE", &path, json!({})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(ctx.verified_at(id).await, None);
    ctx.finish().await;
}

// 3. Page reads -----------------------------------------------------------------

#[tokio::test]
async fn media_list_has_verified_at_and_exam_count() {
    let ctx = setup().await;
    let bare = ctx.media(ctx.owner, "x").await;
    let with_exams = ctx.verified_the_media_with_two_exams().await;
    let (status, body) = ctx.get(ctx.owner, "/home/media").await;
    assert_eq!(status, StatusCode::OK);
    let items = body["items"].as_array().unwrap();
    let find = |id: i64| items.iter().find(|i| i["id"] == json!(id)).unwrap();
    assert_eq!(find(bare)["exam_count"], json!(0));
    assert!(find(bare)["transcript_verified_at"].is_null());
    assert_eq!(find(with_exams)["exam_count"], json!(2));
    assert!(find(with_exams)["transcript_verified_at"].is_string());
    ctx.finish().await;
}

impl Ctx {
    async fn verified_the_media_with_two_exams(&self) -> i64 {
        let id = self.verified_media(self.owner).await;
        self.exam(id, self.owner, json!([{"q":1}]), 10).await;
        self.exam(id, self.owner, json!([{"q":1},{"q":2}]), 5).await;
        id
    }
}

#[tokio::test]
async fn transcript_edit_page_returns_own_media_item_and_404_for_others() {
    let ctx = setup().await;
    let id = ctx.media(ctx.owner, "hello world").await;
    let foreign_id = ctx.media(ctx.other, "hello world").await;

    let (status, body) = ctx
        .get(ctx.owner, &format!("/home/media/{id}/transcript/edit"))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["item"]["id"], json!(id));
    assert_eq!(body["item"]["transcript"], json!("hello world"));

    let (status, _) = ctx
        .get(
            ctx.owner,
            &format!("/home/media/{foreign_id}/transcript/edit"),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    ctx.finish().await;
}

#[tokio::test]
async fn media_detail_lists_exams_newest_first_with_question_count() {
    let ctx = setup().await;
    let id = ctx.verified_media(ctx.owner).await;
    let old = ctx.exam(id, ctx.owner, json!([{"q":1}]), 60).await;
    let new = ctx
        .exam(id, ctx.owner, json!([{"q":1},{"q":2},{"q":3}]), 1)
        .await;
    let (status, body) = ctx.get(ctx.owner, &format!("/home/media/{id}")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["item"]["transcript_verified_at"].is_string());
    let exams = body["exams"].as_array().unwrap();
    assert_eq!(exams.len(), 2);
    assert_eq!(exams[0]["id"], json!(new));
    assert_eq!(exams[1]["id"], json!(old));
    assert_eq!(exams[0]["question_count"], json!(3));
    assert_eq!(exams[1]["question_count"], json!(1));
    ctx.finish().await;
}

#[tokio::test]
async fn media_detail_exam_request_visibility_rules() {
    let ctx = setup().await;
    let path = |id: i64| format!("/home/media/{id}");

    // No requests -> null.
    let a = ctx.verified_media(ctx.owner).await;
    let (_, body) = ctx.get(ctx.owner, &path(a)).await;
    assert!(body["exam_request"].is_null());

    // Pending is shown.
    let b = ctx.verified_media(ctx.owner).await;
    let pending = ctx.request(b, ctx.owner, "pending", 1).await;
    let (_, body) = ctx.get(ctx.owner, &path(b)).await;
    assert_eq!(body["exam_request"]["id"], json!(pending));
    assert_eq!(body["exam_request"]["status"], json!("pending"));

    // Failed newer than the newest exam is shown.
    let c = ctx.verified_media(ctx.owner).await;
    ctx.exam(c, ctx.owner, json!([{"q":1}]), 30).await;
    let failed = ctx.request(c, ctx.owner, "failed", 5).await;
    let (_, body) = ctx.get(ctx.owner, &path(c)).await;
    assert_eq!(body["exam_request"]["id"], json!(failed));
    assert_eq!(body["exam_request"]["status"], json!("failed"));

    // Failed older than the newest exam -> null.
    let d = ctx.verified_media(ctx.owner).await;
    ctx.request(d, ctx.owner, "failed", 30).await;
    ctx.exam(d, ctx.owner, json!([{"q":1}]), 5).await;
    let (_, body) = ctx.get(ctx.owner, &path(d)).await;
    assert!(body["exam_request"].is_null());

    // Done is never shown.
    let e = ctx.verified_media(ctx.owner).await;
    ctx.request(e, ctx.owner, "done", 1).await;
    let (_, body) = ctx.get(ctx.owner, &path(e)).await;
    assert!(body["exam_request"].is_null());
    ctx.finish().await;
}

// 4. Create exam request --------------------------------------------------------

#[tokio::test]
async fn create_exam_request_inserts_pending_and_returns_redirect() {
    let ctx = setup().await;
    let id = ctx.verified_media(ctx.owner).await;
    let path = format!("/home/media/{id}/exams");
    let (status, body) = ctx
        .act(ctx.owner, "POST", &path, json!({"level":"medium"}))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["redirect"].is_string());
    let rows: Vec<(String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT status,level FROM {REQUESTS} WHERE media_id=$1"
    )))
    .bind(id)
    .fetch_all(&ctx.pool)
    .await
    .unwrap();
    assert_eq!(rows, vec![("pending".into(), "medium".into())]);
    ctx.finish().await;
}

#[tokio::test]
async fn create_exam_request_validates_level_and_verification() {
    let ctx = setup().await;
    let id = ctx.verified_media(ctx.owner).await;
    let path = format!("/home/media/{id}/exams");
    for data in [json!({"level":"expert"}), json!({})] {
        let (status, body) = ctx.act(ctx.owner, "POST", &path, data).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(error(&body), "Invalid exam level");
    }
    let unverified = ctx.media(ctx.owner, "words").await;
    let (status, body) = ctx
        .act(
            ctx.owner,
            "POST",
            &format!("/home/media/{unverified}/exams"),
            json!({"level":"easy"}),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error(&body), "Transcript is not verified");
    assert_eq!(
        ctx.count(REQUESTS, id).await + ctx.count(REQUESTS, unverified).await,
        0
    );
    ctx.finish().await;
}

#[tokio::test]
async fn create_exam_request_blocks_while_in_progress_until_done() {
    let ctx = setup().await;
    let id = ctx.verified_media(ctx.owner).await;
    let path = format!("/home/media/{id}/exams");
    let data = || json!({"level":"hard"});
    assert_eq!(
        ctx.act(ctx.owner, "POST", &path, data()).await.0,
        StatusCode::OK
    );

    let (status, body) = ctx.act(ctx.owner, "POST", &path, data()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error(&body), "Exam generation already in progress");

    let sql = format!("UPDATE {REQUESTS} SET status='running' WHERE media_id=$1");
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .execute(&ctx.pool)
        .await
        .unwrap();
    let (status, body) = ctx.act(ctx.owner, "POST", &path, data()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error(&body), "Exam generation already in progress");

    let sql = format!("UPDATE {REQUESTS} SET status='done' WHERE media_id=$1");
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .execute(&ctx.pool)
        .await
        .unwrap();
    assert_eq!(
        ctx.act(ctx.owner, "POST", &path, data()).await.0,
        StatusCode::OK
    );
    assert_eq!(ctx.count(REQUESTS, id).await, 2);
    ctx.finish().await;
}

#[tokio::test]
async fn create_exam_request_on_other_users_media_is_404() {
    let ctx = setup().await;
    let id = ctx.verified_media(ctx.other).await;
    let (status, _) = ctx
        .act(
            ctx.owner,
            "POST",
            &format!("/home/media/{id}/exams"),
            json!({"level":"easy"}),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(ctx.count(REQUESTS, id).await, 0);
    ctx.finish().await;
}

// 5. Exam detail ----------------------------------------------------------------

#[tokio::test]
async fn exam_detail_returns_questions_exactly_as_stored() {
    let ctx = setup().await;
    let id = ctx.verified_media(ctx.owner).await;
    let questions = json!([
        {"type":"vocabulary","question":"Q1?","options":["a","b","c","d"],"answer":2,"explanation":"vì sao"},
        {"type":"content","question":"Q2?","options":["a","b"],"answer":0}
    ]);
    let exam = ctx.exam(id, ctx.owner, questions.clone(), 1).await;
    let (status, body) = ctx
        .get(ctx.owner, &format!("/home/media/{id}/exams/{exam}"))
        .await;
    assert_eq!(status, StatusCode::OK);
    let found = body["exam"]["questions"]
        .as_array()
        .map_or(&body["questions"], |_| &body["exam"]["questions"]);
    assert_eq!(found, &questions);
    ctx.finish().await;
}

#[tokio::test]
async fn exam_detail_404_for_foreign_media_user_non_numeric_and_unknown_subpath() {
    let ctx = setup().await;
    let id = ctx.verified_media(ctx.owner).await;
    let other_media = ctx.verified_media(ctx.owner).await;
    let exam = ctx.exam(id, ctx.owner, json!([{"q":1}]), 1).await;
    let foreign_user_media = ctx.verified_media(ctx.other).await;
    let foreign_exam = ctx
        .exam(foreign_user_media, ctx.other, json!([{"q":1}]), 1)
        .await;

    for path in [
        format!("/home/media/{other_media}/exams/{exam}"),
        format!("/home/media/{foreign_user_media}/exams/{foreign_exam}"),
        format!("/home/media/{id}/exams/{foreign_exam}"),
        format!("/home/media/{id}/exams/abc"),
        format!("/home/media/{id}/foo"),
    ] {
        let (status, _) = ctx.get(ctx.owner, &path).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
    ctx.finish().await;
}

// 6. Delete exam ----------------------------------------------------------------

#[tokio::test]
async fn delete_exam_removes_row_and_rejects_other_user() {
    let ctx = setup().await;
    let id = ctx.verified_media(ctx.owner).await;
    let exam = ctx.exam(id, ctx.owner, json!([{"q":1}]), 1).await;
    let path = format!("/home/media/{id}/exams/{exam}");

    let (status, _) = ctx.act(ctx.other, "DELETE", &path, json!({})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(ctx.count(EXAMS, id).await, 1, "row stays");

    let (status, _) = ctx.act(ctx.owner, "DELETE", &path, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ctx.count(EXAMS, id).await, 0);
    ctx.finish().await;
}

// 7. Cascade --------------------------------------------------------------------

#[tokio::test]
async fn deleting_media_cascades_to_exams_and_requests() {
    let ctx = setup().await;
    let id = ctx.verified_media(ctx.owner).await;
    ctx.exam(id, ctx.owner, json!([{"q":1}]), 1).await;
    ctx.request(id, ctx.owner, "pending", 1).await;
    sqlx::query("DELETE FROM foreign_media WHERE id=$1")
        .bind(id)
        .execute(&ctx.pool)
        .await
        .unwrap();
    assert_eq!(ctx.count(EXAMS, id).await, 0);
    assert_eq!(ctx.count(REQUESTS, id).await, 0);
    ctx.finish().await;
}
