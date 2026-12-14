//! Command/query handler tests with an in-memory repository and a fake clock (no DB).
use async_trait::async_trait;
use blog::application::*;
use blog::domain::*;
use chrono::{DateTime, Duration, TimeZone, Utc};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

struct FakeClock(Mutex<DateTime<Utc>>);

impl FakeClock {
    fn advance(&self, d: Duration) {
        *self.0.lock().unwrap() += d;
    }
}

impl Clock for FakeClock {
    fn now(&self) -> DateTime<Utc> {
        *self.0.lock().unwrap()
    }
}

#[derive(Default)]
struct MemRepo(Mutex<Vec<Post>>);

#[async_trait]
impl PostRepository for MemRepo {
    async fn insert(&self, post: &Post) -> Result<()> {
        self.0.lock().unwrap().push(post.clone());
        Ok(())
    }
    async fn update(&self, post: &Post) -> Result<bool> {
        let mut all = self.0.lock().unwrap();
        match all
            .iter_mut()
            .find(|p| p.id == post.id && p.user_id == post.user_id)
        {
            Some(slot) => {
                *slot = post.clone();
                Ok(true)
            }
            None => Ok(false),
        }
    }
    async fn delete(&self, owner: Uuid, id: Uuid) -> Result<bool> {
        let mut all = self.0.lock().unwrap();
        let before = all.len();
        all.retain(|p| !(p.id == id && p.user_id == owner));
        Ok(all.len() != before)
    }
    async fn find(&self, owner: Uuid, id: Uuid) -> Result<Option<Post>> {
        let all = self.0.lock().unwrap();
        Ok(all
            .iter()
            .find(|p| p.id == id && p.user_id == owner)
            .cloned())
    }
    async fn list_by_owner(&self, owner: Uuid) -> Result<Vec<Post>> {
        let mut v: Vec<Post> = self
            .0
            .lock()
            .unwrap()
            .iter()
            .filter(|p| p.user_id == owner)
            .cloned()
            .collect();
        v.sort_by_key(|p| std::cmp::Reverse(p.updated_at));
        Ok(v)
    }
    async fn list_published(&self, tag: Option<&str>) -> Result<Vec<Post>> {
        let mut v: Vec<Post> = self
            .0
            .lock()
            .unwrap()
            .iter()
            .filter(|p| p.is_published())
            .filter(|p| tag.is_none_or(|t| p.content.tags.iter().any(|x| x == t)))
            .cloned()
            .collect();
        v.sort_by_key(|p| std::cmp::Reverse(p.created_at));
        Ok(v)
    }
    async fn find_published(&self, id: Uuid) -> Result<Option<Post>> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .iter()
            .find(|p| p.id == id && p.is_published())
            .cloned())
    }
    async fn find_by_share_token(&self, token: &str) -> Result<Option<Post>> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .iter()
            .find(|p| p.share.as_ref().is_some_and(|s| s.token == token))
            .cloned())
    }
}

fn setup() -> (BlogService, Arc<FakeClock>, Uuid) {
    let clock = Arc::new(FakeClock(Mutex::new(
        Utc.with_ymd_and_hms(2026, 12, 14, 10, 0, 0).unwrap(),
    )));
    let svc = BlogService::new(Arc::new(MemRepo::default()), clock.clone());
    (svc, clock, Uuid::new_v4())
}

fn input(title: &str, visibility: &str, status: Option<&str>, tags: &[&str]) -> PostInput {
    PostInput {
        title: title.into(),
        short_description: "desc".into(),
        body: "body".into(),
        tags: tags.iter().map(|t| t.to_string()).collect(),
        visibility: visibility.into(),
        status: status.map(str::to_string),
    }
}

async fn create(svc: &BlogService, owner: Uuid, i: PostInput) -> AdminPost {
    svc.create_post(CreatePost { owner, input: i })
        .await
        .unwrap()
}

