//! The list of the router, `router.sessions`, as the daemon makes it: the ledger of shadow mode of
//! block B19 follows the log beside the projection of cost (`hub.rs`, `followed`), and each item
//! is made from the two by [`view_of`], one for each session whose start the ledger took and whose
//! agent and run it knows.
//!
//! - **The order** is that of `sessions.list`: newest first, by the start of the session and then
//!   by its id, both descending. The server narrows and pages the list (`hive_api::server`).
//! - **A folded group** keeps its sessions in the list: the fold writes the item of each of its
//!   sessions as a row of the family `router` ([`Routed::item`], `hive_api::server::rows`), while
//!   the ledger and the cost still hold the group, and the server reads a page across the items
//!   that the ledger gives and those rows, an item of the ledger winning over the row of its
//!   session.
//! - **A refusal** is the one that the writer of shadow mode keeps for the session's own agent
//!   ([`Shadow::refused`]): a session refused with no dial of its tier on its harness reads as
//!   `refused` with `no_dial`, and one whose launch would wait ([`Shadow::waiting`]) with `waits`, why, and
//!   the file to mend. The writer keeps both in memory, so a restart forgets them
//!   until its first pass over the log decides again. The row of a folded session holds the
//!   refusal as the writer held it when the row was written, and keeps it across a restart.
//!
//! **The writer of shadow mode** runs in the daemon (B19's `hive_router::shadow::writer`), in a
//! pass of its own: a job of the writer of the store that catches up the ledger as the writer sees
//! it and appends the shadow decision of every subject that it holds pending ([`decisions`]), so
//! the next pass decides nothing again (`Hub::decide_shadow`). The hub asks for a pass once a job
//! that answers a request, or a batch of the scheduler, is kept, once a part asks after the inputs
//! that it handed, as the importer of transcripts asks once after a tick that handed some
//! (`Hub::ask_shadow`), and when the policies change (`Hub::shadow_due`), and a task of the
//! serving runs it, one at a time: what is asked while a pass runs makes one pass more after it
//! (`listen.rs`, The serving). So the job of a hook holds no work of the writer, and its answer
//! never waits for a pass: under load one pass decides what many hooks started, with one read of
//! the log and one append. A start is kept before its decision, so a daemon that stops between the
//! two leaves the session undecided until the pass of its next start. At its start the daemon runs
//! one pass over the whole log, which decides the sessions that ran while no writer ran. Each pass
//! asks only the subjects that came to wait since the pass before, and after new policies those
//! that the writer refused or found no policy for (B19's `Shadow::decide`), so what it costs does
//! not grow with the log. A pass whose decisions are not written gives them back to the writer
//! (B19's `Shadow::unwritten`), and the next pass asks them again.
//!
//! **The policy of a session** is the one that the snapshot of the registry that stands gives its
//! project, with the router file of the checkout that holds its workspace as its own where the tree
//! knows that folder (D15 of B19, [`Policies`]). That checkout is the nearest folder with a project
//! file at the workspace or above it, whatever git says of the folder. While files disagree about that
//! project, it is the policy by which a launch of the same work would be placed, and where that launch
//! would wait nothing is decided and the writer keeps why (`hive_router::rules::ways`), which the list shows. Where the
//! daemon reads the files of the person, the snapshot is the one that stands when the job decides, and
//! the writer first asks the registry for the checkout of the workspace of each subject, once for each
//! workspace in a run of the daemon (`Checkouts::below`): so a session that starts below a checkout, a
//! worker in it, and a session that the start decides after a restart, before any hook made that
//! checkout a root of the registry again, are each decided by the files of that checkout and never by a
//! part of the files. The pass asks no disk for that: it goes by the picture (`defined/below.rs`), and while nobody knows
//! that checkout, or a folder that the files name, it decides nothing and is made again once somebody does
//! ([`knows_more`]). The log names the folder, and a transcript may have named it before, so the
//! writer reads the way to it anew, and asks for no folder on another machine: beside itself where the
//! folder resolved when it was recorded, and on this node alone where it did not ([`Asks`]). It asks for
//! none behind a link of a repository either, which a pull may have put there since. The
//! policies and the writer's memory are kept under one lock ([`Writing`]), so a new snapshot, which
//! makes the writer forget its refusals and the sessions that waited (D16 of B19), cannot come between
//! the policies by which a job decides and what it keeps. The log leaves a value of the vault out of a
//! folder, so after a restart nobody knows such a folder until a hook names it: a pass decides nothing
//! of a session there, and asks again once one more folder is known ([`decisions`]). Where the ledger
//! holds a subject with more than one shadow decision, which no writer writes, the daemon says how many in its log
//! ([`Ledger::twice`]), once each time the count rises.
//! - **The drift** judges each request by the spellings of the models that the build ships
//!   ([`files::spellings`]).
//! - **A sum past what the API holds** refuses the list with `500 internal`, as the cost refuses a
//!   table that it cannot sum.

