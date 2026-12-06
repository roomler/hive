//! Generators of needs-you items and answers.

use proptest::option::of;
use proptest::prelude::*;

use crate::event::EventId;
use crate::needs::{AnswerFields, NeedsYouId, NeedsYouKind, NeedsYouOption, RaisedItemFields};
use crate::task::{ChecklistItemId, TaskId};

use super::{account_ref, body_ref, decider, every, id, limit_window, name, secret_ref, timestamp};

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
        (name(), name()).prop_map(|(workflow, step)| NeedsYouKind::Gate { workflow, step }),
        Just(NeedsYouKind::Done {}),
        limit,
        Just(NeedsYouKind::Budget {}),
        every().prop_map(|cause| NeedsYouKind::Failure { cause }),
        (id(TaskId::new), id(ChecklistItemId::new))
            .prop_map(|(task, item)| NeedsYouKind::Review { task, item }),
        secret_ref().prop_map(|secret| NeedsYouKind::Secret { secret }),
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
