//! Listening exam generation: selection, run loop and persistence.
//! One run is meant to be started by cron (`foreign:generate-exams`).
use crate::domain::media_exam::{self, LEVELS};
use app_config::ConfigSource;
use chrono::{DateTime, Duration as ChronoDuration, Timelike, Utc};
use serde_json::Value;
use sqlx::{PgPool, Row};
use std::time::Duration;
use uuid::Uuid;

pub const LOCK_NAME: &str = "foreign:generate-exams";
const STALE_RUNNING_MINUTES: i32 = 30;
const ERROR_MAX_CHARS: usize = 500;
const TOP_CANDIDATES: i64 = 5;
const SOURCE_MANUAL: &str = "manual";
const SOURCE_CRON: &str = "cron";
const NOT_VERIFIED: &str = "Transcript is not verified";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelError {
    /// Rate, usage, token, quota or credit exhausted.
    Limit(String),
    Failed(String),
    Timeout,
}

pub trait ExamModel {
    fn generate(
        &self,
        prompt: &str,
    ) -> impl std::future::Future<Output = Result<String, ModelError>> + Send;
}

#[derive(Debug, Clone)]
pub struct ExamGenConfig {
    pub claude_bin: String,
    pub claude_model: Option<String>,
    pub timeout_secs: u64,
    pub max_per_run: u32,
    pub min_interval_secs: u64,
    pub max_per_day: i64,
    pub cooldown_minutes: i64,
    /// Local window as minutes since midnight: start inclusive, end exclusive.
    pub window: (u32, u32),
    pub utc_offset_hours: i32,
}

impl Default for ExamGenConfig {
    fn default() -> Self {
        Self {
            claude_bin: "claude".into(),
            claude_model: None,
            timeout_secs: 300,
            max_per_run: 3,
            min_interval_secs: 60,
            max_per_day: 20,
            cooldown_minutes: 360,
            window: (2 * 60, 5 * 60),
            utc_offset_hours: 7,
        }
    }
}

fn parse_num<T: std::str::FromStr>(
    source: &ConfigSource,
    key: &str,
    default: T,
) -> Result<T, String> {
    match source
        .optional(key)
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        None => Ok(default),
        Some(v) => v
            .parse()
            .map_err(|_| format!("Invalid configuration: {key} must be a number, got '{v}'")),
    }
}

pub fn parse_window(value: &str) -> Result<(u32, u32), String> {
    let bad = || {
        format!(
            "Invalid configuration: FOREIGN_EXAM_WINDOW must look like 02:00-05:00, got '{value}'"
        )
    };
    let (a, b) = value.trim().split_once('-').ok_or_else(bad)?;
    let minutes = |s: &str| -> Option<u32> {
        let (h, m) = s.trim().split_once(':')?;
        let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
        (h < 24 && m < 60).then_some(h * 60 + m)
    };
    let (start, end) = (minutes(a).ok_or_else(bad)?, minutes(b).ok_or_else(bad)?);
    if start == end {
        return Err(bad());
    }
    Ok((start, end))
}

impl ExamGenConfig {
    pub fn from_source(source: &ConfigSource) -> Result<Self, String> {
        let d = Self::default();
        let text = |key: &str| {
            source
                .optional(key)
                .map(str::trim)
                .filter(|v| !v.is_empty())
        };
        let cfg = Self {
            claude_bin: text("FOREIGN_EXAM_CLAUDE_BIN").map_or(d.claude_bin, str::to_owned),
            claude_model: text("FOREIGN_EXAM_CLAUDE_MODEL").map(str::to_owned),
            timeout_secs: parse_num(source, "FOREIGN_EXAM_TIMEOUT_SECS", d.timeout_secs)?,
            max_per_run: parse_num(source, "FOREIGN_EXAM_MAX_PER_RUN", d.max_per_run)?,
            min_interval_secs: parse_num(
                source,
                "FOREIGN_EXAM_MIN_INTERVAL_SECS",
                d.min_interval_secs,
            )?,
            max_per_day: parse_num(source, "FOREIGN_EXAM_MAX_PER_DAY", d.max_per_day)?,
            cooldown_minutes: parse_num(
                source,
                "FOREIGN_EXAM_COOLDOWN_MINUTES",
                d.cooldown_minutes,
            )?,
            window: match text("FOREIGN_EXAM_WINDOW") {
                Some(v) => parse_window(v)?,
                None => d.window,
            },
            utc_offset_hours: parse_num(
                source,
                "FOREIGN_EXAM_UTC_OFFSET_HOURS",
                d.utc_offset_hours,
            )?,
        };
        if cfg.timeout_secs == 0 {
            return Err(
                "Invalid configuration: FOREIGN_EXAM_TIMEOUT_SECS must be greater than 0".into(),
            );
        }
        if cfg.max_per_day < 0 || cfg.cooldown_minutes < 0 {
            return Err("Invalid configuration: FOREIGN_EXAM_MAX_PER_DAY and FOREIGN_EXAM_COOLDOWN_MINUTES must not be negative".into());
        }
        if !(-23..=23).contains(&cfg.utc_offset_hours) {
            return Err(
                "Invalid configuration: FOREIGN_EXAM_UTC_OFFSET_HOURS must be between -23 and 23"
                    .into(),
            );
        }
        Ok(cfg)
    }