#[tokio::test]
async fn create_validates_and_persists() {
    let (svc, _, owner) = setup();
    let bad = svc
        .create_post(CreatePost {
            owner,
            input: input("", "public", None, &[]),
        })
        .await;
    match bad {
        Err(Error::Validation(e)) => {
            assert_eq!(e[FIELD_TITLE], MSG_REQUIRED);
            assert_eq!(e[FIELD_STATUS], MSG_REQUIRED);
        }
        other => panic!("unexpected {other:?}"),
    }
    let p = create(&svc, owner, input("A", "private", None, &["x"])).await;
    let got = svc
        .get_admin_post(GetAdminPost { owner, id: p.id })
        .await
        .unwrap();
    assert_eq!(got.title, "A");
    assert_eq!(got.status, None);
}

#[tokio::test]
async fn update_delete_and_ownership() {
    let (svc, clock, owner) = setup();
    let other = Uuid::new_v4();
    let p = create(&svc, owner, input("A", "private", None, &[])).await;
    clock.advance(Duration::minutes(1));
    let up = svc
        .update_post(UpdatePost {
            owner,
            id: p.id,
            input: input("B", "public", Some("draft"), &[]),
        })
        .await
        .unwrap();
    assert_eq!(up.title, "B");
    assert!(up.updated_at > p.updated_at);
    assert!(matches!(
        svc.update_post(UpdatePost {
            owner: other,
            id: p.id,
            input: input("C", "private", None, &[])
        })
        .await,
        Err(Error::NotFound)
    ));
    assert!(matches!(
        svc.delete_post(DeletePost {
            owner: other,
            id: p.id
        })
        .await,
        Err(Error::NotFound)
    ));
    svc.delete_post(DeletePost { owner, id: p.id })
        .await
        .unwrap();
    assert!(matches!(
        svc.get_admin_post(GetAdminPost { owner, id: p.id }).await,
        Err(Error::NotFound)
    ));
}

#[tokio::test]
async fn share_default_ttl_and_custom_ttl_and_limits() {
    let (svc, clock, owner) = setup();
    let p = create(&svc, owner, input("A", "private", None, &[])).await;
    let link = svc
        .share_post(SharePost {
            owner,
            id: p.id,
            ttl_minutes: None,
        })
        .await
        .unwrap();
    assert_eq!(link.expires_at, clock.now() + Duration::minutes(120));
    assert_eq!(link.path, format!("/shared/{}", link.token));
    let link2 = svc
        .share_post(SharePost {
            owner,
            id: p.id,
            ttl_minutes: Some(10),
        })
        .await
        .unwrap();
    assert_eq!(link2.expires_at, clock.now() + Duration::minutes(10));
    assert_ne!(link.token, link2.token);
    // old token no longer resolves
    assert!(matches!(
        svc.get_shared_post(GetSharedPost { token: link.token })
            .await,
        Err(Error::NotFound)
    ));
    assert!(matches!(
        svc.share_post(SharePost {
            owner,
            id: p.id,
            ttl_minutes: Some(0)
        })
        .await,
        Err(Error::Validation(_))
    ));
    assert!(matches!(
        svc.share_post(SharePost {
            owner,
            id: p.id,
            ttl_minutes: Some(10_081)
        })
        .await,
        Err(Error::Validation(_))
    ));
}

#[tokio::test]
async fn sharing_public_post_is_rejected() {
    let (svc, _, owner) = setup();
    let p = create(&svc, owner, input("A", "public", Some("published"), &[])).await;
    assert!(matches!(
        svc.share_post(SharePost {
            owner,
            id: p.id,
            ttl_minutes: None
        })
        .await,
        Err(Error::PostNotPrivate)
    ));
}

#[tokio::test]
async fn shared_link_valid_before_expiry_and_expired_at_expiry() {
    let (svc, clock, owner) = setup();
    let p = create(&svc, owner, input("A", "private", None, &[])).await;
    let link = svc
        .share_post(SharePost {
            owner,
            id: p.id,
            ttl_minutes: Some(120),
        })
        .await
        .unwrap();
    clock.advance(Duration::minutes(120) - Duration::seconds(1));
    let seen = svc
        .get_shared_post(GetSharedPost {
            token: link.token.clone(),
        })
        .await
        .unwrap();
    assert_eq!(seen.title, "A");
    clock.advance(Duration::seconds(1));
    assert!(matches!(
        svc.get_shared_post(GetSharedPost {
            token: link.token.clone()
        })
        .await,
        Err(Error::ShareExpired)
    ));
    clock.advance(Duration::minutes(5));
    assert!(matches!(
        svc.get_shared_post(GetSharedPost { token: link.token })
            .await,
        Err(Error::ShareExpired)
    ));
}

