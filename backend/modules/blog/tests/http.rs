//! Router-level tests for the blog module, driven by `tower::ServiceExt::oneshot`.
//!
//! The blog crate was not available when these were written, so the tests assume:
//! - `blog::routes(identity: IdentityState, pool: PgPool) -> axum::Router`, nested under `/blog`
//! - table `blog_posts` with column `share_expires_at`, migration `20261214000001_blog_posts`
//! - JSON fields: `title`, `body`, `short_description`, `tags`, `visibility` (`public|private`),
//!   `status` (`draft|published`), `share` (object or null) with `token`, `expires_at`, `path`
//! - validation errors: 422 `{"error":"validation_error","errors":{field:code}}`
//! - share payload `{"ttl_minutes":N}`, endpoints `POST|DELETE /blog/v1/admin/posts/{id}/share`
//!
//! Needs a disposable PostgreSQL: `BLOG_TEST_DATABASE_URL`. Each test uses its own schema.
//! Adjust the constants below if the implementation names differ.
use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use identity::{
    IdentityState,
    application::{
        config::IdentityConfig,
        models::{AccessClaims, GoogleIdentity},
        ports::{GoogleIdentityProvider, PortFuture, TokenCrypto},
    },
    infrastructure::{crypto::JwtCrypto, postgres::IdentityStore},
};
use serde_json::{Value, json};
use sqlx::{Executor, PgPool, postgres::PgPoolOptions};
use std::{path::Path, sync::Arc};
use tower::ServiceExt;
use uuid::Uuid;

const DB_ENV: &str = "BLOG_TEST_DATABASE_URL";
const CLIENT_ID: &str = "blog-test";
const ROOT_EMAIL: &str = "nguyenvannhan0810@gmail.com";
const ADMIN_POSTS: &str = "/blog/v1/admin/posts";
const PUBLIC_POSTS: &str = "/blog/v1/posts";
const SHARED: &str = "/blog/v1/shared";
const VISIBILITY_PUBLIC: &str = "public";
const VISIBILITY_PRIVATE: &str = "private";
const STATUS_DRAFT: &str = "draft";
const STATUS_PUBLISHED: &str = "published";
const DEFAULT_TTL_MINUTES: i64 = 120;
const BODY_LIMIT: usize = 4 << 20;
const TOKEN_HEX_LEN: usize = 64;
const TITLE_MAX: usize = 200;
const TAGS_MAX: usize = 20;
const TTL_MAX_MINUTES: i64 = 10_080;

struct NoGoogle;
impl GoogleIdentityProvider for NoGoogle {
    fn authenticate<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        _: &'a str,
    ) -> PortFuture<'a, GoogleIdentity> {
        unreachable!("google login is not used in these tests")
    }
}

struct Ctx {
    admin: PgPool,
    schema: String,
    pool: PgPool,
    app: Router,
    crypto: Arc<JwtCrypto>,
    client: Uuid,
    root: Uuid,
    other: Uuid,
}

fn sorted_sql(dir: &str) -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(dir);
    let mut files: Vec<_> = std::fs::read_dir(root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".up.sql"))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|p| std::fs::read_to_string(p).unwrap())
        .collect()
}

