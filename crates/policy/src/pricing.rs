use std::collections::HashMap;

use models_list::GPT_MODELS;
use rust_decimal::Decimal;
use serde::Deserialize;

const MILLION: i64 = 1_000_000;

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct PricingPolicyConfig {
    data_pricing_per_gb: Decimal,
    model_pricing: HashMap<String, ModelPricingMillion>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
#[derive(Clone)]
pub struct ModelPricingMillion {
    pub input_cost_per_million_token: Decimal,
    pub output_cost_per_million_token: Decimal,
    pub max_output_token: u32,
}

#[derive(Debug)]
pub struct PricingPolicy {
    data_pricing: Decimal,
    model_pricing: HashMap<String, ModelPricing>,
}

impl From<ModelPricingMillion> for ModelPricing {
    fn from(value: ModelPricingMillion) -> Self {
        let million = Decimal::new(MILLION, 0);
        Self {
            input_cost_per_token: value.input_cost_per_million_token / million,
            output_cost_per_token: value.output_cost_per_million_token / million,
            max_output_token: value.max_output_token,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ModelPricing {
    pub input_cost_per_token: Decimal,
    pub output_cost_per_token: Decimal,
    pub max_output_token: u32,
}

impl PricingPolicy {
    pub fn from_reader<R: std::io::Read>(rdr: R) -> Result<Self, &'static str> {
        let policy_config: PricingPolicyConfig = match serde_yml::from_reader(rdr) {
            Ok(rules) => rules,
            Err(_) => return Err("failed to parse pricing policy"),
        };
        let policy = PricingPolicy {
            data_pricing: policy_config.data_pricing_per_gb / Decimal::new(1_000_000_000, 0),
            model_pricing: policy_config
                .model_pricing
                .into_iter()
                .map(|(model, pricing)| (model, pricing.into()))
                .collect(),
        };
        policy.validate()?;
        Ok(policy)
    }

    /// Per byte pricing for data usage.
    pub fn data_pricing_per_byte(&self) -> Decimal {
        self.data_pricing
    }

    /// Returns None if the model does not exist in the policy.
    pub fn get_model_pricing(&self, model: &str) -> Option<ModelPricing> {
        self.model_pricing.get(model).cloned()
    }

    fn validate(&self) -> Result<(), &'static str> {
        if self.data_pricing.scale() > 10 {
            return Err("too many decimal places in data pricing");
        }
        if !self.data_pricing.is_sign_positive() {
            return Err("data pricing must be positive");
        }
        for model in GPT_MODELS.iter() {
            if !self.model_pricing.contains_key(*model) {
                return Err("pricing policy missing model");
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use models_list::GPT_MODELS;
    use rust_decimal::Decimal;
    use std::io::Cursor;

    // Helper function to generate a YAML string for the pricing policy
    fn generate_pricing_policy_yaml(models: &[&str], data_pricing: &str) -> String {
        let mut model_pricing_entries = String::new();

        for model in models {
            let entry = format!(
                r#"
  {model}:
    input_cost_per_million_token: "0.0001"
    output_cost_per_million_token: "0.0002"
    max_output_token: 2048
"#,
                model = model
            );
            model_pricing_entries.push_str(&entry);
        }

        format!(
            r#"
data_pricing_per_gb: "{data_pricing}"
model_pricing:{model_pricing_entries}
"#,
            data_pricing = data_pricing,
            model_pricing_entries = model_pricing_entries
        )
    }

    #[test]
    fn test_valid_policy() {
        let policy_yaml = generate_pricing_policy_yaml(&GPT_MODELS, "1");
        println!("{}", policy_yaml);
        let cursor = Cursor::new(policy_yaml);
        let policy = PricingPolicy::from_reader(cursor);
        assert!(policy.is_ok());
    }

    #[test]
    fn test_invalid_policy_too_many_decimal_places() {
        let policy_yaml = generate_pricing_policy_yaml(&GPT_MODELS, "0.01");
        let cursor = Cursor::new(policy_yaml);
        let policy = PricingPolicy::from_reader(cursor);
        assert!(policy.is_err());
        assert_eq!(
            policy.unwrap_err(),
            "too many decimal places in data pricing"
        );
    }

    #[test]
    fn test_invalid_policy_negative_data_pricing() {
        let policy_yaml = generate_pricing_policy_yaml(&GPT_MODELS, "-1");
        let cursor = Cursor::new(policy_yaml);
        let policy = PricingPolicy::from_reader(cursor);
        assert!(policy.is_err());
        assert_eq!(policy.unwrap_err(), "data pricing must be positive");
    }

    #[test]
    fn test_missing_model_policy() {
        let missing_model_list: Vec<&str> = GPT_MODELS
            .iter()
            .take(GPT_MODELS.len() - 1)
            .cloned()
            .collect();
        let policy_yaml = generate_pricing_policy_yaml(&missing_model_list, "1");
        let cursor = Cursor::new(policy_yaml);
        let policy = PricingPolicy::from_reader(cursor);
        assert!(policy.is_err());
        assert_eq!(policy.unwrap_err(), "pricing policy missing model");
    }

    #[test]
    fn test_data_pricing_per_byte() {
        let policy_yaml = generate_pricing_policy_yaml(&GPT_MODELS, "1");
        let cursor = Cursor::new(policy_yaml);
        let policy = PricingPolicy::from_reader(cursor).unwrap();
        assert_eq!(policy.data_pricing_per_byte(), Decimal::new(1, 9));
    }

    #[test]
    fn test_get_model_pricing() {
        let policy_yaml = generate_pricing_policy_yaml(&GPT_MODELS, "1");
        let cursor = Cursor::new(policy_yaml);
        let policy = PricingPolicy::from_reader(cursor).unwrap();
        let model_pricing = policy.get_model_pricing("gpt-3.5-turbo");
        assert!(model_pricing.is_some());
        let pricing = model_pricing.unwrap();
        assert_eq!(pricing.input_cost_per_token, Decimal::new(1, 10));
        assert_eq!(pricing.output_cost_per_token, Decimal::new(2, 10));
        assert_eq!(pricing.max_output_token, 2048);
    }
}
