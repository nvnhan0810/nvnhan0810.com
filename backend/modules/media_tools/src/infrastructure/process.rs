use std::io::ErrorKind;
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

use crate::domain::MediaError;

/// Runs `command` without a shell, capturing stdout. The child is killed when
/// the timeout elapses (the future is dropped and `kill_on_drop` fires).
pub(crate) async fn run(
    mut command: Command,
    timeout: Duration,
    bin: &str,
) -> Result<Vec<u8>, MediaError> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let child = command.spawn().map_err(|err| match err.kind() {
        ErrorKind::NotFound | ErrorKind::PermissionDenied => MediaError::ToolMissing,
        _ => {
            tracing::error!(bin, error = %err, "failed to spawn media tool");
            MediaError::MediaUnavailable
        }
    })?;
    let output = tokio::time::timeout(timeout, child.wait_with_output())
        .await
        .map_err(|_| MediaError::Timeout)?
        .map_err(|err| {
            tracing::error!(bin, error = %err, "media tool failed while running");
            MediaError::MediaUnavailable
        })?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(MediaError::MediaUnavailable)
    }
}
