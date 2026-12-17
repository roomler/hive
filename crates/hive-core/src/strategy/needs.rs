//! Generators of needs-you items and answers.

use proptest::option::of;
use proptest::prelude::*;

use crate::event::{EventId, needs};
use crate::needs::{
    AnswerFields, FailureCause, NeedsYouId, NeedsYouKind, NeedsYouOption, RaisedItem,
    RaisedItemFields,
};
use crate::task::{ChecklistItemId, TaskId};

use super::event::{Generator, kind};
use super::{
    account_ref, body_ref, decider, handle, id, limit_window, secret_ref, step_instance, timestamp,
};

/// Any cause of a failure, with its facts.
pub fn failure_cause() -> impl Strategy<Value = FailureCause> {
    prop_oneof![
        Just(FailureCause::Crashed {}),
        id(EventId::new).prop_map(|iteration| FailureCause::LoopStopped { iteration }),
        (id(TaskId::new), id(ChecklistItemId::new))
            .prop_map(|(task, item)| FailureCause::CheckFailedTwice { task, item }),
        id(EventId::new).prop_map(|ran| FailureCause::TemplateFailed { ran }),
    ]
}

/// Any kind of needs-you item.
pub fn needs_you_kind() -> impl Strategy<Value = NeedsYouKind> {
    let limit = (of(account_ref()), of(account_ref()), of(limit_window())).prop_map(
        |(used_up, move_to, window)| NeedsYouKind::Limit {
            used_up,
            move_to,
            window,
        },
    );
    prop_oneof![
        id(EventId::new).prop_map(|request| NeedsYouKind::Permission { request }),
        Just(NeedsYouKind::Question {}),
        Just(NeedsYouKind::Plan {}),
        step_instance().prop_map(|step| NeedsYouKind::Gate { step }),
        Just(NeedsYouKind::Done {}),
        limit,
        id(EventId::new).prop_map(|reached| NeedsYouKind::Budget { reached }),
        failure_cause().prop_map(|cause| NeedsYouKind::Failure { cause }),
        (id(TaskId::new), id(ChecklistItemId::new))
            .prop_map(|(task, item)| NeedsYouKind::Review { task, item }),
        secret_ref().prop_map(|secret| NeedsYouKind::Secret { secret }),
        id(EventId::new).prop_map(|firing| NeedsYouKind::Firing { firing }),
        handle().prop_map(|handle| NeedsYouKind::Handle { handle }),
    ]
}

/// The fields of a raised needs-you item, whose recommendation may not be one of its options.
pub fn any_raised_item_fields() -> impl Strategy<Value = RaisedItemFields> {
    let option = (body_ref(), body_ref()).prop_map(|(text, then)| NeedsYouOption { text, then });
    let options = proptest::collection::vec(option, 0..3);
    let body = (needs_you_kind(), body_ref(), options);
    let rest = (id(NeedsYouId::new), of(0..4u32), of(timestamp()));
    (body, rest).prop_map(|((kind, question, options), (id, recommended, deadline))| {
        RaisedItemFields {
            id,
            kind,
            question,
            options,
            recommended,
            deadline,
        }
    })
}

/// The generators of the data of the needs-you family. An answer chooses or says something.
pub(super) fn needs_kinds() -> Vec<Generator> {
    let raised = any_raised_item_fields()
        .prop_filter_map("a raised item breaks a rule", |fields| {
            RaisedItem::new(fields).ok()
        });
    let answered = (
        id(NeedsYouId::new),
        proptest::option::of(0..4_u32),
        proptest::option::of(body_ref()),
    )
        .prop_filter("an answer says nothing", |(_, choice, text)| {
            choice.is_some() || text.is_some()
        })
        .prop_map(|(item, choice, text)| needs::Answered { item, choice, text });
    let expired = id(NeedsYouId::new).prop_map(|item| needs::Expired { item });
    let withdrawn = (id(NeedsYouId::new), id(EventId::new))
        .prop_map(|(item, cause)| needs::Withdrawn { item, cause });
    let deferred = (id(NeedsYouId::new), timestamp())
        .prop_map(|(item, until)| needs::Deferred { item, until });
    vec![
        kind(raised),
        kind(answered),
        kind(expired),
        kind(withdrawn),
        kind(deferred),
    ]
}

/// The fields of an answer, which may break its rules.
pub fn any_answer_fields() -> impl Strategy<Value = AnswerFields> {
    (decider(), timestamp(), of(0..4u32), of(body_ref())).prop_map(|(by, at, choice, text)| {
        AnswerFields {
            by,
            at,
            choice,
            text,
        }
    })
}
