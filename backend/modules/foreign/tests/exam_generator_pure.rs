//! Pure tests for the exam generator (task T-35 / s2): validate, build_prompt, ClaudeCli,
//! output parsing, config and level choice.
use app_config::ConfigSource;
use foreign::application::exam_generation::{
    ExamGenConfig, ExamModel, ModelError, choose_level, parse_window,
};
use foreign::domain::media_exam::{
    MAX_TRANSCRIPT_CHARS, QUESTION_TYPES, build_prompt, level_for_difficulty, validate,
};
use foreign::infrastructure::claude_cli::{ClaudeCli, parse_output};
use serde_json::{Value, json};
use std::{os::unix::fs::PermissionsExt, path::PathBuf, time::Duration};

const INVALID: &str = "Invalid exam output";
const KEY_WINDOW: &str = "FOREIGN_EXAM_WINDOW";
const KEY_MAX_PER_RUN: &str = "FOREIGN_EXAM_MAX_PER_RUN";

fn question(kind: &str, n: usize) -> Value {
    json!({"type":kind,"prompt":format!("Question {n}?"),"options":["a","b","c","d"],"answer":1,"explanation":"because"})
}

/// 10 questions: 3 vocabulary, 3 context, 2 detail, 2 paraphrase.
fn questions() -> Vec<Value> {
    let kinds = [
        "vocabulary",
        "vocabulary",
        "vocabulary",
        "context",
        "context",
        "context",
        "detail",
        "detail",
        "paraphrase",
        "paraphrase",
    ];
    kinds
        .iter()
        .enumerate()
        .map(|(i, k)| question(k, i))
        .collect()
}

fn payload(items: Vec<Value>) -> String {
    json!({ "questions": items }).to_string()
}

fn assert_invalid(items: Vec<Value>) {
    let err = validate(&payload(items)).expect_err("must be rejected");
    assert!(err.starts_with(INVALID), "got: {err}");
}

fn mutate(f: impl FnOnce(&mut Vec<Value>)) -> Vec<Value> {
    let mut q = questions();
    f(&mut q);
    q
}

#[test]
fn validate_accepts_ten_questions() {
    assert_eq!(validate(&payload(questions())).unwrap().len(), 10);
}

#[test]
fn validate_accepts_json_fences() {
    let text = format!("```json\n{}\n```", payload(questions()));
    assert_eq!(validate(&text).unwrap().len(), 10);
}

#[test]
fn validate_rejects_wrong_count() {
    assert_invalid(mutate(|q| {
        q.pop();
    }));
    assert_invalid(mutate(|q| q.push(question("vocabulary", 99))));
}

#[test]
fn validate_rejects_type_appearing_once() {
    // paraphrase appears only once; the other becomes vocabulary
    assert_invalid(mutate(|q| q[9] = question("vocabulary", 9)));
}

#[test]
fn validate_rejects_unknown_type() {
    assert_invalid(mutate(|q| q[0] = question("grammar", 0)));
}

#[test]
fn validate_rejects_bad_options_and_answers() {
    assert_invalid(mutate(|q| q[0]["options"] = json!(["a", "b", "c"])));
    assert_invalid(mutate(|q| q[0]["options"] = json!(["a", "a", "c", "d"])));
    assert_invalid(mutate(|q| q[0]["answer"] = json!(4)));
    assert_invalid(mutate(|q| q[0]["answer"] = json!("1")));
}

#[test]
fn validate_rejects_empty_prompt_and_non_json() {
    assert_invalid(mutate(|q| q[0]["prompt"] = json!("  ")));
    let err = validate("sorry, I cannot do that").unwrap_err();
    assert!(err.starts_with(INVALID), "got: {err}");
}

#[test]
fn prompt_mentions_types_and_level() {
    let prompt = build_prompt("title", "a short transcript", "medium");
    for kind in QUESTION_TYPES {
        assert!(prompt.contains(kind), "missing type {kind}");
    }
    assert!(prompt.contains("Difficulty: MEDIUM"));
    assert!(build_prompt("title", "t", "hard").contains("Difficulty: HARD"));
}

#[test]
fn prompt_truncates_long_transcript() {
    let prompt = build_prompt("title", &"Ω".repeat(20_000), "easy");
    let xs = prompt.chars().filter(|c| *c == 'Ω').count();
    assert!(xs <= MAX_TRANSCRIPT_CHARS, "{xs} transcript chars");
    assert!(xs > 0);
    assert_eq!(MAX_TRANSCRIPT_CHARS, 12_000);
}

