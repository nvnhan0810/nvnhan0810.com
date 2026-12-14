use crate::{
    application::{
        BlogService, CreatePost, DeletePost, Error, GetAdminPost, GetPublishedPost, GetSharedPost,
        ListAdminPosts, ListPublishedPosts, RevokeShare, SharePost, UpdatePost,
    },
    domain::{PostInput, SystemClock},
    infrastructure::PgPostRepository,
};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Clone)]
pub struct BlogState {
    pub identity: identity::IdentityState,
    pub service: BlogService,
}

type HttpError = (StatusCode, Json<Value>);
type HttpResult<T> = std::result::Result<T, HttpError>;

fn error_body(status: StatusCode, code: &str) -> HttpError {
    (status, Json(json!({ "error": code })))
}

fn response(e: Error) -> HttpError {
    match e {
        Error::Validation(errors) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({"error":"validation_error","errors":errors})),
        ),
        Error::NotFound => error_body(StatusCode::NOT_FOUND, "not_found"),
        Error::PostNotPrivate => error_body(StatusCode::CONFLICT, "post_not_private"),
        Error::ShareExpired => error_body(StatusCode::GONE, "share_expired"),
        Error::Repository(error) => {
            tracing::error!(%error, "Blog repository operation failed");
            error_body(StatusCode::INTERNAL_SERVER_ERROR, "server_error")
        }
    }
}

fn to_json<T: serde::Serialize>(value: &T) -> HttpResult<Json<Value>> {
    serde_json::to_value(value).map(Json).map_err(|error| {
        tracing::error!(%error, "Blog response serialization failed");
        error_body(StatusCode::INTERNAL_SERVER_ERROR, "server_error")
    })
}

/// Authenticates the bearer token and requires the system root account.
async fn owner(state: &BlogState, headers: &HeaderMap) -> HttpResult<Uuid> {
    let token = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .ok_or_else(|| error_body(StatusCode::UNAUTHORIZED, "invalid_token"))?;
    let profile = identity::application::handlers::profile_handler::get(&state.identity, token)
        .await
        .map_err(|e| {
            (
                StatusCode::from_u16(e.status).unwrap_or(StatusCode::UNAUTHORIZED),
                Json(json!({"error":e.code})),
            )
        })?;
    if !identity::domain::policies::system_root::is_system_root(&profile.email) {
        return Err(error_body(StatusCode::FORBIDDEN, "forbidden"));
    }
    Ok(profile.id)
}

fn parse_id(raw: &str) -> HttpResult<Uuid> {
    Uuid::parse_str(raw).map_err(|_| error_body(StatusCode::NOT_FOUND, "not_found"))
}

#[derive(Deserialize)]
struct PostBody {
    #[serde(default)]
    title: String,
    #[serde(default)]
    short_description: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    visibility: String,
    #[serde(default)]
    status: Option<String>,
}

impl From<PostBody> for PostInput {
    fn from(b: PostBody) -> Self {
        Self {
            title: b.title,
            short_description: b.short_description,
            body: b.body,
            tags: b.tags,
            visibility: b.visibility,
            status: b.status,
        }
    }
}

async fn list_admin(State(state): State<BlogState>, headers: HeaderMap) -> HttpResult<Json<Value>> {
    let owner = owner(&state, &headers).await?;
    let items = state
        .service
        .list_admin_posts(ListAdminPosts { owner })
        .await
        .map_err(response)?;
    to_json(&json!({ "items": items }))
}

async fn create(
    State(state): State<BlogState>,
    headers: HeaderMap,
    Json(body): Json<PostBody>,
) -> HttpResult<(StatusCode, Json<Value>)> {
    let owner = owner(&state, &headers).await?;
    let created = state
        .service
        .create_post(CreatePost {
            owner,
            input: body.into(),
        })
        .await
        .map_err(response)?;
    Ok((StatusCode::CREATED, to_json(&created)?))
}

