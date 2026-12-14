use crate::{
    application::{Error, PostRepository, Result},
    domain::{Post, PostContent, Share, Status, Visibility},
};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::{PgPool, Row, migrate::Migrator, postgres::PgRow};
use uuid::Uuid;

pub static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

macro_rules! select {
    ($rest:literal) => {
        concat!("SELECT id,user_id,title,short_description,body,tags,visibility,status,share_token,share_expires_at,created_at,updated_at FROM blog_posts ", $rest)
    };
}

#[derive(Clone)]
pub struct PgPostRepository {
    pool: PgPool,
}

impl PgPostRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn db(error: sqlx::Error) -> Error {
    Error::Repository(Box::new(error))
}

fn corrupt(column: &str, value: &str) -> Error {
    Error::Repository(format!("invalid {column} value in blog_posts: {value}").into())
}

fn to_post(row: &PgRow) -> Result<Post> {
    let visibility: String = row.try_get("visibility").map_err(db)?;
    let status: Option<String> = row.try_get("status").map_err(db)?;
    let token: Option<String> = row.try_get("share_token").map_err(db)?;
    let expires: Option<DateTime<Utc>> = row.try_get("share_expires_at").map_err(db)?;
    let visibility =
        Visibility::parse(&visibility).ok_or_else(|| corrupt("visibility", &visibility))?;
    let status = match status {
        Some(s) => Some(Status::parse(&s).ok_or_else(|| corrupt("status", &s))?),
        None => None,
    };
    Ok(Post {
        id: row.try_get("id").map_err(db)?,
        user_id: row.try_get("user_id").map_err(db)?,
        content: PostContent {
            title: row.try_get("title").map_err(db)?,
            short_description: row.try_get("short_description").map_err(db)?,
            body: row.try_get("body").map_err(db)?,
            tags: row.try_get("tags").map_err(db)?,
            visibility,
            status,
        },
        share: token
            .zip(expires)
            .map(|(token, expires_at)| Share { token, expires_at }),
        created_at: row.try_get("created_at").map_err(db)?,
        updated_at: row.try_get("updated_at").map_err(db)?,
    })
}

fn to_posts(rows: &[PgRow]) -> Result<Vec<Post>> {
    rows.iter().map(to_post).collect()
}

#[async_trait]
impl PostRepository for PgPostRepository {
    async fn insert(&self, post: &Post) -> Result<()> {
        sqlx::query(
            "INSERT INTO blog_posts(id,user_id,title,short_description,body,tags,visibility,status,share_token,share_expires_at,created_at,updated_at) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)",
        )
        .bind(post.id)
        .bind(post.user_id)
        .bind(&post.content.title)
        .bind(&post.content.short_description)
        .bind(&post.content.body)
        .bind(&post.content.tags)
        .bind(post.content.visibility.as_str())
        .bind(post.content.status.map(Status::as_str))
        .bind(post.share.as_ref().map(|s| s.token.as_str()))
        .bind(post.share.as_ref().map(|s| s.expires_at))
        .bind(post.created_at)
        .bind(post.updated_at)
        .execute(&self.pool)
        .await
        .map_err(db)?;
        Ok(())
    }

    async fn update(&self, post: &Post) -> Result<bool> {
        let result = sqlx::query(
            "UPDATE blog_posts SET title=$3,short_description=$4,body=$5,tags=$6,visibility=$7,status=$8,share_token=$9,share_expires_at=$10,updated_at=$11 WHERE id=$1 AND user_id=$2",
        )
        .bind(post.id)
        .bind(post.user_id)
        .bind(&post.content.title)
        .bind(&post.content.short_description)
        .bind(&post.content.body)
        .bind(&post.content.tags)
        .bind(post.content.visibility.as_str())
        .bind(post.content.status.map(Status::as_str))
        .bind(post.share.as_ref().map(|s| s.token.as_str()))
        .bind(post.share.as_ref().map(|s| s.expires_at))
        .bind(post.updated_at)
        .execute(&self.pool)
        .await
        .map_err(db)?;
        Ok(result.rows_affected() > 0)
    }

    async fn delete(&self, owner: Uuid, id: Uuid) -> Result<bool> {
        let result = sqlx::query("DELETE FROM blog_posts WHERE id=$1 AND user_id=$2")
            .bind(id)
            .bind(owner)
            .execute(&self.pool)
            .await
            .map_err(db)?;
        Ok(result.rows_affected() > 0)
    }

    async fn find(&self, owner: Uuid, id: Uuid) -> Result<Option<Post>> {
        let row = sqlx::query(select!("WHERE id=$1 AND user_id=$2"))
            .bind(id)
            .bind(owner)
            .fetch_optional(&self.pool)
            .await
            .map_err(db)?;
        row.as_ref().map(to_post).transpose()
    }

    async fn list_by_owner(&self, owner: Uuid) -> Result<Vec<Post>> {
        let rows = sqlx::query(select!("WHERE user_id=$1 ORDER BY updated_at DESC, id"))
            .bind(owner)
            .fetch_all(&self.pool)
            .await
            .map_err(db)?;
        to_posts(&rows)
    }

    async fn list_published(&self, tag: Option<&str>) -> Result<Vec<Post>> {
        let rows = sqlx::query(select!("WHERE visibility='public' AND status='published' AND ($1::text IS NULL OR $1 = ANY(tags)) ORDER BY created_at DESC, id"))
        .bind(tag)
        .fetch_all(&self.pool)
        .await
        .map_err(db)?;
        to_posts(&rows)
    }

    async fn find_published(&self, id: Uuid) -> Result<Option<Post>> {
        let row = sqlx::query(select!(
            "WHERE id=$1 AND visibility='public' AND status='published'"
        ))
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(db)?;
        row.as_ref().map(to_post).transpose()
    }

    async fn find_by_share_token(&self, token: &str) -> Result<Option<Post>> {
        let row = sqlx::query(select!("WHERE share_token=$1"))
            .bind(token)
            .fetch_optional(&self.pool)
            .await
            .map_err(db)?;
        row.as_ref().map(to_post).transpose()
    }
}
