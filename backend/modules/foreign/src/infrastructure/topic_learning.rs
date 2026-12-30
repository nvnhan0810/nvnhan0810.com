//! SQL for topic steps and quiz attempts.
use crate::domain::topic_learning::{
    ItemKey, ItemKind, Level, Placement, Plan, Target, topic_slug,
};
use serde_json::Value;
use sqlx::PgConnection;
use std::collections::HashMap;
use uuid::Uuid;

pub struct Item {
    pub key: ItemKey,
    pub entry: Value,
}
pub struct Completion {
    pub score: i32,
    pub passed: bool,
    pub completed_at: i64,
}
pub struct Step {
    pub id: i64,
    pub placement: Placement,
    pub items: Vec<ItemKey>,
    /// Completed attempts, oldest first.
    pub history: Vec<Completion>,
}
impl Step {
    pub fn passed(&self) -> bool {
        self.history.iter().any(|completion| completion.passed)
    }
}
pub struct Attempt {
    pub step_id: Option<i64>,
    pub state: Value,
    pub correct: i32,
    pub completed: bool,
}
pub struct Outcome {
    pub attempt_number: i32,
    pub score: i32,
    pub passed: bool,
    pub points: i32,
}

/// Serializes every step change and answer of one user until the transaction ends.
pub async fn lock(connection: &mut PgConnection, owner: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 31003102))")
        .bind(owner.to_string())
        .execute(connection)
        .await?;
    Ok(())
}
/// All words and phrases of the user. Rows are key-share locked so they cannot
/// be deleted while being assigned to steps.
pub async fn items(connection: &mut PgConnection, owner: Uuid) -> Result<Vec<Item>, sqlx::Error> {
    let words: Vec<(i64, Value)> = sqlx::query_as(
        r#"SELECT v.id,
            CASE WHEN effective.entry->>'topic' = ANY($4::text[]) THEN effective.entry
                 ELSE effective.entry || jsonb_strip_nulls(jsonb_build_object(
                     'topic', $2::jsonb ->> btrim(e.metadata->>'group'),
                     'level', COALESCE(effective.entry->>'level',
                                       $3::jsonb ->> btrim(e.metadata->>'level'))
                 )) END
           FROM foreign_vocabularies v
           JOIN foreign_dictionary_entries e ON e.id = v.dictionary_entry_id
           CROSS JOIN LATERAL (SELECT COALESCE(v.entry_override, e.payload) AS entry) effective
           WHERE v.user_id = $1 ORDER BY v.id FOR KEY SHARE OF v"#,
    )
    .bind(owner)
    .bind(crate::domain::topics::enrichment_topics())
    .bind(crate::domain::topics::enrichment_levels())
    .bind(crate::domain::topics::TOPICS.as_slice())
    .fetch_all(&mut *connection)
    .await?;
    let phrases: Vec<(i64, Value)> = sqlx::query_as(
        "SELECT id, payload FROM foreign_phrases WHERE user_id = $1 ORDER BY id FOR KEY SHARE",
    )
    .bind(owner)
    .fetch_all(connection)
    .await?;
    let item = |kind| {
        move |(id, entry)| Item {
            key: ItemKey { kind, id },
            entry,
        }
    };
    Ok(words
        .into_iter()
        .map(item(ItemKind::Word))
        .chain(phrases.into_iter().map(item(ItemKind::Phrase)))
        .collect())
}
/// Steps of the user in step order (level, then id).
pub async fn steps(connection: &mut PgConnection, owner: Uuid) -> Result<Vec<Step>, sqlx::Error> {
    let rows: Vec<(i64, String, String)> =
        sqlx::query_as("SELECT id, topic, level FROM foreign_topic_steps WHERE user_id = $1")
            .bind(owner)
            .fetch_all(&mut *connection)
            .await?;
    let members: Vec<(i64, Option<i64>, Option<i64>)> = sqlx::query_as("SELECT i.step_id, i.vocabulary_id, i.phrase_id FROM foreign_topic_step_items i JOIN foreign_topic_steps s ON s.id = i.step_id WHERE s.user_id = $1 ORDER BY i.vocabulary_id, i.phrase_id")
        .bind(owner)
        .fetch_all(&mut *connection)
        .await?;
    let completions: Vec<(i64, i32, bool, i64)> = sqlx::query_as("SELECT step_id, score, passed, FLOOR(EXTRACT(EPOCH FROM completed_at))::BIGINT FROM foreign_topic_attempts WHERE user_id = $1 AND step_id IS NOT NULL AND completed_at IS NOT NULL ORDER BY completed_at, id")
        .bind(owner)
        .fetch_all(connection)
        .await?;
    let mut items: HashMap<i64, Vec<ItemKey>> = HashMap::new();
    for (step, vocabulary, phrase) in members {
        let key = vocabulary
            .map(|id| ItemKey {
                kind: ItemKind::Word,
                id,
            })
            .or(phrase.map(|id| ItemKey {
                kind: ItemKind::Phrase,
                id,
            }));
        items.entry(step).or_default().extend(key);
    }
    let mut history: HashMap<i64, Vec<Completion>> = HashMap::new();
    for (step, score, passed, completed_at) in completions {
        history.entry(step).or_default().push(Completion {
            score,
            passed,
            completed_at,
        });
    }
    let mut steps: Vec<Step> = rows
        .into_iter()
        .filter_map(|(id, topic, level)| {
            Some(Step {
                id,
                placement: Placement {
                    topic: topic_slug(&topic)?,
                    level: Level::parse(&level)?,
                },
                items: items.remove(&id).unwrap_or_default(),
                history: history.remove(&id).unwrap_or_default(),
            })
        })
        .collect();
    steps.sort_by_key(|step| (step.placement.level, step.id));
    Ok(steps)
}
/// Persist a step plan and delete the steps left empty.
pub async fn apply(
    connection: &mut PgConnection,
    owner: Uuid,
    plan: &Plan,
) -> Result<(), sqlx::Error> {
    if !plan.remove.is_empty() {
        let ids = |kind| -> Vec<i64> {
            plan.remove
                .iter()
                .filter(|key| key.kind == kind)
                .map(|key| key.id)
                .collect()
        };
        sqlx::query("DELETE FROM foreign_topic_step_items WHERE vocabulary_id = ANY($1) OR phrase_id = ANY($2)")
            .bind(ids(ItemKind::Word))
            .bind(ids(ItemKind::Phrase))
            .execute(&mut *connection)
            .await?;
    }
    let mut created = Vec::with_capacity(plan.create.len());
    for placement in &plan.create {
        let id: i64 = sqlx::query_scalar("INSERT INTO foreign_topic_steps(user_id, topic, level) VALUES($1, $2, $3) RETURNING id")
            .bind(owner)
            .bind(placement.topic)
            .bind(placement.level.as_str())
            .fetch_one(&mut *connection)
            .await?;
        created.push(id);
    }
    for (key, target) in &plan.add {
        let step = match *target {
            Target::Existing(id) => id,
            Target::New(index) => created[index],
        };
        sqlx::query("INSERT INTO foreign_topic_step_items(step_id, vocabulary_id, phrase_id) VALUES($1, $2, $3)")
            .bind(step)
            .bind((key.kind == ItemKind::Word).then_some(key.id))
            .bind((key.kind == ItemKind::Phrase).then_some(key.id))
            .execute(&mut *connection)
            .await?;
    }
    sqlx::query("DELETE FROM foreign_topic_steps s WHERE s.user_id = $1 AND NOT EXISTS (SELECT 1 FROM foreign_topic_step_items i WHERE i.step_id = s.id)")
        .bind(owner)
        .execute(connection)
        .await?;
    Ok(())
}
/// Total points and the completion timestamps of every finished attempt,
/// including those whose step no longer exists.
pub async fn activity(
    connection: &mut PgConnection,
    owner: Uuid,
) -> Result<(i64, Vec<i64>), sqlx::Error> {
    let rows: Vec<(i32, i64)> = sqlx::query_as("SELECT points, FLOOR(EXTRACT(EPOCH FROM completed_at))::BIGINT FROM foreign_topic_attempts WHERE user_id = $1 AND completed_at IS NOT NULL")
        .bind(owner)
        .fetch_all(connection)
        .await?;
    Ok((
        rows.iter().map(|row| i64::from(row.0)).sum(),
        rows.iter().map(|row| row.1).collect(),
    ))
}
/// Store a new attempt in place of the user's unfinished one.
pub async fn replace_attempt(
    connection: &mut PgConnection,
    owner: Uuid,
    step_id: i64,
    attempt_number: i32,
    state: &Value,
    total: i32,
) -> Result<i64, sqlx::Error> {
    sqlx::query("DELETE FROM foreign_topic_attempts WHERE user_id = $1 AND completed_at IS NULL")
        .bind(owner)
        .execute(&mut *connection)
        .await?;
    sqlx::query_scalar("INSERT INTO foreign_topic_attempts(user_id, step_id, attempt_number, state, total) VALUES($1, $2, $3, $4, $5) RETURNING id")
        .bind(owner)
        .bind(step_id)
        .bind(attempt_number)
        .bind(state)
        .bind(total)
        .fetch_one(connection)
        .await
}
pub async fn attempt(
    connection: &mut PgConnection,
    owner: Uuid,
    id: i64,
) -> Result<Option<Attempt>, sqlx::Error> {
    let row: Option<(Option<i64>, Value, i32, bool)> = sqlx::query_as("SELECT step_id, state, correct, completed_at IS NOT NULL FROM foreign_topic_attempts WHERE id = $1 AND user_id = $2 FOR UPDATE")
        .bind(id)
        .bind(owner)
        .fetch_optional(connection)
        .await?;
    Ok(row.map(|(step_id, state, correct, completed)| Attempt {
        step_id,
        state,
        correct,
        completed,
    }))
}
pub async fn save_progress(
    connection: &mut PgConnection,
    id: i64,
    state: &Value,
    correct: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE foreign_topic_attempts SET state = $2, correct = $3 WHERE id = $1")
        .bind(id)
        .bind(state)
        .bind(correct)
        .execute(connection)
        .await?;
    Ok(())
}
pub async fn complete(
    connection: &mut PgConnection,
    id: i64,
    outcome: &Outcome,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE foreign_topic_attempts SET attempt_number = $2, score = $3, passed = $4, points = $5, completed_at = now() WHERE id = $1")
        .bind(id)
        .bind(outcome.attempt_number)
        .bind(outcome.score)
        .bind(outcome.passed)
        .bind(outcome.points)
        .execute(connection)
        .await?;
    Ok(())
}