async fn get_admin(
    State(state): State<BlogState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> HttpResult<Json<Value>> {
    let owner = owner(&state, &headers).await?;
    let id = parse_id(&id)?;
    let found = state
        .service
        .get_admin_post(GetAdminPost { owner, id })
        .await
        .map_err(response)?;
    to_json(&found)
}

async fn update(
    State(state): State<BlogState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<PostBody>,
) -> HttpResult<Json<Value>> {
    let owner = owner(&state, &headers).await?;
    let id = parse_id(&id)?;
    let updated = state
        .service
        .update_post(UpdatePost {
            owner,
            id,
            input: body.into(),
        })
        .await
        .map_err(response)?;
    to_json(&updated)
}

async fn delete(
    State(state): State<BlogState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> HttpResult<StatusCode> {
    let owner = owner(&state, &headers).await?;
    let id = parse_id(&id)?;
    state
        .service
        .delete_post(DeletePost { owner, id })
        .await
        .map_err(response)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, Default)]
struct ShareBody {
    #[serde(default)]
    ttl_minutes: Option<i64>,
}

async fn share(
    State(state): State<BlogState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: axum::body::Bytes,
) -> HttpResult<Json<Value>> {
    let owner = owner(&state, &headers).await?;
    let id = parse_id(&id)?;
    let ttl_minutes = if body.iter().all(u8::is_ascii_whitespace) {
        ShareBody::default().ttl_minutes
    } else {
        match serde_json::from_slice::<ShareBody>(&body) {
            Ok(parsed) => parsed.ttl_minutes,
            Err(_) => {
                return Err((
                    StatusCode::UNPROCESSABLE_ENTITY,
                    Json(
                        json!({"error":"validation_error","errors":{"ttl_minutes":crate::domain::MSG_INVALID}}),
                    ),
                ));
            }
        }
    };
    let link = state
        .service
        .share_post(SharePost {
            owner,
            id,
            ttl_minutes,
        })
        .await
        .map_err(response)?;
    to_json(&link)
}

async fn revoke(
    State(state): State<BlogState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> HttpResult<StatusCode> {
    let owner = owner(&state, &headers).await?;
    let id = parse_id(&id)?;
    state
        .service
        .revoke_share(RevokeShare { owner, id })
        .await
        .map_err(response)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct TagQuery {
    tag: Option<String>,
}

async fn list_public(
    State(state): State<BlogState>,
    Query(q): Query<TagQuery>,
) -> HttpResult<Json<Value>> {
    let items = state
        .service
        .list_published_posts(ListPublishedPosts { tag: q.tag })
        .await
        .map_err(response)?;
    to_json(&json!({ "items": items }))
}

async fn get_public(
    State(state): State<BlogState>,
    Path(id): Path<String>,
) -> HttpResult<Json<Value>> {
    let id = parse_id(&id)?;
    let found = state
        .service
        .get_published_post(GetPublishedPost { id })
        .await
        .map_err(response)?;
    to_json(&found)
}

async fn get_shared(
    State(state): State<BlogState>,
    Path(token): Path<String>,
) -> HttpResult<Json<Value>> {
    let found = state
        .service
        .get_shared_post(GetSharedPost { token })
        .await
        .map_err(response)?;
    to_json(&found)
}

/// Builds the router around an already-assembled service (used by tests with fakes).
pub fn router(identity: identity::IdentityState, service: BlogService) -> Router {
    Router::new()
        .route("/v1/admin/posts", get(list_admin).post(create))
        .route(
            "/v1/admin/posts/{id}",
            get(get_admin).put(update).delete(delete),
        )
        .route("/v1/admin/posts/{id}/share", post(share).delete(revoke))
        .route("/v1/posts", get(list_public))
        .route("/v1/posts/{id}", get(get_public))
        .route("/v1/shared/{token}", get(get_shared))
        .with_state(BlogState { identity, service })
}

pub fn routes(identity: identity::IdentityState, pool: sqlx::PgPool) -> Router {
    let service = BlogService::new(Arc::new(PgPostRepository::new(pool)), Arc::new(SystemClock));
    router(identity, service)
}
