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
        self.check_first_tier_should_have_none_lo()?;
        self.check_last_tier_should_have_none_hi()?;
        self.validate_each_tier()?;
        Ok(())
    }

    fn check_first_tier_should_have_none_lo(&self) -> Result<(), &'static str> {
        let Some(first_tier) = self.policies().first() else {
            return Err("tiers empty");
        };
        if first_tier.lo().is_some() {
            return Err("tier lo is not None for the first tier");
        }
        Ok(())
    }

    fn check_last_tier_should_have_none_hi(&self) -> Result<(), &'static str> {
        // safe unwrap because we checked that policies is not empty
        let Some(last_tier) = self.policies().last() else {
            return Err("tiers empty");
        };
        if last_tier.hi().is_some() {
            return Err("tier hi is not None for the last tier");
        }
        Ok(())
    }

    fn validate_each_tier(&self) -> Result<(), &'static str> {
        let policies_len = self.policies().len();

        let mut prev_hi = None;
        for (i, policy) in self.policies().iter().enumerate() {
            policy.validate()?;
            if i != 0 && policy.lo().is_none() {
                return Err("tier lo is None, but not the first tier");
            }
            if i != policies_len - 1 && policy.hi().is_none() {
                return Err("tier hi is None, but not the last tier");
            }
            Self::check_lo_less_than_hi(policy.lo(), policy.hi())?;
            Self::check_no_gap_nor_overlap(prev_hi, policy.lo())?;
            prev_hi = policy.hi();
        }
        Ok(())
    }

    fn check_no_gap_nor_overlap(
        prev_hi: Option<&Decimal>,
        current_lo: Option<&Decimal>,
    ) -> Result<(), &'static str> {
        if let (Some(prev_hi), Some(current_lo)) = (prev_hi, current_lo) {
            if prev_hi > current_lo {
                return Err("tiered policies overlap");
            }
            if prev_hi < current_lo {
                return Err("tiered policies have gap");
            }
        }
        Ok(())
    }

    fn check_lo_less_than_hi(
        current_lo: Option<&Decimal>,
        current_hi: Option<&Decimal>,
    ) -> Result<(), &'static str> {
        if let (Some(current_lo), Some(current_hi)) = (current_lo, current_hi) {
            if current_lo >= current_hi {
                return Err("tired policy must have lo < hi");
            }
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
