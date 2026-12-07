//! Runs the `claude` CLI in print mode to generate exam JSON.
use crate::application::exam_generation::{ExamModel, ModelError};
use serde_json::Value;
use std::{process::Stdio, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
};

const LIMIT_MARKERS: [&str; 8] = [
    "rate limit",
    "usage limit",
    "limit reached",
    "429",
    "quota",
    "credit balance",
    "overloaded",
    "out of tokens",
];
const MESSAGE_MAX_CHARS: usize = 300;

pub struct ClaudeCli {
    pub bin: String,
    pub model: Option<String>,
    pub timeout: Duration,
}

impl ClaudeCli {
    pub fn new(bin: String, model: Option<String>, timeout: Duration) -> Self {
        Self {
            bin,
            model,
            timeout,
        }
    }
}

fn short(text: &str) -> String {
    text.trim().chars().take(MESSAGE_MAX_CHARS).collect()
}

/// Interprets the CLI result. `success` is the process exit status.
pub fn parse_output(success: bool, stdout: &str, stderr: &str) -> Result<String, ModelError> {
    let envelope: Option<Value> = serde_json::from_str(stdout.trim()).ok();
    let is_error = envelope
        .as_ref()
        .and_then(|v| v["is_error"].as_bool())
        .unwrap_or(false);
    let result = envelope.as_ref().and_then(|v| v["result"].as_str());
    if !success || is_error {
        let haystack = format!("{stdout}\n{stderr}").to_lowercase();
        let detail = result
            .filter(|r| !r.trim().is_empty())
            .map(short)
            .unwrap_or_else(|| {
                short(if stderr.trim().is_empty() {
                    stdout
                } else {
                    stderr
                })
            });
        return Err(if LIMIT_MARKERS.iter().any(|m| haystack.contains(m)) {
            ModelError::Limit(detail)
        } else {
            ModelError::Failed(detail)
        });
    }
    result
        .map(str::to_owned)
        .ok_or_else(|| ModelError::Failed("Claude CLI output has no result".into()))
}

impl ExamModel for ClaudeCli {
    async fn generate(&self, prompt: &str) -> Result<String, ModelError> {
        let mut cmd = Command::new(&self.bin);
        cmd.args(["-p", "--output-format", "json"]);
        if let Some(model) = &self.model {
            cmd.args(["--model", model]);
        }
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = cmd
            .spawn()
            .map_err(|e| ModelError::Failed(format!("Cannot start Claude CLI: {e}")))?;
        let mut stdin = child.stdin.take();
        let mut stdout = child.stdout.take();
        let mut stderr = child.stderr.take();
        let input = prompt.to_owned();
        let writer = tokio::spawn(async move {
            if let Some(stdin) = stdin.as_mut() {
                let _ = stdin.write_all(input.as_bytes()).await;
                let _ = stdin.shutdown().await;
            }
        });
        let out_task = tokio::spawn(async move {
            let mut buf = String::new();
            if let Some(s) = stdout.as_mut() {
                let _ = s.read_to_string(&mut buf).await;
            }
            buf
        });
        let err_task = tokio::spawn(async move {
            let mut buf = String::new();
            if let Some(s) = stderr.as_mut() {
                let _ = s.read_to_string(&mut buf).await;
            }
            buf
        });
        let status = match tokio::time::timeout(self.timeout, child.wait()).await {
            Ok(Ok(status)) => status,
            Ok(Err(e)) => return Err(ModelError::Failed(format!("Claude CLI wait failed: {e}"))),
            Err(_) => {
                let _ = child.kill().await;
                writer.abort();
                out_task.abort();
                err_task.abort();
                return Err(ModelError::Timeout);
            }
        };
        let _ = writer.await;
        let out = out_task.await.unwrap_or_default();
        let err = err_task.await.unwrap_or_default();
        parse_output(status.success(), &out, &err)
    }
}
