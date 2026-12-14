//! HTTP integration tests for the media-tools router.
//!
//! Assumed API of the implementation (from the brief):
//! `media_tools::{routes, MediaToolsConfig, MediaToolsState}`, `MediaToolsConfig::from_source(&ConfigSource)`
//! and `routes(MediaToolsState::new(&config)) -> axum::Router`. Fake yt-dlp / ffmpeg shell scripts are used,
//! no network or real binaries are needed.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use app_config::ConfigSource;
use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, Response, StatusCode};
use axum::Router;
use media_tools::{routes, MediaToolsConfig, MediaToolsState};
use serde_json::{json, Value};
use tokio::sync::Mutex;
use tower::ServiceExt;

const YT_URL: &str = "https://www.youtube.com/watch?v=abc";
const FB_URL: &str = "https://www.facebook.com/reel/123";
const FAKE_FILE_BODY: &str = "FAKE-MEDIA-CONTENT";
const INFO_JSON: &str = r#"{"title":"Song","duration":200,"thumbnail":"https://i.ytimg.com/x.jpg","id":"abc"}"#;
const BODY_LIMIT: usize = 1 << 20;

/// TMPDIR is process-global, so tests that touch it must not run concurrently.
static ENV_LOCK: Mutex<()> = Mutex::const_new(());

/// Process-wide temp root; lives until the test process exits so TMPDIR never dangles.
static TMP_BASE: OnceLock<tempfile::TempDir> = OnceLock::new();
static TEST_SEQ: AtomicUsize = AtomicUsize::new(0);

/// A fresh per-test directory under the stable root. Tests hold `ENV_LOCK`, so pointing
/// TMPDIR at it is race-free; the directory is never deleted while other tests run.
fn fresh_tmp_dir() -> PathBuf {
    let base = TMP_BASE.get_or_init(|| tempfile::tempdir().unwrap());
    let dir = base.path().join(format!("t{}", TEST_SEQ.fetch_add(1, Ordering::SeqCst)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

struct Harness {
    app: Router,
    argv_log: PathBuf,
    tmp_root: PathBuf,
    _bin_dir: tempfile::TempDir,
}

fn write_script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// Fake yt-dlp: logs argv (one arg per line, separated by a marker line), prints info JSON
/// for metadata calls, otherwise writes the fake file to the `-o/--output` target.
fn ytdlp_script(argv_log: &Path, extra: &str) -> String {
    format!(
        r#"
{{ echo "---CALL---"; for a in "$@"; do printf '%s\n' "$a"; done; }} >> "{log}"
{extra}
out=""; info=0; prev=""
for a in "$@"; do
  case "$a" in -j|-J|--dump-json|--dump-single-json) info=1;; esac
  case "$prev" in -o|--output) out="$a";; esac
  prev="$a"
done
if [ "$info" = 1 ]; then echo '{info}'; exit 0; fi
if [ -n "$out" ]; then
  out=$(printf '%s' "$out" | sed 's/%(ext)s/mp3/g')
  mkdir -p "$(dirname "$out")"; printf '{body}' > "$out"
fi
echo '{info}'
"#,
        log = argv_log.display(),
        info = INFO_JSON,
        body = FAKE_FILE_BODY,
        extra = extra
    )
}

const FFMPEG_SCRIPT: &str = r#"
for a in "$@"; do last="$a"; done
mkdir -p "$(dirname "$last")"; printf 'FAKE-MEDIA-CONTENT' > "$last"
"#;

struct Opts<'a> {
    ytdlp_extra: &'a str,
    ytdlp_bin: Option<String>,
    env: Vec<(&'a str, &'a str)>,
}

impl Default for Opts<'_> {
    fn default() -> Self {
        Opts { ytdlp_extra: "", ytdlp_bin: None, env: vec![] }
    }
}

fn harness(opts: Opts) -> Harness {
    let bin_dir = tempfile::tempdir().unwrap();
    let tmp_root = fresh_tmp_dir();
    let argv_log = bin_dir.path().join("argv.log");
    let ytdlp = write_script(bin_dir.path(), "yt-dlp", &ytdlp_script(&argv_log, opts.ytdlp_extra));
    let ffmpeg = write_script(bin_dir.path(), "ffmpeg", FFMPEG_SCRIPT);
    std::env::set_var("TMPDIR", &tmp_root);
    let mut values = vec![
        (
            "MEDIA_TOOLS_YTDLP_BIN".to_owned(),
            opts.ytdlp_bin.unwrap_or_else(|| ytdlp.to_str().unwrap().to_owned()),
        ),
        ("MEDIA_TOOLS_FFMPEG_BIN".to_owned(), ffmpeg.to_str().unwrap().to_owned()),
    ];
    values.extend(opts.env.into_iter().map(|(k, v)| (k.to_owned(), v.to_owned())));
    let config = MediaToolsConfig::from_source(&ConfigSource::from_values(values)).unwrap();
    Harness {
        app: Router::new().nest("/media-tools", routes(MediaToolsState::new(&config))),
        argv_log,
        tmp_root,
        _bin_dir: bin_dir,
    }
}

