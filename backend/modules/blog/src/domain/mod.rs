use chrono::{DateTime, Duration, Utc};
use std::collections::BTreeMap;
use uuid::Uuid;

pub const TITLE_MAX: usize = 200;
pub const SHORT_DESCRIPTION_MAX: usize = 500;
pub const BODY_MAX: usize = 100_000;
pub const TAGS_MAX: usize = 20;
pub const TAG_MAX_LEN: usize = 32;
pub const DEFAULT_SHARE_TTL_MINUTES: i64 = 120;
pub const MAX_SHARE_TTL_MINUTES: i64 = 10_080;
pub const MIN_SHARE_TTL_MINUTES: i64 = 1;

pub const FIELD_TITLE: &str = "title";
pub const FIELD_SHORT_DESCRIPTION: &str = "short_description";
pub const FIELD_BODY: &str = "body";
pub const FIELD_TAGS: &str = "tags";
pub const FIELD_VISIBILITY: &str = "visibility";
pub const FIELD_STATUS: &str = "status";
pub const FIELD_TTL: &str = "ttl_minutes";

pub const MSG_REQUIRED: &str = "required";
pub const MSG_TOO_LONG: &str = "too_long";
pub const MSG_INVALID: &str = "invalid";
pub const MSG_TOO_MANY: &str = "too_many";
pub const MSG_OUT_OF_RANGE: &str = "out_of_range";

pub type FieldErrors = BTreeMap<&'static str, &'static str>;

/// Source of the current time, injectable so expiry can be tested.
pub trait Clock: Send + Sync {
    fn now(&self) -> DateTime<Utc>;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Public,
    Private,
}

impl Visibility {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Private => "private",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "public" => Some(Self::Public),
            "private" => Some(Self::Private),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Draft,
    Published,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Published => "published",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "draft" => Some(Self::Draft),
            "published" => Some(Self::Published),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Share {
    pub token: String,
    pub expires_at: DateTime<Utc>,
}

impl Share {
    pub fn is_expired(&self, now: DateTime<Utc>) -> bool {
        now >= self.expires_at
    }
}

/// Raw, unvalidated input for creating or fully replacing a post.
#[derive(Clone, Debug, Default)]
pub struct PostInput {
    pub title: String,
    pub short_description: String,
    pub body: String,
    pub tags: Vec<String>,
    pub visibility: String,
    pub status: Option<String>,
}

/// Validated content of a post.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PostContent {
    pub title: String,
    pub short_description: String,
    pub body: String,
    pub tags: Vec<String>,
    pub visibility: Visibility,
    pub status: Option<Status>,
}

impl PostContent {
    pub fn parse(input: PostInput) -> Result<Self, FieldErrors> {
        let mut errors = FieldErrors::new();
        let title = input.title.trim().to_string();
        if title.is_empty() {
            errors.insert(FIELD_TITLE, MSG_REQUIRED);
        } else if title.chars().count() > TITLE_MAX {
            errors.insert(FIELD_TITLE, MSG_TOO_LONG);
        }
        let short_description = input.short_description.trim().to_string();
        if short_description.chars().count() > SHORT_DESCRIPTION_MAX {
            errors.insert(FIELD_SHORT_DESCRIPTION, MSG_TOO_LONG);
        }
        if input.body.trim().is_empty() {
            errors.insert(FIELD_BODY, MSG_REQUIRED);
        } else if input.body.chars().count() > BODY_MAX {
            errors.insert(FIELD_BODY, MSG_TOO_LONG);
        }
        let tags = match normalize_tags(&input.tags) {
            Ok(tags) => tags,
            Err(message) => {
                errors.insert(FIELD_TAGS, message);
                Vec::new()
            }
        };
        let visibility = match Visibility::parse(input.visibility.trim()) {
            Some(v) => v,
            None => {
                errors.insert(
                    FIELD_VISIBILITY,
                    if input.visibility.trim().is_empty() {
                        MSG_REQUIRED
                    } else {
                        MSG_INVALID
                    },
                );
                Visibility::Private
            }
        };
        let mut status = None;
        if visibility == Visibility::Public && !errors.contains_key(FIELD_VISIBILITY) {
            match input.status.as_deref().map(str::trim) {
                None | Some("") => {
                    errors.insert(FIELD_STATUS, MSG_REQUIRED);
                }
                Some(s) => match Status::parse(s) {
                    Some(parsed) => status = Some(parsed),
                    None => {
                        errors.insert(FIELD_STATUS, MSG_INVALID);
                    }
                },
            }
        }
        if errors.is_empty() {
            Ok(Self {
                title,
                short_description,
                body: input.body,
                tags,
                visibility,
                status,
            })
        } else {
            Err(errors)
        }
    }
}

/// Trim, lowercase, drop empties, de-duplicate keeping order, and validate.
pub fn normalize_tags(raw: &[String]) -> Result<Vec<String>, &'static str> {
    let mut tags: Vec<String> = Vec::new();
    for tag in raw {
        let tag = tag.trim().to_lowercase();
        if tag.is_empty() || tags.contains(&tag) {
            continue;
        }
        if tag.chars().count() > TAG_MAX_LEN {
            return Err(MSG_TOO_LONG);
        }
        if !tag
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            return Err(MSG_INVALID);
        }
        tags.push(tag);
    }
    if tags.len() > TAGS_MAX {
        return Err(MSG_TOO_MANY);
    }
    Ok(tags)
}

pub fn parse_ttl(ttl_minutes: Option<i64>) -> Result<Duration, FieldErrors> {
    let minutes = ttl_minutes.unwrap_or(DEFAULT_SHARE_TTL_MINUTES);
    if !(MIN_SHARE_TTL_MINUTES..=MAX_SHARE_TTL_MINUTES).contains(&minutes) {
        let mut errors = FieldErrors::new();
        errors.insert(FIELD_TTL, MSG_OUT_OF_RANGE);
        return Err(errors);
    }
    Ok(Duration::minutes(minutes))
}

/// 64 lowercase hex chars from two random UUIDs.
pub fn new_share_token() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Post {
    pub id: Uuid,
    pub user_id: Uuid,
    pub content: PostContent,
    pub share: Option<Share>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Post {
    pub fn new(id: Uuid, user_id: Uuid, content: PostContent, now: DateTime<Utc>) -> Self {
        Self {
            id,
            user_id,
            content,
            share: None,
            created_at: now,
            updated_at: now,
        }
    }

    /// Full replace. Switching to public clears any share link.
    pub fn replace(&mut self, content: PostContent, now: DateTime<Utc>) {
        if content.visibility == Visibility::Public {
            self.share = None;
        }
        self.content = content;
        self.updated_at = now;
    }

    pub fn is_published(&self) -> bool {
        self.content.visibility == Visibility::Public
            && self.content.status == Some(Status::Published)
    }

    /// Issues a fresh token, invalidating any previous link. Only private posts can be shared.
    pub fn share(&mut self, ttl: Duration, now: DateTime<Utc>) -> Option<&Share> {
        if self.content.visibility != Visibility::Private {
            return None;
        }
        self.share = Some(Share {
            token: new_share_token(),
            expires_at: now + ttl,
        });
        self.updated_at = now;
        self.share.as_ref()
    }

    pub fn revoke_share(&mut self, now: DateTime<Utc>) {
        if self.share.take().is_some() {
            self.updated_at = now;
        }
    }
}
