use std::time::Duration;

use serde::Deserialize;
use tokio::process::Command;

use crate::application::{MediaDownloader, PortFuture};
use crate::domain::{MediaError, MediaInfo, MediaUrl, Platform};

use super::config::MediaToolsConfig;
use super::process;

const MILLIS_PER_SECOND: f64 = 1000.0;

pub struct YtDlpDownloader {
    bin: String,
    timeout: Duration,
}

#[derive(Debug, Deserialize)]
struct RawInfo {
    id: Option<String>,
    title: Option<String>,
    duration: Option<f64>,
    thumbnail: Option<String>,
}

impl YtDlpDownloader {
    pub fn new(config: &MediaToolsConfig) -> Self {
        Self {
            bin: config.ytdlp_bin.clone(),
            timeout: config.timeout,
        }
    }
}

/// Maps yt-dlp's `--dump-single-json` output to `MediaInfo`.
pub fn parse_info(json: &[u8], platform: Platform) -> Result<MediaInfo, MediaError> {
    let raw: RawInfo = serde_json::from_slice(json).map_err(|_| MediaError::MediaUnavailable)?;
    let duration = raw
        .duration
        .filter(|d| d.is_finite() && *d > 0.0)
        .ok_or(MediaError::MediaUnavailable)?;
    Ok(MediaInfo {
        title: raw.title.unwrap_or_default(),
        // Rounded and non-negative: the cast cannot truncate meaningfully.
        duration_ms: (duration * MILLIS_PER_SECOND).round() as u64,
        thumbnail_url: raw.thumbnail.filter(|t| !t.is_empty()),
        video_id: match platform {
            Platform::Youtube => raw.id.filter(|id| !id.is_empty()),
            Platform::Facebook => None,
        },
        platform,
    })
}

impl MediaDownloader for YtDlpDownloader {
    fn fetch_info<'a>(&'a self, url: &'a MediaUrl) -> PortFuture<'a, MediaInfo> {
        Box::pin(async move {
            let mut command = Command::new(&self.bin);
            command
                .args(["--dump-single-json", "--no-playlist", "--no-warnings", "--"])
                .arg(url.as_str());
            let stdout = process::run(command, self.timeout, &self.bin).await?;
            parse_info(&stdout, url.platform())
        })
    }
}