fn script(dir: &tempfile_dir::Dir, body: &str) -> PathBuf {
    let path = dir.0.join("fake-claude.sh");
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// Minimal temp dir (no extra dev-dependency).
mod tempfile_dir {
    pub struct Dir(pub std::path::PathBuf);
    impl Dir {
        pub fn new() -> Self {
            let p = std::env::temp_dir().join(format!("exam-cli-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&p).unwrap();
            Dir(p)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

/// Serializes writing and executing the fake CLI scripts. A concurrent fork
/// while a script fd is still open makes `exec` fail with ETXTBSY.
static SPAWN_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn run_script(body: &str, timeout: Duration) -> Result<String, ModelError> {
    let _guard = SPAWN_LOCK.lock().await;
    let dir = tempfile_dir::Dir::new();
    let cli = ClaudeCli::new(script(&dir, body).display().to_string(), None, timeout);
    cli.generate("prompt").await
}

const SECONDS: Duration = Duration::from_secs(10);

#[tokio::test]
async fn cli_ok_returns_result_text() {
    let r = run_script(r#"echo '{"result":"X","is_error":false}'"#, SECONDS).await;
    assert_eq!(r, Ok("X".to_owned()));
}

#[tokio::test]
async fn cli_usage_limit_on_stderr_is_limit() {
    let r = run_script("echo 'Usage limit reached' >&2; exit 1", SECONDS).await;
    assert!(matches!(r, Err(ModelError::Limit(_))), "{r:?}");
}

#[tokio::test]
async fn cli_is_error_429_is_limit() {
    let r = run_script(
        r#"echo '{"is_error":true,"result":"API Error: 429 rate limit"}'"#,
        SECONDS,
    )
    .await;
    assert!(matches!(r, Err(ModelError::Limit(_))), "{r:?}");
}

#[tokio::test]
async fn cli_other_failure_is_failed() {
    let r = run_script("echo boom >&2; exit 1", SECONDS).await;
    assert!(matches!(r, Err(ModelError::Failed(_))), "{r:?}");
}

#[tokio::test]
async fn cli_timeout_kills_process() {
    let _guard = SPAWN_LOCK.lock().await;
    let dir = tempfile_dir::Dir::new();
    let pidfile = dir.0.join("pid");
    let body = format!("echo $$ > {}; exec sleep 30", pidfile.display());
    let cli = ClaudeCli::new(
        script(&dir, &body).display().to_string(),
        None,
        Duration::from_millis(500),
    );
    let r = cli.generate("prompt").await;
    assert!(r == Err(ModelError::Timeout), "{r:?}");
    let pid = std::fs::read_to_string(&pidfile).unwrap().trim().to_owned();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        !std::path::Path::new(&format!("/proc/{pid}")).exists(),
        "process {pid} still alive"
    );
}

fn source(pairs: &[(&str, &str)]) -> ConfigSource {
    ConfigSource::from_values(pairs.iter().map(|(k, v)| ((*k).into(), (*v).into())))
}

#[test]
fn config_rejects_bad_window_and_number() {
    assert!(ExamGenConfig::from_source(&source(&[(KEY_WINDOW, "25:00-05:00")])).is_err());
    assert!(ExamGenConfig::from_source(&source(&[(KEY_WINDOW, "02:00")])).is_err());
    assert!(ExamGenConfig::from_source(&source(&[(KEY_MAX_PER_RUN, "abc")])).is_err());
    assert!(parse_window("25:00-05:00").is_err());
}

#[test]
fn config_defaults_apply_when_keys_absent() {
    let config = ExamGenConfig::from_source(&source(&[])).expect("defaults");
    assert_eq!(config.window, (2 * 60, 5 * 60));
    assert!(config.max_per_run > 0);
    assert!(config.max_per_day >= i64::from(config.max_per_run));
    assert!(config.cooldown_minutes > 0);
    assert_eq!(config.claude_bin, "claude");
}

#[test]
fn config_reads_valid_overrides() {
    let config = ExamGenConfig::from_source(&source(&[
        (KEY_MAX_PER_RUN, "7"),
        (KEY_WINDOW, "01:30-04:00"),
    ]))
    .expect("valid");
    assert_eq!(config.max_per_run, 7);
    assert_eq!(config.window, (90, 240));
}

fn utc(hour: u32, minute: u32) -> chrono::DateTime<chrono::Utc> {
    use chrono::TimeZone;
    chrono::Utc
        .with_ymd_and_hms(2026, 12, 7, hour, minute, 0)
        .unwrap()
}

#[test]
fn window_uses_local_time_and_excludes_the_end() {
    // default offset is UTC+7, window 02:00-05:00 local
    let config = ExamGenConfig::default();
    assert!(config.in_window(utc(20, 0))); // 03:00 local
    assert!(config.in_window(utc(19, 0))); // 02:00 local, inclusive
    assert!(!config.in_window(utc(22, 0))); // 05:00 local, exclusive
    assert!(!config.in_window(utc(7, 0))); // 14:00 local
}

#[test]
fn window_wraps_past_midnight() {
    let config = ExamGenConfig {
        window: parse_window("22:00-05:00").unwrap(),
        utc_offset_hours: 0,
        ..ExamGenConfig::default()
    };
    assert!(config.in_window(utc(23, 30)));
    assert!(config.in_window(utc(1, 0)));
    assert!(!config.in_window(utc(12, 0)));
}

#[test]
fn parse_output_maps_results() {
    assert_eq!(
        parse_output(true, r#"{"result":"X","is_error":false}"#, ""),
        Ok("X".to_owned())
    );
    assert!(matches!(
        parse_output(false, "", "Usage limit reached"),
        Err(ModelError::Limit(_))
    ));
    assert!(matches!(
        parse_output(
            true,
            r#"{"is_error":true,"result":"API Error: 429 rate limit"}"#,
            ""
        ),
        Err(ModelError::Limit(_))
    ));
    assert!(matches!(
        parse_output(false, "", "boom"),
        Err(ModelError::Failed(_))
    ));
    assert!(matches!(
        parse_output(true, "not json", ""),
        Err(ModelError::Failed(_))
    ));
}

#[test]
fn levels_follow_difficulty_and_least_covered_level() {
    assert_eq!(level_for_difficulty(Some("advanced")), "hard");
    assert_eq!(level_for_difficulty(Some("intermediate")), "medium");
    assert_eq!(level_for_difficulty(None), "easy");
    assert_eq!(choose_level([1, 1, 0], Some("beginner")), "hard");
    assert_eq!(choose_level([0, 0, 0], Some("advanced")), "hard");
    assert_eq!(choose_level([2, 2, 2], Some("intermediate")), "medium");
    assert_eq!(choose_level([1, 0, 0], None), "medium");
}
