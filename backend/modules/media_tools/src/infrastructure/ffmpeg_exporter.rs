use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::process::Command;

use crate::application::{ClipExporter, ExportedClip, PortFuture};
use crate::domain::{MediaError, MediaUrl, OutputFormat, TrimRange};

use super::config::MediaToolsConfig;
use super::process;

const MAX_FILE_NAME_CHARS: usize = 80;
const FALLBACK_FILE_NAME: &str = "clip";
const MAX_DOWNLOAD_SIZE: &str = "500M";
const SOURCE_STEM: &str = "source";
const TITLE_FILE: &str = "title.txt";
const WORK_DIR_PREFIX: &str = "media_tools_";
const MILLIS_PER_SECOND: f64 = 1000.0;

pub struct FfmpegClipExporter {
    ytdlp_bin: String,
    ffmpeg_bin: String,
    timeout: Duration,
}

/// Deletes the work directory unless disarmed (i.e. handed to `ExportedClip`).
struct WorkDir {
    path: PathBuf,
    armed: bool,
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        if self.armed {
            // Best effort cleanup on any error/timeout/cancel path.
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

/// Keeps ASCII letters/digits/`-`/`_`, max 80 chars, falling back to "clip".
pub fn sanitize_file_name(title: &str) -> String {
    let mapped: String = title
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let mut collapsed = String::with_capacity(mapped.len());
    for c in mapped.chars() {
        if c == '_' && collapsed.ends_with('_') {
            continue;
        }
        collapsed.push(c);
    }
    let trimmed: String = collapsed
        .trim_matches(|c| c == '_' || c == '-')
        .chars()
        .take(MAX_FILE_NAME_CHARS)
        .collect();
    if trimmed.is_empty() {
        FALLBACK_FILE_NAME.to_owned()
    } else {
        trimmed
    }
}

fn seconds(ms: u64) -> String {
    format!("{:.3}", ms as f64 / MILLIS_PER_SECOND)
}

impl FfmpegClipExporter {
    pub fn new(config: &MediaToolsConfig) -> Self {
        Self {
            ytdlp_bin: config.ytdlp_bin.clone(),
            ffmpeg_bin: config.ffmpeg_bin.clone(),
            timeout: config.timeout,
        }
    }

    fn ytdlp_command(
        &self,
        url: &MediaUrl,
        format: OutputFormat,
        range: TrimRange,
        dir: &Path,
    ) -> Command {
        let section = format!("*{}-{}", seconds(range.start_ms()), seconds(range.end_ms()));
        let selector = match format {
            OutputFormat::Audio => "bestaudio/best",
            OutputFormat::Video => "bv*+ba/b",
        };
        let mut command = Command::new(&self.ytdlp_bin);
        command
            .args(["--no-playlist", "--no-warnings", "--no-progress"])
            .args(["--max-filesize", MAX_DOWNLOAD_SIZE])
            .args(["--download-sections", &section, "--force-keyframes-at-cuts"])
            .args(["--ffmpeg-location", &self.ffmpeg_bin])
            .args(["-f", selector])
            .args(["--merge-output-format", "mkv"])
            .arg("--print-to-file")
            .arg("%(title)s")
            .arg(dir.join(TITLE_FILE))
            .arg("-o")
            .arg(dir.join(format!("{SOURCE_STEM}.%(ext)s")))
            .arg("--")
            .arg(url.as_str());
        command
    }

    fn ffmpeg_command(&self, format: OutputFormat, input: &Path, output: &Path) -> Command {
        let mut command = Command::new(&self.ffmpeg_bin);
        command
            .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i"])
            .arg(input);
        match format {
            OutputFormat::Audio => command.args(["-vn", "-c:a", "libmp3lame", "-q:a", "2"]),
            OutputFormat::Video => {
                command.args(["-c:v", "libx264", "-c:a", "aac", "-movflags", "+faststart"])
            }
        };
        command.arg(output);
        command
    }

    async fn run(
        &self,
        url: &MediaUrl,
        format: OutputFormat,
        range: TrimRange,
        dir: &Path,
    ) -> Result<(PathBuf, String), MediaError> {
        process::run(
            self.ytdlp_command(url, format, range, dir),
            self.timeout,
            &self.ytdlp_bin,
        )
        .await?;
        let source = find_source(dir)?;
        let title = std::fs::read_to_string(dir.join(TITLE_FILE)).unwrap_or_default();
        let file_name = format!("{}.{}", sanitize_file_name(&title), format.extension());
        let output = dir.join(format!("output.{}", format.extension()));
        process::run(
            self.ffmpeg_command(format, &source, &output),
            self.timeout,
            &self.ffmpeg_bin,
        )
        .await?;
        if !output.is_file() {
            return Err(MediaError::MediaUnavailable);
        }
        Ok((output, file_name))
    }
}

/// yt-dlp may exit 0 without a file (e.g. over `--max-filesize`): that is a failure.
fn find_source(dir: &Path) -> Result<PathBuf, MediaError> {
    let entries = std::fs::read_dir(dir).map_err(|_| MediaError::MediaUnavailable)?;
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| {
            path.is_file()
                && path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                    n.starts_with(&format!("{SOURCE_STEM}.")) && !n.ends_with(".part")
                })
        })
        .ok_or(MediaError::MediaUnavailable)
}

impl ClipExporter for FfmpegClipExporter {
    fn export<'a>(
        &'a self,
        url: &'a MediaUrl,
        format: OutputFormat,
        range: TrimRange,
    ) -> PortFuture<'a, ExportedClip> {
        Box::pin(async move {
            let path = std::env::temp_dir().join(format!(
                "{WORK_DIR_PREFIX}{}",
                uuid::Uuid::new_v4().simple()
            ));
            tokio::fs::create_dir(&path).await.map_err(|err| {
                tracing::error!(error = %err, "cannot create media work directory");
                MediaError::MediaUnavailable
            })?;
            let mut work = WorkDir { path, armed: true };
            let (output, file_name) = self.run(url, format, range, &work.path).await?;
            work.armed = false;
            Ok(ExportedClip::new(
                output,
                file_name,
                format.content_type(),
                work.path.clone(),
            ))
        })
    }
}
