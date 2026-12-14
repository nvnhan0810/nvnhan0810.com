//! Use-case tests with hand-written fake ports (no network, yt-dlp or ffmpeg).
//!
//! Ports return `PortFuture<'a, T>` (boxed pinned future, no `async_trait`) and
//! are held as `Arc<dyn ...>`; handlers expose `new(..)` and `async handle(cmd)`.
//! `MediaInfo` is built with a struct literal and `ExportedClip` with
//! `ExportedClip::new(path, file_name, content_type, cleanup_dir)`; both are
//! isolated in the helpers below.
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use media_tools::application::{
    ClipExporter, ExportClip, ExportClipHandler, ExportedClip, GetMediaInfo,
    GetMediaInfoHandler, MediaDownloader, PortFuture,
};
use media_tools::domain::{MediaError, MediaInfo, MediaUrl, OutputFormat, Platform, TrimRange};
use tempfile::TempDir;

const VALID_URL: &str = "https://www.youtube.com/watch?v=abc";
const DURATION_MS: u64 = 10_000;

fn info() -> MediaInfo {
    MediaInfo {
        title: "Title".to_string(),
        duration_ms: DURATION_MS,
        platform: Platform::Youtube,
        thumbnail_url: None,
        video_id: Some("id".to_string()),
    }
}

fn clip_in(dir: TempDir, file_name: &str, format: OutputFormat) -> ExportedClip {
    let path = dir.path().join(file_name);
    std::fs::write(&path, b"data").unwrap();
    // Hand ownership of the directory to the clip: it must delete it on drop.
    let cleanup_dir = dir.keep();
    ExportedClip::new(
        path,
        file_name.to_string(),
        format.content_type(),
        cleanup_dir,
    )
}

struct FakeDownloader {
    calls: Mutex<u32>,
    result: Result<MediaInfo, MediaError>,
}

impl FakeDownloader {
    fn new(result: Result<MediaInfo, MediaError>) -> Arc<Self> {
        Arc::new(Self { calls: Mutex::new(0), result })
    }
    fn calls(&self) -> u32 {
        *self.calls.lock().unwrap()
    }
}

impl MediaDownloader for FakeDownloader {
    fn fetch_info<'a>(&'a self, _url: &'a MediaUrl) -> PortFuture<'a, MediaInfo> {
        *self.calls.lock().unwrap() += 1;
        let result = self.result.clone();
        Box::pin(async move { result })
    }
}

type Recorded = (String, OutputFormat, u64, u64);

struct FakeExporter {
    calls: Mutex<Vec<Recorded>>,
    failure: Option<MediaError>,
    /// Directory created by the exporter before it reports a failure.
    leaked_dir: Mutex<Option<PathBuf>>,
    /// When set, exporter creates a temp dir and returns it inside the clip.
    created_dir: Mutex<Option<PathBuf>>,
}

impl FakeExporter {
    fn ok() -> Arc<Self> {
        Self::build(None)
    }
    fn failing(error: MediaError) -> Arc<Self> {
        Self::build(Some(error))
    }
    fn build(failure: Option<MediaError>) -> Arc<Self> {
        Arc::new(Self {
            calls: Mutex::new(vec![]),
            failure,
            leaked_dir: Mutex::new(None),
            created_dir: Mutex::new(None),
        })
    }
    fn calls(&self) -> Vec<Recorded> {
        self.calls.lock().unwrap().clone()
    }
}

impl ClipExporter for FakeExporter {
    fn export<'a>(
        &'a self,
        url: &'a MediaUrl,
        format: OutputFormat,
        range: TrimRange,
    ) -> PortFuture<'a, ExportedClip> {
        self.calls.lock().unwrap().push((
            url.as_str().to_string(),
            format,
            range.start_ms(),
            range.end_ms(),
        ));
        let dir = tempfile::tempdir().unwrap();
        *self.created_dir.lock().unwrap() = Some(dir.path().to_path_buf());
        let result = match self.failure.clone() {
            Some(error) => {
                *self.leaked_dir.lock().unwrap() = Some(dir.path().to_path_buf());
                Err(error) // `dir` dropped here -> must not leave garbage
            }
            None => Ok(clip_in(dir, &format!("clip.{}", format.extension()), format)),
        };
        Box::pin(async move { result })
    }
}

fn export_handler(
    downloader: &Arc<FakeDownloader>,
    exporter: &Arc<FakeExporter>,
) -> ExportClipHandler {
    ExportClipHandler::new(downloader.clone(), exporter.clone())
}

fn export_cmd(url: &str, format: OutputFormat, start_ms: u64, end_ms: u64) -> ExportClip {
    ExportClip { url: url.to_string(), format, start_ms, end_ms }
}

// ---------- GetMediaInfo ----------

#[tokio::test]
async fn get_info_returns_downloader_info() {
    let downloader = FakeDownloader::new(Ok(info()));
    let handler = GetMediaInfoHandler::new(downloader.clone());
    let got = handler
        .handle(GetMediaInfo { url: VALID_URL.to_string() })
        .await
        .expect("info");
    assert_eq!(got, info());
    assert_eq!(downloader.calls(), 1);
}

