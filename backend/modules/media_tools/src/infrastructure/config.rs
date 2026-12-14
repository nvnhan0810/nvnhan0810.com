use std::time::Duration;

use app_config::ConfigSource;

const ENV_YTDLP_BIN: &str = "MEDIA_TOOLS_YTDLP_BIN";
const ENV_FFMPEG_BIN: &str = "MEDIA_TOOLS_FFMPEG_BIN";
const ENV_TIMEOUT_SECS: &str = "MEDIA_TOOLS_TIMEOUT_SECS";
const ENV_MAX_CONCURRENT: &str = "MEDIA_TOOLS_MAX_CONCURRENT";

const DEFAULT_YTDLP_BIN: &str = "yt-dlp";
const DEFAULT_FFMPEG_BIN: &str = "ffmpeg";
const DEFAULT_TIMEOUT_SECS: u64 = 120;
const DEFAULT_MAX_CONCURRENT: usize = 2;

#[derive(Debug, Clone)]
pub struct MediaToolsConfig {
    pub ytdlp_bin: String,
    pub ffmpeg_bin: String,
    pub timeout: Duration,
    pub max_concurrent: usize,
}

impl Default for MediaToolsConfig {
    fn default() -> Self {
        Self {
            ytdlp_bin: DEFAULT_YTDLP_BIN.to_owned(),
            ffmpeg_bin: DEFAULT_FFMPEG_BIN.to_owned(),
            timeout: Duration::from_secs(DEFAULT_TIMEOUT_SECS),
            max_concurrent: DEFAULT_MAX_CONCURRENT,
        }
    }
}

impl MediaToolsConfig {
    pub fn from_source(source: &ConfigSource) -> Result<Self, String> {
        let text = |name: &str, default: &str| {
            source
                .optional(name)
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .unwrap_or(default)
                .to_owned()
        };
        let number = |name: &str, default: u64| -> Result<u64, String> {
            match source
                .optional(name)
                .map(str::trim)
                .filter(|v| !v.is_empty())
            {
                None => Ok(default),
                Some(raw) => raw
                    .parse::<u64>()
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or_else(|| format!("Invalid configuration: {name}")),
            }
        };
        Ok(Self {
            ytdlp_bin: text(ENV_YTDLP_BIN, DEFAULT_YTDLP_BIN),
            ffmpeg_bin: text(ENV_FFMPEG_BIN, DEFAULT_FFMPEG_BIN),
            timeout: Duration::from_secs(number(ENV_TIMEOUT_SECS, DEFAULT_TIMEOUT_SECS)?),
            max_concurrent: usize::try_from(number(
                ENV_MAX_CONCURRENT,
                DEFAULT_MAX_CONCURRENT as u64,
            )?)
            .map_err(|_| format!("Invalid configuration: {ENV_MAX_CONCURRENT}"))?,
        })
    }
}
