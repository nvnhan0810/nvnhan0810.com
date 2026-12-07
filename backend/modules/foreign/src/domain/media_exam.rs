//! Listening exam prompt building and output validation (pure).
use serde_json::{Map, Value, json};
use std::collections::HashSet;

pub const QUESTION_COUNT: usize = 10;
pub const MIN_PER_TYPE: usize = 2;
pub const OPTION_COUNT: usize = 4;
pub const MAX_TRANSCRIPT_CHARS: usize = 12_000;
pub const MAX_PROMPT_CHARS: usize = 500;
pub const QUESTION_TYPES: [&str; 4] = ["vocabulary", "context", "detail", "paraphrase"];
pub const LEVELS: [&str; 3] = ["easy", "medium", "hard"];

const INVALID_PREFIX: &str = "Invalid exam output: ";

fn level_guidance(level: &str) -> &'static str {
    match level {
        "medium" => {
            "Difficulty: MEDIUM. Mix common and less common words; require connecting two nearby pieces of information; distractors should be plausible."
        }
        "hard" => {
            "Difficulty: HARD. Use less common vocabulary and idioms, implied meaning and inference; distractors must be very close to the correct option."
        }
        _ => {
            "Difficulty: EASY. Use common words, explicit facts stated directly, and clearly different options."
        }
    }
}

/// Maps a media difficulty to the default exam level.
pub fn level_for_difficulty(difficulty: Option<&str>) -> &'static str {
    match difficulty {
        Some("intermediate") => "medium",
        Some("advanced") => "hard",
        _ => "easy",
    }
}

pub fn build_prompt(title: &str, transcript: &str, level: &str) -> String {
    let transcript: String = transcript.chars().take(MAX_TRANSCRIPT_CHARS).collect();
    format!(
        "You write listening-comprehension multiple-choice exams for language learners.\n\
Based on the transcript below, output ONLY a JSON object, with no markdown and no commentary, of the form:\n\
{{\"questions\":[{{\"type\":\"vocabulary|context|detail|paraphrase\",\"prompt\":\"...\",\"options\":[\"...\",\"...\",\"...\",\"...\"],\"answer\":0,\"explanation\":\"...\"}}]}}\n\
Rules:\n\
- Exactly {QUESTION_COUNT} questions.\n\
- Each question has exactly {OPTION_COUNT} distinct, non-empty options; \"answer\" is the 0-based index (0-3) of the correct option.\n\
- At least {MIN_PER_TYPE} questions of each type:\n\
  * vocabulary: meaning or usage of words taken from the transcript.\n\
  * context: why or in what situation something is said.\n\
  * detail: facts stated in the audio.\n\
  * paraphrase: about the content of the media, but worded with sentences that do NOT appear in the transcript.\n\
- Each prompt is at most {MAX_PROMPT_CHARS} characters. \"explanation\" briefly justifies the answer.\n\
- Write the questions, options and explanations in the same language as the transcript.\n\
- {guidance}\n\n\
Title: {title}\n\n\
Transcript:\n{transcript}\n",
        guidance = level_guidance(level),
    )
}

fn strip_fence(raw: &str) -> &str {
    let trimmed = raw.trim();
    let Some(rest) = trimmed.strip_prefix("```") else {
        return trimmed;
    };
    let rest = rest.strip_prefix("json").unwrap_or(rest);
    rest.trim().strip_suffix("```").unwrap_or(rest).trim()
}

/// Validates the model output and returns the normalized question array.
pub fn validate(raw: &str) -> Result<Vec<Value>, String> {
    validate_inner(raw).map_err(|reason| format!("{INVALID_PREFIX}{reason}"))
}

fn validate_inner(raw: &str) -> Result<Vec<Value>, String> {
    let root: Value =
        serde_json::from_str(strip_fence(raw)).map_err(|_| "not valid JSON".to_owned())?;
    let items = root
        .get("questions")
        .and_then(Value::as_array)
        .ok_or("missing questions array")?;
    if items.len() != QUESTION_COUNT {
        return Err(format!(
            "expected {QUESTION_COUNT} questions, got {}",
            items.len()
        ));
    }
    let mut per_type = [0usize; QUESTION_TYPES.len()];
    let mut out = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        let n = i + 1;
        let obj: &Map<String, Value> = item
            .as_object()
            .ok_or_else(|| format!("question {n} is not an object"))?;
        let kind = obj.get("type").and_then(Value::as_str).unwrap_or("");
        let slot = QUESTION_TYPES
            .iter()
            .position(|t| *t == kind)
            .ok_or_else(|| format!("question {n} has invalid type"))?;
        per_type[slot] += 1;
        let prompt = obj
            .get("prompt")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if prompt.is_empty() || prompt.chars().count() > MAX_PROMPT_CHARS {
            return Err(format!("question {n} has invalid prompt"));
        }
        let options: Vec<String> = obj
            .get("options")
            .and_then(Value::as_array)
            .filter(|o| o.len() == OPTION_COUNT)
            .and_then(|o| {
                o.iter()
                    .map(|v| v.as_str().map(|s| s.trim().to_owned()))
                    .collect::<Option<Vec<_>>>()
            })
            .ok_or_else(|| format!("question {n} must have {OPTION_COUNT} string options"))?;
        let distinct: HashSet<&String> = options.iter().collect();
        if options.iter().any(String::is_empty) || distinct.len() != OPTION_COUNT {
            return Err(format!("question {n} has empty or duplicate options"));
        }
        let answer = obj
            .get("answer")
            .and_then(Value::as_i64)
            .filter(|a| (0..OPTION_COUNT as i64).contains(a))
            .ok_or_else(|| format!("question {n} has invalid answer"))?;
        let explanation = match obj.get("explanation") {
            None | Some(Value::Null) => "",
            Some(Value::String(s)) => s.trim(),
            Some(_) => return Err(format!("question {n} has invalid explanation")),
        };
        out.push(json!({
            "type": kind,
            "prompt": prompt,
            "options": options,
            "answer": answer,
            "explanation": explanation,
        }));
    }
    if let Some(slot) = per_type.iter().position(|c| *c < MIN_PER_TYPE) {
        return Err(format!(
            "need at least {MIN_PER_TYPE} questions of type {}",
            QUESTION_TYPES[slot]
        ));
    }
    Ok(out)
}
