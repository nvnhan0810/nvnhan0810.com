use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;

use crate::domain::{MediaError, MediaInfo, MediaUrl, OutputFormat, TrimRange};

pub type PortFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, MediaError>> + Send + 'a>>;

pub trait MediaDownloader: Send + Sync {
    fn fetch_info<'a>(&'a self, url: &'a MediaUrl) -> PortFuture<'a, MediaInfo>;
}

pub trait ClipExporter: Send + Sync {
    fn export<'a>(
        &'a self,
        url: &'a MediaUrl,
        format: OutputFormat,
        range: TrimRange,
    ) -> PortFuture<'a, ExportedClip>;
}

/// Removes the directory it owns when dropped (best effort).
#[derive(Debug)]
pub struct ClipGuard {
    dir: PathBuf,
}

impl ClipGuard {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }
}

impl Drop for ClipGuard {
    fn drop(&mut self) {
        // Best effort: nothing sensible to do on failure inside Drop.
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[derive(Debug)]
pub struct ExportedClip {
    pub path: PathBuf,
    pub file_name: String,
    pub content_type: &'static str,
    _guard: ClipGuard,
}

impl ExportedClip {
    /// `cleanup_dir` is deleted recursively when the clip is dropped.
    pub fn new(
        path: PathBuf,
        file_name: String,
        content_type: &'static str,
        cleanup_dir: PathBuf,
    ) -> Self {
        Self {
            path,
            file_name,
            content_type,
            _guard: ClipGuard::new(cleanup_dir),
        }
    }
}

#[derive(Debug, Clone)]
pub struct GetMediaInfo {
    pub url: String,
}

pub struct GetMediaInfoHandler {
    downloader: Arc<dyn MediaDownloader>,
}

impl GetMediaInfoHandler {
    pub fn new(downloader: Arc<dyn MediaDownloader>) -> Self {
        Self { downloader }
    }

    pub async fn handle(&self, query: GetMediaInfo) -> Result<MediaInfo, MediaError> {
        let url = MediaUrl::parse(&query.url)?;
        self.downloader.fetch_info(&url).await
    }
}

#[derive(Debug, Clone)]
pub struct ExportClip {
    pub url: String,
    pub format: OutputFormat,
    pub start_ms: u64,
    pub end_ms: u64,
}

pub struct ExportClipHandler {
    downloader: Arc<dyn MediaDownloader>,
    exporter: Arc<dyn ClipExporter>,
}

impl ExportClipHandler {
    pub fn new(downloader: Arc<dyn MediaDownloader>, exporter: Arc<dyn ClipExporter>) -> Self {
        Self {
            downloader,
            exporter,
        }
    }

    pub async fn handle(&self, cmd: ExportClip) -> Result<ExportedClip, MediaError> {
        let url = MediaUrl::parse(&cmd.url)?;
        let range = TrimRange::new(cmd.start_ms, cmd.end_ms)?;
        let info = self.downloader.fetch_info(&url).await?;
        if range.end_ms() > info.duration_ms {
            return Err(MediaError::InvalidRange);
        }
        self.exporter.export(&url, cmd.format, range).await
    }
}
