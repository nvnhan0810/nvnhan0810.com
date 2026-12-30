use crate::domain::{Clock, FieldErrors, Post, PostContent, PostInput, Visibility, parse_ttl};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::Serialize;
use std::sync::Arc;
use uuid::Uuid;

pub const SHARED_PATH_PREFIX: &str = "/shared/";

#[derive(Debug)]
pub enum Error {
    Validation(FieldErrors),
    NotFound,
    PostNotPrivate,
    ShareExpired,
    Repository(Box<dyn std::error::Error + Send + Sync>),
}

pub type Result<T> = std::result::Result<T, Error>;

/// Port: persistence of posts.
#[async_trait]
pub trait PostRepository: Send + Sync {
    async fn insert(&self, post: &Post) -> Result<()>;
    /// Returns false when the post does not exist for that owner.
    async fn update(&self, post: &Post) -> Result<bool>;
    async fn delete(&self, owner: Uuid, id: Uuid) -> Result<bool>;
    async fn find(&self, owner: Uuid, id: Uuid) -> Result<Option<Post>>;
    /// Ordered by `updated_at` descending.
    async fn list_by_owner(&self, owner: Uuid) -> Result<Vec<Post>>;
    /// Public + published only, newest `created_at` first.
    async fn list_published(&self, tag: Option<&str>) -> Result<Vec<Post>>;
    /// Returns the post only when it is public and published.
    async fn find_published(&self, id: Uuid) -> Result<Option<Post>>;
    async fn find_by_share_token(&self, token: &str) -> Result<Option<Post>>;
}

