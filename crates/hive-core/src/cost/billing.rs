//! What a request was billed under, beside its counts of tokens.

use serde::{Deserialize, Serialize};

use super::{CostError, MAX_EXACT};
use crate::check::checked_by;
use crate::id::ExternalId;

checked_by! {
    /// What one request was billed under, beside its counts of tokens: the conditions that the
    /// vendor prices it by, and its uses that are no tokens. A leaf type, which the model-request
    /// event carries beside [`TokenCounts`](super::TokenCounts).
    ///
    /// A vendor prices one model differently by speed, by where the inference ran and by batch,
    /// and charges for uses such as a web search, which it counts per request beside the tokens.
    /// A condition is a name and a setting, such as `speed` and `fast` or `inference_geo` and
    /// `us`. A use is a unit and a count above zero, such as `web_search_requests` and `2`. Each
    /// is named as the harness reports it, in printable text without spaces, as an [`ExternalId`]
    /// is. The adapter writes what the harness reported and judges nothing, so a standard setting
    /// is written like any other. The price table decides what each one costs.
    ///
    /// Conditions are sorted by name with each name once, and uses by unit with each unit once,
    /// so that one billing has one spelling. A condition or a unit that a vendor adds later is one
    /// more value, and no new version of any kind. Serialised as
    /// `{"conditions":[{"name":"speed","setting":"fast"}],"uses":[{"unit":"web_search_requests","count":2}]}`.
    Billing(BillingFields) = "BillingFields", CostError
}

impl Billing {
    /// A request billed under no condition, with no use beside its tokens.
    pub const NONE: Self = Self(BillingFields {
        conditions: Vec::new(),
        uses: Vec::new(),
    });
}

/// The fields of a billing, as they are written. [`Billing::new`] checks them.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BillingFields {
    /// The conditions, by name.
    pub conditions: Vec<Condition>,
    /// The uses that are no tokens, by unit.
    pub uses: Vec<UseCount>,
}

/// One condition a request was billed under: a name and its setting, as the harness reported
/// them. Serialised as `{"name":"speed","setting":"fast"}`.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    /// The name, such as `service_tier`.
    pub name: ExternalId,
    /// The setting, such as `batch`.
    pub setting: ExternalId,
}

/// How many times a request used one unit that is no token, such as a web search. Serialised as
/// `{"unit":"web_search_requests","count":2}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UseCount {
    /// The unit, as the harness names it.
    pub unit: ExternalId,
    /// How many, from 1 to [`MAX_EXACT`].
    pub count: u64,
}

impl BillingFields {
    /// The rules of a billing: conditions by name and uses by unit, each once, no use of none.
    fn check(&self) -> Result<(), CostError> {
        if !names_once(&self.conditions) {
            return Err(CostError::Conditions);
        }
        if self.uses.iter().any(|used| used.count > MAX_EXACT) {
            return Err(CostError::TooLarge);
        }
        let units_once = self.uses.windows(2).all(|pair| pair[0].unit < pair[1].unit);
        if !units_once || self.uses.iter().any(|used| used.count == 0) {
            return Err(CostError::Uses);
        }
        Ok(())
    }
}

/// Whether conditions are sorted by name, each name once. A price row names its conditions by the
/// same rule.
pub(super) fn names_once(conditions: &[Condition]) -> bool {
    conditions
        .windows(2)
        .all(|pair| pair[0].name < pair[1].name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{any_billing_fields, config};
    use proptest::prelude::*;

    fn read(json: &str) -> Result<Billing, serde_json::Error> {
        serde_json::from_str(json)
    }

    #[test]
    fn a_billing_is_written_as_the_harness_reported_it() {
        let json = r#"{"conditions":[{"name":"inference_geo","setting":"us"},{"name":"service_tier","setting":"standard"},{"name":"speed","setting":"fast"}],"uses":[{"unit":"web_fetch_requests","count":1},{"unit":"web_search_requests","count":2}]}"#;
        let billing = read(json).unwrap();
        assert_eq!(serde_json::to_string(&billing).unwrap(), json);
        let none = r#"{"conditions":[],"uses":[]}"#;
        assert_eq!(read(none).unwrap(), Billing::NONE);
        assert_eq!(Billing::new(BillingFields::default()), Ok(Billing::NONE));
        // The largest count is 2^53 - 1, and 2^53 is refused below.
        let most = r#"{"conditions":[],"uses":[{"unit":"a","count":9007199254740991}]}"#;
        assert_eq!(read(most).unwrap().uses[0].count, MAX_EXACT);
        for broken in [
            r#"{"conditions":[{"name":"speed","setting":"fast"},{"name":"speed","setting":"standard"}],"uses":[]}"#,
            r#"{"conditions":[{"name":"speed","setting":"fast"},{"name":"inference_geo","setting":"us"}],"uses":[]}"#,
            r#"{"conditions":[{"name":"speed","setting":"very fast"}],"uses":[]}"#,
            r#"{"conditions":[{"name":"","setting":"fast"}],"uses":[]}"#,
            r#"{"conditions":[{"name":"speed","setting":"fast","note":"x"}],"uses":[]}"#,
            r#"{"conditions":[],"uses":[{"unit":"web_search_requests","count":0}]}"#,
            r#"{"conditions":[],"uses":[{"unit":"b","count":1},{"unit":"a","count":1}]}"#,
            r#"{"conditions":[],"uses":[{"unit":"a","count":1},{"unit":"a","count":2}]}"#,
            r#"{"conditions":[],"uses":[{"unit":"a","count":9007199254740992}]}"#,
            r#"{"conditions":[],"uses":[{"unit":"a","count":1.5}]}"#,
            r#"{"conditions":[]}"#,
        ] {
            assert!(read(broken).is_err(), "{broken}");
        }
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn reading_a_billing_keeps_its_rules(fields in any_billing_fields()) {
            let read = read(&serde_json::to_string(&fields).unwrap());
            match Billing::new(fields) {
                Ok(billing) => prop_assert_eq!(read.unwrap(), billing),
                Err(_) => prop_assert!(read.is_err()),
            }
        }
    }
}