    /// True when the local time is inside the scheduled window (wraps past midnight if start > end).
    pub fn in_window(&self, now: DateTime<Utc>) -> bool {
        let local = now + ChronoDuration::hours(i64::from(self.utc_offset_hours));
        let t = local.hour() * 60 + local.minute();
        let (start, end) = self.window;
        if start < end {
            (start..end).contains(&t)
        } else {
            t >= start || t < end
        }
    }
}

/// Level with the fewest exams; ties go to the difficulty mapping, then easy, medium, hard.
pub fn choose_level(counts: [i64; 3], difficulty: Option<&str>) -> &'static str {
    let preferred = media_exam::level_for_difficulty(difficulty);
    let min = counts.iter().copied().min().unwrap_or(0);
    let at_min = |i: usize| counts[i] == min;
    if let Some(i) = LEVELS
        .iter()
        .position(|l| *l == preferred)
        .filter(|i| at_min(*i))
    {
        return LEVELS[i];
    }
    LEVELS[(0..LEVELS.len()).find(|i| at_min(*i)).unwrap_or(0)]
}

#[derive(Debug, Clone)]
pub struct Selected {
    pub media_id: i64,
    pub user_id: Uuid,
    pub title: String,
    pub transcript: String,
    pub level: &'static str,
}

const CANDIDATE_SELECT: &str = "SELECT m.id, m.user_id, COALESCE(m.payload->>'title','') AS title, \
 m.payload->>'transcript' AS transcript, m.payload->>'difficulty' AS difficulty, \
 (SELECT count(*) FROM foreign_media_exams e WHERE e.media_id=m.id) AS exam_count, \
 (SELECT max(l.listened_at) FROM foreign_listen_logs l WHERE l.media_id=m.id) AS last_listened, \
 m.transcript_verified_at \
 FROM foreign_media m \
 WHERE m.transcript_verified_at IS NOT NULL \
 AND btrim(COALESCE(m.payload->>'transcript','')) <> '' \
 AND NOT EXISTS (SELECT 1 FROM foreign_exam_requests r WHERE r.media_id=m.id AND r.status IN ('pending','running')) \
 AND NOT (m.id = ANY($1))";

/// Scheduled selection. `pick(n)` must return an index below `n`.
pub async fn select_scheduled(
    pool: &PgPool,
    exclude: &[i64],
    pick: &mut dyn FnMut(usize) -> usize,
) -> Result<Option<Selected>, sqlx::Error> {
    let fresh = format!(
        "SELECT * FROM ({CANDIDATE_SELECT}) c WHERE exam_count = 0 ORDER BY transcript_verified_at ASC, id ASC LIMIT 1"
    );
    let mut rows = sqlx::query(sqlx::AssertSqlSafe(fresh))
        .bind(exclude)
        .fetch_all(pool)
        .await?;
    if rows.is_empty() {
        let older = format!(
            "SELECT * FROM ({CANDIDATE_SELECT}) c ORDER BY exam_count ASC, last_listened ASC NULLS FIRST, id ASC LIMIT {TOP_CANDIDATES}"
        );
        rows = sqlx::query(sqlx::AssertSqlSafe(older))
            .bind(exclude)
            .fetch_all(pool)
            .await?;
    }
    if rows.is_empty() {
        return Ok(None);
    }
    let row = &rows[pick(rows.len()).min(rows.len() - 1)];
    let media_id: i64 = row.get("id");
    let difficulty: Option<String> = row.get("difficulty");
    let counts = level_counts(pool, media_id).await?;
    Ok(Some(Selected {
        media_id,
        user_id: row.get("user_id"),
        title: row.get("title"),
        transcript: row
            .get::<Option<String>, _>("transcript")
            .unwrap_or_default(),
        level: choose_level(counts, difficulty.as_deref()),
    }))
}