async fn post(app: &Router, path: &str, body: Value) -> Response<Body> {
    app.clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/media-tools/{path}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap()
}

async fn json_of(res: Response<Body>) -> (StatusCode, Value) {
    let status = res.status();
    let bytes = to_bytes(res.into_body(), BODY_LIMIT).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn export_body(url: &str, format: &str, start: u64, end: u64) -> Value {
    json!({"url": url, "format": format, "start_ms": start, "end_ms": end})
}

fn tmp_is_empty(h: &Harness) -> bool {
    std::fs::read_dir(&h.tmp_root).unwrap().next().is_none()
}

// ---------- /info ----------

#[tokio::test]
async fn info_returns_youtube_metadata() {
    let _g = ENV_LOCK.lock().await;
    let h = harness(Opts::default());
    let (status, body) = json_of(post(&h.app, "info", json!({"url": YT_URL})).await).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({"title":"Song","duration_ms":200000,"thumbnail_url":"https://i.ytimg.com/x.jpg","video_id":"abc","platform":"youtube"})
    );
}

#[tokio::test]
async fn info_facebook_has_platform_and_null_video_id() {
    let _g = ENV_LOCK.lock().await;
    let h = harness(Opts::default());
    let (status, body) = json_of(post(&h.app, "info", json!({"url": FB_URL})).await).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["platform"], "facebook");
    assert!(body["video_id"].is_null());
}

#[tokio::test]
async fn info_rejects_bad_input() {
    let _g = ENV_LOCK.lock().await;
    let h = harness(Opts::default());
    let (s, b) = json_of(post(&h.app, "info", json!({"url": "https://example.com/x"})).await).await;
    assert_eq!((s, b), (StatusCode::BAD_REQUEST, json!({"error":"unsupported_host"})));
    let (s, b) = json_of(post(&h.app, "info", json!({"url": "not a url"})).await).await;
    assert_eq!((s, b), (StatusCode::BAD_REQUEST, json!({"error":"invalid_url"})));
    let (s, b) = json_of(post(&h.app, "info", json!({})).await).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert!(b.get("error").is_some(), "body must have error field: {b}");
}

#[tokio::test]
async fn info_maps_tool_failures() {
    let _g = ENV_LOCK.lock().await;
    let h = harness(Opts { ytdlp_extra: "echo boom >&2; exit 1", ..Opts::default() });
    let (s, b) = json_of(post(&h.app, "info", json!({"url": YT_URL})).await).await;
    assert_eq!((s, b), (StatusCode::BAD_GATEWAY, json!({"error":"media_unavailable"})));

    let h = harness(Opts {
        ytdlp_bin: Some("/nonexistent/yt-dlp-missing".into()),
        ..Opts::default()
    });
    let (s, b) = json_of(post(&h.app, "info", json!({"url": YT_URL})).await).await;
    assert_eq!((s, b), (StatusCode::SERVICE_UNAVAILABLE, json!({"error":"tool_missing"})));
}

#[tokio::test]
async fn info_times_out_when_tool_hangs() {
    let _g = ENV_LOCK.lock().await;
    let h = harness(Opts {
        ytdlp_extra: "sleep 30",
        env: vec![("MEDIA_TOOLS_TIMEOUT_SECS", "1")],
        ..Opts::default()
    });
    let started = Instant::now();
    let (s, b) = json_of(post(&h.app, "info", json!({"url": YT_URL})).await).await;
    assert_eq!((s, b), (StatusCode::GATEWAY_TIMEOUT, json!({"error":"timeout"})));
    assert!(started.elapsed() < Duration::from_secs(10));
}

// ---------- /export ----------

#[tokio::test]
async fn export_audio_returns_mp3_attachment_and_cleans_tmp() {
    let _g = ENV_LOCK.lock().await;
    let h = harness(Opts::default());
    let res = post(&h.app, "export", export_body(YT_URL, "audio", 1000, 5000)).await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()[header::CONTENT_TYPE], "audio/mpeg");
    let disp = res.headers()[header::CONTENT_DISPOSITION].to_str().unwrap().to_owned();
    assert!(disp.contains("attachment"), "{disp}");
    assert!(disp.trim_end_matches(['"', ';', ' ']).ends_with(".mp3"), "{disp}");
    let bytes = to_bytes(res.into_body(), BODY_LIMIT).await.unwrap();
    assert_eq!(bytes, FAKE_FILE_BODY.as_bytes());
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(tmp_is_empty(&h), "request temp dir must be removed after body is read");
}

