use crate::domain::{
    dictionary::{Entry, normalize_word},
    topics::{LEVELS, TOPICS},
};
use serde_json::Value;

/// Reads an optional label from untyped input; `null` is the same as not sending it.
pub fn optional_label(value: &Value, error: &'static str) -> Result<Option<String>, &'static str> {
    match value {
        Value::Null => Ok(None),
        Value::String(label) => Ok(Some(label.clone())),
        _ => Err(error),
    }
}
pub fn validate(entry: &mut Entry) -> Result<(), &'static str> {
    entry.word = normalize_word(&entry.word).ok_or("invalid_word")?;
    if entry.meanings.is_empty() || entry.meanings.len() > 100 {
        return Err("invalid_meanings");
    }
    if entry
        .topic
        .as_deref()
        .is_some_and(|topic| !TOPICS.contains(&topic))
    {
        return Err("invalid_topic");
    }
    if entry
        .level
        .as_deref()
        .is_some_and(|level| !LEVELS.contains(&level))
    {
        return Err("invalid_level");
    }
    let mut count = 0;
    for meaning in &entry.meanings {
        if meaning.definitions.is_empty() {
            return Err("invalid_meanings");
        }
        for definition in &meaning.definitions {
            count += 1;
            if definition.definition.trim().is_empty() {
                return Err("invalid_meanings");
            }
        }
    }
    if count > 200
        || serde_json::to_vec(entry)
            .map_err(|_| "invalid_entry")?
            .len()
            > 256 * 1024
    {
        return Err("entry_too_large");
    }
    Ok(())
}
