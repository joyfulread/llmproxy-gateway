use std::num::NonZeroU32;

use rust_decimal::Decimal;
use serde::Deserialize;

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct ConccurencyPolicyTiers {
    tiers: Vec<ConcurrencyPolicyRule>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct ConcurrencyPolicyRule {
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
            .find(|rule| rule.match_rule(accumulated_topup))
            .map(|rule| rule.concurrency)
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

impl ConcurrencyPolicyRule {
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
