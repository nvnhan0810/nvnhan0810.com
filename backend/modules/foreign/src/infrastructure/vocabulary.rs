use crate::domain::dictionary::Entry;
use serde::Serialize;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;
#[derive(Serialize, sqlx::FromRow)]
pub struct Vocabulary {
    pub id: i64,
    pub word: String,
    pub entry: serde_json::Value,
    pub created_at: String,
}
pub async fn save_tx(
    tx: &mut Transaction<'_, Postgres>,
    user: Uuid,
    entry: &Entry,
) -> Result<i64, sqlx::Error> {
    // First saved dictionary data wins; saving again never overwrites a curated/shared entry.
    let dictionary_id: i64 = sqlx::query_scalar("INSERT INTO foreign_dictionary_entries(word,payload) VALUES($1,$2) ON CONFLICT(word) DO UPDATE SET word=EXCLUDED.word RETURNING id")
        .bind(&entry.word).bind(serde_json::to_value(entry).expect("entry serialization")).fetch_one(&mut **tx).await?;
    sqlx::query_scalar("INSERT INTO foreign_vocabularies(user_id,dictionary_entry_id) VALUES($1,$2) ON CONFLICT(user_id,dictionary_entry_id) DO UPDATE SET user_id=EXCLUDED.user_id RETURNING id")
        .bind(user).bind(dictionary_id).fetch_one(&mut **tx).await
}
pub async fn save(pool: &PgPool, user: Uuid, entry: &Entry) -> Result<i64, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let id = save_tx(&mut tx, user, entry).await?;
    tx.commit().await?;
    Ok(id)
}
pub async fn list(
    pool: &PgPool,
    user: Uuid,
    q: &str,
    before: i64,
) -> Result<Vec<Vocabulary>, sqlx::Error> {
    sqlx::query_as("SELECT v.id,e.word,COALESCE(v.entry_override,e.payload) AS entry,v.created_at::text AS created_at FROM foreign_vocabularies v JOIN foreign_dictionary_entries e ON e.id=v.dictionary_entry_id WHERE v.user_id=$1 AND v.id < $2 AND ($3='' OR strpos(e.word,lower($3))>0) ORDER BY v.id DESC LIMIT 31")
        .bind(user).bind(before).bind(q).fetch_all(pool).await
}
#[derive(Serialize, sqlx::FromRow)]
pub struct Unclassified {
    pub kind: String,
    pub id: i64,
    pub word: String,
    #[serde(skip)]
    pub total: i64,
}
/// Words first, then phrases, each by id. `total` counts all matches, ignoring `limit`.
pub async fn unclassified(
    pool: &PgPool,
    user: Uuid,
    limit: i64,
) -> Result<Vec<Unclassified>, sqlx::Error> {
    sqlx::query_as(
        r#"SELECT kind, id, word, count(*) OVER() AS total FROM (
            SELECT 'word' AS kind, v.id, e.word
            FROM foreign_vocabularies v
            JOIN foreign_dictionary_entries e ON e.id = v.dictionary_entry_id
            WHERE v.user_id = $1
              AND (COALESCE(v.entry_override, e.payload)->>'topic' = ANY($4::text[])) IS NOT TRUE
              AND ($3::jsonb ->> btrim(e.metadata->>'group')) IS NULL
            UNION ALL
            SELECT 'phrase', p.id, p.phrase FROM foreign_phrases p
            WHERE p.user_id = $1 AND (p.payload->>'topic' = ANY($4::text[])) IS NOT TRUE
        ) items ORDER BY kind DESC, id LIMIT $2"#,
    )
    .bind(user)
    .bind(limit)
    .bind(crate::domain::topics::enrichment_topics())
    .bind(crate::domain::topics::TOPICS.as_slice())
    .fetch_all(pool)
    .await
}
pub enum Kind {
    Word,
    Phrase,
}
pub struct Classification {
    pub kind: Kind,
    pub id: i64,
    pub topic: String,
    pub level: String,
}
/// All or nothing: returns `false`, changing nothing, if any item is not owned by `user`.
pub async fn classify(
    pool: &PgPool,
    user: Uuid,
    items: &[Classification],
) -> Result<bool, sqlx::Error> {
    let mut tx = pool.begin().await?;
    for item in items {
        // Words are classified per user; the shared dictionary stays untouched.
        let sql = match item.kind {
            Kind::Word => {
                "UPDATE foreign_vocabularies v SET entry_override=COALESCE(v.entry_override,e.payload) || jsonb_build_object('topic',$3::text,'level',$4::text),updated_at=now() FROM foreign_dictionary_entries e WHERE e.id=v.dictionary_entry_id AND v.id=$1 AND v.user_id=$2"
            }
            Kind::Phrase => {
                "UPDATE foreign_phrases SET payload=payload || jsonb_build_object('topic',$3::text,'level',$4::text),updated_at=now() WHERE id=$1 AND user_id=$2"
            }
        };
        let result = sqlx::query(sql)
            .bind(item.id)
            .bind(user)
            .bind(&item.topic)
            .bind(&item.level)
            .execute(&mut *tx)
            .await?;
        if result.rows_affected() != 1 {
            return Ok(false);
        }
    }
    tx.commit().await?;
    Ok(true)
}