use core::cmp::Reverse;
use core::fmt;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, PoisonError};

use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::router::RouterSessionView;
use hive_core::clock::{Clock, Entropy, draw};
use hive_core::event::{Event, EventId};
use hive_core::id::{NodeId, SessionId, WorkspaceId};
use hive_core::place::Folder;
use hive_registry::kinds::accounts::Using;
use hive_router::rules::files;
use hive_router::shadow::decide::{Facts, ShadowEvent};
use hive_router::shadow::drift::Spellings;
use hive_router::shadow::ledger::Ledger;
use hive_router::shadow::writer::{OfRoutes, Shadow};
use hive_store::contract::StoreError;
use hive_store::ingest::places::Resolve;
use hive_store::projections::cost::Cost;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::places::Place;

use super::hub::Checkouts;
use super::placing::came::Came;
use crate::accounts::launch::OfFile;
use crate::cli::router::view::{NotDecided, view_of};

/// What the daemon keeps for the list of the router beside its projections: the memory of the
/// writer of shadow mode, with its refusals, and the spellings by which a drift is judged.
#[derive(Clone, Debug)]
pub struct Routing {
    /// The writer of shadow mode, whose refusals the list shows, shared with the jobs of the
    /// writer.
    pub shadow: Arc<Mutex<Writing>>,
    /// The spellings of the models, one model each.
    pub spellings: Spellings,
    /// The person's rules for using their accounts, by which the list of the accounts says how the order
    /// uses each (block B31).
    pub using: Using,
    /// What the accounts file says of a launch on this node, by which a launch takes the order (block B31).
    pub of_accounts: OfFile,
}

impl Routing {
    /// What a daemon keeps at its start: no refusal, the policies `policies`, and the spellings
    /// of the models of the build.
    pub fn new(policies: Arc<dyn Policies>) -> Self {
        Self {
            shadow: Arc::new(Mutex::new(Writing {
                shadow: Shadow::new(),
                policies,
                unknown: None,
                unread: BTreeSet::new(),
                is_read: false,
            })),
            spellings: files::spellings(),
            using: Using::default(),
            of_accounts: OfFile::default(),
        }
    }
}

impl Default for Routing {
    fn default() -> Self {
        Self::new(Arc::new(NoPolicies))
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
        let writing = self
            .routing
            .shadow
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut items = Vec::new();
        for session in self.ledger.sessions() {
            items.extend(self.made(session, &writing.shadow)?);
        }
        items.sort_by_key(|item| Reverse((item.started_at, item.session)));
        Ok(items)
    }

    /// The item of one session as [`Routed::items`] gives it, or `None` where the list gives
    /// none of it, or the refusal of an item with a sum past what the API holds.
    pub fn item(&self, session: SessionId) -> Result<Option<RouterSessionView>, Problem> {
        let writing = self
            .routing
            .shadow
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.made(session, &writing.shadow)
    }

