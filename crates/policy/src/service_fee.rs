use std::num::NonZeroU32;

use rust_decimal::Decimal;
use serde::Deserialize;

use crate::{PolicyTier, TierdPolicies};

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServiceFeePolicyTiers {
    tiers: Vec<ServiceFeePolicyRule>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct ServiceFeePolicyRule {
    lo: Option<Decimal>,
    hi: Option<Decimal>,
    /// percentage. Use 35 for 35 percent.
    service_fee_percentage: NonZeroU32,
}

impl ServiceFeePolicyTiers {
    pub fn from_reader<R: std::io::Read>(rdr: R) -> Result<Self, &'static str> {
        let tiers: ServiceFeePolicyTiers = match serde_yml::from_reader(rdr) {
            Ok(tiers) => tiers,
            Err(_) => return Err("failed to parse service fee policy tiers"),
        };
        tiers.validate()?;
        Ok(tiers)
    }

    /// Returns None if the model does not exist in the policy.
    pub fn get_policy(&self, accumulated_topup: &Decimal) -> Option<Decimal> {
        self.tiers
            .iter()
            .find(|rule| rule.match_tier(accumulated_topup))
            .map(|rule| Decimal::new(100i64 + rule.service_fee_percentage.get() as i64, 2))
    }
}

impl TierdPolicies for ServiceFeePolicyTiers {
    type Policy = ServiceFeePolicyRule;
    fn policies(&self) -> &[Self::Policy] {
        &self.tiers
    }
}

impl PolicyTier for ServiceFeePolicyRule {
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
        if self.service_fee_percentage.get() == 0 {
            return Err("key limit must be greater than 0");
        }
        Ok(())
    }
}
