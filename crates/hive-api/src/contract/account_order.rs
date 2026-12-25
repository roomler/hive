//! The person's word on the order of their accounts: a skip of one account, and a new order of all of
//! them (`docs/concepts/account.md`).
//!
//! - `POST /v1/account-order`: `account-order.set`, a command of [`crate::contract::command`] recorded as
//!   `account.reordered`. It gives the whole order, and the order that the person was shown.
//! - `POST /v1/account-order/skips`: `account-order.skip`, a command recorded as `account.skip_set`. It
//!   leaves an account out until a time or until the person takes it back, or takes that back.
//!
//! **Both are the person's alone.** As with a budget, the sender of the request decides that and not the
//! kind of its credential: a command that a process of a session sends is `422 command_refused`, so no
//! agent moves its work to another account of the person by itself. Each running session may have sent it,
//! so a command that does not come from a page is refused in the same way while the process of one of them
//! is not known. Neither needs the setting [`steer`](crate::contract::launch::SETTING).
//!
//! **The order stands in the accounts file and nowhere else.** The server writes the one line `order` of
//! that file and keeps every other byte of it. The event says who changed the order, when, and what it
//! was.
//!
//! - `seen` is the order that the person was shown, as `accounts.list` gives it, and it is judged first.
//!   Where it is not the order of the list, because the accounts were put in another order or because one
//!   came or went, the answer is `409 command_conflict` whatever `order` holds, and nothing is written. So
//!   of two new orders that are sent at once the second is refused, since the order that it saw is no longer
//!   the one that holds.
//! - Then `order` is held against the list: it names each account of it once. One that names an account
//!   twice, leaves one out or names another one is `422 command_refused`, as the order that stands already
//!   is.
//! - A file that is a link or that does not read holds no order to judge these two by, and one that changed
//!   while it was written was judged by an older one. Each is `422 command_refused`, and stays as it is.
//!
//! **The last word on a skip holds**, whoever of the person's surfaces sent it. An account that is not of
//! the person's list is `404 not_found`. An end that has passed is `422 command_refused`, and so is an end
//! for a skip that is taken back, since it would say nothing. A body that leaves `until` out is
//! `400 bad_body`, so that no account is left out for good by a field that was forgotten.
//!
//! What an order and a skip lead to is in the list of the accounts
//! ([`AccountView::state`](crate::contract::views::AccountView::state)).
//!
//! The resource is of phase 2. A server that does not serve it answers both routes `501 not_built`, and
//! `GET /v1/installation` does not name it under `serves`.

use schemars::{JsonSchema, Schema};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use hive_core::id::AccountId;
use hive_core::time::Timestamp;

/// `POST /v1/account-order`: put the accounts of the person in another order. The command that records it
/// as `account.reordered`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OrderBody {
    /// Each account of the person's list once, in the new order.
    pub order: Vec<AccountId>,
    /// The order that the person was shown, as `accounts.list` gave it. It is judged before `order`.
    pub seen: Vec<AccountId>,
}

/// `POST /v1/account-order/skips`: leave an account out of every order, or take that back. The command
/// that records it as `account.skip_set`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(transform = until_is_said)]
pub struct SkipBody {
    /// The account, one of the person's list.
    pub account: AccountId,
    /// Whether it is left out. `false` takes a skip back, and changes nothing where none stands.
    pub skipped: bool,
    /// When the skip ends by itself, or `null` where it holds until the person takes it back. It is `null`
    /// where `skipped` is `false`. It is always said.
    #[serde(deserialize_with = "said")]
    pub until: Option<Timestamp>,
}

/// Reads an end that stands in the body, `null` as well. A field that a reader of its own reads has no
/// value where it is left out, so a body without it is refused.
fn said<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Timestamp>, D::Error> {
    Option::deserialize(deserializer)
}

/// States in the schema that the end is always said, as [`said`] reads it.
fn until_is_said(schema: &mut Schema) {
    if let Some(required) = schema.get_mut("required").and_then(Value::as_array_mut) {
        required.push("until".into());
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const ID: &str = "019af463-8f9b-7001-8203-040506070809";

    #[test]
    fn a_skip_says_its_end_or_that_it_has_none() {
        for (skipped, until) in [
            (true, json!("2026-12-06T11:00:00.000Z")),
            (true, Value::Null),
            (false, Value::Null),
        ] {
            let body = json!({ "account": ID, "skipped": skipped, "until": until });
            let read: SkipBody =
                serde_json::from_value(body.clone()).unwrap_or_else(|why| panic!("{body}: {why}"));
            assert_eq!(read.until.is_none(), until.is_null(), "{body}");
            assert_eq!(serde_json::to_value(read).expect("a body writes"), body);
        }
        let without = json!({ "account": ID, "skipped": true });
        let why = serde_json::from_value::<SkipBody>(without)
            .expect_err("no account is left out for good by a field that was forgotten");
        assert!(why.to_string().contains("missing field `until`"), "{why}");
        let schema = schemars::schema_for!(SkipBody);
        let mut required: Vec<&str> = schema.as_value()["required"]
            .as_array()
            .expect("the body has fields that are always said")
            .iter()
            .filter_map(Value::as_str)
            .collect();
        required.sort_unstable();
        assert_eq!(required, ["account", "skipped", "until"]);
    }

    #[test]
    fn a_new_order_comes_with_the_order_that_was_shown() {
        let body = json!({ "order": [ID], "seen": [ID] });
        let read: OrderBody = serde_json::from_value(body.clone()).expect("an order reads");
        assert_eq!(serde_json::to_value(read).expect("a body writes"), body);
        for left_out in ["order", "seen"] {
            let mut without = body.clone();
            without.as_object_mut().expect("an object").remove(left_out);
            serde_json::from_value::<OrderBody>(without)
                .expect_err("an order is never written over one that was not seen");
        }
    }
}