#[tokio::test]
async fn revoke_share_is_idempotent_and_kills_link() {
    let (svc, _, owner) = setup();
    let p = create(&svc, owner, input("A", "private", None, &[])).await;
    let link = svc
        .share_post(SharePost {
            owner,
            id: p.id,
            ttl_minutes: None,
        })
        .await
        .unwrap();
    svc.revoke_share(RevokeShare { owner, id: p.id })
        .await
        .unwrap();
    svc.revoke_share(RevokeShare { owner, id: p.id })
        .await
        .unwrap();
    assert!(matches!(
        svc.get_shared_post(GetSharedPost { token: link.token })
            .await,
        Err(Error::NotFound)
    ));
    assert!(matches!(
        svc.revoke_share(RevokeShare {
            owner,
            id: Uuid::new_v4()
        })
        .await,
        Err(Error::NotFound)
    ));
}

#[tokio::test]
async fn public_queries_only_expose_published_posts() {
    let (svc, clock, owner) = setup();
    let draft = create(&svc, owner, input("D", "public", Some("draft"), &["rust"])).await;
    let private = create(&svc, owner, input("P", "private", None, &["rust"])).await;
    clock.advance(Duration::minutes(1));
    let a = create(
        &svc,
        owner,
        input("A", "public", Some("published"), &["rust", "web"]),
    )
    .await;
    clock.advance(Duration::minutes(1));
    let b = create(
        &svc,
        owner,
        input("B", "public", Some("published"), &["web"]),
    )
    .await;

    let all = svc
        .list_published_posts(ListPublishedPosts { tag: None })
        .await
        .unwrap();
    assert_eq!(
        all.iter().map(|p| p.id).collect::<Vec<_>>(),
        vec![b.id, a.id]
    );
    let rust = svc
        .list_published_posts(ListPublishedPosts {
            tag: Some(" RUST ".into()),
        })
        .await
        .unwrap();
    assert_eq!(rust.iter().map(|p| p.id).collect::<Vec<_>>(), vec![a.id]);

    assert!(
        svc.get_published_post(GetPublishedPost { id: a.id })
            .await
            .is_ok()
    );
    for id in [draft.id, private.id, Uuid::new_v4()] {
        assert!(matches!(
            svc.get_published_post(GetPublishedPost { id }).await,
            Err(Error::NotFound)
        ));
    }
}

#[tokio::test]
async fn admin_list_is_scoped_to_owner_and_reports_expired_flag() {
    let (svc, clock, owner) = setup();
    create(&svc, Uuid::new_v4(), input("Other", "private", None, &[])).await;
    let p = create(&svc, owner, input("A", "private", None, &[])).await;
    svc.share_post(SharePost {
        owner,
        id: p.id,
        ttl_minutes: Some(1),
    })
    .await
    .unwrap();
    let list = svc
        .list_admin_posts(ListAdminPosts { owner })
        .await
        .unwrap();
    assert_eq!(list.len(), 1);
    assert!(!list[0].share.as_ref().unwrap().expired);
    clock.advance(Duration::minutes(1));
    let list = svc
        .list_admin_posts(ListAdminPosts { owner })
        .await
        .unwrap();
    assert!(list[0].share.as_ref().unwrap().expired);
}

#[tokio::test]
async fn switching_to_public_drops_share_link() {
    let (svc, _, owner) = setup();
    let p = create(&svc, owner, input("A", "private", None, &[])).await;
    let link = svc
        .share_post(SharePost {
            owner,
            id: p.id,
            ttl_minutes: None,
        })
        .await
        .unwrap();
    svc.update_post(UpdatePost {
        owner,
        id: p.id,
        input: input("A", "public", Some("published"), &[]),
    })
    .await
    .unwrap();
    assert!(matches!(
        svc.get_shared_post(GetSharedPost { token: link.token })
            .await,
        Err(Error::NotFound)
    ));
}
