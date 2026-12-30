//! Use cases of topic-based learning. Each runs in one transaction holding the
//! user's lock, so steps stay consistent and points are granted only once.
use crate::{
    domain::{
        games,
        topic_learning::{self as rules, Card, ItemKey, ItemKind, Question, Status},
        topics::TOPICS,
    },
    infrastructure::{
        practice,
        topic_learning::{self as store, Item, Outcome, Step},
    },
};
use serde_json::{Value, json};
use sqlx::{PgPool, Postgres, Transaction};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug)]
pub enum Error {
    TopicNotFound,
    StepNotFound,
    StepLocked,
    AttemptNotFound,
    AttemptCompleted,
    AlreadyAnswered,
    InvalidAnswer,
    NotEnoughWords,
    Database(sqlx::Error),
    CorruptState(serde_json::Error),
}
impl From<sqlx::Error> for Error {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}
impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Self::CorruptState(error)
    }
}

async fn begin(pool: &PgPool, owner: Uuid) -> Result<Transaction<'static, Postgres>, Error> {
    let mut tx = pool.begin().await?;
    store::lock(&mut tx, owner).await?;
    Ok(tx)
}
/// Bring the steps up to date with the user's items and return both.
async fn sync(
    tx: &mut Transaction<'static, Postgres>,
    owner: Uuid,
) -> Result<(Vec<Item>, Vec<Step>), Error> {
    let items = store::items(tx, owner).await?;
    let steps = store::steps(tx, owner).await?;
    let placements: Vec<_> = items
        .iter()
        .map(|item| (item.key, rules::placement(&item.entry)))
        .collect();
    let current: Vec<_> = steps
        .iter()
        .map(|step| rules::PlanStep {
            id: step.id,
            placement: step.placement,
            passed: step.passed(),
            items: step.items.clone(),
        })
        .collect();
    let plan = rules::plan(&placements, &current);
    // Always applied: deleting items can leave a step empty without a plan.
    store::apply(tx, owner, &plan).await?;
    let steps = store::steps(tx, owner).await?;
    Ok((items, steps))
}
fn today() -> i64 {
    rules::local_day(games::now() as i64)
}

struct StepView<'a> {
    step: &'a Step,
    number: usize,
    status: Status,
    strength: i32,
}
impl StepView<'_> {
    fn needs_review(&self) -> bool {
        rules::needs_review(self.step.passed(), self.strength)
    }
    fn best_score(&self) -> Option<i32> {
        self.step.history.iter().map(|c| c.score).max()
    }
}
/// The steps of one topic with their derived state, in step order.
fn topic_steps<'a>(steps: &'a [Step], topic: &str, today: i64) -> Vec<StepView<'a>> {
    let steps: Vec<&Step> = steps
        .iter()
        .filter(|step| step.placement.topic == topic)
        .collect();
    let passed: Vec<bool> = steps.iter().map(|step| step.passed()).collect();
    steps
        .into_iter()
        .zip(rules::statuses(&passed))
        .enumerate()
        .map(|(index, (step, status))| {
            let strength = match step.history.last() {
                Some(last) if step.passed() => {
                    rules::strength(last.score, rules::local_day(last.completed_at), today)
                }
                _ => 0,
            };
            StepView {
                step,
                number: index + 1,
                status,
                strength,
            }
        })
        .collect()
}
fn progress(views: &[StepView]) -> i32 {
    rules::progress(&views.iter().map(|v| v.strength).collect::<Vec<_>>())
}

