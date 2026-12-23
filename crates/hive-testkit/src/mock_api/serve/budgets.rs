//! The command of the mock that sets a budget, where it was started to take it
//! ([`super::Options::budgets`]).
//!
//! The mock writes no event and weighs nothing, as with the commands of the inbox: it answers the
//! command `202` and holds no budget after it. Its log has no cap and its files none, and each of
//! them reads, so its answer names no other cap and nothing that it could not ask. A place that its
//! log does not hold is `404 not_found`.

use hive_api::contract::budgets::{BudgetAccepted, BudgetOf};
use hive_api::contract::command::Accepted;
use hive_api::contract::error::{ErrorCode, Problem};
use hive_core::actor::Actor;

/// Whether the place of a budget stands in the views of the log.
pub(super) fn stands(place: &BudgetOf, views: &super::super::golden::Views) -> bool {
    match place {
        BudgetOf::Run { run } => views.runs.iter().any(|view| view.run.id == *run),
        BudgetOf::Project { project } => views
            .projects
            .iter()
            .any(|view| view.project.id == *project),
        BudgetOf::Account { account } => {
            let mut listed = views
                .accounts
                .iter()
                .filter_map(|view| view.account.as_ref());
            listed.any(|listed| listed.id == *account)
        }
    }
}

/// The refusal of the command by `actor`, or `None` where the mock takes it.
pub(super) fn refused(actor: Option<&Actor>) -> Option<Problem> {
    (!matches!(actor, Some(Actor::Person { .. }))).then(|| {
        Problem::new(
            ErrorCode::CommandRefused,
            "A budget is set by the person: the processes of a session set none.",
        )
    })
}

/// The answer to the command that it took.
pub(super) fn accepted(accepted: Accepted) -> BudgetAccepted {
    BudgetAccepted {
        accepted,
        binds: Vec::new(),
        unweighed: Vec::new(),
    }
}
