use serde::{Deserialize, Serialize};
use url::Url;

pub const MAX_CLIP_MS: u64 = 600_000;

const YOUTUBE_HOSTS: [&str; 5] = [
    "youtube.com",
    "www.youtube.com",
    "m.youtube.com",
    "music.youtube.com",
    "youtu.be",
];
const FACEBOOK_HOSTS: [&str; 5] = [
    "facebook.com",
    "www.facebook.com",
    "m.facebook.com",
    "web.facebook.com",
    "fb.watch",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Youtube,
    Facebook,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MediaError {
    #[error("invalid url")]
    InvalidUrl,
    #[error("unsupported host")]
    UnsupportedHost,
    #[error("invalid range")]
    InvalidRange,
    #[error("range too long")]
    RangeTooLong,
    #[error("media unavailable")]
    MediaUnavailable,
    #[error("required tool missing")]
    ToolMissing,
    #[error("operation timed out")]
    Timeout,
}

impl MediaError {
    pub fn code(&self) -> &'static str {
        match self {
            MediaError::InvalidUrl => "invalid_url",
            MediaError::UnsupportedHost => "unsupported_host",
            MediaError::InvalidRange => "invalid_range",
            MediaError::RangeTooLong => "range_too_long",
            MediaError::MediaUnavailable => "media_unavailable",
            MediaError::ToolMissing => "tool_missing",
            MediaError::Timeout => "timeout",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaUrl {
    value: String,
    platform: Platform,
}

impl MediaUrl {
    pub fn parse(input: &str) -> Result<MediaUrl, MediaError> {
        let trimmed = input.trim();
        if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return Err(MediaError::InvalidUrl);
        }
        let url = Url::parse(trimmed).map_err(|_| MediaError::InvalidUrl)?;
        if url.scheme() != "http" && url.scheme() != "https" {
            return Err(MediaError::InvalidUrl);
        }
        if !url.username().is_empty() || url.password().is_some() || url.port().is_some() {
            return Err(MediaError::UnsupportedHost);
        }
        let host = url
            .host_str()
            .ok_or(MediaError::InvalidUrl)?
            .to_ascii_lowercase();
        let platform = if YOUTUBE_HOSTS.contains(&host.as_str()) {
            Platform::Youtube
        } else if FACEBOOK_HOSTS.contains(&host.as_str()) {
            Platform::Facebook
        } else {
            return Err(MediaError::UnsupportedHost);
        };
        Ok(MediaUrl {
            value: url.to_string(),
            platform,
        })
    }

    pub fn as_str(&self) -> &str {
        &self.value
    }

    pub fn platform(&self) -> Platform {
        self.platform
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    Video,
    Audio,
}

impl OutputFormat {
    pub fn extension(&self) -> &'static str {
        match self {
            OutputFormat::Video => "mp4",
            OutputFormat::Audio => "mp3",
        }
    }

    pub fn content_type(&self) -> &'static str {
        match self {
            OutputFormat::Video => "video/mp4",
            OutputFormat::Audio => "audio/mpeg",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrimRange {
    start_ms: u64,
    end_ms: u64,
}

impl TrimRange {
    pub fn new(start_ms: u64, end_ms: u64) -> Result<TrimRange, MediaError> {
        if end_ms <= start_ms {
            return Err(MediaError::InvalidRange);
        }
        if end_ms - start_ms > MAX_CLIP_MS {
            return Err(MediaError::RangeTooLong);
        }
        Ok(TrimRange { start_ms, end_ms })
    }

    pub fn start_ms(&self) -> u64 {
        self.start_ms
    }

    pub fn end_ms(&self) -> u64 {
        self.end_ms
    }

    pub fn duration_ms(&self) -> u64 {
        self.end_ms - self.start_ms
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MediaInfo {
    pub title: String,
    pub duration_ms: u64,
    pub thumbnail_url: Option<String>,
    pub video_id: Option<String>,
    pub platform: Platform,
}
