//! The list of the router, `router.sessions`, as the daemon makes it: the ledger of shadow mode of
//! block B19 follows the log beside the projection of cost (`hub.rs`, `followed`), and each item
//! is made from the two by [`view_of`], one for each session whose start the ledger took and whose
//! agent and run it knows.
//!
//! - **The order** is that of `sessions.list`: newest first, by the start of the session and then
//!   by its id, both descending. The server narrows and pages the list (`hive_api::server`).
//! - **A refusal** is the one that the writer of shadow mode keeps for the session's own agent
//!   ([`Shadow::refused`]): a session refused with no dial of its tier on its harness reads as
//!   `refused` with `no_dial`. The writer keeps its refusals in memory, so a restart forgets them
//!   until its first pass over the log decides again.
//!
//! **The writer of shadow mode** runs in the daemon (B19's `hive_router::shadow::writer`). Each
//! job of the ingest, after the ingest took its events and before the job commits, catches up the
//! ledger as the writer sees it and appends the shadow decision of every subject that it holds
//! pending ([`decisions`]): so a session's start and its decision are kept together, and the next
//! job decides nothing again. At its start the daemon runs one such job over the whole log, which
//! decides the sessions that ran while no writer ran. The policy of a session is the one that the
//! snapshot of the registry that stands gives its project, with the router file of the checkout of
//! its workspace as its own where the tree knows that checkout (D15 of B19, [`Policies`]). A new
//! snapshot makes the writer forget its refusals and the sessions that had no policy (D16 of B19).
//! Where the ledger holds a subject with more than one shadow decision, which no writer writes, the
//! daemon says how many in its log ([`Ledger::twice`]), once each time the count rises.
//! - **The drift** judges each request by the spellings of the models that the build ships
//!   ([`files::spellings`]).
//! - **A sum past what the API holds** refuses the list with `500 internal`, as the cost refuses a
//!   table that it cannot sum.

use core::cmp::Reverse;
use std::sync::{Arc, Mutex, PoisonError};

use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::router::RouterSessionView;
use hive_core::clock::{Clock, Entropy, draw};
use hive_core::event::{Event, EventId};
use hive_core::id::NodeId;
use hive_core::place::Folder;
use hive_router::contract::Policy;
use hive_router::rules::files;
use hive_router::shadow::decide::Facts;
use hive_router::shadow::drift::Spellings;
use hive_router::shadow::ledger::Ledger;
use hive_router::shadow::writer::Shadow;
use hive_store::contract::StoreError;
use hive_store::projections::cost::Cost;
use hive_store::projections::tree::Tree;

use crate::cli::router::view::view_of;

/// What the daemon keeps for the list of the router beside its projections: the memory of the
/// writer of shadow mode, with its refusals, and the spellings by which a drift is judged.
#[derive(Clone, Debug)]
pub struct Routing {
    /// The writer's memory, whose refusals the list shows, shared with the jobs of the writer.
    pub shadow: Arc<Mutex<Shadow>>,
    /// The spellings of the models, one model each.
    pub spellings: Spellings,
}

impl Routing {
    /// What a daemon keeps at its start: no refusal, and the spellings of the models of the build.
    pub fn new() -> Self {
        Self {
            shadow: Arc::new(Mutex::new(Shadow::new())),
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
        let shadow = self
            .routing
            .shadow
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let refused = shadow.refused();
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

/// The policies by which the writer of shadow mode decides a session: those of one snapshot of the
/// registry (`defined.rs`), or none.
pub trait Policies: Send + Sync {
    /// The policy of a session's facts, the checkout of its workspace being `checkout` where the
    /// tree knows it, or `None` where there is none and the session waits.
    fn policy(&self, facts: &Facts, checkout: Option<&Folder>) -> Option<Policy>;
}

/// No policy: the writer decides nothing, as before the registry gives one.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoPolicies;

impl Policies for NoPolicies {
    fn policy(&self, _: &Facts, _: Option<&Folder>) -> Option<Policy> {
        None
    }
}

/// The texts of the shadow decisions of every subject that `ledger` holds pending and the writer
/// `shadow` does not refuse, each under an id made from `clock` and `entropy`, on the node
/// `node`. The checkout of a session's workspace is the one that `tree` records for it, where the
/// workspace is a folder of `node`, the node of the home whose registry gives the policies.
///
/// # Errors
///
/// A source of randomness that gives nothing, or a decision that is no event, which no writer of
/// B19 makes: the job then writes nothing of what it took.
pub fn decisions(
    shadow: &mut Shadow,
    ledger: &Ledger,
    tree: &Tree,
    policies: &dyn Policies,
    node: NodeId,
    (clock, entropy): (&dyn Clock, &dyn Entropy),
) -> Result<Vec<String>, StoreError> {
    let decided = shadow.decide(ledger, &mut |facts| {
        let checkout = tree
            .place(facts.found.workspace())
            .filter(|place| place.node == node)
            .and_then(|place| place.checkout);
        policies.policy(facts, checkout.as_ref())
    });
    decided
        .into_iter()
        .map(|event| {
            let id = draw(clock, entropy)
                .map_err(|error| StoreError::new(format!("no id for a shadow decision: {error}")))?
                .id(EventId::new);
            let event = Event::new(event.fields(id, node)).map_err(|error| {
                StoreError::new(format!("a shadow decision is no event: {error}"))
            })?;
            serde_json::to_string(&event).map_err(|error| {
                StoreError::new(format!("a shadow decision is not written: {error}"))
            })
        })
        .collect()
}
