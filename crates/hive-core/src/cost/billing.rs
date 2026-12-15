//! What a request was billed under, beside its counts of tokens.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{CostError, Count};
use crate::id::ExternalId;

/// What one request was billed under, beside its counts of tokens: the conditions that the vendor
/// prices it by, its uses that are no tokens, and whether those uses are reported. A leaf type,
/// which the model-request event carries beside [`TokenCounts`](super::TokenCounts).
///
/// A vendor prices one model differently by speed, by where the inference ran and by batch, and
/// charges for uses such as a web search, which it counts per request beside the tokens. A
/// condition is a name and a setting, such as `speed` and `fast` or `inference_geo` and `us`. A
/// use is a unit and a count above zero, such as `web_search_requests` and `2`. Each is named as
/// the harness reports it, in printable text without spaces, as an [`ExternalId`] is. The adapter
/// writes what the harness reported and judges nothing, so a standard setting is written like any
/// other. The price table decides what each one costs.
///
/// A source that sees a request but not its uses says that its uses are not reported
/// ([`Billing::with_uses_unreported`]), as telemetry does for a side request of the harness whose
/// fee stands on no line it reads. The uses it lists are then not all the uses of the request, and
/// its cost is unknown ([`CostError::UsesUnreported`]): never a known cost from uses that nobody
/// counted. A billing made by [`Billing::new`] reports its uses, as every billing did before the
/// member was added.
///
/// Conditions are sorted by name with each name once, and uses by unit with each unit once, so
/// that one billing has one spelling. A condition or a unit that a vendor adds later is one more
/// value, and no new version of any kind. Serialised as
/// `{"conditions":[{"name":"speed","setting":"fast"}],"uses":[{"unit":"web_search_requests","count":2}]}`,
/// and with `"uses_unreported":true` after the uses where they are not reported. A billing whose
/// uses are reported is written without the member, as it was before.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "Written", into = "Written")]
pub struct Billing {
    fields: BillingFields,
    uses_unreported: bool,
}

impl Billing {
    /// A request billed under no condition, with no use beside its tokens, and its uses reported.
    pub const NONE: Self = Self {
        fields: BillingFields {
            conditions: Vec::new(),
            uses: Vec::new(),
        },
        uses_unreported: false,
    };

    /// Makes the billing of a request whose uses are reported from its fields, or says which rule
    /// they break.
    pub fn new(fields: BillingFields) -> Result<Self, CostError> {
        fields.check()?;
        Ok(Self {
            fields,
            uses_unreported: false,
        })
    }

    /// This billing, saying that the uses of the request are not reported: the source that writes
    /// it could not see them, so its cost is unknown ([`CostError::UsesUnreported`]).
    #[must_use]
    pub fn with_uses_unreported(self) -> Self {
        Self {
            uses_unreported: true,
            ..self
        }
    }

    /// Whether the billing says that the uses of the request are not reported.
    pub fn uses_unreported(&self) -> bool {
        self.uses_unreported
    }

    /// The fields, to change them and make the value again. Whether the uses are reported is not
    /// among them: [`Billing::new`] makes a billing that reports them, and
    /// [`Billing::with_uses_unreported`] says otherwise again.
    pub fn into_fields(self) -> BillingFields {
        self.fields
    }
}

impl core::ops::Deref for Billing {
    type Target = BillingFields;

    fn deref(&self) -> &BillingFields {
        &self.fields
    }
}

impl TryFrom<BillingFields> for Billing {
    type Error = CostError;

    fn try_from(fields: BillingFields) -> Result<Self, CostError> {
        Self::new(fields)
    }
}

impl From<Billing> for BillingFields {
    fn from(billing: Billing) -> Self {
        billing.fields
    }
}

/// A billing as it is written: the two lists of [`BillingFields`], and the member that says that
/// the uses are not reported, which stands only where it is `true`. The data of an event that
/// writes it `false` is not as this build writes it, so the reader of events refuses it.
///
/// The schema names this form `Billing`, and it is the billing of the second version of
/// `model_request.completed` alone, which this build writes only for a request whose uses are not
/// reported. So the schema asks for the member there, and a text of the second version without it
/// is refused by the schema as by the reader. A billing whose uses are reported is written in the
/// first version, whose schema names its form, the fields without the member, `BillingFields`.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "Billing", transform = member_required)]
struct Written {
    /// The conditions, by name.
    conditions: Vec<Condition>,
    /// The uses that are no tokens, by unit.
    uses: Vec<UseCount>,
    /// That the uses are not reported: `true`. A billing whose uses are reported is written without
    /// the member.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    #[schemars(schema_with = "only_true")]
    uses_unreported: bool,
}

