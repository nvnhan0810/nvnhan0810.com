//! Domain unit tests: validation, share TTL and share expiry (no DB).
use blog::domain::*;
use chrono::{DateTime, Duration, TimeZone, Utc};
use uuid::Uuid;

fn t0() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 14, 10, 0, 0).unwrap()
}

fn input(visibility: &str, status: Option<&str>) -> PostInput {
    PostInput {
        title: "  Hello  ".into(),
        short_description: " short ".into(),
        body: "# Body".into(),
        tags: vec!["Rust".into(), "web-dev".into()],
        visibility: visibility.into(),
        status: status.map(str::to_string),
    }
}

fn err(i: PostInput) -> FieldErrors {
    PostContent::parse(i).expect_err("expected validation errors")
}

fn private_post() -> Post {
    let c = PostContent::parse(input("private", None)).unwrap();
    Post::new(Uuid::new_v4(), Uuid::new_v4(), c, t0())
}

#[test]
fn valid_private_post_has_no_status_and_is_normalized() {
    let c = PostContent::parse(input("private", Some("published"))).unwrap();
    assert_eq!(c.status, None);
    assert_eq!(c.title, "Hello");
    assert_eq!(c.short_description, "short");
    assert_eq!(c.tags, vec!["rust", "web-dev"]);
}

#[test]
fn public_post_requires_valid_status() {
    assert_eq!(err(input("public", None))[FIELD_STATUS], MSG_REQUIRED);
    assert_eq!(err(input("public", Some("")))[FIELD_STATUS], MSG_REQUIRED);
    assert_eq!(
        err(input("public", Some("nope")))[FIELD_STATUS],
        MSG_INVALID
    );
    let c = PostContent::parse(input("public", Some("draft"))).unwrap();
    assert_eq!(c.status, Some(Status::Draft));
    let c = PostContent::parse(input("public", Some("published"))).unwrap();
    assert_eq!(c.status, Some(Status::Published));
}

#[test]
fn visibility_required_or_invalid() {
    assert_eq!(err(input("", None))[FIELD_VISIBILITY], MSG_REQUIRED);
    assert_eq!(err(input("secret", None))[FIELD_VISIBILITY], MSG_INVALID);
}

#[test]
fn title_rules() {
    let mut i = input("private", None);
    i.title = "   ".into();
    assert_eq!(err(i)[FIELD_TITLE], MSG_REQUIRED);
    let mut i = input("private", None);
    i.title = "a".repeat(TITLE_MAX + 1);
    assert_eq!(err(i)[FIELD_TITLE], MSG_TOO_LONG);
    let mut i = input("private", None);
    i.title = "a".repeat(TITLE_MAX);
    assert!(PostContent::parse(i).is_ok());
}

#[test]
fn short_description_and_body_rules() {
    let mut i = input("private", None);
    i.short_description = "a".repeat(SHORT_DESCRIPTION_MAX + 1);
    assert_eq!(err(i)[FIELD_SHORT_DESCRIPTION], MSG_TOO_LONG);
    let mut i = input("private", None);
    i.body = " \n ".into();
    assert_eq!(err(i)[FIELD_BODY], MSG_REQUIRED);
    let mut i = input("private", None);
    i.body = "a".repeat(BODY_MAX + 1);
    assert_eq!(err(i)[FIELD_BODY], MSG_TOO_LONG);
}

#[test]
fn tags_allow_lowercase_digits_and_dash_only() {
    let ok = normalize_tags(&["Rust".into(), " a-1 ".into(), "rust".into(), "".into()]).unwrap();
    assert_eq!(ok, vec!["rust", "a-1"]);
    for bad in ["has space", "under_score", "dot.", "tiếng"] {
        assert_eq!(normalize_tags(&[bad.into()]), Err(MSG_INVALID), "{bad}");
    }
    assert_eq!(
        normalize_tags(&["a".repeat(TAG_MAX_LEN + 1)]),
        Err(MSG_TOO_LONG)
    );
    assert!(normalize_tags(&["a".repeat(TAG_MAX_LEN)]).is_ok());
    let many: Vec<String> = (0..=TAGS_MAX).map(|n| format!("t{n}")).collect();
    assert_eq!(normalize_tags(&many), Err(MSG_TOO_MANY));
    assert!(normalize_tags(&many[..TAGS_MAX]).is_ok());
}

#[test]
fn ttl_defaults_and_limits() {
    assert_eq!(parse_ttl(None).unwrap(), Duration::minutes(120));
    assert_eq!(parse_ttl(Some(1)).unwrap(), Duration::minutes(1));
    assert_eq!(parse_ttl(Some(10_080)).unwrap(), Duration::minutes(10_080));
    for bad in [0, -5, 10_081] {
        assert_eq!(
            parse_ttl(Some(bad)).unwrap_err()[FIELD_TTL],
            MSG_OUT_OF_RANGE
        );
    }
}

#[test]
fn share_valid_before_and_expired_at_or_after_expiry() {
    let mut post = private_post();
    let share = post.share(Duration::minutes(120), t0()).unwrap().clone();
    assert_eq!(share.expires_at, t0() + Duration::minutes(120));
    assert!(!share.is_expired(share.expires_at - Duration::seconds(1)));
    assert!(share.is_expired(share.expires_at));
    assert!(share.is_expired(share.expires_at + Duration::seconds(1)));
}

#[test]
fn share_token_is_64_hex_and_regenerated() {
    let mut post = private_post();
    let first = post
        .share(Duration::minutes(5), t0())
        .unwrap()
        .token
        .clone();
    assert_eq!(first.len(), 64);
    assert!(first.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')));
    let second = post
        .share(Duration::minutes(5), t0())
        .unwrap()
        .token
        .clone();
    assert_ne!(first, second);
}

#[test]
fn only_private_posts_can_be_shared_and_public_switch_clears_share() {
    let mut post = private_post();
    post.share(Duration::minutes(5), t0());
    assert!(post.share.is_some());
    let public = PostContent::parse(input("public", Some("published"))).unwrap();
    post.replace(public, t0() + Duration::minutes(1));
    assert!(post.share.is_none());
    assert!(post.is_published());
    assert!(post.share(Duration::minutes(5), t0()).is_none());
}

#[test]
fn revoke_share_clears_token() {
    let mut post = private_post();
    post.share(Duration::minutes(5), t0());
    post.revoke_share(t0());
    assert!(post.share.is_none());
}