    /// The item of a session, with why the writer took no decision, where it keeps why.
    fn made(
        &self,
        session: SessionId,
        shadow: &Shadow,
    ) -> Result<Option<RouterSessionView>, Problem> {
        let subject = self
            .ledger
            .facts(session)
            .map(|facts| (session, facts.agent));
        let not_decided = NotDecided {
            refused: subject.and_then(|subject| shadow.refused().get(&subject)),
            waits: subject.and_then(|subject| shadow.waiting().get(&subject)),
        };
        view_of(
            self.ledger,
            session,
            not_decided,
            self.cost,
            &self.routing.spellings,
        )
        .map_err(|error| {
            Problem::new(
                ErrorCode::Internal,
                format!("The list of the router is not made: {error}."),
            )
        })
    }
}

/// The policies by which the writer of shadow mode decides a session: those of one snapshot of the
/// registry (`defined.rs`), or none.
pub trait Policies: Send + Sync {
    /// What the routes give the request of a session's facts, whose workspace is the folder `folder` where the
    /// tree knows it: its policy, or that there is none or why a launch of it would wait, and then the session
    /// waits.
    fn policy(&self, facts: &Facts, folder: Option<&Folder>) -> OfRoutes;
}

/// The writer of shadow mode: its memory, and the policies of the snapshot of the registry that
/// stands, by which it decides where the daemon reads no files of the person, under one lock (the
/// module doc).
pub struct Writing {
    /// The writer's memory, whose refusals the list shows.
    pub shadow: Shadow,
    /// The policies that the registry gave last (`Hub::define_policies`).
    pub policies: Arc<dyn Policies>,
    /// How many folders were known as they came ([`Came::count`]) at the last pass that decided nothing of a subject
    /// since nobody knew its folder, or `None` where there is no such subject.
    unknown: Option<usize>,
    /// What the last pass did not know of the disk, so that it decided nothing of a subject.
    unread: BTreeSet<Unread>,
    /// Whether some of it came to be known since.
    is_read: bool,
}

/// What a pass did not know of the disk.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(in crate::daemon) enum Unread {
    /// The checkouts of a folder of the log, beside another.
    Checkouts(Folder, Folder),
    /// What the files define of the policies.
    Policies,
}

impl Unread {
    fn is_known(&self, checkouts: &dyn Checkouts) -> bool {
        match self {
            Self::Checkouts(folder, beside) => checkouts.knows_of_the_log(folder, beside),
            Self::Policies => checkouts.known_policies().is_ok(),
        }
    }
}

/// Whether the disk answered since for something of which the last pass of `writing` knew nothing. The next pass asks again
/// then ([`decisions`]). It asks no disk, and holds the lock of `writing` for no question.
pub fn knows_more(writing: &Mutex<Writing>, checkouts: &dyn Checkouts) -> bool {
    let of = || writing.lock().unwrap_or_else(PoisonError::into_inner);
    let unread = of().unread.clone();
    // Each is asked for, so that one pass of the picture brings them all.
    let known = unread.iter().filter(|one| one.is_known(checkouts)).count();
    if known > 0 {
        of().is_read = true;
    }
    known > 0
}

impl fmt::Debug for Writing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Writing")
            .field("shadow", &self.shadow)
            .finish_non_exhaustive()
    }
}

/// No policy: the writer decides nothing, as before the registry gives one.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoPolicies;

impl Policies for NoPolicies {
    fn policy(&self, _: &Facts, _: Option<&Folder>) -> OfRoutes {
        OfRoutes::NoRoutes
    }
}

/// The registry, as the writer of shadow mode asks it for the checkout of a workspace on the word of the
/// log.
#[derive(Clone, Copy)]
pub struct Asks<'a> {
    /// The checkouts of the registry.
    pub checkouts: &'a dyn Checkouts,
    /// The file system of the node.
    pub places: &'a dyn Resolve,
    /// The folders that hold a value of the vault, as they came. The log shows each without it.
    pub came: &'a Came,
}

