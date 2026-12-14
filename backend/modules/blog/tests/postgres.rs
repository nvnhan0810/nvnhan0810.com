//! Migration and constraint tests for the blog module (need `BLOG_TEST_DATABASE_URL`).
//!
//! Assumed schema: table `blog_posts(id, visibility, status, ...)`; a public post must have a
//! non-NULL `status`. Migration files: `20261214000001_blog_posts.{up,down}.sql`.
use sqlx::{Executor, PgPool, postgres::PgPoolOptions};
use uuid::Uuid;

const DB_ENV: &str = "BLOG_TEST_DATABASE_URL";
const UP: &str = include_str!("../migrations/20261214000001_blog_posts.up.sql");
const DOWN: &str = include_str!("../migrations/20261214000001_blog_posts.down.sql");
const TABLE: &str = "blog_posts";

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
    let insert = |visibility: &'static str, status: Option<&'static str>| {
        let pool = db.pool.clone();
        async move {
            sqlx::query("INSERT INTO blog_posts(id, title, body, visibility, status) VALUES($1, 't', 'b', $2, $3)")
                .bind(Uuid::new_v4())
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