async fn level_counts(pool: &PgPool, media_id: i64) -> Result<[i64; 3], sqlx::Error> {
    let rows = sqlx::query(
        "SELECT level, count(*) AS n FROM foreign_media_exams WHERE media_id=$1 GROUP BY level",
    )
    .bind(media_id)
    .fetch_all(pool)
    .await?;
    let mut counts = [0i64; 3];
    for row in rows {
        let level: String = row.get("level");
        if let Some(i) = LEVELS.iter().position(|l| *l == level) {
            counts[i] = row.get("n");
        }
    }
    Ok(counts)
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RunOutcome {
    pub locked: bool,
    pub paused_until: Option<DateTime<Utc>>,
    pub calls: u32,
    pub manual_done: u32,
    pub manual_failed: u32,
    pub cron_created: u32,
    pub cron_failed: u32,
    pub hit_limit: bool,
}

fn truncate_error(text: &str) -> String {
    text.chars().take(ERROR_MAX_CHARS).collect()
}

fn model_error_text(error: &ModelError) -> String {
    match error {
        ModelError::Limit(m) | ModelError::Failed(m) => m.clone(),
        ModelError::Timeout => "Claude CLI timed out".into(),
    }
}

async fn generate_exam<M: ExamModel>(
    model: &M,
    title: &str,
    transcript: &str,
    level: &str,
) -> Result<Vec<Value>, ModelError> {
    let raw = model
        .generate(&media_exam::build_prompt(title, transcript, level))
        .await?;
    media_exam::validate(&raw).map_err(ModelError::Failed)
}

async fn insert_exam(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    media_id: i64,
    user_id: Uuid,
    level: &str,
    source: &str,
    questions: &[Value],
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("INSERT INTO foreign_media_exams(media_id,user_id,level,source,questions) VALUES ($1,$2,$3,$4,$5) RETURNING id")
        .bind(media_id)
        .bind(user_id)
        .bind(level)
        .bind(source)
        .bind(sqlx::types::Json(questions))
        .fetch_one(&mut **tx)
        .await
}

async fn set_pause(pool: &PgPool, minutes: i64, error: &str) -> Result<DateTime<Utc>, sqlx::Error> {
    sqlx::query_scalar("UPDATE foreign_exam_generator_state SET paused_until=now()+make_interval(mins => $1::int), last_error=$2, updated_at=now() WHERE id=1 RETURNING paused_until")
        .bind(minutes as i32)
        .bind(truncate_error(error))
        .fetch_one(pool)
        .await
}

async fn clear_error(pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE foreign_exam_generator_state SET last_error=NULL, updated_at=now() WHERE id=1",
    )
    .execute(pool)
    .await?;
    Ok(())
}

async fn finish_request(
    pool: &PgPool,
    id: i64,
    status: &str,
    error: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE foreign_exam_requests SET status=$2, error=$3, updated_at=now() WHERE id=$1",
    )
    .bind(id)
    .bind(status)
    .bind(error.map(truncate_error))
    .execute(pool)
    .await?;
    Ok(())
}

async fn count_cron_last_day(pool: &PgPool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT count(*) FROM foreign_media_exams WHERE source=$1 AND created_at > now() - interval '24 hours'")
        .bind(SOURCE_CRON)
        .fetch_one(pool)
        .await
}

/// Runs one generation pass. Takes the advisory lock, honours the pause, then handles
/// manual requests (any time) and scheduled work (inside the window).
pub async fn run_once<M: ExamModel>(
    pool: &PgPool,
    model: &M,
    cfg: &ExamGenConfig,
    clock: &dyn Fn() -> DateTime<Utc>,
    pick: &mut dyn FnMut(usize) -> usize,
) -> Result<RunOutcome, sqlx::Error> {
    // The lock is session-level, so it lives on its own connection.
    let mut lock_conn = pool.acquire().await?;
    let got: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock(hashtext($1))")
        .bind(LOCK_NAME)
        .fetch_one(&mut *lock_conn)
        .await?;
    if !got {
        tracing::info!("foreign:generate-exams is already running; exiting");
        return Ok(RunOutcome {
            locked: true,
            ..Default::default()
        });
    }
    let result = run_locked(pool, model, cfg, clock, pick).await;
    let released = sqlx::query("SELECT pg_advisory_unlock(hashtext($1))")
        .bind(LOCK_NAME)
        .execute(&mut *lock_conn)
        .await;
    if released.is_err() {
        // Closing the connection drops the session lock.
        let _ = lock_conn.close().await;
    }
    result
}