pub async fn overview(pool: &PgPool, owner: Uuid) -> Result<Value, Error> {
    let mut tx = begin(pool, owner).await?;
    let (items, steps) = sync(&mut tx, owner).await?;
    let (points, completed) = store::activity(&mut tx, owner).await?;
    tx.commit().await?;
    let today = today();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    let mut unclassified = 0;
    for item in &items {
        match rules::placement(&item.entry) {
            Some(placement) => *counts.entry(placement.topic).or_default() += 1,
            None => unclassified += 1,
        }
    }
    let topics: Vec<Value> = TOPICS
        .into_iter()
        .filter_map(|topic| {
            let item_count = *counts.get(topic)?;
            let views = topic_steps(&steps, topic, today);
            Some(json!({
                "topic": topic,
                "item_count": item_count,
                "steps_total": views.len(),
                "steps_passed": views.iter().filter(|v| v.step.passed()).count(),
                "progress": progress(&views),
                "needs_review": views.iter().any(StepView::needs_review),
            }))
        })
        .collect();
    let days: Vec<i64> = completed.into_iter().map(rules::local_day).collect();
    Ok(json!({
        "streak": rules::streak(&days, today),
        "points": points,
        "unclassified_count": unclassified,
        "topics": topics,
    }))
}

pub async fn topic(pool: &PgPool, owner: Uuid, slug: &str) -> Result<Value, Error> {
    let slug = rules::topic_slug(slug).ok_or(Error::TopicNotFound)?;
    let mut tx = begin(pool, owner).await?;
    let (_, steps) = sync(&mut tx, owner).await?;
    tx.commit().await?;
    let views = topic_steps(&steps, slug, today());
    let rows: Vec<Value> = views
        .iter()
        .map(|view| {
            json!({
                "id": view.step.id,
                "number": view.number,
                "level": view.step.placement.level.as_str(),
                "item_count": view.step.items.len(),
                "status": view.status,
                "best_score": view.best_score(),
                "strength": view.strength,
                "needs_review": view.needs_review(),
                "attempts": view.step.history.len(),
            })
        })
        .collect();
    Ok(json!({"topic": slug, "progress": progress(&views), "steps": rows}))
}

/// The step, if it belongs to the user and topic and is unlocked.
fn unlocked<'a>(steps: &'a [Step], topic: &str, id: i64) -> Result<StepView<'a>, Error> {
    let view = topic_steps(steps, topic, today())
        .into_iter()
        .find(|view| view.step.id == id)
        .ok_or(Error::StepNotFound)?;
    if view.status == Status::Locked {
        return Err(Error::StepLocked);
    }
    Ok(view)
}
fn entries(items: &[Item]) -> HashMap<ItemKey, &Value> {
    items.iter().map(|item| (item.key, &item.entry)).collect()
}

pub async fn step(pool: &PgPool, owner: Uuid, slug: &str, id: i64) -> Result<Value, Error> {
    let slug = rules::topic_slug(slug).ok_or(Error::TopicNotFound)?;
    let mut tx = begin(pool, owner).await?;
    let (items, steps) = sync(&mut tx, owner).await?;
    tx.commit().await?;
    let view = unlocked(&steps, slug, id)?;
    let entries = entries(&items);
    let rows: Vec<Value> = view
        .step
        .items
        .iter()
        .filter_map(|key| {
            let entry = entries.get(key)?;
            Some(json!({"kind": key.kind, "id": key.id, "reveal": rules::step_reveal(entry)}))
        })
        .collect();
    Ok(json!({
        "id": id,
        "topic": slug,
        "number": view.number,
        "level": view.step.placement.level.as_str(),
        "items": rows,
    }))
}

pub async fn start(pool: &PgPool, owner: Uuid, slug: &str, id: i64) -> Result<Value, Error> {
    let slug = rules::topic_slug(slug).ok_or(Error::TopicNotFound)?;
    let mut tx = begin(pool, owner).await?;
    let (items, steps) = sync(&mut tx, owner).await?;
    let view = unlocked(&steps, slug, id)?;
    let pool_cards: Vec<Card> = items
        .iter()
        .map(|item| Card::new(item.key, &item.entry))
        .collect();
    let step_cards = pool_cards
        .iter()
        .filter(|card| view.step.items.contains(&card.key))
        .cloned()
        .collect();
    let questions = rules::questions(step_cards, &pool_cards).ok_or(Error::NotEnoughWords)?;
    let public: Vec<Value> = questions
        .iter()
        .enumerate()
        .map(|(index, q)| {
            json!({"index": index, "type": q.kind, "prompt": q.prompt, "options": q.options})
        })
        .collect();
    let attempt_id = store::replace_attempt(
        &mut tx,
        owner,
        id,
        view.step.history.len() as i32 + 1,
        &serde_json::to_value(&questions)?,
        questions.len() as i32,
    )
    .await?;
    tx.commit().await?;
    Ok(json!({"attempt_id": attempt_id, "total": public.len(), "questions": public}))
}

