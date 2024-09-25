use std::collections::HashMap;

use models_list::{model_category, GPT_MODELS_CATEGORIES};
use rust_decimal::Decimal;
use serde::Deserialize;

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct RateLimitPolicyTiers {
    tiers: Vec<RateLimitPolicyRule>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct RateLimitPolicyRule {
    lo: Option<Decimal>,
    hi: Option<Decimal>,
    #[serde(with = "serde_with::rust::maps_duplicate_key_is_error")]
    policy: HashMap<String, RateLimitPolicy>,
}

#[derive(Default, Clone, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct RateLimitPolicy {
    pub rpm: u32,
    pub tpm: u32,
    pub ipm: u32,
    pub rpd: u32,
    pub tpd: u32,
    pub ipd: u32,
}

impl RateLimitPolicyTiers {
    pub fn from_reader<R: std::io::Read>(rdr: R) -> Result<Self, &'static str> {
        let tiers: RateLimitPolicyTiers = match serde_yml::from_reader(rdr) {
            Ok(tiers) => tiers,
            Err(_) => return Err("failed to parse rate limit policy tiers"),
        };
        tiers.validate()?;
        Ok(tiers)
    }

    /// Returns None if the model does not exist in the policy.
    pub fn get_policy(&self, model: &str, accumulated_topup: &Decimal) -> Option<&RateLimitPolicy> {
        let model_category = model_category(model)?;
        self.tiers
            .iter()
            .find(|rule| rule.match_rule(accumulated_topup))
            .and_then(|rule| rule.policy.get(model_category))
    }

    /// Ensures that the tiers are sorted by lo, and only the first can have None lo,
    /// and the last can have None hi, and that each lo, hi does not overlap.
    /// and that the first rule must have None lo and the last rule must have None hi.
    fn validate(&self) -> Result<(), &'static str> {
        let tiers = &self.tiers;
        if tiers.is_empty() {
            return Err("rate limit policy tiers empty");
        }
        // safe unwrap because we checked that tiers is not empty
        if tiers.first().unwrap().lo.is_some() {
            return Err("rate limit policy rule lo is not None for the first rule");
        }
        // safe unwrap because we checked that tiers is not empty
        if tiers.last().unwrap().hi.is_some() {
            return Err("rate limit policy rule hi is not None for the last rule");
        }
        let tiers_len = tiers.len();

        let mut prev_hi = None;
        for (i, rule) in tiers.iter().enumerate() {
            rule.validate()?;
            if i != 0 && rule.lo.is_none() {
                return Err("rate limit policy rule lo is None, but not the first rule");
            }
            if i != tiers_len - 1 && rule.hi.is_none() {
                return Err("rate limit policy rule hi is None, but not the last rule");
            }
            if let Some(prev_hi) = prev_hi {
                // safe unwrap because prev_hi is Some, and therefore i != 0,
                // and therefore rule.lo.is_none() is false, since otherwise
                // we would have returned an error above.
                let current_lo = rule.lo.unwrap();
                if prev_hi > current_lo {
                    return Err("rate limit policy rule overlap");
                }
                if prev_hi < current_lo {
                    return Err("rate limit policy rule has gap");
                }
            }
            prev_hi = rule.hi;
        }
        Ok(())
    }
}

