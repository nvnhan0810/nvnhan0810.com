//! Listening exam reads and actions for a media item.
use super::{
    media::{bad, missing},
    vocabulary::{ApiError, internal},
};
use serde_json::{Value, json};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

const LEVELS: [&str; 3] = ["easy", "medium", "hard"];
const ACTIVE_REQUEST_INDEX: &str = "foreign_exam_requests_active";

/// Detail page payload: media, its exams (newest first) and the latest relevant request.
pub async fn detail(pool: &PgPool, owner: Uuid, id: i64) -> Result<Value, ApiError> {
    let item = super::media::get(pool, owner, id).await?;
    let exams:Vec<Value>=sqlx::query_scalar("SELECT jsonb_build_object('id',id,'level',level,'source',source,'question_count',jsonb_array_length(questions),'created_at',created_at) FROM foreign_media_exams WHERE media_id=$1 AND user_id=$2 ORDER BY created_at DESC,id DESC").bind(id).bind(owner).fetch_all(pool).await.map_err(internal)?;
    let request:Option<Value>=sqlx::query_scalar("SELECT jsonb_build_object('id',r.id,'level',r.level,'status',r.status,'error',r.error,'created_at',r.created_at) FROM foreign_exam_requests r WHERE r.media_id=$1 AND r.user_id=$2 AND r.status IN ('pending','running','failed') AND (r.status<>'failed' OR r.created_at>COALESCE((SELECT max(e.created_at) FROM foreign_media_exams e WHERE e.media_id=r.media_id),'-infinity')) ORDER BY r.created_at DESC,r.id DESC LIMIT 1").bind(id).bind(owner).fetch_optional(pool).await.map_err(internal)?;
    Ok(json!({"item":item,"exams":exams,"exam_request":request}))
}

/// One exam with its questions, scoped to the media and the owner.
pub async fn exam(pool: &PgPool, owner: Uuid, id: i64, exam_id: i64) -> Result<Value, ApiError> {
    let item = super::media::get(pool, owner, id).await?;
    let exam:Value=sqlx::query_scalar("SELECT jsonb_build_object('id',id,'level',level,'source',source,'created_at',created_at,'questions',questions) FROM foreign_media_exams WHERE id=$1 AND media_id=$2 AND user_id=$3").bind(exam_id).bind(id).bind(owner).fetch_optional(pool).await.map_err(internal)?.ok_or_else(missing)?;
    Ok(json!({"item":item,"exam":exam}))
}

/// Mark the transcript as verified, keeping the first timestamp.
pub async fn verify(
    tx: &mut Transaction<'_, Postgres>,
    owner: Uuid,
    id: i64,
    payload: &Value,
) -> Result<(), ApiError> {
    if payload["transcript"]
        .as_str()
        .unwrap_or("")
        .trim()
        .is_empty()
    {
        return Err(bad("Transcript is empty"));
    }
    sqlx::query("UPDATE foreign_media SET transcript_verified_at=COALESCE(transcript_verified_at,now()) WHERE id=$1 AND user_id=$2").bind(id).bind(owner).execute(&mut **tx).await.map_err(internal)?;
    Ok(())
}

pub async fn unverify(
    tx: &mut Transaction<'_, Postgres>,
    owner: Uuid,
    id: i64,
) -> Result<(), ApiError> {
    sqlx::query("UPDATE foreign_media SET transcript_verified_at=NULL WHERE id=$1 AND user_id=$2")
        .bind(id)
        .bind(owner)
        .execute(&mut **tx)
        .await
        .map_err(internal)?;
    Ok(())
}

/// Queue a manual generation request. The generator itself runs elsewhere.
pub async fn request(
    tx: &mut Transaction<'_, Postgres>,
    owner: Uuid,
    id: i64,
    data: &Value,
) -> Result<(), ApiError> {
    let level = data["level"]
        .as_str()
        .filter(|level| LEVELS.contains(level))
        .ok_or_else(|| bad("Invalid exam level"))?;
    let verified: bool = sqlx::query_scalar(
        "SELECT transcript_verified_at IS NOT NULL FROM foreign_media WHERE id=$1 AND user_id=$2",
    )
    .bind(id)
    .bind(owner)
    .fetch_one(&mut **tx)
    .await
    .map_err(internal)?;
    if !verified {
        return Err(bad("Transcript is not verified"));
    }
    let busy = || bad("Exam generation already in progress");
    let active: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM foreign_exam_requests WHERE media_id=$1 AND status IN ('pending','running'))").bind(id).fetch_one(&mut **tx).await.map_err(internal)?;
    if active {
        return Err(busy());
    }
    // The media row is locked FOR UPDATE by the caller, but keep the unique index as the last guard.
    sqlx::query("INSERT INTO foreign_exam_requests(media_id,user_id,level) VALUES($1,$2,$3)")
        .bind(id)
        .bind(owner)
        .bind(level)
        .execute(&mut **tx)
        .await
        .map_err(|error| match &error {
            sqlx::Error::Database(db) if db.constraint() == Some(ACTIVE_REQUEST_INDEX) => busy(),
            _ => internal(error),
        })?;
    Ok(())
}

pub async fn delete(
    tx: &mut Transaction<'_, Postgres>,
    owner: Uuid,
    id: i64,
    exam_id: i64,
) -> Result<(), ApiError> {
    let result =
        sqlx::query("DELETE FROM foreign_media_exams WHERE id=$1 AND media_id=$2 AND user_id=$3")
            .bind(exam_id)
            .bind(id)
            .bind(owner)
            .execute(&mut **tx)
            .await
            .map_err(internal)?;
    if result.rows_affected() != 1 {
        return Err(missing());
    }
    Ok(())
}
