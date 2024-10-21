use rust_decimal::Decimal;

pub mod concurrency;
pub mod delete_apikey_cooldown;
pub mod key_limit;
pub mod pricing;
pub mod rate_limit;
pub mod service_fee;

pub(crate) trait TierdPolicies {
    type Policy: PolicyTier;
    fn policies(&self) -> &[Self::Policy];
    /// Ensures that the policies are sorted by lo, and only the first can have None lo,
    /// and the last can have None hi, and that each lo, hi does not overlap.
    fn validate(&self) -> Result<(), &'static str> {
        let policies = self.policies();
        if policies.is_empty() {
            return Err("tiers empty");
        }
        // safe unwrap because we checked that policies is not empty
        if policies.first().unwrap().lo().is_some() {
            return Err("tier lo is not None for the first tier");
        }
        // safe unwrap because we checked that policies is not empty
        if policies.last().unwrap().hi().is_some() {
            return Err("tier hi is not None for the last tier");
        }
        let policies_len = policies.len();

        let mut prev_hi = None;
        for (i, policy) in policies.iter().enumerate() {
            policy.validate()?;
            if i != 0 && policy.lo().is_none() {
                return Err("tier lo is None, but not the first tier");
            }
            if i != policies_len - 1 && policy.hi().is_none() {
                return Err("tier hi is None, but not the last tier");
            }
            if let Some(prev_hi) = prev_hi {
                // safe unwrap because prev_hi is Some, and therefore i != 0,
                // and therefore policy.lo().is_none() is false, since otherwise
                // we would have returned an error above.
                let current_lo = policy.lo().unwrap();
                if prev_hi > current_lo {
                    return Err("tierd policies overlap");
                }
                if prev_hi < current_lo {
                    return Err("tierd policies have gap");
                }
            }
            prev_hi = policy.hi();
        }
        Ok(())
    }
}

pub(crate) trait PolicyTier {
    fn lo(&self) -> Option<&Decimal>;
    fn hi(&self) -> Option<&Decimal>;
    fn validate(&self) -> Result<(), &'static str>;
    fn match_tier(&self, amount: &Decimal) -> bool {
        match (self.lo(), self.hi()) {
            (Some(lo), Some(hi)) => lo <= amount && amount < hi,
            (Some(lo), None) => lo <= amount,
            (None, Some(hi)) => amount < hi,
            (None, None) => true,
        }
    }
}
