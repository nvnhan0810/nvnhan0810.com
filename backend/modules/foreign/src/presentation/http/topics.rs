use super::{
    routes::ForeignState,
    vocabulary::{ApiError, user},
};
use crate::application::topic_learning::{self, Error};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use serde::Deserialize;
use serde_json::{Value, json};

fn api_error(error: Error) -> ApiError {
    let (status, code) = match error {
        Error::TopicNotFound => (StatusCode::NOT_FOUND, "topic_not_found"),
        Error::StepNotFound => (StatusCode::NOT_FOUND, "step_not_found"),
        Error::StepLocked => (StatusCode::FORBIDDEN, "step_locked"),
        Error::AttemptNotFound => (StatusCode::NOT_FOUND, "attempt_not_found"),
        Error::AttemptCompleted => (StatusCode::CONFLICT, "attempt_completed"),
        Error::AlreadyAnswered => (StatusCode::CONFLICT, "already_answered"),
        Error::InvalidAnswer => (StatusCode::BAD_REQUEST, "invalid_answer"),
        Error::NotEnoughWords => (StatusCode::CONFLICT, "not_enough_words"),
        Error::Database(error) => {
            tracing::error!(%error, "topic learning query failed");
            (StatusCode::INTERNAL_SERVER_ERROR, "server_error")
        }
        Error::CorruptState(error) => {
            tracing::error!(%error, "topic attempt state is invalid");
            (StatusCode::INTERNAL_SERVER_ERROR, "server_error")
        }
    };
    (status, Json(json!({"error": code})))
}
/// A step id that is not a number names no step.
fn step_id(value: &str) -> Result<i64, ApiError> {
    value.parse().map_err(|_| api_error(Error::StepNotFound))
}

pub async fn overview(
    State(state): State<ForeignState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let owner = user(&state, &headers).await?;
    topic_learning::overview(&state.pool, owner)
        .await
        .map(Json)
        .map_err(api_error)
}
pub async fn topic(
    State(state): State<ForeignState>,
    headers: HeaderMap,
    Path(topic): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let owner = user(&state, &headers).await?;
    topic_learning::topic(&state.pool, owner, &topic)
        .await
        .map(Json)
        .map_err(api_error)
}
pub async fn step(
    State(state): State<ForeignState>,
    headers: HeaderMap,
    Path((topic, step)): Path<(String, String)>,
) -> Result<Json<Value>, ApiError> {
    let owner = user(&state, &headers).await?;
    topic_learning::step(&state.pool, owner, &topic, step_id(&step)?)
        .await
        .map(Json)
        .map_err(api_error)
}
pub async fn start(
    State(state): State<ForeignState>,
    headers: HeaderMap,
    Path((topic, step)): Path<(String, String)>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let owner = user(&state, &headers).await?;
    topic_learning::start(&state.pool, owner, &topic, step_id(&step)?)
        .await
        .map(|body| (StatusCode::CREATED, Json(body)))
        .map_err(api_error)
}
#[derive(Deserialize)]
pub struct Answer {
    question: i64,
    option: i64,
}
pub async fn answer(
    State(state): State<ForeignState>,
    headers: HeaderMap,
    Path(attempt): Path<String>,
    Json(body): Json<Answer>,
) -> Result<Json<Value>, ApiError> {
    let owner = user(&state, &headers).await?;
    let attempt = attempt
        .parse()
        .map_err(|_| api_error(Error::AttemptNotFound))?;
    topic_learning::answer(&state.pool, owner, attempt, body.question, body.option)
        .await
        .map(Json)
        .map_err(api_error)
}