#[tokio::test]
async fn get_info_invalid_url_does_not_call_downloader() {
    let downloader = FakeDownloader::new(Ok(info()));
    let handler = GetMediaInfoHandler::new(downloader.clone());
    let err = handler
        .handle(GetMediaInfo { url: "https://example.com".to_string() })
        .await
        .unwrap_err();
    assert!(matches!(err, MediaError::UnsupportedHost));
    let err = handler
        .handle(GetMediaInfo { url: "abc".to_string() })
        .await
        .unwrap_err();
    assert!(matches!(err, MediaError::InvalidUrl));
    assert_eq!(downloader.calls(), 0);
}

#[tokio::test]
async fn get_info_propagates_media_unavailable() {
    let downloader = FakeDownloader::new(Err(MediaError::MediaUnavailable));
    let handler = GetMediaInfoHandler::new(downloader.clone());
    let err = handler
        .handle(GetMediaInfo { url: VALID_URL.to_string() })
        .await
        .unwrap_err();
    assert!(matches!(err, MediaError::MediaUnavailable));
}

// ---------- ExportClip ----------

#[tokio::test]
async fn export_happy_path_calls_exporter_with_params() {
    let downloader = FakeDownloader::new(Ok(info()));
    let exporter = FakeExporter::ok();
    let clip = export_handler(&downloader, &exporter)
        .handle(export_cmd(VALID_URL, OutputFormat::Audio, 1000, 5000))
        .await
        .expect("clip");
    assert!(clip.file_name.ends_with(".mp3"), "{}", clip.file_name);
    assert_eq!(
        exporter.calls(),
        vec![(VALID_URL.to_string(), OutputFormat::Audio, 1000, 5000)]
    );
}

#[tokio::test]
async fn export_end_beyond_duration_is_invalid_range() {
    let downloader = FakeDownloader::new(Ok(info()));
    let exporter = FakeExporter::ok();
    let err = export_handler(&downloader, &exporter)
        .handle(export_cmd(VALID_URL, OutputFormat::Audio, 1000, DURATION_MS + 1))
        .await
        .unwrap_err();
    assert!(matches!(err, MediaError::InvalidRange));
    assert!(exporter.calls().is_empty());
}

#[tokio::test]
async fn export_invalid_range_calls_nothing() {
    let downloader = FakeDownloader::new(Ok(info()));
    let exporter = FakeExporter::ok();
    let handler = export_handler(&downloader, &exporter);
    let err = handler
        .handle(export_cmd(VALID_URL, OutputFormat::Video, 5000, 1000))
        .await
        .unwrap_err();
    assert!(matches!(err, MediaError::InvalidRange));
    let err = handler
        .handle(export_cmd(VALID_URL, OutputFormat::Video, 0, 600_001))
        .await
        .unwrap_err();
    assert!(matches!(err, MediaError::RangeTooLong));
    assert_eq!(downloader.calls(), 0);
    assert!(exporter.calls().is_empty());
}

#[tokio::test]
async fn export_invalid_url_calls_nothing() {
    let downloader = FakeDownloader::new(Ok(info()));
    let exporter = FakeExporter::ok();
    let err = export_handler(&downloader, &exporter)
        .handle(export_cmd("http://localhost/x", OutputFormat::Audio, 0, 1000))
        .await
        .unwrap_err();
    assert!(matches!(err, MediaError::UnsupportedHost));
    assert_eq!(downloader.calls(), 0);
    assert!(exporter.calls().is_empty());
}

#[tokio::test]
async fn export_propagates_timeout_from_exporter() {
    let downloader = FakeDownloader::new(Ok(info()));
    let exporter = FakeExporter::failing(MediaError::Timeout);
    let result = export_handler(&downloader, &exporter)
        .handle(export_cmd(VALID_URL, OutputFormat::Audio, 1000, 5000))
        .await;
    assert!(matches!(result, Err(MediaError::Timeout)));
}

// ---------- Cleanup ----------

#[test]
fn dropping_exported_clip_removes_temp_dir() {
    let dir = tempfile::tempdir().unwrap();
    let dir_path = dir.path().to_path_buf();
    let clip = clip_in(dir, "clip.mp3", OutputFormat::Audio);
    assert!(dir_path.join("clip.mp3").exists());
    drop(clip);
    assert!(!dir_path.exists(), "temp dir must be removed on drop");
}

#[tokio::test]
async fn export_failure_leaves_no_temp_dir() {
    let downloader = FakeDownloader::new(Ok(info()));
    let exporter = FakeExporter::failing(MediaError::Timeout);
    let _ = export_handler(&downloader, &exporter)
        .handle(export_cmd(VALID_URL, OutputFormat::Audio, 1000, 5000))
        .await;
    let leaked = exporter.leaked_dir.lock().unwrap().clone().expect("exporter ran");
    assert!(!leaked.exists());
}

#[tokio::test]
async fn export_success_then_drop_removes_temp_dir() {
    let downloader = FakeDownloader::new(Ok(info()));
    let exporter = FakeExporter::ok();
    let clip = export_handler(&downloader, &exporter)
        .handle(export_cmd(VALID_URL, OutputFormat::Audio, 1000, 5000))
        .await
        .expect("clip");
    let dir = exporter.created_dir.lock().unwrap().clone().expect("dir");
    assert!(dir.exists());
    drop(clip);
    assert!(!dir.exists());
}
