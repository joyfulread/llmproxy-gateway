use std::{collections::BTreeSet, sync::LazyLock};

pub const GPT_MODELS_STR: &str = include_str!("../gpt_model_ids_2024-09-25.txt");

pub static GPT_MODELS: LazyLock<Vec<&str>> =
    LazyLock::new(|| GPT_MODELS_STR.trim().split('\n').collect());

pub static GPT_MODELS_CATEGORIES: LazyLock<Vec<&str>> = LazyLock::new(|| {
    GPT_MODELS
        .iter()
        .filter_map(|model| model_category(model))
        .collect::<BTreeSet<&str>>()
        .into_iter()
        .collect()
});

pub fn model_category(name: &str) -> Option<&'static str> {
    if name.starts_with("gpt-4o-mini") {
        return Some("gpt-4o-mini");
    }
    if name.starts_with("gpt-4-turbo") {
        return Some("gpt-4-turbo");
    }
    if name.starts_with("gpt-3.5-turbo") {
        return Some("gpt-3.5-turbo");
    }
    if name.starts_with("gpt-4o") || name == "chatgpt-4o-latest" {
        return Some("gpt-4o");
    }
    if name.starts_with("gpt-4") {
        return Some("gpt-4");
    }
    if name.starts_with("gpt-3.5") {
        return Some("gpt-3.5");
    }
    None
}

#[cfg(test)]
mod test_models {
    use crate::{model_category, GPT_MODELS_CATEGORIES};

    #[test]
    fn test_category() {
        let expected = [
            ("gpt-4-1106-preview", "gpt-4"),
            ("gpt-4-turbo", "gpt-4-turbo"),
            ("gpt-4-turbo-2024-04-09", "gpt-4-turbo"),
            ("gpt-4-0125-preview", "gpt-4"),
            ("gpt-3.5-turbo", "gpt-3.5-turbo"),
            ("gpt-4-turbo-preview", "gpt-4-turbo"),
            ("gpt-3.5-turbo-0125", "gpt-3.5-turbo"),
            ("gpt-3.5-turbo-16k", "gpt-3.5-turbo"),
            ("gpt-4o-2024-08-06", "gpt-4o"),
            ("gpt-3.5-turbo-1106", "gpt-3.5-turbo"),
            ("gpt-3.5-turbo-instruct-0914", "gpt-3.5-turbo"),
            ("gpt-4", "gpt-4"),
            ("gpt-4-0613", "gpt-4"),
            ("gpt-3.5-turbo-instruct", "gpt-3.5-turbo"),
            ("gpt-4o-mini-2024-07-18", "gpt-4o-mini"),
            ("gpt-4o-mini", "gpt-4o-mini"),
            ("gpt-4o", "gpt-4o"),
            ("chatgpt-4o-latest", "gpt-4o"),
            ("gpt-4o-2024-05-13", "gpt-4o"),
        ];

        for (name, category) in expected {
            assert_eq!(model_category(name), Some(category));
        }
    }

    #[test]
    fn test_categories() {
        let categories = [
            "gpt-4",
            "gpt-4-turbo",
            "gpt-3.5-turbo",
            "gpt-4o",
            "gpt-4o-mini",
        ];

        assert_eq!(GPT_MODELS_CATEGORIES.len(), categories.len());

        for category in categories.iter() {
            assert!(GPT_MODELS_CATEGORIES.contains(category));
        }
    }
}