async fn run_locked<M: ExamModel>(
    pool: &PgPool,
    model: &M,
    cfg: &ExamGenConfig,
    clock: &dyn Fn() -> DateTime<Utc>,
    pick: &mut dyn FnMut(usize) -> usize,
) -> Result<RunOutcome, sqlx::Error> {
    let mut out = RunOutcome::default();
    let paused: Option<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT paused_until FROM foreign_exam_generator_state WHERE id=1 AND paused_until > now()",
    )
    .fetch_optional(pool)
    .await?
    .flatten();
    if let Some(until) = paused {
        tracing::info!("foreign:generate-exams paused until {until}");
        out.paused_until = Some(until);
        return Ok(out);
    }
    sqlx::query("UPDATE foreign_exam_requests SET status='pending', updated_at=now() WHERE status='running' AND updated_at < now() - make_interval(mins => $1)")
        .bind(STALE_RUNNING_MINUTES)
        .execute(pool)
        .await?;

    let interval = Duration::from_secs(cfg.min_interval_secs);

    // Manual requests, oldest first, at any hour.
    while out.calls < cfg.max_per_run {
        let claimed = sqlx::query("UPDATE foreign_exam_requests SET status='running', updated_at=now() \
            WHERE id = (SELECT id FROM foreign_exam_requests WHERE status='pending' ORDER BY created_at ASC, id ASC LIMIT 1 FOR UPDATE SKIP LOCKED) \
            RETURNING id, media_id, user_id, level")
            .fetch_optional(pool)
            .await?;
        let Some(req) = claimed else { break };
        let (req_id, media_id, user_id): (i64, i64, Uuid) =
            (req.get("id"), req.get("media_id"), req.get("user_id"));
        let level: String = req.get("level");
        let media = sqlx::query("SELECT COALESCE(payload->>'title','') AS title, COALESCE(payload->>'transcript','') AS transcript, transcript_verified_at IS NOT NULL AS verified FROM foreign_media WHERE id=$1")
            .bind(media_id)
            .fetch_optional(pool)
            .await?;
        let Some(media) = media.filter(|m| {
            m.get::<bool, _>("verified") && !m.get::<String, _>("transcript").trim().is_empty()
        }) else {
            finish_request(pool, req_id, "failed", Some(NOT_VERIFIED)).await?;
            out.manual_failed += 1;
            continue;
        };
        if out.calls > 0 {
            tokio::time::sleep(interval).await;
        }
        out.calls += 1;
        let (title, transcript): (String, String) = (media.get("title"), media.get("transcript"));
        match generate_exam(model, &title, &transcript, &level).await {
            Ok(questions) => {
                let mut tx = pool.begin().await?;
                let exam_id = insert_exam(
                    &mut tx,
                    media_id,
                    user_id,
                    &level,
                    SOURCE_MANUAL,
                    &questions,
                )
                .await?;
                sqlx::query("UPDATE foreign_exam_requests SET status='done', error=NULL, exam_id=$2, updated_at=now() WHERE id=$1")
                    .bind(req_id)
                    .bind(exam_id)
                    .execute(&mut *tx)
                    .await?;
                tx.commit().await?;
                clear_error(pool).await?;
                out.manual_done += 1;
            }
            Err(ModelError::Limit(message)) => {
                finish_request(pool, req_id, "pending", None).await?;
                out.paused_until = Some(set_pause(pool, cfg.cooldown_minutes, &message).await?);
                out.hit_limit = true;
                return Ok(out);
            }
            Err(error) => {
                finish_request(pool, req_id, "failed", Some(&model_error_text(&error))).await?;
                out.manual_failed += 1;
            }
        }
    }

    // Scheduled work, only inside the local window.
    let mut excluded: Vec<i64> = Vec::new();
    while out.calls < cfg.max_per_run && cfg.in_window(clock()) {
        if count_cron_last_day(pool).await? >= cfg.max_per_day {
            tracing::info!(
                "foreign:generate-exams reached the daily limit of {}",
                cfg.max_per_day
            );
            break;
        }
        let Some(sel) = select_scheduled(pool, &excluded, pick).await? else {
            break;
        };
        if out.calls > 0 {
            tokio::time::sleep(interval).await;
        }
        out.calls += 1;
        match generate_exam(model, &sel.title, &sel.transcript, sel.level).await {
            Ok(questions) => {
                let mut tx = pool.begin().await?;
                insert_exam(
                    &mut tx,
                    sel.media_id,
                    sel.user_id,
                    sel.level,
                    SOURCE_CRON,
                    &questions,
                )
                .await?;
                tx.commit().await?;
                clear_error(pool).await?;
                out.cron_created += 1;
            }
            Err(ModelError::Limit(message)) => {
                out.paused_until = Some(set_pause(pool, cfg.cooldown_minutes, &message).await?);
                out.hit_limit = true;
                return Ok(out);
            }
            Err(error) => {
                tracing::warn!(
                    media_id = sel.media_id,
                    "scheduled exam failed: {}",
                    model_error_text(&error)
                );
                excluded.push(sel.media_id);
                out.cron_failed += 1;
            }
        }
    }
    Ok(out)
}