// ---- Views -----------------------------------------------------------------

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct ShareView {
    pub token: String,
    pub expires_at: DateTime<Utc>,
    pub expired: bool,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct AdminPost {
    pub id: Uuid,
    pub title: String,
    pub short_description: String,
    pub body: String,
    pub tags: Vec<String>,
    pub visibility: &'static str,
    pub status: Option<&'static str>,
    pub share: Option<ShareView>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl AdminPost {
    pub fn from_post(post: &Post, now: DateTime<Utc>) -> Self {
        Self {
            id: post.id,
            title: post.content.title.clone(),
            short_description: post.content.short_description.clone(),
            body: post.content.body.clone(),
            tags: post.content.tags.clone(),
            visibility: post.content.visibility.as_str(),
            status: post.content.status.map(|s| s.as_str()),
            share: post.share.as_ref().map(|s| ShareView {
                token: s.token.clone(),
                expires_at: s.expires_at,
                expired: s.is_expired(now),
            }),
            created_at: post.created_at,
            updated_at: post.updated_at,
        }
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct PublicPost {
    pub id: Uuid,
    pub title: String,
    pub short_description: String,
    pub body: String,
    pub tags: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<&Post> for PublicPost {
    fn from(post: &Post) -> Self {
        Self {
            id: post.id,
            title: post.content.title.clone(),
            short_description: post.content.short_description.clone(),
            body: post.content.body.clone(),
            tags: post.content.tags.clone(),
            created_at: post.created_at,
            updated_at: post.updated_at,
        }
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct PostSummary {
    pub id: Uuid,
    pub title: String,
    pub short_description: String,
    pub tags: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<&Post> for PostSummary {
    fn from(post: &Post) -> Self {
        Self {
            id: post.id,
            title: post.content.title.clone(),
            short_description: post.content.short_description.clone(),
            tags: post.content.tags.clone(),
            created_at: post.created_at,
            updated_at: post.updated_at,
        }
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct ShareLink {
    pub token: String,
    pub expires_at: DateTime<Utc>,
    pub path: String,
}

// ---- Commands --------------------------------------------------------------

pub struct CreatePost {
    pub owner: Uuid,
    pub input: PostInput,
}
pub struct UpdatePost {
    pub owner: Uuid,
    pub id: Uuid,
    pub input: PostInput,
}
pub struct DeletePost {
    pub owner: Uuid,
    pub id: Uuid,
}
pub struct SharePost {
    pub owner: Uuid,
    pub id: Uuid,
    pub ttl_minutes: Option<i64>,
}
pub struct RevokeShare {
    pub owner: Uuid,
    pub id: Uuid,
}

// ---- Queries ---------------------------------------------------------------

pub struct ListAdminPosts {
    pub owner: Uuid,
}
pub struct GetAdminPost {
    pub owner: Uuid,
    pub id: Uuid,
}
pub struct ListPublishedPosts {
    pub tag: Option<String>,
}
pub struct GetPublishedPost {
    pub id: Uuid,
}
pub struct GetSharedPost {
    pub token: String,
}

/// Application service: dispatches commands and queries to their handlers.
#[derive(Clone)]
pub struct BlogService {
    repo: Arc<dyn PostRepository>,
    clock: Arc<dyn Clock>,
}

impl BlogService {
    pub fn new(repo: Arc<dyn PostRepository>, clock: Arc<dyn Clock>) -> Self {
        Self { repo, clock }
    }

    // Commands
    pub async fn create_post(&self, cmd: CreatePost) -> Result<AdminPost> {
        let content = PostContent::parse(cmd.input).map_err(Error::Validation)?;
        let now = self.clock.now();
        let post = Post::new(Uuid::new_v4(), cmd.owner, content, now);
        self.repo.insert(&post).await?;
        Ok(AdminPost::from_post(&post, now))
    }

    pub async fn update_post(&self, cmd: UpdatePost) -> Result<AdminPost> {
        let content = PostContent::parse(cmd.input).map_err(Error::Validation)?;
        let mut post = self.load(cmd.owner, cmd.id).await?;
        let now = self.clock.now();
        post.replace(content, now);
        if !self.repo.update(&post).await? {
            return Err(Error::NotFound);
        }
        Ok(AdminPost::from_post(&post, now))
    }

    pub async fn delete_post(&self, cmd: DeletePost) -> Result<()> {
        if self.repo.delete(cmd.owner, cmd.id).await? {
            Ok(())
        } else {
            Err(Error::NotFound)
        }
    }

    pub async fn share_post(&self, cmd: SharePost) -> Result<ShareLink> {
        let ttl = parse_ttl(cmd.ttl_minutes).map_err(Error::Validation)?;
        let mut post = self.load(cmd.owner, cmd.id).await?;
        let now = self.clock.now();
        let share = post.share(ttl, now).ok_or(Error::PostNotPrivate)?.clone();
        if !self.repo.update(&post).await? {
            return Err(Error::NotFound);
        }
        Ok(ShareLink {
            path: format!("{SHARED_PATH_PREFIX}{}", share.token),
            token: share.token,
            expires_at: share.expires_at,
        })
    }

    pub async fn revoke_share(&self, cmd: RevokeShare) -> Result<()> {
        let mut post = self.load(cmd.owner, cmd.id).await?;
        if post.share.is_none() {
            return Ok(());
        }
        post.revoke_share(self.clock.now());
        if !self.repo.update(&post).await? {
            return Err(Error::NotFound);
        }
        Ok(())
    }

    // Queries
    pub async fn list_admin_posts(&self, q: ListAdminPosts) -> Result<Vec<AdminPost>> {
        let now = self.clock.now();
        let posts = self.repo.list_by_owner(q.owner).await?;
        Ok(posts.iter().map(|p| AdminPost::from_post(p, now)).collect())
    }

    pub async fn get_admin_post(&self, q: GetAdminPost) -> Result<AdminPost> {
        let post = self.load(q.owner, q.id).await?;
        Ok(AdminPost::from_post(&post, self.clock.now()))
    }

    pub async fn list_published_posts(&self, q: ListPublishedPosts) -> Result<Vec<PostSummary>> {
        let tag = q.tag.map(|t| t.trim().to_lowercase());
        let posts = self.repo.list_published(tag.as_deref()).await?;
        Ok(posts.iter().map(PostSummary::from).collect())
    }

    pub async fn get_published_post(&self, q: GetPublishedPost) -> Result<PublicPost> {
        // Public posts are owned by the single admin; lookup by id across owners.
        let post = self
            .repo
            .find_published(q.id)
            .await?
            .ok_or(Error::NotFound)?;
        Ok(PublicPost::from(&post))
    }

    pub async fn get_shared_post(&self, q: GetSharedPost) -> Result<PublicPost> {
        let post = self
            .repo
            .find_by_share_token(&q.token)
            .await?
            .ok_or(Error::NotFound)?;
        let share = post.share.as_ref().ok_or(Error::NotFound)?;
        if post.content.visibility != Visibility::Private {
            return Err(Error::NotFound);
        }
        if share.is_expired(self.clock.now()) {
            return Err(Error::ShareExpired);
        }
        Ok(PublicPost::from(&post))
    }

    async fn load(&self, owner: Uuid, id: Uuid) -> Result<Post> {
        self.repo.find(owner, id).await?.ok_or(Error::NotFound)
    }
}
