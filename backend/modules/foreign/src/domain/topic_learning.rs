//! Pure rules of topic-based learning: step splitting, unlocking, scoring,
//! strength, streak and quiz building.
use super::{
    games,
    topics::{LEVELS, TOPICS},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};

pub const STEP_SIZE: usize = 6;
pub const PASS_SCORE: i32 = 80;
pub const REVIEW_STRENGTH: i32 = 60;
pub const OPTION_COUNT: usize = 4;
/// Memory level recorded for a word answered wrongly.
pub const FORGOT_LEVEL: i16 = 1;
const GRACE_DAYS: i64 = 7;
const DECAY_PERIOD_DAYS: i64 = 3;
const DECAY_PER_PERIOD: i64 = 10;
const PERFECT_BONUS: i32 = 10;
/// Asia/Ho_Chi_Minh is UTC+7 all year.
const LOCAL_OFFSET_SECONDS: i64 = 7 * 3600;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    Easy,
    Medium,
    Hard,
}
impl Level {
    const ALL: [Level; 3] = [Level::Easy, Level::Medium, Level::Hard];
    pub fn parse(value: &str) -> Option<Self> {
        LEVELS
            .iter()
            .position(|level| *level == value)
            .map(|i| Self::ALL[i])
    }
    pub fn as_str(self) -> &'static str {
        LEVELS[self as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    Word,
    Phrase,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ItemKey {
    pub kind: ItemKind,
    pub id: i64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Placement {
    pub topic: &'static str,
    pub level: Level,
}

pub fn topic_slug(value: &str) -> Option<&'static str> {
    TOPICS.into_iter().find(|topic| *topic == value)
}
/// Entries without a topic do not take part; a missing level means medium.
pub fn placement(entry: &Value) -> Option<Placement> {
    let topic = topic_slug(entry["topic"].as_str()?)?;
    let level = entry["level"]
        .as_str()
        .and_then(Level::parse)
        .unwrap_or(Level::Medium);
    Some(Placement { topic, level })
}

#[derive(Clone, Debug)]
pub struct PlanStep {
    pub id: i64,
    pub placement: Placement,
    pub passed: bool,
    pub items: Vec<ItemKey>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Existing(i64),
    /// Index into `Plan::create`.
    New(usize),
}
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub remove: Vec<ItemKey>,
    pub create: Vec<Placement>,
    pub add: Vec<(ItemKey, Target)>,
}
/// Changes that bring the stored steps in line with the current items.
/// Steps left without items are to be deleted by the caller.
pub fn plan(items: &[(ItemKey, Option<Placement>)], steps: &[PlanStep]) -> Plan {
    let current: HashMap<ItemKey, Option<Placement>> = items.iter().copied().collect();
    let mut plan = Plan::default();
    let mut assigned = BTreeSet::new();
    // Steps that may still receive items, with their size.
    let mut open: Vec<(Target, Placement, usize)> = Vec::new();
    let mut ordered: Vec<&PlanStep> = steps.iter().collect();
    ordered.sort_by_key(|step| step.id);
    for step in ordered {
        let mut size = 0;
        for key in &step.items {
            if current.get(key).copied().flatten() == Some(step.placement) {
                assigned.insert(*key);
                size += 1;
            } else {
                plan.remove.push(*key);
            }
        }
        if !step.passed {
            open.push((Target::Existing(step.id), step.placement, size));
        }
    }
    let mut pending: Vec<(Placement, ItemKey)> = items
        .iter()
        .filter(|(key, _)| !assigned.contains(key))
        .filter_map(|(key, placement)| placement.map(|p| (p, *key)))
        .collect();
    pending.sort_by_key(|(placement, key)| (placement.level, *key));
    for (placement, key) in pending {
        let free = open
            .iter_mut()
            .find(|(_, p, size)| *p == placement && *size < STEP_SIZE);
        let target = match free {
            Some((target, _, size)) => {
                *size += 1;
                *target
            }
            None => {
                let target = Target::New(plan.create.len());
                plan.create.push(placement);
                open.push((target, placement, 1));
                target
            }
        };
        plan.add.push((key, target));
    }
    plan
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Passed,
    Available,
    Locked,
}
/// Statuses of the steps of one topic, given in step order.
pub fn statuses(passed: &[bool]) -> Vec<Status> {
    let mut previous_passed = true;
    passed
        .iter()
        .map(|&passed| {
            let status = if passed {
                Status::Passed
            } else if previous_passed {
                Status::Available
            } else {
                Status::Locked
            };
            previous_passed &= passed;
            status
        })
        .collect()
}

pub fn score(correct: i32, total: i32) -> i32 {
    if total <= 0 {
        return 0;
    }
    correct * 100 / total
}
pub fn passes(score: i32) -> bool {
    score >= PASS_SCORE
}
pub fn points(correct: i32, total: i32, attempt_number: i32) -> i32 {
    let rate = match attempt_number {
        ..=1 => 10,
        2 => 8,
        _ => 5,
    };
    let bonus = if total > 0 && correct == total {
        PERFECT_BONUS
    } else {
        0
    };
    correct * rate + bonus
}

/// Local calendar day number of a Unix timestamp.
pub fn local_day(epoch_seconds: i64) -> i64 {
    (epoch_seconds + LOCAL_OFFSET_SECONDS).div_euclid(86_400)
}
/// Strength of a passed step from its latest completion.
pub fn strength(score: i32, completed_day: i64, today: i64) -> i32 {
    let overdue = (today - completed_day - GRACE_DAYS).max(0);
    let periods = (overdue + DECAY_PERIOD_DAYS - 1) / DECAY_PERIOD_DAYS;
    (i64::from(score) - periods * DECAY_PER_PERIOD).max(0) as i32
}
pub fn needs_review(passed: bool, strength: i32) -> bool {
    passed && strength < REVIEW_STRENGTH
}
pub fn progress(strengths: &[i32]) -> i32 {
    if strengths.is_empty() {
        return 0;
    }
    strengths.iter().sum::<i32>() / strengths.len() as i32
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Streak {
    pub current: u32,
    pub longest: u32,
    pub active_today: bool,
}
/// `days` are the local days with at least one completion, in any order.
pub fn streak(days: &[i64], today: i64) -> Streak {
    let days: BTreeSet<i64> = days.iter().copied().collect();
    let mut streak = Streak {
        active_today: days.contains(&today),
        ..Streak::default()
    };
    let mut run = 0;
    let mut previous = None;
    for day in days {
        run = if previous == Some(day - 1) {
            run + 1
        } else {
            1
        };
        previous = Some(day);
        streak.longest = streak.longest.max(run);
        if day == today || day == today - 1 {
            streak.current = run;
        }
    }
    streak
}

/// Flashcards and quiz feedback share the first sense used by the quiz.
pub fn step_reveal(entry: &Value) -> Value {
    let mut reveal = games::reveal(entry);
    if let Some(meanings) = reveal["meanings"].as_array_mut() {
        meanings.truncate(1);
    }
    reveal
}

/// The parts of an item a quiz can ask about.
#[derive(Clone, Debug)]
pub struct Card {
    pub key: ItemKey,
    pub topic: Option<&'static str>,
    pub word: String,
    pub meaning: String,
    pub reveal: Value,
}
impl Card {
    pub fn new(key: ItemKey, entry: &Value) -> Self {
        let text = |value: &Value| value.as_str().unwrap_or_default().trim().to_owned();
        let mut meaning = text(&entry["meanings"][0]["definitions"][0]["definition_vi"]);
        if meaning.is_empty() {
            meaning = games::definition(entry).trim().to_owned();
        }
        Self {
            key,
            topic: placement(entry).map(|p| p.topic),
            word: text(&entry["word"]),
            meaning,
            reveal: step_reveal(entry),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum QuestionType {
    /// Prompt is the word, options are meanings.
    Meaning,
    /// Prompt is the meaning, options are words.
    Word,
}
/// Server-side question; `answer` must not be sent before it is chosen.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Question {
    pub item: ItemKey,
    pub kind: QuestionType,
    pub prompt: String,
    pub options: Vec<String>,
    pub answer: usize,
    pub chosen: Option<usize>,
    pub reveal: Value,
}
fn shuffle<T>(items: &mut [T]) {
    for i in (1..items.len()).rev() {
        let random = uuid::Uuid::new_v4().as_u128();
        items.swap(i, (random % (i as u128 + 1)) as usize);
    }
}
fn normalized(text: &str) -> String {
    text.trim().to_lowercase()
}
/// One question per step card, in random order. Distractors come from the same
/// topic first, then from the rest of the pool. `None` when a question cannot
/// get enough distinct options.
pub fn questions(mut step: Vec<Card>, pool: &[Card]) -> Option<Vec<Question>> {
    step.retain(|card| !card.word.is_empty() && !card.meaning.is_empty());
    if step.is_empty() {
        return None;
    }
    shuffle(&mut step);
    step.into_iter()
        .enumerate()
        .map(|(index, card)| question(index, card, pool))
        .collect()
}
fn question(index: usize, card: Card, pool: &[Card]) -> Option<Question> {
    let kind = if index % 2 == 0 {
        QuestionType::Meaning
    } else {
        QuestionType::Word
    };
    let (prompt, correct) = match kind {
        QuestionType::Meaning => (&card.word, &card.meaning),
        QuestionType::Word => (&card.meaning, &card.word),
    };
    let (mut same_topic, mut others): (Vec<&Card>, Vec<&Card>) = pool
        .iter()
        .filter(|other| other.key != card.key)
        .partition(|other| card.topic.is_some() && other.topic == card.topic);
    shuffle(&mut same_topic);
    shuffle(&mut others);
    let mut seen = BTreeSet::from([normalized(correct)]);
    let mut options = vec![correct.clone()];
    for other in same_topic.into_iter().chain(others) {
        if options.len() == OPTION_COUNT {
            break;
        }
        let (other_prompt, option) = match kind {
            QuestionType::Meaning => (&other.word, &other.meaning),
            QuestionType::Word => (&other.meaning, &other.word),
        };
        // A card sharing the prompt would make its option correct too.
        if !option.is_empty()
            && normalized(other_prompt) != normalized(prompt)
            && seen.insert(normalized(option))
        {
            options.push(option.clone());
        }
    }
    if options.len() < OPTION_COUNT {
        return None;
    }
    let mut order: Vec<usize> = (0..OPTION_COUNT).collect();
    shuffle(&mut order);
    let answer = order.iter().position(|&i| i == 0)?;
    Some(Question {
        item: card.key,
        kind,
        prompt: prompt.clone(),
        options: order.iter().map(|&i| options[i].clone()).collect(),
        answer,
        chosen: None,
        reveal: card.reveal,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn step_card_and_quiz_share_one_sense() {
        let entry = json!({
            "word": "harbor",
            "meanings": [
                {"partOfSpeech": "noun", "definitions": [
                    {"definition": "a sheltered place for ships", "definition_vi": "bến cảng",
                     "example": "The ship entered the harbor."},
                    {"definition": "a refuge", "definition_vi": "nơi trú ẩn"}
                ]},
                {"partOfSpeech": "verb", "definitions": [
                    {"definition": "to hide someone", "definition_vi": "che giấu"}
                ]}
            ]
        });
        let key = ItemKey {
            kind: ItemKind::Word,
            id: 1,
        };
        let card = Card::new(key, &entry);
        assert_eq!(card.meaning, "bến cảng");
        assert_eq!(card.reveal, step_reveal(&entry));
        let meanings = card.reveal["meanings"].as_array().unwrap();
        assert_eq!(meanings.len(), 1);
        assert_eq!(meanings[0]["definition_vi"], card.meaning);
        assert_eq!(meanings[0]["example"], "The ship entered the harbor.");
        assert_eq!(
            games::reveal(&entry)["meanings"].as_array().unwrap().len(),
            3
        );
    }
}
