//! Migration and constraint tests for the blog module (need `BLOG_TEST_DATABASE_URL`).
//!
//! Assumed schema: table `blog_posts(id, visibility, status, ...)`; a public post must have a
//! non-NULL `status`. Migration files: `20261214000001_blog_posts.{up,down}.sql`.
use sqlx::{Executor, PgPool, postgres::PgPoolOptions};
use std::path::Path;
use uuid::Uuid;

const DB_ENV: &str = "BLOG_TEST_DATABASE_URL";
const UP: &str = include_str!("../migrations/20261214000001_blog_posts.up.sql");
const DOWN: &str = include_str!("../migrations/20261214000001_blog_posts.down.sql");
const TABLE: &str = "blog_posts";

/// Identity tables must exist first: `blog_posts.user_id` references `identity_users(id)`.
fn identity_migrations() -> Vec<String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../identity/migrations");
    let mut files: Vec<_> = std::fs::read_dir(dir)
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

struct Db {
    admin: PgPool,
    pool: PgPool,
    schema: String,
}

async fn connect() -> Db {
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
        .max_connections(2)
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
    for sql in identity_migrations() {
        pool.execute(sqlx::raw_sql(sqlx::AssertSqlSafe(sql)))
            .await
            .unwrap();
    }
    Db {
        admin,
        pool,
        schema,
    }
}

impl Db {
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

    async fn insert_user(&self) -> Uuid {
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO identity_users(id,google_subject,email,name) VALUES($1,$2,$3,'u')",
        )
        .bind(id)
        .bind(id.to_string())
        .bind(format!("{id}@example.com"))
        .execute(&self.pool)
        .await
        .unwrap();
        id
    }

    async fn table_exists(&self) -> bool {
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM information_schema.tables WHERE table_schema = $1 AND table_name = $2)")
            .bind(&self.schema)
            .bind(TABLE)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

#[tokio::test]
#[ignore = "requires BLOG_TEST_DATABASE_URL pointing to disposable PostgreSQL"]
async fn up_then_down_runs_cleanly() {
    let db = connect().await;
    db.pool.execute(sqlx::raw_sql(UP)).await.unwrap();
    assert!(db.table_exists().await);
    db.pool.execute(sqlx::raw_sql(DOWN)).await.unwrap();
    assert!(!db.table_exists().await);
    // Down drops only the blog table; identity tables stay.
    let identity_left: bool =
        sqlx::query_scalar("SELECT to_regclass('identity_users') IS NOT NULL")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert!(identity_left);
    // The migration can be re-applied after rollback.
    db.pool.execute(sqlx::raw_sql(UP)).await.unwrap();
    assert!(db.table_exists().await);
    db.finish().await;
}

#[tokio::test]
#[ignore = "requires BLOG_TEST_DATABASE_URL pointing to disposable PostgreSQL"]
async fn constraints_reject_public_post_with_null_status() {
    let db = connect().await;
    db.pool.execute(sqlx::raw_sql(UP)).await.unwrap();
    let user = db.insert_user().await;
    let insert = |visibility: &'static str, status: Option<&'static str>| {
        let pool = db.pool.clone();
        async move {
            sqlx::query("INSERT INTO blog_posts(id, user_id, title, body, visibility, status, created_at, updated_at) VALUES($1, $2, 't', 'b', $3, $4, now(), now())")
                .bind(Uuid::new_v4())
                .bind(user)
                .bind(visibility)
                .bind(status)
                .execute(&pool)
                .await
        }
    };
    let err = insert("public", None)
        .await
        .expect_err("public + NULL status must be rejected");
    assert!(
        err.as_database_error()
            .is_some_and(|e| e.is_check_violation()),
        "{err}"
    );
    insert("public", Some("draft"))
        .await
        .expect("public draft is valid");
    insert("private", None)
        .await
        .expect("private without status is valid");
    db.finish().await;
}