async fn setup() -> Ctx {
    let url =
        std::env::var(DB_ENV).unwrap_or_else(|_| panic!("set {DB_ENV} to a disposable database"));
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .unwrap();
    let schema = format!("blog_test_{}", Uuid::new_v4().simple());
    admin
        .execute(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
        .await
        .unwrap();
    let search = schema.clone();
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .after_connect(move |conn, _| {
            let search = search.clone();
            Box::pin(async move {
                sqlx::query("SELECT set_config('search_path',$1,false)")
                    .bind(search)
                    .execute(conn)
                    .await?;
                Ok(())
            })
        })
        .connect(&url)
        .await
        .unwrap();
    for sql in sorted_sql("../identity/migrations")
        .into_iter()
        .chain(sorted_sql("migrations"))
    {
        pool.execute(sqlx::raw_sql(sqlx::AssertSqlSafe(sql)))
            .await
            .unwrap();
    }
    let config = IdentityConfig {
        app_url: "https://sso.example".into(),
        google_client_id: "g".into(),
        google_client_secret: "fixture".into(),
        key_id: "test-key".into(),
        access_ttl: 900,
        refresh_ttl: 86400,
    };
    let crypto = Arc::new(
        JwtCrypto::new(
            &config,
            include_bytes!("../../identity/tests/fixtures/private.pem"),
            include_bytes!("../../identity/tests/fixtures/public.pem"),
        )
        .unwrap(),
    );
    let identity = IdentityState {
        config: Arc::new(config),
        store: Arc::new(IdentityStore(pool.clone())),
        google: Arc::new(NoGoogle),
        crypto: crypto.clone(),
    };
    let client = Uuid::new_v4();
    sqlx::query("INSERT INTO sso_clients(id,client_id,name,client_type,redirect_uris,scopes) VALUES($1,$2,'t','public',ARRAY['https://x.example/cb'],ARRAY['profile'])")
        .bind(client).bind(CLIENT_ID).execute(&pool).await.unwrap();
    let (root, other) = (Uuid::new_v4(), Uuid::new_v4());
    for (id, email) in [
        (root, ROOT_EMAIL.to_owned()),
        (other, format!("{other}@example.com")),
    ] {
        sqlx::query(
            "INSERT INTO identity_users(id,google_subject,email,name) VALUES($1,$2,$3,'u')",
        )
        .bind(id)
        .bind(id.to_string())
        .bind(email)
        .execute(&pool)
        .await
        .unwrap();
    }
    let app = Router::new().nest("/blog", blog::routes(identity, pool.clone()));
    Ctx {
        admin,
        schema,
        pool,
        app,
        crypto,
        client,
        root,
        other,
    }
}

impl Ctx {
    async fn finish(self) {
        self.pool.close().await;
        self.admin
            .execute(sqlx::AssertSqlSafe(format!(
                "DROP SCHEMA {} CASCADE",
                self.schema
            )))
            .await
            .unwrap();
    }

    async fn token(&self, user: Uuid) -> String {
        let grant = Uuid::new_v4();
        sqlx::query("INSERT INTO identity_grants(id,user_id,sso_client_id,scopes,expires_at) VALUES($1,$2,$3,ARRAY['profile'],now()+interval '1 hour')")
            .bind(grant).bind(user).bind(self.client).execute(&self.pool).await.unwrap();
        let now = chrono::Utc::now().timestamp();
        self.crypto
            .sign(&AccessClaims {
                iss: "https://sso.example".into(),
                sub: user,
                aud: "https://sso.example".into(),
                client_id: CLIENT_ID.into(),
                scope: "profile".into(),
                iat: now,
                exp: now + 900,
                jti: Uuid::new_v4(),
                grant_id: grant,
                is_system_root: false,
            })
            .unwrap()
    }

    async fn call(
        &self,
        user: Option<Uuid>,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut req = Request::builder().method(method).uri(uri);
        if let Some(user) = user {
            req = req.header(
                header::AUTHORIZATION,
                format!("Bearer {}", self.token(user).await),
            );
        }
        let body = match body {
            Some(v) => {
                req = req.header(header::CONTENT_TYPE, "application/json");
                Body::from(v.to_string())
            }
            None => Body::empty(),
        };
        let res = self
            .app
            .clone()
            .oneshot(req.body(body).unwrap())
            .await
            .unwrap();
        let status = res.status();
        let bytes = axum::body::to_bytes(res.into_body(), BODY_LIMIT)
            .await
            .unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    /// Request as the system-root user.
    async fn as_root(&self, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        self.call(Some(self.root), method, uri, body).await
    }

    async fn anon_get(&self, uri: &str) -> (StatusCode, Value) {
        self.call(None, Method::GET, uri, None).await
    }

    async fn create(&self, payload: Value) -> Value {
        let (status, body) = self.as_root(Method::POST, ADMIN_POSTS, Some(payload)).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body
    }

    async fn share(&self, id: &str, ttl: Option<i64>) -> (StatusCode, Value) {
        let body = ttl.map(|t| json!({"ttl_minutes": t}));
        self.as_root(Method::POST, &format!("{ADMIN_POSTS}/{id}/share"), body)
            .await
    }

    async fn expire_share(&self, id: &str) {
        sqlx::query(
            "UPDATE blog_posts SET share_expires_at = now() - interval '1 minute' WHERE id = $1",
        )
        .bind(Uuid::parse_str(id).unwrap())
        .execute(&self.pool)
        .await
        .unwrap();
    }
}

fn public_post(title: &str, status: &str) -> Value {
    json!({"title": title, "body": "Body text", "short_description": "short",
           "tags": ["rust"], "visibility": VISIBILITY_PUBLIC, "status": status})
}

fn private_post(title: &str) -> Value {
    json!({"title": title, "body": "Secret body", "short_description": "short",
           "tags": [], "visibility": VISIBILITY_PRIVATE})
}

fn id_of(post: &Value) -> String {
    post["id"].as_str().unwrap().to_owned()
}

fn token_of(share: &Value) -> String {
    share["token"].as_str().unwrap().to_owned()
}

macro_rules! blog_test {
    ($name:ident, |$c:ident| $body:block) => {
        #[tokio::test]
        #[ignore = "requires BLOG_TEST_DATABASE_URL pointing to disposable PostgreSQL"]
        async fn $name() {
            let $c = setup().await;
            $body
            $c.finish().await;
        }
    };
}

// ---------- authorization ----------

blog_test!(admin_endpoints_require_bearer_token, |c| {
    let (status, body) = c.call(None, Method::GET, ADMIN_POSTS, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({"error": "invalid_token"}));
    let (status, body) = c
        .call(None, Method::POST, ADMIN_POSTS, Some(private_post("t")))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({"error": "invalid_token"}));
});

blog_test!(admin_endpoints_forbid_non_root_user, |c| {
    let (status, body) = c.call(Some(c.other), Method::GET, ADMIN_POSTS, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, json!({"error": "forbidden"}));
    let (status, body) = c
        .call(
            Some(c.other),
            Method::POST,
            ADMIN_POSTS,
            Some(private_post("t")),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, json!({"error": "forbidden"}));
});

blog_test!(admin_endpoints_succeed_for_root, |c| {
    let (status, _) = c.as_root(Method::GET, ADMIN_POSTS, None).await;
    assert_eq!(status, StatusCode::OK);
});

// ---------- create ----------

blog_test!(create_public_post_echoes_status_and_has_no_share, |c| {
    let post = c.create(public_post("Hello", STATUS_DRAFT)).await;
    assert_eq!(post["status"], STATUS_DRAFT);
    assert_eq!(post["share"], Value::Null);
    assert_eq!(post["title"], "Hello");
});

blog_test!(create_private_post_nulls_status_even_if_sent, |c| {
    let mut payload = private_post("Mine");
    payload["status"] = json!(STATUS_PUBLISHED);
    let post = c.create(payload).await;
    assert_eq!(post["status"], Value::Null);
});

blog_test!(public_post_without_status_is_rejected, |c| {
    let mut payload = public_post("No status", STATUS_DRAFT);
    payload.as_object_mut().unwrap().remove("status");
    let (status, body) = c.as_root(Method::POST, ADMIN_POSTS, Some(payload)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["errors"]["status"], "required");
});

// ---------- validation ----------

async fn create_error(c: &Ctx, mutate: impl FnOnce(&mut Value)) -> Value {
    let mut payload = private_post("ok");
    mutate(&mut payload);
    let (status, body) = c.as_root(Method::POST, ADMIN_POSTS, Some(payload)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    body["errors"].clone()
}

blog_test!(validation_title_and_body, |c| {
    assert_eq!(
        create_error(&c, |p| p["title"] = json!("")).await["title"],
        "required"
    );
    let long = "a".repeat(TITLE_MAX + 1);
    assert_eq!(
        create_error(&c, |p| p["title"] = json!(long)).await["title"],
        "too_long"
    );
    assert_eq!(
        create_error(&c, |p| p["body"] = json!("")).await["body"],
        "required"
    );
});

blog_test!(validation_tags, |c| {
    let many: Vec<String> = (0..=TAGS_MAX).map(|i| format!("tag{i}")).collect();
    assert_eq!(many.len(), TAGS_MAX + 1);
    assert_eq!(
        create_error(&c, |p| p["tags"] = json!(many)).await["tags"],
        "too_many"
    );
    assert_eq!(
        create_error(&c, |p| p["tags"] = json!(["bad tag!"])).await["tags"],
        "invalid"
    );
});

blog_test!(tags_are_lowercased_trimmed_and_deduplicated, |c| {
    let mut payload = private_post("Tags");
    payload["tags"] = json!(["  Rust ", "rust", "RUST", "Web"]);
    let post = c.create(payload).await;
    assert_eq!(post["tags"], json!(["rust", "web"]));
});

// ---------- update / delete ----------

blog_test!(put_replaces_all_fields, |c| {
    let created = c.create(public_post("Old", STATUS_DRAFT)).await;
    let id = id_of(&created);
    let replacement = json!({"title": "New", "body": "New body", "short_description": "new short",
        "tags": ["a", "b"], "visibility": VISIBILITY_PUBLIC, "status": STATUS_PUBLISHED});
    let (status, body) = c
        .as_root(
            Method::PUT,
            &format!("{ADMIN_POSTS}/{id}"),
            Some(replacement),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, got) = c
        .as_root(Method::GET, &format!("{ADMIN_POSTS}/{id}"), None)
        .await;
    assert_eq!(got["title"], "New");
    assert_eq!(got["body"], "New body");
    assert_eq!(got["short_description"], "new short");
    assert_eq!(got["tags"], json!(["a", "b"]));
    assert_eq!(got["status"], STATUS_PUBLISHED);
});

blog_test!(delete_returns_204_then_404, |c| {
    let id = id_of(&c.create(private_post("Gone")).await);
    let uri = format!("{ADMIN_POSTS}/{id}");
    let (status, _) = c.as_root(Method::DELETE, &uri, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = c.as_root(Method::GET, &uri, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body, json!({"error": "not_found"}));
});

blog_test!(non_uuid_id_is_not_found, |c| {
    let (status, _) = c
        .as_root(Method::GET, &format!("{ADMIN_POSTS}/not-a-uuid"), None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
});

// ---------- public reads ----------

blog_test!(
    public_list_has_only_published_public_posts_newest_first_without_body,
    |c| {
        let first = id_of(&c.create(public_post("First", STATUS_PUBLISHED)).await);
        let second = id_of(&c.create(public_post("Second", STATUS_PUBLISHED)).await);
        c.create(public_post("Draft", STATUS_DRAFT)).await;
        c.create(private_post("Private")).await;
        let (status, body) = c.anon_get(PUBLIC_POSTS).await;
        assert_eq!(status, StatusCode::OK);
        let items = body
            .as_array()
            .cloned()
            .or_else(|| body["items"].as_array().cloned())
            .expect("list");
        let ids: Vec<&str> = items.iter().map(|p| p["id"].as_str().unwrap()).collect();
        assert_eq!(ids, vec![second.as_str(), first.as_str()]);
        assert!(items.iter().all(|p| p.get("body").is_none()));
    }
);

blog_test!(public_list_filters_by_tag, |c| {
    let mut rust = public_post("Rusty", STATUS_PUBLISHED);
    rust["tags"] = json!(["rust"]);
    let mut web = public_post("Webby", STATUS_PUBLISHED);
    web["tags"] = json!(["web"]);
    let rust_id = id_of(&c.create(rust).await);
    c.create(web).await;
    let (status, body) = c.anon_get(&format!("{PUBLIC_POSTS}?tag=rust")).await;
    assert_eq!(status, StatusCode::OK);
    let items = body
        .as_array()
        .cloned()
        .or_else(|| body["items"].as_array().cloned())
        .expect("list");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["id"], rust_id);
});

blog_test!(public_detail_hides_draft_and_private, |c| {
    let published = id_of(&c.create(public_post("Live", STATUS_PUBLISHED)).await);
    let draft = id_of(&c.create(public_post("Draft", STATUS_DRAFT)).await);
    let private = id_of(&c.create(private_post("Private")).await);
    let (status, body) = c.anon_get(&format!("{PUBLIC_POSTS}/{published}")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["body"], "Body text");
    for id in [draft, private] {
        let (status, body) = c.anon_get(&format!("{PUBLIC_POSTS}/{id}")).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body, json!({"error": "not_found"}));
    }
});

// ---------- share links ----------

blog_test!(share_private_post_returns_token_expiry_and_path, |c| {
    let id = id_of(&c.create(private_post("Share me")).await);
    let before = chrono::Utc::now();
    let (status, body) = c.share(&id, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let token = token_of(&body);
    assert_eq!(token.len(), TOKEN_HEX_LEN);
    assert!(token.chars().all(|ch| ch.is_ascii_hexdigit()));
    assert_eq!(body["path"], format!("/shared/{token}"));
    let expires =
        chrono::DateTime::parse_from_rfc3339(body["expires_at"].as_str().unwrap()).unwrap();
    let drift =
        (expires.with_timezone(&chrono::Utc) - before).num_seconds() - DEFAULT_TTL_MINUTES * 60;
    assert!(drift.abs() < 60, "expires_at off by {drift}s");
});

blog_test!(share_rejects_out_of_range_ttl, |c| {
    let id = id_of(&c.create(private_post("TTL")).await);
    for ttl in [0, TTL_MAX_MINUTES + 1] {
        let (status, body) = c.share(&id, Some(ttl)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "ttl {ttl}");
        assert_eq!(body["errors"]["ttl_minutes"], "out_of_range");
    }
});

blog_test!(share_public_post_conflicts, |c| {
    let id = id_of(&c.create(public_post("Public", STATUS_PUBLISHED)).await);
    let (status, body) = c.share(&id, None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body, json!({"error": "post_not_private"}));
});

blog_test!(shared_link_ok_before_expiry_and_gone_after, |c| {
    let id = id_of(&c.create(private_post("Timed")).await);
    let (_, share) = c.share(&id, Some(5)).await;
    let uri = format!("{SHARED}/{}", token_of(&share));
    let (status, body) = c.anon_get(&uri).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["body"], "Secret body");
    c.expire_share(&id).await;
    let (status, body) = c.anon_get(&uri).await;
    assert_eq!(status, StatusCode::GONE);
    assert_eq!(body, json!({"error": "share_expired"}));
});

blog_test!(unknown_share_token_is_not_found, |c| {
    let (status, _) = c
        .anon_get(&format!("{SHARED}/{}", "0".repeat(TOKEN_HEX_LEN)))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
});

blog_test!(resharing_rotates_token, |c| {
    let id = id_of(&c.create(private_post("Rotate")).await);
    let (_, first) = c.share(&id, None).await;
    let (_, second) = c.share(&id, None).await;
    assert_ne!(token_of(&first), token_of(&second));
    let (status, _) = c.anon_get(&format!("{SHARED}/{}", token_of(&first))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = c.anon_get(&format!("{SHARED}/{}", token_of(&second))).await;
    assert_eq!(status, StatusCode::OK);
});

blog_test!(revoking_share_invalidates_token, |c| {
    let id = id_of(&c.create(private_post("Revoke")).await);
    let (_, share) = c.share(&id, None).await;
    let (status, _) = c
        .as_root(Method::DELETE, &format!("{ADMIN_POSTS}/{id}/share"), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = c.anon_get(&format!("{SHARED}/{}", token_of(&share))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
});

blog_test!(making_shared_post_public_clears_share, |c| {
    let id = id_of(&c.create(private_post("Flip")).await);
    let (_, share) = c.share(&id, None).await;
    let flipped = public_post("Flip", STATUS_PUBLISHED);
    let (status, body) = c
        .as_root(Method::PUT, &format!("{ADMIN_POSTS}/{id}"), Some(flipped))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["share"], Value::Null);
    let (status, _) = c.anon_get(&format!("{SHARED}/{}", token_of(&share))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
});