/// The schema of a member that stands only as `true`.
fn only_true(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({ "const": true })
}

/// The schema of [`Written`] asks for the member that says that the uses are not reported, as
/// the second version of `model_request.completed`, the one place of this form, always holds it.
fn member_required(schema: &mut schemars::Schema) {
    if let Some(required) = schema
        .get_mut("required")
        .and_then(serde_json::Value::as_array_mut)
    {
        required.push("uses_unreported".into());
    }
}

impl TryFrom<Written> for Billing {
    type Error = CostError;

    fn try_from(written: Written) -> Result<Self, CostError> {
        let billing = Self::new(BillingFields {
            conditions: written.conditions,
            uses: written.uses,
        })?;
        Ok(Self {
            uses_unreported: written.uses_unreported,
            ..billing
        })
    }
}

impl From<Billing> for Written {
    fn from(billing: Billing) -> Self {
        Self {
            conditions: billing.fields.conditions,
            uses: billing.fields.uses,
            uses_unreported: billing.uses_unreported,
        }
    }
}

/// The fields of a billing: its conditions and its uses. [`Billing::new`] checks them. Written
/// alone, as the first version of `model_request.completed` writes a billing, they say nothing of
/// whether the uses are reported, which is to say that they are.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BillingFields {
    /// The conditions, by name.
    pub conditions: Vec<Condition>,
    /// The uses that are no tokens, by unit.
    pub uses: Vec<UseCount>,
}

/// One condition a request was billed under: a name and its setting, as the harness reported
/// them. Serialised as `{"name":"speed","setting":"fast"}`.
#[derive(
    Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    /// The name, such as `service_tier`.
    pub name: ExternalId,
    /// The setting, such as `batch`.
    pub setting: ExternalId,
}

/// How many times a request used one unit that is no token, such as a web search. Serialised as
/// `{"unit":"web_search_requests","count":2}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UseCount {
    /// The unit, as the harness names it.
    pub unit: ExternalId,
    /// How many, from 1 to 2^53 - 1.
    pub count: Count<1>,
}

impl BillingFields {
    /// The rules of a billing: conditions by name and uses by unit, each once. A use keeps its
    /// bounds by the type of its count.
    fn check(&self) -> Result<(), CostError> {
        if !names_once(&self.conditions) {
            return Err(CostError::Conditions);
        }
        if !self.uses.windows(2).all(|pair| pair[0].unit < pair[1].unit) {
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
    use crate::cost::MAX_EXACT;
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
        assert_eq!(read(most).unwrap().uses[0].count.get(), MAX_EXACT);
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

    /// A billing says that its uses are not reported by a member after the uses that stands only
    /// as `true`. Without it the uses are reported, so a billing written before the member reads
    /// as one that reports them, and writes back as it was.
    #[test]
    fn a_billing_says_where_its_uses_are_not_reported() {
        let reported = r#"{"conditions":[],"uses":[{"unit":"web_search_requests","count":1}]}"#;
        let billing = read(reported).unwrap();
        assert!(!billing.uses_unreported());
        assert_eq!(serde_json::to_string(&billing).unwrap(), reported);
        let unreported = r#"{"conditions":[{"name":"speed","setting":"normal"}],"uses":[],"uses_unreported":true}"#;
        let billing = read(unreported).unwrap();
        assert!(billing.uses_unreported());
        assert_eq!(serde_json::to_string(&billing).unwrap(), unreported);
        let fields = billing.clone().into_fields();
        let made = Billing::new(fields.clone()).unwrap();
        assert!(!made.uses_unreported());
        assert_eq!(made.clone().with_uses_unreported(), billing);
        assert_eq!(BillingFields::from(billing), fields);
        assert!(!Billing::NONE.uses_unreported());
        // A member written `false` says what no member says, and is written as no member. The
        // reader of events refuses it, as it is not what this build writes.
        let said = read(r#"{"conditions":[],"uses":[],"uses_unreported":false}"#).unwrap();
        assert_eq!(said, Billing::NONE);
        for broken in [
            r#"{"conditions":[],"uses":[],"uses_unreported":"yes"}"#,
            r#"{"conditions":[],"uses":[],"uses_unreported":1}"#,
            r#"{"conditions":[],"uses":[],"uses_unreported":null}"#,
            r#"{"conditions":[],"uses":[],"unreported":true}"#,
            r#"{"conditions":[{"name":"speed","setting":"fast"},{"name":"speed","setting":"normal"}],"uses":[],"uses_unreported":true}"#,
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
