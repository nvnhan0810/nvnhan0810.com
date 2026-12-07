//! Pure tests for the exam generator (task T-35 / s2): validate, build_prompt, ClaudeCli, config.
//!
//! The implementation was NOT available when these were written. ASSUMED API (adjust the
//! `use` below and the helpers if the real names differ):
//! - `foreign::exam_generator::validate(&str) -> Result<Vec<serde_json::Value>, String>`
//! - `foreign::exam_generator::build_prompt(transcript: &str, level: &str) -> String`
//! - `foreign::exam_generator::MAX_TRANSCRIPT_CHARS` (= 12_000)
//! - `ClaudeCli::new(program: impl Into<PathBuf>, timeout: Duration)` implementing `ExamModel`
//!   (`async fn generate(&self, prompt: &str) -> ModelResult`)
//! - `ModelResult::{Ok(String), Limit, Failed(String), Timeout}`
//! - `GeneratorConfig::from_lookup(impl Fn(&str) -> Option<String>) -> Result<GeneratorConfig, String>`
//!   with env keys `FOREIGN_EXAM_WINDOW` and `FOREIGN_EXAM_MAX_PER_RUN`.
use foreign::exam_generator::{
    ClaudeCli, ExamModel, GeneratorConfig, MAX_TRANSCRIPT_CHARS, ModelResult, build_prompt,
    validate,
};
use serde_json::{Value, json};
use std::{os::unix::fs::PermissionsExt, path::PathBuf, time::Duration};

const TYPES: [&str; 4] = ["vocabulary", "context", "detail", "paraphrase"];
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
    let prompt = build_prompt("a short transcript", "medium");
    for kind in TYPES {
        assert!(prompt.contains(kind), "missing type {kind}");
    }
    assert!(prompt.contains("medium"));
}

#[test]
fn prompt_truncates_long_transcript() {
    let prompt = build_prompt(&"x".repeat(20_000), "easy");
    let xs = prompt.chars().filter(|c| *c == 'x').count();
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

async fn run_script(body: &str, timeout: Duration) -> ModelResult {
    let dir = tempfile_dir::Dir::new();
    let cli = ClaudeCli::new(script(&dir, body), timeout);
    cli.generate("prompt").await
}

const SECONDS: Duration = Duration::from_secs(10);

#[tokio::test]
async fn cli_ok_returns_result_text() {
    let r = run_script(r#"echo '{"result":"X","is_error":false}'"#, SECONDS).await;
    assert!(matches!(r, ModelResult::Ok(ref s) if s == "X"), "{r:?}");
}

#[tokio::test]
async fn cli_usage_limit_on_stderr_is_limit() {
    let r = run_script("echo 'Usage limit reached' >&2; exit 1", SECONDS).await;
    assert!(matches!(r, ModelResult::Limit), "{r:?}");
}

#[tokio::test]
async fn cli_is_error_429_is_limit() {
    let r = run_script(
        r#"echo '{"is_error":true,"result":"API Error: 429 rate limit"}'"#,
        SECONDS,
    )
    .await;
    assert!(matches!(r, ModelResult::Limit), "{r:?}");
}

#[tokio::test]
async fn cli_other_failure_is_failed() {
    let r = run_script("echo boom >&2; exit 1", SECONDS).await;
    assert!(matches!(r, ModelResult::Failed(_)), "{r:?}");
}

#[tokio::test]
async fn cli_timeout_kills_process() {
    let dir = tempfile_dir::Dir::new();
    let pidfile = dir.0.join("pid");
    let body = format!("echo $$ > {}; exec sleep 30", pidfile.display());
    let cli = ClaudeCli::new(script(&dir, &body), Duration::from_millis(500));
    let r = cli.generate("prompt").await;
    assert!(matches!(r, ModelResult::Timeout), "{r:?}");
    let pid = std::fs::read_to_string(&pidfile).unwrap().trim().to_owned();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        !std::path::Path::new(&format!("/proc/{pid}")).exists(),
        "process {pid} still alive"
    );
}

#[test]
fn config_rejects_bad_window_and_number() {
    let bad_window =
        GeneratorConfig::from_lookup(|k| (k == KEY_WINDOW).then(|| "25:00-05:00".into()));
    assert!(bad_window.is_err());
    let bad_number = GeneratorConfig::from_lookup(|k| (k == KEY_MAX_PER_RUN).then(|| "abc".into()));
    assert!(bad_number.is_err());
}

#[test]
fn config_defaults_apply_when_keys_absent() {
    let config = GeneratorConfig::from_lookup(|_| None).expect("defaults");
    assert!(config.max_per_run > 0);
    assert!(config.max_per_day >= config.max_per_run);
    assert!(config.cooldown > Duration::ZERO);
}

#[test]
fn config_reads_valid_overrides() {
    let config = GeneratorConfig::from_lookup(|k| (k == KEY_MAX_PER_RUN).then(|| "7".into()))
        .expect("valid");
    assert_eq!(config.max_per_run, 7);
}
