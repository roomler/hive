//! Generators of the data of the secret family.

use proptest::option::of;
use proptest::prelude::*;

use super::cost::any_count;
use super::event::{Generator, kind};
use super::{every, external_id, handle, id, name, secret_ref};
use crate::event::EventId;
use crate::event::secret::{self, DenyReason, Door, OpenDoor};
use crate::handle::{PatternName, Reach, Scope, SecretRef};
use crate::id::{NodeId, ProjectId};
use crate::name::RoleName;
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
        Just(DenyReason::GrantRevoked {}),
        Just(DenyReason::GrantUnnamed {}),
    ]
}

/// A list of a scope: every one, or up to a few named, none twice.
pub fn reach<T: PartialEq + core::fmt::Debug + Clone + 'static>(
    one: impl Strategy<Value = T> + 'static,
) -> impl Strategy<Value = Reach<T>> {
    prop_oneof![
        Just(Reach::Every {}),
        proptest::collection::vec(one, 0..4).prop_map(|mut only| {
            let mut seen = Vec::new();
            only.retain(|one| {
                let new = !seen.contains(one);
                if new {
                    seen.push(one.clone());
                }
                new
            });
            Reach::Only { only }
        }),
    ]
}

/// Who may use a handle.
pub fn scope() -> impl Strategy<Value = Scope> {
    (
        reach(id(ProjectId::new)),
        reach(name::<RoleName>()),
        reach(id(NodeId::new)),
    )
        .prop_map(|(projects, roles, nodes)| Scope {
            projects,
            roles,
            nodes,
        })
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
    let stored = (handle(), every(), every(), scope(), every()).prop_map(
        |(handle, backend, delivery, scope, guard)| secret::Stored {
            handle,
            backend,
            delivery,
            scope,
            guard,
        },
    );
    let rotated = (handle(), every()).prop_map(|(handle, guard)| secret::Rotated { handle, guard });
    let scoped = (handle(), scope()).prop_map(|(handle, scope)| secret::Scoped { handle, scope });
    let removed = handle().prop_map(|handle| secret::Removed { handle });
    let passed = (
        secret_ref_or_none(),
        prop_oneof![Just(OpenDoor::TypedPrompt {}), Just(OpenDoor::Stored {})],
    )
        .prop_map(|((secret, event), door)| secret::Unchecked {
            door,
            secret,
            event,
        });
    let allowed = (
        name::<PatternName>(),
        of(id(ProjectId::new)),
        of(id(ProjectId::new)),
    )
        .prop_map(|(pattern, project, within)| secret::Allowed {
            pattern,
            project,
            within,
        });
    let searched = (id(EventId::new), any_count())
        .prop_map(|(passed, found)| secret::Searched { passed, found });
    let allowance_ended = id(EventId::new).prop_map(|allowed| secret::AllowanceEnded { allowed });
    let file_allowed = (id(ProjectId::new), id(NeedsYouId::new))
        .prop_map(|(project, answered)| secret::FileAllowed { project, answered });
    vec![
        kind(used),
        kind(denied),
        kind(caught),
        kind(exposed),
        kind(stored),
        kind(rotated),
        kind(scoped),
        kind(removed),
        kind(passed),
        kind(allowed),
        kind(searched),
        kind(allowance_ended),
        kind(file_allowed),
    ]
}

/// What was found in a text that had passed, with the event that holds it where one does, or
/// nothing where nothing was looked for.
fn secret_ref_or_none() -> impl Strategy<Value = (Option<SecretRef>, Option<EventId>)> {
    prop_oneof![
        Just((None, None)),
        (secret_ref(), of(id(EventId::new))).prop_map(|(secret, event)| (Some(secret), event)),
    ]
}