#[tokio::test]
async fn export_video_returns_mp4() {
    let _g = ENV_LOCK.lock().await;
    let h = harness(Opts::default());
    let res = post(&h.app, "export", export_body(YT_URL, "video", 1000, 5000)).await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()[header::CONTENT_TYPE], "video/mp4");
    let disp = res.headers()[header::CONTENT_DISPOSITION].to_str().unwrap().to_owned();
    assert!(disp.contains("attachment"), "{disp}");
    assert!(disp.trim_end_matches(['"', ';', ' ']).ends_with(".mp4"), "{disp}");
    let _ = to_bytes(res.into_body(), BODY_LIMIT).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(tmp_is_empty(&h));
}

#[tokio::test]
async fn export_rejects_invalid_ranges_and_hosts() {
    let _g = ENV_LOCK.lock().await;
    let h = harness(Opts::default());
    for (body, code) in [
        (export_body(YT_URL, "audio", 5000, 5000), "invalid_range"),
        (export_body(YT_URL, "audio", 5000, 1000), "invalid_range"),
        (export_body(YT_URL, "audio", 0, 600_001), "range_too_long"),
        // fake yt-dlp reports duration 200s => 200_000 ms
        (export_body(YT_URL, "audio", 100_000, 200_001), "invalid_range"),
        (export_body("https://example.com/x", "audio", 0, 1000), "unsupported_host"),
    ] {
        let (s, b) = json_of(post(&h.app, "export", body.clone()).await).await;
        assert_eq!((s, b), (StatusCode::BAD_REQUEST, json!({"error": code})), "{body}");
    }
    assert!(tmp_is_empty(&h));
}

#[tokio::test]
async fn export_failure_cleans_tmp() {
    let _g = ENV_LOCK.lock().await;
    let h = harness(Opts {
        ytdlp_extra: r#"case " $* " in *--dump*|*" -j "*|*" -J "*) ;; *) exit 1;; esac"#,
        ..Opts::default()
    });
    let (s, b) = json_of(post(&h.app, "export", export_body(YT_URL, "audio", 0, 1000)).await).await;
    assert!(s.is_client_error() || s.is_server_error());
    assert!(b.get("error").is_some());
    assert!(tmp_is_empty(&h));
}

#[tokio::test]
async fn export_passes_url_after_double_dash_without_shell_interpretation() {
    let _g = ENV_LOCK.lock().await;
    let h = harness(Opts::default());
    let evil = "https://www.youtube.com/watch?v=a;touch$IFS/tmp/x";
    let res = post(&h.app, "export", export_body(evil, "audio", 0, 1000)).await;
    let _ = to_bytes(res.into_body(), BODY_LIMIT).await.unwrap();
    let log = std::fs::read_to_string(&h.argv_log).unwrap();
    let calls: Vec<Vec<&str>> = log
        .split("---CALL---\n")
        .filter(|c| !c.is_empty())
        .map(|c| c.lines().collect())
        .collect();
    assert!(!calls.is_empty());
    for args in calls {
        let url_idx: Vec<usize> = args
            .iter()
            .enumerate()
            .filter(|(_, a)| a.contains("youtube.com"))
            .map(|(i, _)| i)
            .collect();
        assert_eq!(url_idx.len(), 1, "URL must be a single argv entry: {args:?}");
        let dd = args.iter().position(|a| *a == "--").expect("missing -- separator");
        assert!(dd < url_idx[0], "URL must come after --: {args:?}");
        assert!(args[url_idx[0]].contains(";touch$IFS/tmp/x"), "URL mangled: {args:?}");
    }
    assert!(!Path::new("/tmp/x").exists());
}

#[tokio::test]
async fn export_over_concurrency_limit_fails_fast_with_503() {
    let _g = ENV_LOCK.lock().await;
    let h = harness(Opts {
        ytdlp_extra: r#"case " $* " in *--dump*|*" -j "*|*" -J "*) ;; *) sleep 5;; esac"#,
        env: vec![("MEDIA_TOOLS_MAX_CONCURRENT", "1")],
        ..Opts::default()
    });
    let first_app = h.app.clone();
    let first = tokio::spawn(async move {
        post(&first_app, "export", export_body(YT_URL, "audio", 0, 1000)).await.status()
    });
    tokio::time::sleep(Duration::from_millis(1000)).await;
    let started = Instant::now();
    let res = post(&h.app, "export", export_body(YT_URL, "audio", 0, 1000)).await;
    assert!(started.elapsed() < Duration::from_secs(3), "second request must not hang");
    assert_eq!(res.status(), StatusCode::SERVICE_UNAVAILABLE);
    let _ = first.await;
}