impl RateLimitPolicyRule {
    fn validate(&self) -> Result<(), &'static str> {
        for model_category in GPT_MODELS_CATEGORIES.iter() {
            if !self.policy.contains_key(*model_category) {
                return Err("rate limit policy rule missing model");
            }
        }
        for model_category in self.policy.keys() {
            if !GPT_MODELS_CATEGORIES.contains(&model_category.as_str()) {
                return Err("rate limit policy rule contains unknown model");
            }
        }
        Ok(())
    }

    fn match_rule(&self, accum_topup: &Decimal) -> bool {
        let ge_lo = match self.lo {
            None => true,
            Some(lo) => &lo <= accum_topup,
        };
        let lt_hi = match self.hi {
            None => true,
            Some(hi) => &hi > accum_topup,
        };
        ge_lo && lt_hi
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use models_list::GPT_MODELS;
    use rust_decimal::Decimal;
    use std::io::Cursor;

    // Helper function to generate a YAML string for the rate limit policy
    fn generate_rate_limit_policy_yaml(
        categories: &[&str],
        tiers: &[(Option<&str>, Option<&str>, RateLimitPolicy)],
    ) -> String {
        let mut tiers_entries = String::new();

        for (lo, hi, policy) in tiers {
            let lo_str = if let Some(lo) = lo {
                format!("lo: \"{lo}\"", lo = lo)
            } else {
                String::new()
            };

            let hi_str = if let Some(hi) = hi {
                if lo.is_some() {
                    format!("\n    hi: \"{hi}\"", hi = hi)
                } else {
                    format!("hi: \"{hi}\"", hi = hi)
                }
            } else {
                String::new()
            };

            let mut policy_entries = String::new();
            for category in categories {
                let entry = format!(
                    r#"
      {category}:
        rpm: {rpm}
        tpm: {tpm}
        ipm: {ipm}
        rpd: {rpd}
        tpd: {tpd}
        ipd: {ipd}
"#,
                    category = category,
                    rpm = policy.rpm,
                    tpm = policy.tpm,
                    ipm = policy.ipm,
                    rpd = policy.rpd,
                    tpd = policy.tpd,
                    ipd = policy.ipd
                );
                policy_entries.push_str(&entry);
            }

            let rule_entry = format!(
                r#"
  - {lo_str}{hi_str}
    policy:{policy_entries}
"#,
                lo_str = lo_str,
                hi_str = hi_str,
                policy_entries = policy_entries
            );
            tiers_entries.push_str(&rule_entry);
        }

        let tiers = format!(
            r#"
tiers:{tiers_entries}
"#,
            tiers_entries = tiers_entries
        );
        tiers
    }

    // Dummy policies for testing
    const DUMMY_POLICY_1: RateLimitPolicy = RateLimitPolicy {
        rpm: 60,
        tpm: 600,
        ipm: 6000,
        rpd: 1440,
        tpd: 14400,
        ipd: 144000,
    };
    const DUMMY_POLICY_2: RateLimitPolicy = RateLimitPolicy {
        rpm: 120,
        tpm: 1200,
        ipm: 12000,
        rpd: 2880,
        tpd: 28800,
        ipd: 288000,
    };

    #[test]
    fn test_valid_policy_tiers() {
        let policy_yaml = generate_rate_limit_policy_yaml(
            &GPT_MODELS_CATEGORIES,
            &[
                (None, Some("100.00"), DUMMY_POLICY_1.clone()),
                (Some("100.00"), None, DUMMY_POLICY_2.clone()),
            ],
        );
        let cursor = Cursor::new(policy_yaml);
        let tiers = RateLimitPolicyTiers::from_reader(cursor);
        assert!(tiers.is_ok());
    }

    #[test]
    fn test_invalid_policy_tiers_missing_model() {
        let policy_yaml = generate_rate_limit_policy_yaml(
            &["invalid-category"],
            &[(None, None, DUMMY_POLICY_1.clone())],
        );
        let cursor = Cursor::new(policy_yaml);
        let tiers = RateLimitPolicyTiers::from_reader(cursor);
        assert!(tiers.is_err());
        assert_eq!(tiers.unwrap_err(), "rate limit policy rule missing model");
    }

    #[test]
    fn test_policy_missing_hi_lo() {
        let policy_yaml = generate_rate_limit_policy_yaml(
            &GPT_MODELS_CATEGORIES,
            &[
                (Some("0.00"), Some("100.00"), DUMMY_POLICY_1.clone()),
                (Some("100.00"), None, DUMMY_POLICY_2.clone()),
            ],
        );
        let cursor = Cursor::new(policy_yaml);
        let tiers = RateLimitPolicyTiers::from_reader(cursor);
        assert!(tiers.is_err());
        assert_eq!(
            tiers.unwrap_err(),
            "rate limit policy rule lo is not None for the first rule"
        );
    }

    #[test]
    fn test_policy_overlapping_tiers() {
        let policy_yaml = generate_rate_limit_policy_yaml(
            &GPT_MODELS_CATEGORIES,
            &[
                (None, Some("100.00"), DUMMY_POLICY_1.clone()),
                (Some("50.00"), None, DUMMY_POLICY_2.clone()),
            ],
        );
        let cursor = Cursor::new(policy_yaml);
        let tiers = RateLimitPolicyTiers::from_reader(cursor);
        assert!(tiers.is_err());
        assert_eq!(tiers.unwrap_err(), "rate limit policy rule overlap");
    }

    #[test]
    fn test_policy_gapping_tiers() {
        let policy_yaml = generate_rate_limit_policy_yaml(
            &GPT_MODELS_CATEGORIES,
            &[
                (None, Some("100.00"), DUMMY_POLICY_1.clone()),
                (Some("150.00"), None, DUMMY_POLICY_2.clone()),
            ],
        );
        let cursor = Cursor::new(policy_yaml);
        let tiers = RateLimitPolicyTiers::from_reader(cursor);
        assert!(tiers.is_err());
        assert_eq!(tiers.unwrap_err(), "rate limit policy rule has gap");
    }

    #[test]
    fn test_get_policy() {
        let policy_yaml = generate_rate_limit_policy_yaml(
            &GPT_MODELS_CATEGORIES,
            &[
                (None, Some("100.00"), DUMMY_POLICY_1.clone()),
                (Some("100.00"), None, DUMMY_POLICY_2.clone()),
            ],
        );
        let cursor = Cursor::new(policy_yaml);
        let tiers = RateLimitPolicyTiers::from_reader(cursor).unwrap();

        let model = GPT_MODELS[0];

        let policy = tiers.get_policy(model, &Decimal::new(5000, 2)); // 50.00
        assert!(policy.is_some());
        let policy = policy.unwrap();
        assert_eq!(policy.rpm, DUMMY_POLICY_1.rpm);
        assert_eq!(policy.tpm, DUMMY_POLICY_1.tpm);
        assert_eq!(policy.ipm, DUMMY_POLICY_1.ipm);
        assert_eq!(policy.rpd, DUMMY_POLICY_1.rpd);
        assert_eq!(policy.tpd, DUMMY_POLICY_1.tpd);
        assert_eq!(policy.ipd, DUMMY_POLICY_1.ipd);

        let policy = tiers.get_policy(model, &Decimal::new(15000, 2)); // 150.00
        assert!(policy.is_some());
        let policy = policy.unwrap();
        assert_eq!(policy.rpm, DUMMY_POLICY_2.rpm);
        assert_eq!(policy.tpm, DUMMY_POLICY_2.tpm);
        assert_eq!(policy.ipm, DUMMY_POLICY_2.ipm);
        assert_eq!(policy.rpd, DUMMY_POLICY_2.rpd);
        assert_eq!(policy.tpd, DUMMY_POLICY_2.tpd);
        assert_eq!(policy.ipd, DUMMY_POLICY_2.ipd);
    }
}
