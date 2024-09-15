use std::sync::LazyLock;

pub const GPT_MODELS_STR: &str = include_str!("../gpt_model_ids_2024-09-15.txt");

pub static GPT_MODELS: LazyLock<Vec<&str>> =
    LazyLock::new(|| GPT_MODELS_STR.trim().split('\n').collect());

#[cfg(test)]
mod test_models {
    use crate::GPT_MODELS;

    #[test]
    fn print_test() {
        for models in GPT_MODELS.iter() {
            println!("{}", models);
        }
    }
}
