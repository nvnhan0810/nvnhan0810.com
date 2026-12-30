//! Optional classification of saved words and phrases.
pub const TOPICS: [&str; 12] = [
    "daily-life",
    "food",
    "travel",
    "work",
    "technology",
    "education",
    "health",
    "nature",
    "people",
    "entertainment",
    "society",
    "other",
];
pub const LEVELS: [&str; 3] = ["easy", "medium", "hard"];

/// Translate the dictionary editor's groups into the learning taxonomy.
/// Unknown groups stay unclassified so the learner can choose a topic.
pub fn enrichment_topics() -> serde_json::Value {
    serde_json::json!({
        "General": "other",
        "People": "people",
        "Family": "people",
        "Daily Life": "daily-life",
        "Home": "daily-life",
        "Food": "food",
        "Travel": "travel",
        "Transport": "travel",
        "Education": "education",
        "Work": "work",
        "Business": "work",
        "Finance": "work",
        "Technology": "technology",
        "Science": "education",
        "Health": "health",
        "Nature": "nature",
        "Animals": "nature",
        "Environment": "nature",
        "Sports": "entertainment",
        "Entertainment": "entertainment",
        "Arts": "entertainment",
        "Culture": "society",
        "Society": "society",
        "Politics": "society",
        "Law": "society",
        "Emotions": "people",
        "Communication": "people",
        "Time": "daily-life",
        "Shopping": "daily-life",
        "Clothing": "daily-life",
        "Weather": "nature",
        "Places": "travel",
        "Body": "health",
        "Relationships": "people",
        "Religion": "society",
        "History": "education",
        "Mathematics": "education"
    })
}

pub fn enrichment_levels() -> serde_json::Value {
    serde_json::json!({
        "A1": "easy", "A2": "easy",
        "B1": "medium", "B2": "medium",
        "C1": "hard", "C2": "hard"
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enrichment_only_produces_supported_classifications() {
        let groups = enrichment_topics();
        let levels = enrichment_levels();
        assert_eq!(groups.as_object().unwrap().len(), 37);
        assert_eq!(levels.as_object().unwrap().len(), 6);
        for topic in groups.as_object().unwrap().values() {
            assert!(TOPICS.contains(&topic.as_str().unwrap()));
        }
        for level in levels.as_object().unwrap().values() {
            assert!(LEVELS.contains(&level.as_str().unwrap()));
        }
        assert_eq!(groups["Daily Life"], "daily-life");
        assert_eq!(groups["Finance"], "work");
        assert_eq!(levels["A2"], "easy");
        assert_eq!(levels["B1"], "medium");
        assert_eq!(levels["C2"], "hard");
    }
}