/// Score a finished attempt and describe where the user can go next.
async fn finish(
    tx: &mut Transaction<'static, Postgres>,
    owner: Uuid,
    attempt_id: i64,
    step_id: Option<i64>,
    correct: i32,
    total: i32,
) -> Result<Value, Error> {
    let steps = store::steps(tx, owner).await?;
    let previous = steps
        .iter()
        .find(|step| Some(step.id) == step_id)
        .map_or(0, |step| step.history.len());
    let attempt_number = previous as i32 + 1;
    let score = rules::score(correct, total);
    let outcome = Outcome {
        attempt_number,
        score,
        passed: rules::passes(score),
        points: rules::points(correct, total, attempt_number),
    };
    store::complete(tx, attempt_id, &outcome).await?;
    let (_, steps) = sync(tx, owner).await?;
    let mut best_score = score;
    let mut next_step_id = None;
    if let Some(step) = steps.iter().find(|step| Some(step.id) == step_id) {
        let views = topic_steps(&steps, step.placement.topic, today());
        if let Some(index) = views.iter().position(|view| view.step.id == step.id) {
            best_score = views[index].best_score().unwrap_or(score);
            next_step_id = views
                .get(index + 1)
                .filter(|next| next.status != Status::Locked)
                .map(|next| next.step.id);
        }
    }
    let (_, completed) = store::activity(tx, owner).await?;
    let days: Vec<i64> = completed.into_iter().map(rules::local_day).collect();
    Ok(json!({
        "score": outcome.score,
        "passed": outcome.passed,
        "points": outcome.points,
        "attempt_number": outcome.attempt_number,
        "best_score": best_score,
        "next_step_id": next_step_id,
        "streak": rules::streak(&days, today()),
    }))
}

pub async fn answer(
    pool: &PgPool,
    owner: Uuid,
    attempt_id: i64,
    question: i64,
    option: i64,
) -> Result<Value, Error> {
    let mut tx = begin(pool, owner).await?;
    let attempt = store::attempt(&mut tx, owner, attempt_id)
        .await?
        .ok_or(Error::AttemptNotFound)?;
    if attempt.completed {
        return Err(Error::AttemptCompleted);
    }
    let mut questions: Vec<Question> = serde_json::from_value(attempt.state)?;
    let option = usize::try_from(option).map_err(|_| Error::InvalidAnswer)?;
    let current = usize::try_from(question)
        .ok()
        .and_then(|index| questions.get_mut(index))
        .filter(|q| option < q.options.len())
        .ok_or(Error::InvalidAnswer)?;
    if current.chosen.is_some() {
        return Err(Error::AlreadyAnswered);
    }
    current.chosen = Some(option);
    let is_correct = option == current.answer;
    let correct_option = current.answer;
    let reveal = current.reveal.clone();
    // A word deleted meanwhile is simply not rated.
    if !is_correct && current.item.kind == ItemKind::Word {
        practice::rate(&mut tx, owner, current.item.id, rules::FORGOT_LEVEL).await?;
    }
    let correct = attempt.correct + i32::from(is_correct);
    let answered = questions.iter().filter(|q| q.chosen.is_some()).count();
    let total = questions.len();
    store::save_progress(
        &mut tx,
        attempt_id,
        &serde_json::to_value(&questions)?,
        correct,
    )
    .await?;
    let result = if answered == total {
        Some(
            finish(
                &mut tx,
                owner,
                attempt_id,
                attempt.step_id,
                correct,
                total as i32,
            )
            .await?,
        )
    } else {
        None
    };
    tx.commit().await?;
    Ok(json!({
        "correct": is_correct,
        "correct_option": correct_option,
        "reveal": reveal,
        "answered": answered,
        "total": total,
        "result": result,
    }))
}
