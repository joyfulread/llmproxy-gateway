use std::num::NonZeroU32;

use rust_decimal::Decimal;
use serde::Deserialize;

use crate::{PolicyTier, TierdPolicies};

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct ConccurencyPolicyTiers {
    tiers: Vec<ConcurrencyPolicyRule>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct ConcurrencyPolicyRule {
    lo: Option<Decimal>,
    hi: Option<Decimal>,
    concurrency: NonZeroU32,
}

impl ConccurencyPolicyTiers {
    pub fn from_reader<R: std::io::Read>(rdr: R) -> Result<Self, &'static str> {
        let tiers: ConccurencyPolicyTiers = match serde_yml::from_reader(rdr) {
            Ok(tiers) => tiers,
            Err(_) => return Err("failed to parse concurrency policy tiers"),
        };
        tiers.validate()?;
        Ok(tiers)
    }

    /// Returns None if the model does not exist in the policy.
    pub fn get_policy(&self, accumulated_topup: &Decimal) -> Option<NonZeroU32> {
        self.tiers
            .iter()
            .find(|rule| rule.match_tier(accumulated_topup))
            .map(|rule| rule.concurrency)
    }
}

impl TierdPolicies for ConccurencyPolicyTiers {
    type Policy = ConcurrencyPolicyRule;
    fn policies(&self) -> &[Self::Policy] {
        &self.tiers
    }
}

impl PolicyTier for ConcurrencyPolicyRule {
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
        if self.concurrency.get() == 0 {
            return Err("concurrency must be greater than 0");
        }
        Ok(())
    }
}
