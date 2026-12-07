//! DB tests for exam selection and the generator run loop (task T-35 / s2).
//!
//! Needs a disposable PostgreSQL: set `TEST_DATABASE_URL` (or `DATABASE_URL`). Every test
//! uses its own schema; because the advisory lock is database-wide, tests are serialised.
//!
//! The implementation was NOT available when these were written. ASSUMED API (adjust the
//! imports/helpers if the real names differ):
//! - `select_media(&PgPool, &mut dyn FnMut(usize) -> usize) -> Result<Option<Selection>, _>`
//!   where the closure is the RNG: given `n` candidates it returns an index in `0..n`.
//!   `Selection { media_id: i64, user_id: Uuid, level }` (`level` implements `Display`).
//! - `run(&PgPool, &impl ExamModel, &GeneratorConfig, &RunOptions) -> Result<_, _>`,
//!   `RunOptions { now: DateTime<FixedOffset>, dry_run: bool }` (`now` is the injected clock; the
//!   cron window is checked against its local time).
//! - `GeneratorConfig` fields `max_per_run`, `max_per_day`, `cooldown`; env keys
//!   `FOREIGN_EXAM_MAX_PER_RUN`, `FOREIGN_EXAM_MAX_PER_DAY`; default window 02:00-05:00.
//! - `ADVISORY_LOCK_KEY: i64`.
//! - `ExamModel::generate(&self, &str) -> ModelResult` (native async fn in trait).
//! - Request lifecycle uses `foreign_exam_requests.status` and `foreign_exam_generator_state`.
use chrono::{DateTime, Duration as Span, FixedOffset, TimeZone, Utc};
use foreign::exam_generator::{
    ADVISORY_LOCK_KEY, ExamModel, GeneratorConfig, ModelResult, RunOptions, run, select_media,
};
use serde_json::{Value, json};
use sqlx::{Executor, PgPool, postgres::PgPoolOptions};
use std::{
    collections::VecDeque,
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};
use uuid::Uuid;

const EXAMS: &str = "foreign_media_exams";
const REQUESTS: &str = "foreign_exam_requests";
const STATE: &str = "foreign_exam_generator_state";
const INVALID: &str = "Invalid exam output";
const SELECTION_POOL: usize = 5;
const MAX_PER_RUN: u32 = 2;
const MAX_PER_DAY: u32 = 3;
const KEY_MAX_PER_RUN: &str = "FOREIGN_EXAM_MAX_PER_RUN";
const KEY_MAX_PER_DAY: &str = "FOREIGN_EXAM_MAX_PER_DAY";
const TZ_OFFSET_SECONDS: i32 = 7 * 3600;

static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn valid_output() -> String {
    let kinds = [
        "vocabulary",
        "vocabulary",
        "context",
        "context",
        "detail",
        "detail",
        "detail",
        "paraphrase",
        "paraphrase",
        "vocabulary",
    ];
    let items: Vec<Value> = kinds
        .iter()
        .enumerate()
        .map(|(i, k)| json!({"type":k,"prompt":format!("Q{i}?"),"options":["a","b","c","d"],"answer":0,"explanation":"e"}))
        .collect();
    json!({ "questions": items }).to_string()
}

/// Scripted model; once the script is empty it keeps returning valid output.
struct Fake {
    script: Mutex<VecDeque<ModelResult>>,
    calls: AtomicUsize,
}
impl Fake {
    fn new(script: Vec<ModelResult>) -> Self {
        Self {
            script: Mutex::new(script.into()),
            calls: AtomicUsize::new(0),
        }
    }
    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}
impl ExamModel for Fake {
    async fn generate(&self, _prompt: &str) -> ModelResult {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.script
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| ModelResult::Ok(valid_output()))
    }
}

struct Ctx {
    admin: PgPool,
    schema: String,
    pool: PgPool,
    user: Uuid,
    _guard: tokio::sync::MutexGuard<'static, ()>,
}