impl Asks<'_> {
    /// Asks for the checkout that holds the folder of `place`, which becomes a root of the registry
    /// where one does. The log names the folder, so it is asked for through the links on its way as they
    /// are now: beside itself where it resolved when it was recorded, and otherwise on this node alone,
    /// since it was gone then, or a transcript named it. A link of a repository that took its place since is not
    /// followed, and what is behind it is no root for the word of the log (`Moves::reaches_by`).
    pub(in crate::daemon) fn ask(&self, place: &Place) -> Result<(), Unread> {
        let here = Folder::new(".").expect("a folder");
        let beside = if place.resolved { &place.folder } else { &here };
        let asked = (self.checkouts).of_the_log(&place.folder, beside, self.places);
        asked.map_err(|_| Unread::Checkouts(place.folder.clone(), beside.clone()))
    }
}

/// The texts of the shadow decisions of every subject that came to wait in `ledger` since the writer of
/// `writing` last decided, or that it is to ask again, and that it does not refuse, each under an id
/// made from `clock` and `entropy`, on the node `node`. The folder of a session's workspace is the one
/// that `tree` records for it, where it is a folder of `node`, the node of the home whose registry
/// gives the policies. Where the daemon reads the files of the person (`checkouts`), the policies are
/// those of the snapshot that stands, once the registry was asked for the checkout of each workspace
/// not in `asked`, which then holds it (the module doc). One whose folder holds a value of the vault is asked
/// for by the folder as a hook named it, and where nobody knows that, nobody has read its files, so nothing is
/// decided of it. Once one more folder is known as it came, the writer forgets as after a change of a file, and asks
/// again. So it does not matter whether the pass came before the hook that named the folder, or before the disk said
/// where that one leads.
///
/// **Nothing is decided of a subject of whose files nobody knows yet**: neither where the checkouts of its folder are not
/// known, as on a drive that is away, nor while a folder that the files name was not asked for. The writer asks again once
/// that is known ([`knows_more`]).
///
/// It gives the texts with the decisions that they write, which the caller gives back to the writer
/// where it does not write the texts (`Shadow::unwritten`).
///
/// # Errors
///
/// A source of randomness that gives nothing, or a decision that is no event, which no writer of
/// B19 makes: the writer is then given back every decision of the call, and the next asks them
/// again.
pub fn decisions(
    writing: &mut Writing,
    ledger: &mut Ledger,
    (tree, asked): (&Tree, &mut BTreeSet<WorkspaceId>),
    checkouts: Option<Asks<'_>>,
    node: NodeId,
    (clock, entropy): (&dyn Clock, &dyn Entropy),
) -> Result<(Vec<String>, Vec<ShadowEvent>), StoreError> {
    let Writing {
        shadow,
        policies,
        unknown,
        unread,
        is_read,
    } = writing;
    // The count is read before any folder is asked for: one that comes to be known meanwhile makes the next pass ask.
    let known = checkouts.map_or(0, |recorded| recorded.came.count());
    if unknown.is_some_and(|before| before != known) {
        *unknown = None;
        shadow.forget();
    }
    if std::mem::take(is_read) {
        unread.clear();
        shadow.forget();
    }
    let decided = shadow.decide(ledger, &mut |facts| {
        let workspace = facts.found.workspace();
        let place = tree.place(workspace).filter(|place| place.node == node);
        let Some(recorded) = checkouts else {
            return policies.policy(facts, place.as_ref().map(|place| &place.folder));
        };
        let came = place.as_ref().map(|place| recorded.came.place(place));
        let Some(place) = came.map_or(Some(None), |place| place.map(Some)) else {
            *unknown = Some(known);
            return OfRoutes::NoRoutes;
        };
        if let Some(place) = &place
            && !asked.contains(&workspace)
        {
            if let Err(not) = recorded.ask(place) {
                unread.insert(not);
                return OfRoutes::NoRoutes;
            }
            asked.insert(workspace);
        }
        let Ok(policies) = recorded.checkouts.known_policies() else {
            unread.insert(Unread::Policies);
            return OfRoutes::NoRoutes;
        };
        policies.policy(facts, place.as_ref().map(|place| &place.folder))
    });
    let texts = decided
        .iter()
        .cloned()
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
        .collect::<Result<Vec<String>, StoreError>>();
    match texts {
        Ok(texts) => Ok((texts, decided)),
        Err(error) => {
            shadow.unwritten(&decided);
            Err(error)
        }
    }
}
