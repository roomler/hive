//! The list of the router, `router.sessions`, as the daemon makes it: the ledger of shadow mode of
//! block B19 follows the log beside the projection of cost (`hub.rs`, `followed`), and each item
//! is made from the two by [`view_of`], one for each session whose start the ledger took and whose
//! agent and run it knows.
//!
//! - **The order** is that of `sessions.list`: newest first, by the start of the session and then
//!   by its id, both descending. The server narrows and pages the list (`hive_api::server`).
//! - **A refusal** is the one that the writer of shadow mode keeps for the session's own agent
//!   ([`Shadow::refused`]): a session refused with no dial of its tier on its harness reads as
//!   `refused` with `no_dial`. The daemon runs no writer yet, so it keeps no refusal, and every
//!   session that the log decided nothing for reads as `undecided`.
//! - **The drift** judges each request by the spellings of the models that the build ships
//!   ([`files::spellings`]).
//! - **A sum past what the API holds** refuses the list with `500 internal`, as the cost refuses a
//!   table that it cannot sum.

use core::cmp::Reverse;

use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::router::RouterSessionView;
use hive_router::rules::files;
use hive_router::shadow::drift::Spellings;
use hive_router::shadow::ledger::Ledger;
use hive_router::shadow::writer::Shadow;
use hive_store::projections::cost::Cost;

use crate::cli::router::view::view_of;

/// What the daemon keeps for the list of the router beside its projections: the memory of the
/// writer of shadow mode, with its refusals, and the spellings by which a drift is judged.
#[derive(Clone, Debug)]
pub struct Routing {
    /// The writer's memory, whose refusals the list shows.
    pub shadow: Shadow,
    /// The spellings of the models, one model each.
    pub spellings: Spellings,
}

impl Routing {
    /// What a daemon keeps at its start: no refusal, and the spellings of the models of the build.
    pub fn new() -> Self {
        Self {
            shadow: Shadow::new(),
            spellings: files::spellings(),
        }
    }
}

impl Default for Routing {
    fn default() -> Self {
        Self::new()
    }
}

/// The list of the router over the ledger and the projection of cost as of one cursor.
#[derive(Clone, Copy, Debug)]
pub struct Routed<'a> {
    /// The ledger of shadow mode.
    pub ledger: &'a Ledger,
    /// The projection of cost, whose requests and table make the costs of an item.
    pub cost: &'a Cost,
    /// What the daemon keeps beside them.
    pub routing: &'a Routing,
}

impl Routed<'_> {
    /// The items of the list, newest first, or the refusal of a list with a sum past what the API
    /// holds.
    pub fn items(&self) -> Result<Vec<RouterSessionView>, Problem> {
        let refused = self.routing.shadow.refused();
        let mut items = Vec::new();
        for session in self.ledger.sessions() {
            let why = self
                .ledger
                .facts(session)
                .and_then(|facts| refused.get(&(session, facts.agent)));
            let made = view_of(
                self.ledger,
                session,
                why,
                self.cost,
                &self.routing.spellings,
            )
            .map_err(|error| {
                Problem::new(
                    ErrorCode::Internal,
                    format!("The list of the router is not made: {error}."),
                )
            })?;
            items.extend(made);
        }
        items.sort_by_key(|item| Reverse((item.started_at, item.session)));
        Ok(items)
    }
}
