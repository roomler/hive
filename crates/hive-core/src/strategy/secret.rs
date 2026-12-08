//! Generators of the data of the secret family.

use proptest::option::of;
use proptest::prelude::*;

use super::event::{Generator, kind};
use super::{every, external_id, handle, id, secret_ref};
use crate::event::secret::{self, DenyReason, Door};
use crate::needs::NeedsYouId;

/// Any door of the sanitizer. A door of a call names the call.
pub fn door() -> impl Strategy<Value = Door> {
    let call = || (of(external_id()), external_id());
    prop_oneof![
        Just(Door::Composed {}),
        Just(Door::TypedPrompt {}),
        call().prop_map(|(harness_id, tool)| Door::ToolCall { harness_id, tool }),
        call().prop_map(|(harness_id, tool)| Door::ConnectorResult { harness_id, tool }),
        call().prop_map(|(harness_id, tool)| Door::HarnessResult { harness_id, tool }),
        Just(Door::Stored {}),
    ]
}

/// Any reason of the vault to refuse a handle.
pub fn deny_reason() -> impl Strategy<Value = DenyReason> {
    prop_oneof![
        Just(DenyReason::Project {}),
        Just(DenyReason::Role {}),
        Just(DenyReason::Node {}),
        Just(DenyReason::Unknown {}),
        id(NeedsYouId::new).prop_map(|item| DenyReason::Person { item }),
    ]
}

/// The generators of the data of the secret family. A catch is one that its door allows.
pub(super) fn secret_kinds() -> Vec<Generator> {
    let used =
        (handle(), every(), of(id(NeedsYouId::new))).prop_map(|(handle, delivery, answered)| {
            secret::Used {
                handle,
                delivery,
                answered,
            }
        });
    let caught = (secret_ref(), door(), every())
        .prop_map(|(secret, door, action)| secret::Caught {
            secret,
            door,
            action,
        })
        .prop_filter("the door does not allow the action", |caught| {
            caught.allowed().is_ok()
        });
    let denied =
        (handle(), deny_reason()).prop_map(|(handle, reason)| secret::Denied { handle, reason });
    let exposed =
        (secret_ref(), of(external_id()), external_id()).prop_map(|(secret, harness_id, tool)| {
            secret::Exposed {
                secret,
                harness_id,
                tool,
            }
        });
    vec![kind(used), kind(denied), kind(caught), kind(exposed)]
}
