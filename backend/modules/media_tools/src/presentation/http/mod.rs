use std::sync::Arc;
use std::time::Duration;

use axum::{
    body::{Body, Bytes},
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use futures_util::StreamExt;
use serde_json::{json, Value};
use tokio::sync::Semaphore;
use tokio_util::io::ReaderStream;

use crate::application::{
    ClipExporter, ExportClip, ExportClipHandler, GetMediaInfo, GetMediaInfoHandler, MediaDownloader,
};
use crate::domain::{MediaError, OutputFormat};
use crate::infrastructure::config::MediaToolsConfig;
use crate::infrastructure::ffmpeg_exporter::FfmpegClipExporter;
use crate::infrastructure::ytdlp::YtDlpDownloader;

const SLOT_WAIT: Duration = Duration::from_secs(1);

#[derive(Clone)]
pub struct MediaToolsState {
    info: Arc<GetMediaInfoHandler>,
    export: Arc<ExportClipHandler>,
    slots: Arc<Semaphore>,
}

impl MediaToolsState {
    pub fn new(config: &MediaToolsConfig) -> Self {
        let downloader: Arc<dyn MediaDownloader> = Arc::new(YtDlpDownloader::new(config));
        let exporter: Arc<dyn ClipExporter> = Arc::new(FfmpegClipExporter::new(config));
        Self::with_ports(downloader, exporter, config.max_concurrent)
    }

    pub fn with_ports(
        downloader: Arc<dyn MediaDownloader>,
        exporter: Arc<dyn ClipExporter>,
        max_concurrent: usize,
    ) -> Self {
        Self {
            info: Arc::new(GetMediaInfoHandler::new(downloader.clone())),
            export: Arc::new(ExportClipHandler::new(downloader, exporter)),
            slots: Arc::new(Semaphore::new(max_concurrent)),
        }
    }
}

pub fn routes(state: MediaToolsState) -> Router {
    Router::new()
        .route("/info", post(info))
        .route("/export", post(export))
        .with_state(state)
}

struct ApiError(MediaError);

impl From<MediaError> for ApiError {
    fn from(err: MediaError) -> Self {
        Self(err)
    }
}

fn status_for(err: &MediaError) -> StatusCode {
    match err {
        MediaError::InvalidUrl
        | MediaError::UnsupportedHost
        | MediaError::InvalidRange
        | MediaError::RangeTooLong => StatusCode::BAD_REQUEST,
        MediaError::MediaUnavailable => StatusCode::BAD_GATEWAY,
        MediaError::ToolMissing => StatusCode::SERVICE_UNAVAILABLE,
        MediaError::Timeout => StatusCode::GATEWAY_TIMEOUT,
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        // Busy slots reuse `Timeout` code but with 503 (see `export`).
        (status_for(&self.0), Json(json!({ "error": self.0.code() }))).into_response()
    }
}

fn parse_body(body: &Bytes) -> Result<Value, MediaError> {
    serde_json::from_slice(body).map_err(|_| MediaError::InvalidUrl)
}

fn url_field(body: &Value) -> Result<String, MediaError> {
    body.get("url")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or(MediaError::InvalidUrl)
}

fn ms_field(body: &Value, name: &str) -> Result<u64, MediaError> {
    body.get(name)
        .and_then(Value::as_u64)
        .ok_or(MediaError::InvalidRange)
}

fn format_field(body: &Value) -> Result<OutputFormat, MediaError> {
    match body.get("format").and_then(Value::as_str) {
        Some("video") => Ok(OutputFormat::Video),
        Some("audio") => Ok(OutputFormat::Audio),
        _ => Err(MediaError::InvalidUrl),
    }
}

async fn info(
    axum::extract::State(state): axum::extract::State<MediaToolsState>,
    body: Bytes,
) -> Result<Json<crate::domain::MediaInfo>, ApiError> {
    let url = url_field(&parse_body(&body)?)?;
    Ok(Json(state.info.handle(GetMediaInfo { url }).await?))
}

async fn export(
    axum::extract::State(state): axum::extract::State<MediaToolsState>,
    body: Bytes,
) -> Result<Response, ApiError> {
    let body = parse_body(&body)?;
    let command = ExportClip {
        url: url_field(&body)?,
        format: format_field(&body)?,
        start_ms: ms_field(&body, "start_ms")?,
        end_ms: ms_field(&body, "end_ms")?,
    };

    let permit = match tokio::time::timeout(SLOT_WAIT, state.slots.clone().acquire_owned()).await {
        Ok(Ok(permit)) => permit,
        _ => {
            return Ok((
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "error": MediaError::Timeout.code() })),
            )
                .into_response());
        }
    };

    let clip = state.export.handle(command).await?;
    let file = tokio::fs::File::open(&clip.path).await.map_err(|err| {
        tracing::error!(error = %err, "cannot open exported clip");
        MediaError::MediaUnavailable
    })?;
    let length = file.metadata().await.ok().map(|m| m.len());
    let content_type = clip.content_type;
    let disposition = format!("attachment; filename=\"{}\"", clip.file_name);

    // The closure owns the clip and the permit: both are dropped (directory
    // removed, slot released) when the stream ends or the client disconnects.
    let stream = ReaderStream::new(file).map(move |chunk| {
        let _keep = (&clip, &permit);
        chunk
    });

    let mut response = Response::new(Body::from_stream(stream));
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    if let Ok(value) = HeaderValue::from_str(&disposition) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    if let Some(length) = length {
        headers.insert(header::CONTENT_LENGTH, HeaderValue::from(length));
    }
    Ok(response)
}