fn database_url() -> String {
    std::env::var("TEST_DATABASE_URL")
        .or_else(|_| std::env::var("DATABASE_URL"))
        .expect("set TEST_DATABASE_URL to a disposable database")
}

fn sorted_sql(dir: &str) -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(dir);
    let mut files: Vec<_> = std::fs::read_dir(root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".up.sql"))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|p| std::fs::read_to_string(p).unwrap())
        .collect()
}

async fn setup() -> Ctx {
    let guard = SERIAL.lock().await;
    let url = database_url();
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .unwrap();
    let schema = format!("exam_gen_{}", Uuid::new_v4().simple());
    admin
        .execute(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
        .await
        .unwrap();
    let search = schema.clone();
    let pool = PgPoolOptions::new()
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
        .connect(&url)
        .await
        .unwrap();
    for sql in sorted_sql("../identity/migrations")
        .into_iter()
        .chain(sorted_sql("migrations"))
    {
        pool.execute(sqlx::raw_sql(sqlx::AssertSqlSafe(sql)))
            .await
            .unwrap();
    }
    let user = Uuid::new_v4();
    sqlx::query("INSERT INTO identity_users(id,google_subject,email,name) VALUES($1,$2,$3,'u')")
        .bind(user)
        .bind(user.to_string())
        .bind(format!("{user}@example.com"))
        .execute(&pool)
        .await
        .unwrap();
    Ctx {
        admin,
        schema,
        pool,
        user,
        _guard: guard,
    }
}

fn config() -> GeneratorConfig {
    let lookup = |key: &str| match key {
        KEY_MAX_PER_RUN => Some(MAX_PER_RUN.to_string()),
        KEY_MAX_PER_DAY => Some(MAX_PER_DAY.to_string()),
        _ => None,
    };
    GeneratorConfig::from_lookup(lookup).expect("config")
}

fn local(hour: u32) -> DateTime<FixedOffset> {
    let offset = FixedOffset::east_opt(TZ_OFFSET_SECONDS).unwrap();
    let day = Utc::now().with_timezone(&offset).date_naive();
    offset
        .from_local_datetime(&day.and_hms_opt(hour, 0, 0).unwrap())
        .unwrap()
}

fn real_now() -> DateTime<FixedOffset> {
    Utc::now().with_timezone(&FixedOffset::east_opt(TZ_OFFSET_SECONDS).unwrap())
}

fn opts(now: DateTime<FixedOffset>) -> RunOptions {
    RunOptions {
        now,
        dry_run: false,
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

    async fn media_with(
        &self,
        transcript: &str,
        difficulty: &str,
        verified_hours_ago: Option<i64>,
    ) -> i64 {
        let payload =
            json!({"type":"youtube","title":"t","transcript":transcript,"difficulty":difficulty});
        sqlx::query_scalar("INSERT INTO foreign_media(user_id,payload,transcript_verified_at) VALUES($1,$2,CASE WHEN $3::bigint IS NULL THEN NULL ELSE now()-make_interval(hours=>$3::int) END) RETURNING id")
            .bind(self.user)
            .bind(payload)
            .bind(verified_hours_ago)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn verified(&self) -> i64 {
        self.media_with("some transcript text", "intermediate", Some(1))
            .await
    }

    async fn exam(&self, media: i64, level: &str, source: &str, created_at: DateTime<Utc>) -> i64 {
        let sql = format!(
            "INSERT INTO {EXAMS}(media_id,user_id,level,source,questions,created_at) VALUES($1,$2,$3,$4,'[]',$5) RETURNING id"
        );
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(media)
            .bind(self.user)
            .bind(level)
            .bind(source)
            .bind(created_at)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn exams(&self, media: i64, n: usize) {
        for _ in 0..n {
            self.exam(media, "medium", "cron", Utc::now() - Span::days(3))
                .await;
        }
    }

    async fn listen(&self, media: i64, days_ago: i32) {
        sqlx::query("INSERT INTO foreign_listen_logs(user_id,media_id,listened_at) VALUES($1,$2,now()-make_interval(days=>$3))")
            .bind(self.user)
            .bind(media)
            .bind(days_ago)
            .execute(&self.pool)
            .await
            .unwrap();
    }

    async fn request(&self, media: i64, status: &str, updated: DateTime<Utc>) -> i64 {
        let sql = format!(
            "INSERT INTO {REQUESTS}(media_id,user_id,level,status,created_at,updated_at) VALUES($1,$2,'medium',$3,$4,$4) RETURNING id"
        );
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(media)
            .bind(self.user)
            .bind(status)
            .bind(updated)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn pending(&self, media: i64) -> i64 {
        self.request(media, "pending", Utc::now() - Span::minutes(1))
            .await
    }

    async fn request_row(&self, id: i64) -> (String, Option<String>, Option<i64>) {
        let sql = format!("SELECT status,error,exam_id FROM {REQUESTS} WHERE id=$1");
        sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn count(&self, table: &str, filter: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM {table} WHERE {filter}"
        )))
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn select(&self, pick: usize) -> Option<(i64, String)> {
        let mut rng = move |n: usize| pick.min(n - 1);
        select_media(&self.pool, &mut rng)
            .await
            .expect("select")
            .map(|s| (s.media_id, s.level.to_string()))
    }
}

// ---------- selection ----------

#[tokio::test]
async fn selection_ignores_unverified_and_empty_transcript() {
    let ctx = setup().await;
    ctx.media_with("has text", "intermediate", None).await;
    ctx.media_with("", "intermediate", Some(1)).await;
    ctx.media_with("   ", "intermediate", Some(1)).await;
    assert_eq!(ctx.select(0).await, None);
    ctx.finish().await;
}

#[tokio::test]
async fn selection_prefers_zero_exam_media_earliest_verified_first() {
    let ctx = setup().await;
    let with_exams = ctx.verified().await;
    ctx.exams(with_exams, 1).await;
    let newer = ctx.media_with("text", "intermediate", Some(2)).await;
    let oldest = ctx.media_with("text", "intermediate", Some(10)).await;
    for pick in [0, 1, 4] {
        assert_eq!(ctx.select(pick).await.unwrap().0, oldest, "pick {pick}");
    }
    let _ = newer;
    ctx.finish().await;
}

#[tokio::test]
async fn selection_when_all_have_exams_stays_in_top_five() {
    let ctx = setup().await;
    // media i has i exams (1..=8), none listened to
    let mut ids = vec![];
    for i in 1..=8 {
        let id = ctx.verified().await;
        ctx.exams(id, i).await;
        ids.push(id);
    }
    let top5: Vec<i64> = ids[..SELECTION_POOL].to_vec();
    for pick in 0..SELECTION_POOL {
        let chosen = ctx.select(pick).await.unwrap().0;
        assert!(top5.contains(&chosen), "pick {pick} chose {chosen}");
    }
    // a "last candidate" rng always lands on the 5th media, deterministically
    assert_eq!(
        ctx.select(usize::MAX).await.unwrap().0,
        ids[SELECTION_POOL - 1]
    );
    assert_eq!(
        ctx.select(usize::MAX).await.unwrap().0,
        ids[SELECTION_POOL - 1]
    );
    ctx.finish().await;
}

#[tokio::test]
async fn selection_ties_prefer_never_listened_then_longest_ago() {
    let ctx = setup().await;
    let recent = ctx.verified().await;
    let old = ctx.verified().await;
    let never = ctx.verified().await;
    for id in [recent, old, never] {
        ctx.exams(id, 1).await;
    }
    ctx.listen(recent, 1).await;
    ctx.listen(old, 30).await;
    assert_eq!(ctx.select(0).await.unwrap().0, never);
    assert_eq!(ctx.select(1).await.unwrap().0, old);
    assert_eq!(ctx.select(2).await.unwrap().0, recent);
    ctx.finish().await;
}

#[tokio::test]
async fn selection_skips_media_with_pending_request() {
    let ctx = setup().await;
    let busy = ctx.verified().await;
    ctx.pending(busy).await;
    assert_eq!(ctx.select(0).await, None);
    let free = ctx.verified().await;
    assert_eq!(ctx.select(0).await.unwrap().0, free);
    ctx.finish().await;
}

#[tokio::test]
async fn level_is_the_missing_one_or_follows_difficulty() {
    let ctx = setup().await;
    let covered = ctx.verified().await;
    ctx.exam(covered, "easy", "cron", Utc::now() - Span::days(2))
        .await;
    ctx.exam(covered, "medium", "cron", Utc::now() - Span::days(2))
        .await;
    let (id, level) = ctx.select(0).await.unwrap();
    // `covered` has exams so the fresh media below must not exist yet
    assert_eq!((id, level.as_str()), (covered, "hard"));

    let advanced = ctx.media_with("text", "advanced", Some(1)).await;
    let (id, level) = ctx.select(0).await.unwrap();
    assert_eq!((id, level.as_str()), (advanced, "hard"));
    ctx.finish().await;
}

// ---------- run loop ----------

#[tokio::test]
async fn manual_request_becomes_done_with_manual_exam() {
    let ctx = setup().await;
    let media = ctx.verified().await;
    let request = ctx.pending(media).await;
    let model = Fake::new(vec![]);
    run(&ctx.pool, &model, &config(), &opts(local(14)))
        .await
        .expect("run");
    assert_eq!(model.calls(), 1);
    let (status, error, exam_id) = ctx.request_row(request).await;
    assert_eq!((status.as_str(), error), ("done", None));
    let exam_id = exam_id.expect("exam_id");
    let sql = format!("SELECT source, jsonb_array_length(questions) FROM {EXAMS} WHERE id=$1");
    let (source, len): (String, i32) = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(exam_id)
        .fetch_one(&ctx.pool)
        .await
        .unwrap();
    assert_eq!((source.as_str(), len), ("manual", 10));
    ctx.finish().await;
}

#[tokio::test]
async fn invalid_output_marks_request_failed() {
    let ctx = setup().await;
    let media = ctx.verified().await;
    let request = ctx.pending(media).await;
    let model = Fake::new(vec![ModelResult::Ok("definitely not json".into())]);
    run(&ctx.pool, &model, &config(), &opts(local(14)))
        .await
        .expect("run");
    let (status, error, exam_id) = ctx.request_row(request).await;
    assert_eq!(status, "failed");
    assert!(error.unwrap_or_default().starts_with(INVALID));
    assert_eq!(exam_id, None);
    assert_eq!(ctx.count(EXAMS, "true").await, 0);
    ctx.finish().await;
}

#[tokio::test]
async fn outside_window_only_manual_requests_are_processed() {
    let ctx = setup().await;
    let manual = ctx.verified().await;
    ctx.verified().await;
    ctx.verified().await;
    ctx.pending(manual).await;
    let model = Fake::new(vec![]);
    run(&ctx.pool, &model, &config(), &opts(local(14)))
        .await
        .expect("run");
    assert_eq!(model.calls(), 1);
    assert_eq!(ctx.count(EXAMS, "source='cron'").await, 0);
    ctx.finish().await;
}

#[tokio::test]
async fn inside_window_creates_cron_exams_up_to_max_per_run() {
    let ctx = setup().await;
    for _ in 0..4 {
        ctx.verified().await;
    }
    let model = Fake::new(vec![]);
    run(&ctx.pool, &model, &config(), &opts(local(3)))
        .await
        .expect("run");
    assert_eq!(model.calls(), MAX_PER_RUN as usize);
    assert_eq!(
        ctx.count(EXAMS, "source='cron'").await,
        i64::from(MAX_PER_RUN)
    );
    ctx.finish().await;
}

#[tokio::test]
async fn limit_pauses_requeues_and_stops_calls() {
    let ctx = setup().await;
    let media = ctx.verified().await;
    let request = ctx.pending(media).await;
    ctx.verified().await;
    let config = config();
    let now = real_now();
    let model = Fake::new(vec![ModelResult::Limit]);
    run(&ctx.pool, &model, &config, &opts(now))
        .await
        .expect("run");
    assert_eq!(model.calls(), 1, "no further calls after Limit");
    assert_eq!(ctx.request_row(request).await.0, "pending");
    let sql = format!("SELECT paused_until FROM {STATE} WHERE id=1");
    let paused: DateTime<Utc> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .fetch_one(&ctx.pool)
        .await
        .unwrap();
    let expected = now.with_timezone(&Utc) + Span::from_std(config.cooldown).unwrap();
    assert!(
        (paused - expected).num_seconds().abs() < 120,
        "paused_until {paused}, expected ~{expected}"
    );

    let second = Fake::new(vec![]);
    run(&ctx.pool, &second, &config, &opts(now))
        .await
        .expect("paused run is Ok");
    assert_eq!(second.calls(), 0);
    assert_eq!(ctx.request_row(request).await.0, "pending");
    ctx.finish().await;
}

#[tokio::test]
async fn max_per_day_blocks_scheduled_calls() {
    let ctx = setup().await;
    let now = local(3);
    let done = ctx.verified().await;
    for _ in 0..MAX_PER_DAY {
        ctx.exam(
            done,
            "medium",
            "cron",
            now.with_timezone(&Utc) - Span::hours(1),
        )
        .await;
    }
    ctx.verified().await;
    let model = Fake::new(vec![]);
    run(&ctx.pool, &model, &config(), &opts(now))
        .await
        .expect("run");
    assert_eq!(model.calls(), 0);
    ctx.finish().await;
}

#[tokio::test]
async fn stale_running_request_is_requeued_and_processed() {
    let ctx = setup().await;
    let media = ctx.verified().await;
    let now = local(14);
    let stale = ctx
        .request(
            media,
            "running",
            now.with_timezone(&Utc) - Span::minutes(31),
        )
        .await;
    let model = Fake::new(vec![]);
    run(&ctx.pool, &model, &config(), &opts(now))
        .await
        .expect("run");
    assert_eq!(model.calls(), 1);
    assert_eq!(ctx.request_row(stale).await.0, "done");
    ctx.finish().await;
}

#[tokio::test]
async fn held_advisory_lock_skips_the_run() {
    let ctx = setup().await;
    let media = ctx.verified().await;
    let request = ctx.pending(media).await;
    let mut holder = ctx.pool.acquire().await.unwrap();
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(ADVISORY_LOCK_KEY)
        .execute(&mut *holder)
        .await
        .unwrap();
    let model = Fake::new(vec![]);
    let result = run(&ctx.pool, &model, &config(), &opts(local(3))).await;
    sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(ADVISORY_LOCK_KEY)
        .execute(&mut *holder)
        .await
        .unwrap();
    drop(holder);
    result.expect("lock held elsewhere is not an error");
    assert_eq!(model.calls(), 0);
    assert_eq!(ctx.request_row(request).await.0, "pending");
    ctx.finish().await;
}

#[tokio::test]
async fn dry_run_makes_no_calls_and_no_inserts() {
    let ctx = setup().await;
    let manual = ctx.verified().await;
    ctx.verified().await;
    let request = ctx.pending(manual).await;
    let model = Fake::new(vec![]);
    let options = RunOptions {
        now: local(3),
        dry_run: true,
    };
    run(&ctx.pool, &model, &config(), &options)
        .await
        .expect("run");
    assert_eq!(model.calls(), 0);
    assert_eq!(ctx.count(EXAMS, "true").await, 0);
    assert_eq!(ctx.count(REQUESTS, "true").await, 1);
    assert_eq!(ctx.request_row(request).await.0, "pending");
    ctx.finish().await;
}
