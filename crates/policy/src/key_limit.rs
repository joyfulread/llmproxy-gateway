use std::num::NonZeroU32;

use rust_decimal::Decimal;
use serde::Deserialize;

use crate::{PolicyTier, TierdPolicies};

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct KeyLimitPolicyTiers {
    tiers: Vec<KeyLimitPolicyRule>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct KeyLimitPolicyRule {
    lo: Option<Decimal>,
    hi: Option<Decimal>,
    key_limit: NonZeroU32,
}

impl KeyLimitPolicyTiers {
    pub fn from_reader<R: std::io::Read>(rdr: R) -> Result<Self, &'static str> {
        let tiers: KeyLimitPolicyTiers = match serde_yml::from_reader(rdr) {
            Ok(tiers) => tiers,
            Err(_) => return Err("failed to parse key limit policy tiers"),
        };
        tiers.validate()?;
        Ok(tiers)
    }

    /// Returns None if the model does not exist in the policy.
    pub fn get_policy(&self, accumulated_topup: &Decimal) -> Option<NonZeroU32> {
        self.tiers
            .iter()
            .find(|rule| rule.match_tier(accumulated_topup))
            .map(|rule| rule.key_limit)
    }
}

impl TierdPolicies for KeyLimitPolicyTiers {
    type Policy = KeyLimitPolicyRule;
    fn policies(&self) -> &[Self::Policy] {
        &self.tiers
    }
}

impl PolicyTier for KeyLimitPolicyRule {
    #[inline]
    fn lo(&self) -> Option<&Decimal> {
        self.lo.as_ref()
    }
    #[inline]
    fn hi(&self) -> Option<&Decimal> {
        self.hi.as_ref()
    }
    #[inline]
    fn validate(&self) -> Result<(), &'static str> {
        if self.key_limit.get() == 0 {
            return Err("key limit must be greater than 0");
        }
        Ok(())
    }
}
