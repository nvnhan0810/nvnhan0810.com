use super::{
    media::{bad, missing},
    routes::ForeignState,
};
use crate::{
    domain::{
        dictionary::Entry,
        topics::{LEVELS, TOPICS},
    },
    infrastructure::vocabulary::{self, Classification, Kind},
};
use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
};
use serde::Deserialize;
use serde_json::{Value, json};
pub type ApiError = (StatusCode, Json<Value>);
pub fn internal(_: sqlx::Error) -> ApiError {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({"error":"server_error"})),
    )
}
pub async fn user(state: &ForeignState, headers: &HeaderMap) -> Result<uuid::Uuid, ApiError> {
    let token = headers
        .get("authorization")
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "))
        .ok_or((
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"invalid_token"})),
        ))?;
    let profile = identity::application::handlers::profile_handler::get(&state.identity, token)
        .await
        .map_err(|e| {
            (
                StatusCode::from_u16(e.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
                Json(json!({"error":e.code})),
            )
        })?;
    Ok(profile.id)
}
pub async fn save(
    State(state): State<ForeignState>,
    headers: HeaderMap,
    Json(mut entry): Json<Entry>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let owner = user(&state, &headers).await?;
    crate::application::vocabulary::validate(&mut entry)
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({"error":e}))))?;
    let id = vocabulary::save(&state.pool, owner, &entry)
        .await
        .map_err(internal)?;
    Ok((
        StatusCode::CREATED,
        Json(json!({"id":id,"word":entry.word})),
    ))
}
#[derive(Deserialize)]
pub struct ListQuery {
    #[serde(default)]
    pub q: String,
    pub before: Option<i64>,
}
pub async fn list(
    State(state): State<ForeignState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<Value>, ApiError> {
    let owner = user(&state, &headers).await?;
    if query.q.len() > 100 {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"invalid_query"})),
        ));
    }
    let mut rows = vocabulary::list(
        &state.pool,
        owner,
        &query.q,
        query.before.unwrap_or(i64::MAX),
    )
    .await
    .map_err(internal)?;
    let next = if rows.len() > 30 {
        rows.truncate(30);
        rows.last().map(|r| r.id)
    } else {
        None
    };
    Ok(Json(json!({"items":rows,"next_cursor":next})))
}
#[derive(Deserialize)]
pub struct UnclassifiedQuery {
    pub limit: Option<i64>,
}
pub async fn unclassified(
    State(state): State<ForeignState>,
    headers: HeaderMap,
    Query(query): Query<UnclassifiedQuery>,
) -> Result<Json<Value>, ApiError> {
    let owner = user(&state, &headers).await?;
    let limit = query.limit.unwrap_or(50).clamp(1, 100);
    let items = vocabulary::unclassified(&state.pool, owner, limit)
        .await
        .map_err(internal)?;
    let total = items.first().map_or(0, |item| item.total);
    Ok(Json(json!({"items":items,"total":total})))
}
fn classifications(body: &Value) -> Result<Vec<Classification>, ApiError> {
    let rows = body["items"]
        .as_array()
        .filter(|rows| (1..=100).contains(&rows.len()))
        .ok_or_else(|| bad("invalid_items"))?;
    let label = |value: &Value, allowed: &[&str], error: &str| {
        value
            .as_str()
            .filter(|label| allowed.contains(label))
            .map(str::to_owned)
            .ok_or_else(|| bad(error))
    };
    rows.iter()
        .map(|row| {
            let kind = match row["kind"].as_str() {
                Some("word") => Kind::Word,
                Some("phrase") => Kind::Phrase,
                _ => return Err(bad("invalid_items")),
            };
            Ok(Classification {
                kind,
                id: row["id"].as_i64().ok_or_else(|| bad("invalid_items"))?,
                topic: label(&row["topic"], &TOPICS, "invalid_topic")?,
                level: label(&row["level"], &LEVELS, "invalid_level")?,
            })
        })
        .collect()
}
pub async fn classify(
    State(state): State<ForeignState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let owner = user(&state, &headers).await?;
    let items = classifications(&body)?;
    if !vocabulary::classify(&state.pool, owner, &items)
        .await
        .map_err(internal)?
    {
        return Err(missing());
    }
    Ok(Json(json!({"updated":items.len()})))
}
