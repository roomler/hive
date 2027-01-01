//! The daemon without a socket: one request in, one answer out.
//!
//! Every request passes the door of the API (`hive_api::contract::door::admit`), whatever its
//! path, so its four rules hold for a hook as for a route. What passed goes one of two ways:
//!
//! - **A hook**, `POST /hooks/<harness>`, with the harness's own input as its body. The adapter of
//!   that harness reads it into events, the ingest appends them, the projections catch up, and
//!   the answer is what the harness reads as the answer to its hook. The path is no route of the
//!   API: its body and its answer are the harness's own, and no client of the API asks it. It
//!   takes the token of `api.json` alone, and the credential of a page is refused
//!   `403 token_needed` (the module doc of `paths.rs`). After the door and that rule it is
//!   answered in the order of a route: the path, where a harness that no adapter reads is
//!   `404 not_found` whatever the method, and a method other than `POST` is `405` with
//!   `Allow: POST`; the query, which a hook does not take (`400 bad_parameter`); and the body, of
//!   at most [`HOOK_MOST`] bytes (`413 body_too_large`). The ingest that refuses what a hook gives
//!   in a way that the same input always gives refuses it `400 bad_body`, so that neither its
//!   shim nor the drain of the spool hands it over again, and a fault of the store is `500`.
//! - **A route of the API**, which the server of `hive-api` answers from the projections.
//!
//! A hook is answered after its events are in the log and in the projections, so a read that
//! follows the answer sees them. The hub is held by one lock, and its projections, which the jobs
//! of the writer read as well, by one of their own: `turn.rs` says in which order they are taken.
//! It writes the store that it was made with itself, or, once the daemon handed that store to the
//! writer thread of the store on SQLite ([`Hub::hand_over`], `keep.rs`), through jobs of that
//! thread. The input of a hook, and each part of a body of telemetry (`telemetry.rs`, In parts), go
//! to that thread as one job, and the hub gives the wait for its answer ([`Served::Waits`]), which
//! the socket waits for outside the lock of the hub: so the hooks in flight share one commit.
//! The answer of a hook that no rule decided waits for no sync, so its job asks only that what it
//! wrote be written (`keep.rs`):
//! its group commits without a sync of the journal, a crash of the daemon loses nothing of it, and
//! the syncer of the store syncs the journal behind the answer, so that a loss of power may take
//! the hooks answered since the last sync, a tail and never one in the middle
//! (`docs/concepts/storage.md`). An answer that waits for a sync waits for the disk: on hosted
//! runners of Linux whose disks took 0.3 ms for the median sync and up to 210 ms at the 99th
//! percentile, the round trip of a hook of the type `http` went past 50 ms at the 99th percentile
//! in 12 rounds of 18, at 92 to 266 ms, where each answer waited for a sync, and in none, at 1 to
//! 42 ms, where none did. Every other job of the hub asks for a sync, but the opening of a reader,
//! which writes nothing, and every part of a body of telemetry but its last. The job observes the
//! input and hands what the adapter made of it to the ingest, in the order in which the hooks came,
//! both over the tree as the writer sees it: what the commits and the jobs before it in its group
//! wrote. So a hook sees the start of its session that another hook of its group took, and the
//! ingest opens the run of a new session once. Once the job is kept, the projections catch up with the
//! hub free (`hub/follow.rs`), and the hub answers the request under its lock again
//! ([`Hub::answer_kept`]). The projections follow the log with one cursor
//! (`hive_store::log::follow`): the tree and the activity of the run tree, cost, time and limits,
//! the ledger of shadow mode, from which with cost the list of the router is made (`router.rs`),
//! the findings that the analyser recorded, from which with the tree the list of the findings is
//! made (`findings.rs`), what stands open in each session (`open.rs`), the tasks and the inbox,
//! caught up after each commit and before the answer. The tree of the writer, and what stands
//! open, the inbox and the ledger of shadow mode as the writer sees them, are kept apart from them,
//! on the thread of the keeper: they hold what a group wrote before its commit, which no reader
//! sees yet, and they follow the writer's own view again where a group is rolled back. The
//! daemon's hub folds (`Hub::folding`, `fold.rs`): the tree, the activity, the decisions, cost,
//! time, limits, the ledger of shadow mode, what stands open and the inbox, and of the scheduler
//! the book and what the analysis read, part their state by group, a group that ended past the
//! hold leaves them and the writer's four, and its answers stand as rows of the store, which every
//! read joins to what memory holds. The tasks and the findings take no part in the fold, nor do
//! the sessions with no end (`unseen.rs`), which need none: a group folds only once each of its
//! sessions has an end that stands, by when the settle of every catch up has let them go
//! ([`settled`]).
//!
//! The made ids of a hook are drawn from its stamp: the observation and the ingest draw from the
//! one clock and source of randomness of the stamp (`stamp.rs`). A hook comes again under its
//! stamp where the shim spooled what the daemon took, or the spool is drained twice, and what
//! Hive took between the two takes can change what a second take writes under the ids of the
//! first, so the job of a hook takes its input once: the hub knows each stamp that it took
//! (`taken.rs`), and the job of a hook whose stamp it knows observes the input for its answer
//! alone, and writes nothing. The job records the stamp once the ingest took its batch, and the
//! answer of the writer settles it (`Hub::hand_off_settled`): a group that commits keeps it, and
//! one that does not, or a job that is undone, lets it go, so the next take of the input takes it
//! whole. The hub closes a run that the ingest opened, or that a launch opened by itself, once its
//! sessions ended long enough ago, on the tick of the socket ([`Hub::close_runs`]), and on the
//! same tick ends `lost` each session
//! whose harness, as the hooks of the session named its process, that tick and the tick before
//! found gone ([`Hub::lose_gone`], `watch.rs`). The job of a hook watches the process that the
//! hook names, and the job of the tick ends the session, both on the thread of the keeper in their
//! order, so the tick ends no session that a hook before its job moved to a process that runs.
//!
//! # The rules
//!
//! The adapter is told the version with which this home launched the session of a hook, whatever
//! the hook states (`ruled.rs`), and gives an ask only under a version that it was tested against.
//! Where the adapter gives an ask of an input, the job asks the list of rules in force
//! (`crate::rules::daemon`, `crate::rules::hook`) after it observed the input and before it hands
//! anything to the ingest, and waits [`ASK_MOST`] for it at most: a rule that panics or takes too
//! long costs that wait, and gives the answer of a list that cannot be reached. Of a call that starts workers
//! the list is asked again then, by a job of its own (`ruled.rs`, A call that starts workers). The ask, the queue
//! before it, the commit and the wait after it have one bound, which counts from the moment at
//! which the request came, and an ask for which nothing is left of it is not made (`ruled.rs`, The
//! time of an answer). Each decision is an
//! event `rule.decided` after the events of the input, in the same batch, with an id drawn from the
//! stamp of the hook apart from the draws of its events (`crate::rules::ids`), so an input writes
//! the same ids for what its harness did whether a rule matched it or not. The answer goes back
//! once the batch is kept, in the form of the harness (`Adapter::reply`). One that holds back what
//! passes, a refusal or a hold, waits for nothing more: the syncer of the store syncs the decision
//! behind it, and a loss of power may take the record of a call that never ran, while an answer
//! that came too late for the shim would let the call run. One by which a rule lets go on what
//! passes, as with context that it added, waits for the sync of its decision, for a bound that ends
//! well inside the time of the shim (`Bounds::ruled` of `listen.rs`), and outside the lock of the
//! hub. An ask that no rule matched waits for none.
//!
//! An input that the hub took before is answered as it was then (`ruled.rs`), and its decisions,
//! which the first take wrote, are not written again. So is the input of a second hook of one
//! firing whose first was asked, where both say the same of the call (`twins.rs`). Where they
//! differ, and where the first was not asked, as one of the spool, the rules are asked of
//! the second, and its batch holds their decisions alone. An ask
//! that the list did not answer is said on the standard error, a line for each rule and minute at
//! the most (`ruled.rs`).
//!
//! An input of the spool is never asked: its shim answered the harness by the table of the rules
//! (`crate::rules::fallback`), and the harness has gone on. Where a rule closed the point, the
//! frame of the hook names it, and the job writes that decision of the shim
//! (`crate::rules::hook::by_the_shim`), with an id of its own. It does so for an input that the hub
//! took before as well: a daemon that answered too late may have decided on that input, and both
//! decisions are facts of the log, of which the one of the shim was applied. Any other decision
//! of that daemon is written again as one of the shim that the answer went on without, since the
//! shim keeps a hook in the spool only where it handed no answer to the harness. The job looks those
//! decisions up in the log by their ids, which derive from the stamp of the hook (`ruled.rs`), so
//! a start of the daemon in between changes nothing. The ids are the same at each pass, so the store
//! holds each decision once. Where the shim let the end of a turn go that a rule closed, since the
//! harness had been refused it before, the frame names that rule as well, and the job writes its
//! refusal as one that the end went on without. A permission that the late daemon refused then waits for the person,
//! and its item is raised. One that the shim refused waits for nobody, and the item that the late
//! daemon raised for it is withdrawn. A hub given no rules answers every ask as a
//! list where no rule matches.
//!
//! # A fold that fails
//!
//! The projections follow the log by folds: the one at the making of the hub, the catch up after
//! each kept job, and a rebuild apart (`Rebuild`). Whoever waits for a job reads the log ahead of
//! the catch up once it is kept (`ahead.rs`), which takes what was read, since a read
//! of the store may wait for the disk for seconds. A fold whose read of the store fails leaves
//! every projection reset (`Followers::catch_up`), which answers every view as over an empty log.
//! So the hub keeps the error of the fold that failed ([`Hub::unfolded`]), says the first such
//! failure in the daemon's log, through the writer of diagnostics, and says when a fold passes
//! again. The catch up after the next kept job rebuilds the projections, with the hub free,
//! and the tick of the ends asks for a rebuild on the reader apart with no lock held where the last
//! fold failed ([`Hub::refold`], `listen.rs`), so the projections follow the log again at the next
//! tick where no hook comes. A rebuild apart that fails where the last fold failed leaves them
//! reset as they stood: it is said, and the next tick asks again. One that fails where the
//! projections that stand follow the log, as a rebuild for a new price table, or a refold that a
//! catch up which passed overtook, leaves those that stand, which answer as before, and is said in
//! a line of its own. The hub keeps the table that the registry gave last, and the tick rebuilds
//! the projections by it where they price by another, so that a new table that a rebuild that
//! failed, or a refold by the table before it that came late, left out is taken within a tick. The
//! start of the daemon writes its `api.json` only once a fold passed (`listen.rs`, The start).
//!
//! # The ends taken again
//!
//! The job of a stamped hook whose events end a turn keeps its input while the session stands
//! (`ends.rs`). A stamped input that the adapter asks the ends of its turn of is not told an end
//! at or after its time whose input the hub keeps, and where the input then opens a call or a
//! request of that turn and its agent, at or before the time of the end, the job takes the input
//! of the first such end again after it, in the same batch: under the stamp of the end, so with
//! its time and its made ids, and with the adapter told that what the late input opened stands
//! beside what stood at the end. The end then closes the late call as it closed what stood at its
//! first take, by what its own input says. Where the late input opens nothing so, the job observes
//! it again with every end told, and takes that. The record of the takes is not asked of the end
//! taken again (`taken.rs` holds its stamp, which keeps out the end where its hook comes again):
//! this take is made inside the job of the late input alone, under the stamp of that input, which
//! the record holds once the batch is kept, so that a late input that comes again takes nothing
//! twice. Of two calls of one turn whose inputs both come after its end, each is closed as though
//! it stood alone, a known limit.
//!
//! A reading that an adapter skipped, with why, is said on the daemon's standard error, one line
//! for each, and nothing of the input with it: a point is named where it is one that the harness is
//! known to have, in the daemon's own word (`skips.rs`). The hub hands its lines to
//! the writer of diagnostics (`diagnostics.rs`) and writes none itself, so that no request waits
//! on a standard error that nobody reads. An input of a point that the adapter does not read is
//! said once for each harness and point, for the life of the daemon, since such a point may come
//! with every call of a tool. Any other skip is said each time. The hook is answered all the
//! same: a harness goes on whatever Hive could not read, and the person sees what Hive did not
//! take.
//!
//! # The scheduler
//!
//! The hub owns the scheduler of the timers and of Hive's own jobs (`crate::scheduler`), which the
//! start opens over the home ([`Hub::schedule`]), and the book of the timers is one of the
//! projections that it follows. The socket looks on the clock on a tick of its own (`listen.rs`):
//! it waits for what [`Hub::schedule_wait`] says, and the look ([`Hub::look_on_the_clock`]) reads
//! the clock once and hands each batch of the scheduler to the writer, in its order, as every
//! write of the hub goes. The asks of the jobs run on tasks of their own through the seams of the
//! scheduler, and their answers end their firings ([`Hub::fired_outside`]). What the writer
//! answers of each batch goes back to the scheduler ([`Hub::timers_written`]). The hub does not
//! look while its projections do not follow the log, since the book then stands empty and the
//! scheduler would set again what the log holds. An answer that is no commit stops the
//! scheduler, as the outcome of a failed commit is unknown, and the next look opens it again over
//! the book that the projections read from the log, with `jobs.toml` read again. The tick waits
//! at least [`LEAST_WAIT`] between two looks, since a timer that is due stands in the book while
//! the ask of its firing is outside, and [`LOOK_EVERY`] while the scheduler stands stopped, so
//! that a store that keeps refusing is not asked again on every turn.

use core::num::{NonZeroU32, NonZeroU64};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use hive_adapter::{
    Adapter, Cx, Declaration, EndedTurn, HarnessVersion, Input, Known, ObserveError, Observed,
    OpenCall, Skipped, Standing, Tested, Tree as SessionTree,
};
use hive_api::contract::budgets::{BudgetBody, BudgetOf};
use hive_api::contract::command::{Accepted, COMMAND, command_id};
use hive_api::contract::cursor::{AnyUuid, Cursor};
use hive_api::contract::door::{
    Admitted, Asked, Door, OpenRequest, Passed, Reached, Token, admit, headers, read_body,
};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::findings::FindingView;
use hive_api::contract::launch;
use hive_api::contract::live::{CONTENT_TYPE, Frame};
use hive_api::contract::resource::Resource;
use hive_api::contract::router::RouterSessionView;
use hive_api::contract::routes::{Method, ROUTES, Route, Takes, path_value};
use hive_api::contract::views::SanitizerState;
use hive_api::server::events::Listing;
use hive_api::server::read::{Made, Ordered, Projected, Rows, Views, World};
use hive_api::server::rows::Named;
use hive_api::server::stream::{Next, Stream};
use hive_api::server::{self, Answer, Answered, Asking, InstallationFacts, State};
use hive_claude::sessions::Record;
use hive_core::body::BodyRef;
use hive_core::clock::{Clock, Entropy, draw};
use hive_core::cost::{PriceTable, PriceTableFields};
use hive_core::event::{Data, Event, EventFields, EventId, ReadEvent, Source};
use hive_core::handle::SecretRef;
use hive_core::id::{
    AccountId, AgentId, ExternalId, NodeId, PersonId, ProjectId, SessionId, TurnId, WorkspaceId,
};
use hive_core::name::HarnessName;
use hive_core::needs::NeedsYouId;
use hive_core::spine::{EndCause, Project, ProjectFields, SessionEnd};
use hive_core::time::{Duration, Timestamp};
use hive_orch::inbox::facts::StoreFacts;
use hive_orch::inbox::give::gives;
use hive_orch::inbox::record::Inbox;
use hive_orch::timers::book::Book;
use hive_orch::timers::drive::{Answer as JobAnswer, Outside, Pending, Stopped};
use hive_orch::timers::plan::LOOK_EVERY;
use hive_registry::kinds::accounts::Using;
use hive_registry::kinds::sanitizer::InForce;
use hive_router::shadow::ledger::Ledger as ShadowLedger;
use hive_rules::contract::{Answer as RuleAnswer, Ask, Go, Point};
use hive_rules::list::asker::{ASK_MOST, Asked as RulesAsked};
use hive_store::contract::{
    Appended, Blobs, Entry, NoSanitizer, Position, ReadError, Reader, Sanitizer, Scope, Stale,
    Store, StoreError, Stored,
};
use hive_store::ingest::attribute::{Declarations, NoDeclarations};
use hive_store::ingest::places::Resolve;
use hive_store::ingest::{Around, Given as Handed, Ingest, NotTaken, Seen as SeenSession};
use hive_store::log::fold::{FoldedRead, Key, Mark, Row};
use hive_store::log::follow::{Followers, Mended, Reached as CaughtUp, Twice, catch_up_mended};
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::day::Zone;
use hive_store::projections::limits::{Known as KnownAccounts, Limits};
use hive_store::projections::tasks::Tasks;
use hive_store::projections::time::Time;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::{Activity, Online};
use hive_store::projections::tree::decisions::Decisions;
use hive_store::sqlite::Durability;
use hive_store::sqlite::SqliteReader;
use hive_store::sqlite::damaged::DamagedRows;
use tokio::sync::{Notify, oneshot};

use self::fold::line::{self, Done};
pub use self::fold::step_apart;
use self::fold::{Call, Fold, RowsOf, RowsOfCall};
pub use self::fold::{Ready, Wanted, lend};
use self::follow::{Followed, takes_the_log};
pub use self::follow::{Keeps, with_the_log_followed};
use self::order::{Locked, Rank, comes_to};
use self::over::NotOver;
use self::spawned::{Placing, Spawned, Sums};
#[cfg(test)]
pub(crate) use self::turn::has_the_turn;
#[cfg(test)]
pub use self::turn::while_a_job_has_them;
pub use self::turn::with_the_turn;
use self::turn::{Apart, Turn};
use self::waiting::Folders;
pub use self::waiting::Leaving;
use super::ahead::{Ahead, Pages};
use super::defined::moves::Moves;
use super::defined::{Tried, Unfiled};
use super::diagnostics::Diagnostics;
use super::disk::FoldersOnDisk;
use super::ends::{Ends, Gone, KeptEnd, needed};
use super::findings::{Found as Findings, Recorded};
use super::holder::{self, Whose};
use super::hook_key::{self, Ask as KeyAsk, Judged, Keys, NotGiven, gone_on};
use super::inbox::allowed;
use super::inbox::called::{Called, CalledIn};
use super::inbox::confirmed::{self, Confirming, Declares};
use super::inbox::held::Holds;
use super::inbox::refused::{self, Settled};
use super::inbox::send::{HeldSessions, Now, Sends};
use super::inbox::sender::{
    self, Commanded, Confirms, Learns, NotThePersons, Persons, Sender, Sessions, UNASKED,
};
use super::inbox::serve::{CONFIRMS, Shown};
use super::inbox::unbriefed::{self, NotBriefed};
use super::inbox::uninterrupted::{self, NotInterrupted};
use super::inbox::unresumed::{self, NotResumed};
use super::inbox::unstopped::{self, NotStopped, Still};
use super::inbox::{self as items, Unwritten};
use super::keep::{Busy, Keeper};
use super::launching::OfThisHome;
use super::live::{Ending, Growth, OwnReader, Place, Places, Room, Watch};
use super::memory::{GivesBack, give_back};
use super::once::{self, Before, Once};
use super::open::{Opens, Outstanding, opens};
use super::opened::Used;
use super::parts::{Serve, Stands};
use super::paths::{Own, installation_only};
use super::picture::{NotRead, Picture, Reported, Unread};
use super::placing::accepted::{AcceptedLosses, Losses, MakesAnew};
use super::placing::desk::{Desk, Went};
use super::placing::files::{self, Grounds};
use super::placing::item::Met;
use super::placing::kept::Moved;
use super::placing::laid::{self, Laid};
use super::placing::launch::{Became, ToPlace};
use super::placing::learning::Learning;
use super::placing::lost::Lost as LostEvents;
use super::placing::runs::Runs;
use super::placing::{budgets, setting, step};
use super::quiet::{Due, Look, Quiet, Spent};
use super::router::{Asks, NoPolicies, Policies, Routed, Routing, Writing, decisions};
use super::ruled::late::Late;
use super::ruled::{
    self, Answers, AskedBefore, ByTheShim, Launches, LaunchesNow, NotReached, Ruled, Since, Unasked,
};
use super::served::{
    self, Aside, Command, Decided, Deciding, Earlier, Flight, Found, Handing, Job, Ledger, Members,
    On, OverSeams, PartJob, Reading, Reply, Sees, Sent, Serving, Under, Underway, Viewing, Work,
    Working,
};
use super::skips;
#[cfg(test)]
use super::sources::Hand;
use super::spool::{self, Note};
use super::stamp::{SEED_BYTES, STAMP, Sources, Stamp, StampClock, StampEntropy};
use super::starting::Starting;
use super::steered::{self, Knows, LastLook, NotTurned, WentOff, Withdrawn};
use super::taken::Taken;
use super::telemetry::{
    self, NotReceived, PART_RECORDS, Received, Receiver, Signal, TELEMETRY_MOST,
};
use super::through::{Appends, AsRead, Doors, JobDoor, LineRead, Says, where_logged};
use super::to_rotate::ToRotate;
use super::twins::{Door as HookDoor, Name, Twins};
use super::unsearched::{Pass, Unsearched};
use super::unseen::{Fate, UNSEEN_FOR_MS, Unended, Unseen, held_past};
use super::waits::{self, Kind, Life, Said, Waits};
use super::watch::{self, HARNESS_PROCESS, Held, Lost, Start, Watched, harness_process};
use super::{parts, ui};
use crate::accounts::known::{Shown as ShownAccounts, over};
use crate::accounts::last::Lasts;
use crate::accounts::launch::OfFile;
use crate::accounts::raise::raised;
use crate::accounts::skips::Skips;
use crate::cli::hook::Dropped;
use crate::enforce::launch::NoLaunch;
use crate::rules::daemon::Rules;
use crate::rules::hook as way_back;
use crate::rules::ids::RuleEntropy;
use crate::sanitizer::consent::Yes;
use crate::sanitizer::guards::{self as home_guards, HomeGuards};
use crate::sanitizer::noticed::{self, FoundIds, Noticed};
use crate::sanitizer::{HomeSanitizer, at_lines, without_a_yes};
use crate::scheduler::{self, Scheduler, Seams};

/// What the daemon says where a fold of the log into the projections failed after one that passed,
/// before the error (the module doc, A fold that fails).
const UNFOLDED: &str = "hive daemon: the projections did not follow the log, as the store failed, so they stand empty until a fold passes, which the next hook or the next tick asks for";

/// What the daemon says where a fold of the log into the projections passed after one that
/// failed.
const FOLLOWS_AGAIN: &str = "hive daemon: the projections follow the log again";

/// What the daemon says where a rebuild of the projections apart failed while those that stand
/// follow the log, as one for a new price table: they answer as before, and the tick rebuilds them
/// where they price by another table than the registry gave last (the module doc, A fold that
/// fails).
const UNREBUILT: &str = "hive daemon: a rebuild of the projections failed, as the store failed, so those that stand answer as before, and the next tick rebuilds them where they price by a table that the registry no longer gives";

/// The path under which a hook is posted, before the name of its harness.
pub use super::paths::HOOKS;

/// The least the tick of the scheduler waits between two looks: below the time within which a
/// firing is on time (`ON_TIME_MS`), so that a timer stays on time (the module doc, The scheduler).
pub const LEAST_WAIT: core::time::Duration = core::time::Duration::from_millis(250);

/// The most bytes of the input of a hook that the daemon reads.
pub const HOOK_MOST: usize = 8 * 1024 * 1024;

/// The name of the project that the home keeps for a folder that no project declares.
pub const UNFILED: &str = "unfiled";

/// The reads of the contract that a process of a session is answered as well, by the ids of their routes: each
/// gives ids, names, numbers and states, or the words of the definition files, and none gives what was said in a
/// session, an event of the log or the words of an item. Every other read that the daemon serves is the
/// person's ([`Hub::is_the_persons`]), so a route that joins the contract is refused to a session until it is
/// named here, and a test is red until somebody judged it (`listen/tests/reads.rs`).
pub(super) const TOLD_TO_A_SESSION: &[&str] = &[
    "accounts.list",
    "actor.get",
    "agents.get",
    "agents.list",
    "agents.uses",
    "cost.get",
    "findings.list",
    "inbox.rules",
    "inbox.rules.declared",
    // Every command of `hive` asks it first.
    "installation.get",
    "nodes.list",
    "placements.list",
    "project-moves.list",
    "projects.list",
    // What a rotation would do and cost, and the words with which it would be refused: an id, a number, a tool, a rule
    // or a time, and no text of the session.
    "rotations.get",
    "router.sessions",
    "runs.get",
    "runs.list",
    "runs.tree",
    "secrets.get",
    "secrets.list",
    "sessions.get",
    "sessions.list",
    // The title, the description and the lines of a task by their references alone. A short text can be guessed
    // from its reference, and that is taken here: the harness keeps the tasks of a session in files of the person,
    // which a session of the same person can read anyway, so the references tell it no more than those do.
    "tasks.list",
    "templates.list",
    // Of each lost event its ids, its time and its kind, and why its row does not read in words of Hive.
    "unknown-events.list",
];

/// One request, as the socket read it.
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    /// The method.
    pub method: &'a str,
    /// The path, without the query.
    pub path: &'a str,
    /// The query, without its `?`, or empty.
    pub query: &'a str,
    /// The headers, by name and value, in their order.
    pub headers: &'a [(&'a str, &'a str)],
    /// The body.
    pub body: &'a [u8],
}

/// The daemon of one home, over one store.
pub struct Hub<S: Store> {
    /// Where the hub writes: its store, or the keeper that owns the store.
    writes: Writes<S>,
    /// The jobs of the hub that the keeper holds, to which an input of a part gives way
    /// (`served.rs`, A part that hands an input).
    flight: Arc<Flight>,
    /// The reader of the hub, through which its projections follow the log and the server reads it.
    reader: S::Reader,
    /// The reader apart, on which the log is read with no lock of the hub held: the pages of the
    /// list of the events, and the projections rebuilt by a new price table or after a fold that
    /// failed, so that no request waits for a read of the whole log. No call of the hub reads on
    /// it.
    apart: Arc<dyn Reader + Send + Sync>,
    /// The log read ahead of the lock of the hub after each kept job, on a reader of its own
    /// (`ahead.rs`).
    ahead: Arc<Ahead>,
    /// The projections, which follow the log with one cursor.
    followers: Arc<Mutex<Followers>>,
    /// The turn at the projections, which a job of the writer and a call on the hub take before them
    /// (`turn.rs`).
    turn: Arc<Turn>,
    /// Whether the call on the hub that runs said that it needs no projections (`turn.rs`).
    alone: bool,
    /// The error of the last fold of the log into the projections, where it failed: they stand
    /// reset until a fold passes (the module doc, A fold that fails).
    unfolded: Option<StoreError>,
    /// The price table that the registry gave last, or one that prices nothing: the table by which
    /// the projections are rebuilt ([`Hub::refold`]), whichever they price by now.
    priced: PriceTable,
    /// The tree and what stands open as the writer sees them, which the jobs of the ingest read on
    /// the thread of the keeper (the module doc).
    viewed: Arc<Mutex<Viewed>>,
    /// Whether a pass of the writer of shadow mode is asked for and not handed to the keeper yet
    /// ([`Hub::shadow_due`]).
    shadow_due: bool,
    /// What wakes the task that runs the passes of the writer of shadow mode
    /// ([`Hub::shadow_notice`]).
    shadow_notice: Arc<Notify>,
    ingest: Ingest,
    projects: Vec<Project>,
    adapters: Vec<Arc<dyn Adapter>>,
    door: Door,
    installation: InstallationFacts,
    clock: Arc<dyn Clock>,
    entropy: Arc<dyn Entropy>,
    /// Where each reading that an adapter skipped is said: the writer of diagnostics.
    diagnostics: Diagnostics,
    /// The points that an adapter does not read that the hub said, each with its harness, those
    /// that are not known as one (`skips.rs`).
    said: BTreeSet<(String, Option<&'static str>)>,
    /// The events of telemetry that an adapter does not read that the hub said, in the same way.
    said_of_telemetry: BTreeSet<(String, Option<&'static str>)>,
    /// The lines of telemetry that the hub says once for its life, which it said (`Told`).
    said_once: BTreeSet<String>,
    /// The credential that the paths of the daemon's own take.
    own: OwnPaths,
    /// What the files of the person say.
    world: Arc<World>,
    /// The folders that declare a project, as the snapshot of the registry that stands says them
    /// (`defined.rs`): each job of the ingest takes those that stand when it is handed off.
    declarations: Arc<dyn Declarations>,
    /// The checkouts of the registry, which add the checkout of a session that starts below one
    /// before its run is filed (`Hub::watch_checkouts`), where the daemon watches the files.
    checkouts: Option<Arc<dyn Checkouts>>,
    /// The file system of the node, which the jobs of the ingest ask for the folder of a session: as it is
    /// for a hook, and beside its file for what a part read out of one ([`Hub::resolve_on`]).
    resolve: Arc<dyn Resolve>,
    /// What the jobs know of the disk in the place of asking it, and the sessions that wait for their folder
    /// ([`Hub::go_by`]).
    folders: Option<Folders>,
    /// The sessions that wait for their folder and whose harness the ticks found gone, as the watch held each then, and when it
    /// was heard last. In the log it would have ended as lost.
    gone: BTreeMap<SessionId, (Held, Timestamp)>,
    /// The enforcement of the router (`hub/spawned.rs`), or `None` where the hub has none
    /// ([`Hub::place_workers`]): the rule of the router then has nothing to say.
    placing: Option<Placing>,
    /// The origin of the dev server of the web UI, in the mode of development.
    dev: Option<String>,
    /// Views that stand in for the projections.
    stand_in: Option<Arc<dyn Views + Send + Sync>>,
    /// What the list of the router reads beside the projections (`router.rs`).
    routing: Arc<Routing>,
    /// The home whose ratings of the detectors the list of the findings reads at each answer
    /// (`findings.rs`), or `None` to read none.
    home: Option<PathBuf>,
    /// The receivers of telemetry, one for each harness (`parts::receivers`).
    receivers: Vec<Arc<dyn Receiver>>,
    /// What gives the memory that the daemon let go back to the system (`memory.rs`).
    pub(super) gives_back: GivesBack,
    /// The files of the web UI that it serves: those of the build (`ui::ASSETS`).
    assets: &'static [ui::Asset],
    /// The places of the live streams (`live.rs`).
    places: Places,
    /// The newest position of the log, which wakes the live streams, and their end at the stop.
    growth: Growth,
    /// Where the work of the served resources beside the lock of the hub runs (`live.rs`).
    room: Room,
    /// Where the work before a command runs, and the commands whose work does (`served.rs`, Work before
    /// a command).
    works: Room,
    underway: Underway,
    /// The process of the harness of each session that a hook named (`watch.rs`), which the jobs
    /// of the hooks and of the tick change on the thread of the keeper, in their order.
    watch: Arc<Mutex<Watched>>,
    /// What the looks of the importer of transcripts found (`quiet.rs`), which the tick of the ends
    /// reads for the sessions whose transcripts stay quiet.
    quiet: Quiet,
    /// What the hub keeps of the sessions that nothing sees (`unseen.rs`), which the tick of the
    /// ends reads after the quiet ones.
    unseen: Unseen,
    /// Those of them that Hive launched (`hub/let_go.rs`), which that tick asks about beside the lock.
    launched: let_go::DueLaunched,
    /// How far the search of what passed unchecked came, or `None` while none runs (`hub/search.rs`).
    pass: Option<Pass>,
    /// The records of the live processes of each harness that the last look of its importer read
    /// (`watch.rs`, The records), which the tick of the ends watches.
    records: BTreeMap<String, Vec<Record>>,
    /// The versions of the records of a shape that no tested release wrote, as the hub last said
    /// them: it says them again where another version comes or one goes, and not where only the
    /// count of the live processes of a version changes.
    records_skipped: BTreeSet<String>,
    /// The harnesses whose records a tick of the ends took in since the start ([`Hub::learns`]).
    records_taken: BTreeSet<String>,
    /// The inputs of hooks that the hub took, by their stamps (`taken.rs`), which the jobs of the
    /// hooks read and record on the thread of the keeper.
    taken: Arc<Mutex<Taken>>,
    /// The inputs of hooks that the hub took of late, by the ids of the harness, so that the input
    /// of a second hook of one firing is known (`twins.rs`). The jobs of the hooks read and record
    /// them beside the stamps.
    twins: Arc<Mutex<Twins>>,
    /// The answers of the rules to the inputs that the hub took of late (`ruled.rs`), which the
    /// jobs of the hooks read and record beside the stamps.
    ruled: Arc<Mutex<Answers>>,
    /// When each rule was last said not to be reached (`ruled.rs`).
    unasked: Unasked,
    /// How often no rule answered an ask in time (`ruled/late.rs`), which a write off the lock of
    /// the hub holds as well ([`WriteLate`]).
    late: Arc<Late>,
    /// The inputs of the hooks that ended a turn, kept while their sessions stand (`ends.rs`), which
    /// the jobs of the hooks read and keep on the thread of the keeper.
    ends: Arc<Mutex<Ends>>,
    /// The key of the hooks of the type `http` (`hook_key.rs`).
    hook_keys: Arc<Keys>,
    /// The one-time codes that pages handed in (`opened.rs`).
    opened: Used,
    /// The crates that serve resources beside the server of phase 1 (`parts::serves`).
    serves: Vec<Box<dyn Serve>>,
    /// What answers the commands of the sessions that Hive launched, by the ids of their routes
    /// (those of [`launch::COMMANDS`] but [`launch::MESSAGE`]), once the part that holds those
    /// sessions gave it (`served.rs`, A part that controls sessions).
    steered: Option<Box<dyn Serve>>,
    /// What looks at the folder and the profiles of a launch before its job, once the part runs that launches.
    looks: Option<Arc<dyn laid::Looks>>,
    /// How many confirmations of the standing rules have their folders asked for now.
    confirms: Arc<AtomicUsize>,
    /// What ends the wait for those folders in a test, in the place of the time.
    #[cfg(test)]
    confirms_until: Option<Hand>,
    /// How long the start of the daemon took ([`Hub::started_in`]).
    start_took: Option<Duration>,
    /// Whether the person turned steer off in this daemon ([`Hub::steer`]), which each job by steer looks at
    /// right before it acts (`steered.rs`, What a turn off waits for).
    withdrawn: Withdrawn,
    /// The resources of the server of phase 1 whose routes go to the `Serve` that names them all
    /// the same: none but in a test of `served.rs`, where a route of phase 1 stands in for the
    /// route of a command, as the server serves every resource of phase 1.
    handed: Vec<Resource>,
    /// What each command was answered with, by its id (`served.rs`), which the jobs of the
    /// commands read and keep on the thread of the keeper.
    commands: Arc<Mutex<Ledger>>,
    /// The commands that act each time that they run, as the file of the home holds them (`once.rs`), or
    /// `None` for a hub without a home, which knows none from before its start.
    once: Option<Arc<Once>>,
    /// The scheduler of the timers and of Hive's own jobs, once the start opened it
    /// ([`Hub::schedule`]).
    scheduling: Option<Scheduling>,
    /// The answer rows of the groups that folded, with the mark of those that the answers read and
    /// what the folded groups name of the world ([`Hub::read_rows`]), or `None` while no group
    /// folds: every answer then reads the projections alone.
    rows: Option<Folds>,
    /// The sanitizer that passes the words of the items of the inbox (`inbox.rs`, Words): the one
    /// that the hub was given, that of its home, or the sanitizer of phase 1, which passes nothing.
    sanitizer: Arc<dyn Sanitizer>,
    /// The sanitizer of the home, which every text passes on its way into the log (`through.rs`).
    guard: Option<HomeSanitizer>,
    /// The line of the log that last said which entries of `sanitizer.toml` wait for a yes ([`Hub::fall_due`]).
    waits_said: Option<String>,
    /// Each yes to an entry of `sanitizer.toml` that holds and that no job recorded yet ([`Hub::take_the_yeses`]).
    yeses: Vec<allowed::Allowance>,
    /// How the doors of the jobs say what they could not check (`through.rs`).
    says: Says,
    /// The rules that the daemon keeps ([`Given::rules`]), which the job of a hook asks (the module
    /// doc, The rules), and which take their file again after a scan (`listen.rs`).
    rules: Option<Arc<Rules>>,
    /// What the rules of the sanitizer ask ([`Given::guards`]).
    guards: Option<Arc<HomeGuards>>,
    /// The sessions that this home launched ([`Given::launches`]).
    launches: LaunchesNow,
    /// The answers on their way into the sessions that asked (`inbox/send.rs`), or `None` until the part
    /// that holds the launched sessions said what takes them ([`Hub::answers_into`]).
    sends: Option<Sends>,
    /// The most that the job of a hook waits for the answer of the list in force: [`ASK_MOST`],
    /// but in a test, whose asker answers in its own time on a loaded machine.
    asks_within: core::time::Duration,
    /// What ends the pause before a call is asked about again in a test, in the place of the time.
    #[cfg(test)]
    pauses: Option<ruled::Pauses>,
    /// The standing rules of the inbox in force, and since when they stand (`inbox.rs`, The standing
    /// rules).
    standing: items::Standing,
    /// The lost events that the person accepted, by the log, and the damaged rows beside them, once the start
    /// counts these (`placing/accepted.rs`).
    accepted: AcceptedLosses,
    losses: Losses,
    /// What the files declare of them, held against what the person confirmed
    /// (`inbox/confirmed.rs`), which gives those in force, and what came since that comparison.
    confirming: confirmed::Comparisons,
    /// What the hub said last of the rules that wait for the person's confirmation.
    waits: Option<String>,
    /// What the hub said of the confirmed projects in which something stops the rules, by project:
    /// `None` until the confirmed folders were read for the first time.
    stops: Option<BTreeMap<ProjectId, String>>,
    /// The fold of the projections into the answer rows, where the store keeps them
    /// ([`Hub::folding`], `fold.rs`), or `None`: the projections then hold the whole log.
    fold: Option<Fold<S>>,
    /// The word of the start (`starting.rs`), to which the read of the whole log says how far it is
    /// until the daemon serves. A hub that no start of a daemon makes has none.
    starting: Option<Arc<Starting>>,
    /// The reader through which the start takes the whole log, where it is not the hub's own
    /// ([`Given::log`]), until the hub hands its store over.
    log: Option<Arc<dyn Reader + Send + Sync>>,
}

/// The scheduler of the hub, with what it was opened with, so that the hub opens it again after
/// it stopped (the module doc, The scheduler).
struct Scheduling {
    /// The scheduler, which only who has the turn at the projections takes: a call on the hub, and a
    /// step of the fold off the lock of the hub (`fold.rs`).
    scheduler: Arc<Mutex<Scheduler>>,
    /// The home, whose `jobs.toml` switches the jobs on.
    home: PathBuf,
    /// When the daemon opened, before which a timer that came due fired late by cause `down`.
    opened: Timestamp,
    /// The seams through which the jobs ask outside the process.
    seams: Arc<dyn Seams>,
}

/// What a look of the scheduler gave ([`Hub::look_on_the_clock`]): the waits for its batches, in
/// their order, and the firings whose jobs ask outside the process, with the seams that answer
/// them.
pub struct Looking {
    /// The waits for the batches, each of which the caller hands back to [`Hub::timers_written`].
    pub waits: Vec<Waiting>,
    /// The firings whose jobs ask outside, each of which the caller answers through the seams and
    /// hands back to [`Hub::fired_outside`].
    pub outside: Vec<Outside>,
    /// The seams of the scheduler.
    pub seams: Arc<dyn Seams>,
}

/// What the daemon gives its hub beside the parts of the walking skeleton, which a test of block
/// B07 builds as they are (`tests/skeleton.rs`).
#[derive(Clone, Default)]
pub struct Given {
    /// The token of `api.json`: the one credential that a path of the daemon's own takes
    /// (`paths::installation_only`). A hub without it refuses each such path
    /// `403 token_needed`.
    pub token: Option<Token>,
    /// What the files of the person say (block B11).
    pub world: World,
    /// The price table of the registry (block B11), by which cost prices each request, or `None`
    /// for a table that prices nothing, so that every request stays unpriced until the registry
    /// gives one ([`Hub::define`]).
    pub prices: Option<PriceTable>,
    /// The folders that declare a project (block B11, `defined.rs`), by which the ingest files the
    /// run of a session that the person started, or `None` for none: every such run is then filed
    /// under the project of the home for unfiled work.
    pub declarations: Option<Arc<dyn Declarations>>,
    /// The policies by which the writer of shadow mode decides (`router.rs`), or `None` for none:
    /// the writer then decides no session.
    pub policies: Option<Arc<dyn Policies>>,
    /// The origin of the dev server of the web UI, in the mode of development (`--dev`).
    pub dev: Option<String>,
    /// Views that stand in for the projections: the golden views of a checkpoint, in the test of
    /// the examples before the joins with blocks B09 and B10 (`tests/daemon/examples.rs`). The
    /// events still come from the store.
    pub stand_in: Option<Arc<dyn Views + Send + Sync>>,
    /// The key of the hooks of the type `http` (`hook_key.rs`), which admits the path of a hook
    /// alone after the door, and which the daemon shares with its socket. A hub given none holds
    /// no key until `POST /daemon/hook-key` draws one, and keeps no file of it.
    pub hook_keys: Option<Arc<Keys>>,
    /// The home, whose file of the ratings of the detectors decides which detectors the list of
    /// the findings shows (`findings.rs`), or `None` to read no rating: each detector is then
    /// shown as the build puts it by default.
    pub home: Option<PathBuf>,
    /// The sanitizer that passes the words of the items of the inbox before the store takes them,
    /// or `None` for the sanitizer of phase 1, which passes nothing: the words then stay out of
    /// the store (`inbox.rs`, Words).
    pub sanitizer: Option<Arc<dyn Sanitizer>>,
    /// The sanitizer of the home (B30, `crate::sanitizer`), which every text passes on its way into
    /// the log (`through.rs`), or `None` to take each as it came. It passes the words of the items
    /// too, where `sanitizer` names no other.
    pub guard: Option<HomeSanitizer>,
    /// What the rules of the sanitizer ask (`crate::sanitizer::guards`), to which the job of a hook says
    /// what it knows beside its ask, or `None` where `rules` holds none of them.
    pub guards: Option<Arc<HomeGuards>>,
    /// The word of the start of the daemon (`starting.rs`), to which the read of the whole log says
    /// how far it is, or `None` to say nothing.
    pub starting: Option<Arc<Starting>>,
    /// The reader through which the start takes the whole log, or `None` for that of the hub:
    /// [`Hub::folding`] then has the log read ahead (`SqliteStore::log_ahead`). The hub lets it go as
    /// it hands its store over.
    pub log: Option<Arc<dyn Reader + Send + Sync>>,
    /// The rules that the daemon keeps (block B28, `crate::rules::daemon`), whose list in force the
    /// start made, or `None` for a hub without a list.
    pub rules: Option<Arc<Rules>>,
    /// What the daemon knows of the sessions that this home launched, whose hooks alone are asked of
    /// the rules (`ruled.rs`), or `None` where it knows none.
    pub launches: Option<Arc<dyn Launches>>,
    /// What the files declare of the standing rules of the inbox (block B11, `defined.rs`); by
    /// default nothing.
    pub standing: Arc<Declares>,
    /// The person's rules for using their accounts (block B31, `defined.rs`).
    pub using: Using,
    /// What the accounts file says of a launch on this node (block B31, `defined.rs`).
    pub of_accounts: OfFile,
}

/// Where the hub writes (the module doc).
enum Writes<S> {
    /// The store that the hub was made with, which it writes itself, under its lock.
    Own(S),
    /// The keeper to which the hub handed its store: each write is a job of its thread.
    Kept(Arc<dyn Hands<S>>),
    /// The store went to a keeper that did not start, and the hub writes nothing.
    Gone,
}

/// A write of the hub as a job of a keeper: it gets the writer and the way to read the writer's own
/// view, and its error drops what it wrote.
type Write<S> = Box<dyn FnOnce(&mut S, Viewing<S>) -> Result<(), StoreError> + Send>;

/// The answer to a write, called once what it wrote is kept, or with why it is not.
type Written = Box<dyn FnOnce(Result<(), StoreError>) + Send>;

/// A keeper as the hub holds it: whatever its type, it runs the writes of the hub
/// ([`Keeper::try_run_as`]), and says when the store is synced ([`Keeper::once_synced`]).
trait Hands<S>: Send + Sync {
    /// Queues `write`, and calls `written` once what it wrote is as durable as `durability`
    /// asks. A full queue is [`Busy::Full`] at once.
    fn hand(&self, write: Write<S>, written: Written, durability: Durability) -> Result<(), Busy>;

    /// Queues `write` as [`Hands::hand`] does, and waits for room where the queue is full
    /// ([`Keeper::run_as`]). No write calls it.
    fn hand_in_turn(
        &self,
        write: Write<S>,
        written: Written,
        durability: Durability,
    ) -> Result<(), Busy>;

    /// Calls `then` once the store is synced through every write that was answered before.
    fn once_synced(&self, then: Box<dyn FnOnce() + Send>);
}

impl<K: Keeper> Hands<K::Writer> for K {
    fn hand(
        &self,
        write: Write<K::Writer>,
        written: Written,
        durability: Durability,
    ) -> Result<(), Busy> {
        self.try_run_as(
            durability,
            move |writer| write(writer, K::own_view),
            written,
        )
    }

    fn hand_in_turn(
        &self,
        write: Write<K::Writer>,
        written: Written,
        durability: Durability,
    ) -> Result<(), Busy> {
        self.run_as(
            durability,
            move |writer| write(writer, K::own_view),
            written,
        )
    }

    fn once_synced(&self, then: Box<dyn FnOnce() + Send>) {
        Keeper::once_synced(self, then);
    }
}

/// The position of the change that an append made, where it made one (`taken.rs`, With the
/// commit).
fn changed_at(appended: &Appended) -> Option<Position> {
    match appended {
        Appended::New(position) | Appended::Replaced { position, .. } => Some(*position),
        Appended::Kept { .. } | Appended::Refused(_) => None,
    }
}

/// The forget of the inputs of the ends of turns that a tick asks for ([`Hub::forget_takes`]),
/// run off the lock of the hub. The job of a hook holds the record of the inputs of the ends across
/// its writes, and a tick after a long load can find the files of thousands of sessions due, whose
/// removal took 19.5 s for 14,005 sessions on one machine, so neither the wait for the record nor
/// the removal of the files holds the hub. Of the inputs of the ends, the clock of the hub measures
/// the day past which they go all the same.
#[must_use = "the inputs of the ends of turns are forgotten only when it runs"]
pub struct ForgetEnds {
    ends: Arc<Mutex<Ends>>,
    projections: Apart,
    now: Timestamp,
    diagnostics: Diagnostics,
}

impl ForgetEnds {
    /// Forgets in the record the inputs of the ends of the sessions that ended, as the projections
    /// hold them, and gives their files to remove. It reads the sessions of the record, then which
    /// of them ended, then forgets them, each under one lock alone and never one inside another,
    /// and waits for the record where the job of a hook holds it.
    pub fn forgotten(&self) -> Gone {
        let sessions = lock(&self.ends).sessions();
        let ended: BTreeMap<SessionId, Timestamp> = if sessions.is_empty() {
            BTreeMap::new()
        } else {
            let followers = self.projections.lock();
            let open = one_of::<Outstanding>(&followers);
            sessions
                .into_iter()
                .filter_map(|session| open.ended(session).map(|at| (session, at)))
                .collect()
        };
        lock(&self.ends).forget(|session| ended.get(&session).copied(), self.now)
    }

    /// Forgets them and removes their files with no lock held, and says where the record was not
    /// written or a file of it not removed.
    pub fn run(self) {
        if let Some(line) = self.forgotten().remove() {
            self.diagnostics.say(line);
        }
    }
}

/// The write of the count of the asks that no rule answered into the home ([`Hub::write_late`]),
/// run off the lock of the hub, since it waits for the disk (`ruled/late.rs`).
pub struct WriteLate {
    late: Arc<Late>,
    home: PathBuf,
    clock: Arc<dyn Clock>,
    diagnostics: Diagnostics,
}

impl WriteLate {
    /// Writes what was counted since the last write, where anything was, and says what went wrong.
    pub fn run(&self) {
        for line in self.late.write(&self.home, self.clock.now()) {
            self.diagnostics.say(line);
        }
    }
}

/// The guard of a lock that a panic under it left poisoned as of one that was let go.
fn lock<T>(mutex: &Mutex<T>) -> Locked<'_, T> {
    Locked::by(|| mutex.lock().unwrap_or_else(PoisonError::into_inner))
}

/// The settling of a job that the hub handed to a keeper ([`Hub::hand_off_settled`]): called once
/// from its `done`, or with `false` where the keeper drops the `done` without a call.
struct Settling(Option<Box<dyn FnOnce(bool) + Send>>);

impl Settling {
    fn settle(mut self, kept: bool) {
        if let Some(settle) = self.0.take() {
            settle(kept);
        }
    }
}

impl Drop for Settling {
    fn drop(&mut self) {
        if let Some(settle) = self.0.take() {
            settle(false);
        }
    }
}

/// The own view of a store that the hub writes itself: a reader of it, which sees every append
/// that returned, since no group of a keeper is open on it.
fn read_own<S: Store>(store: &S, read: &mut dyn FnMut(&dyn Reader)) {
    read(&store.reader());
}

/// What [`Viewed::taken`] copies of the projections of the hub for [`Viewed::again`]: the five
/// of the writer's view, which the fold bounds, with their position.
struct Copies {
    tree: Tree,
    open: Outstanding,
    inbox: Inbox,
    ledger: ShadowLedger,
    told: budgets::Told,
    from: Option<Position>,
}

/// The tree, what stands open in each session, the ledger of shadow mode, the inbox (`inbox.rs`) and
/// the budgets (`placing/budgets.rs`), as the writer sees them: what the commits and the jobs before the job that reads
/// them in its open group wrote. They start from the projections of the hub, and each job of the
/// ingest catches them up through the writer's own view before it reads them, the five of them at
/// one position, so that a catch up reads the log once for them ([`follow_five`]). All but the budgets
/// forget a group as it folds, in the job that writes its rows (`hub/fold.rs`), as the projections of
/// the hub forget it. Where a group is rolled back, the position names a change that the store no
/// longer holds, and the catch up builds them again from the log
/// (`hive_store::log::follow::catch_up_mended`), as it does after a read that failed. In a hub that folds,
/// the log holds every group that folded, which the projections of the hub no longer hold and no
/// fold would find again, so the five take the projections of the hub again instead ([`Seed`]),
/// as they do once the hub rebuilt its projections, by a new price table or after a fold of the
/// log that failed. Those projections may not have taken yet the event for which the five were to
/// be built from the whole log, one that comes again in place of an event of a group that folded:
/// then the five are built so, and take the projections once more as soon as these have taken it.
#[derive(Default)]
struct Viewed {
    tree: Tree,
    open: Outstanding,
    /// The ledger of shadow mode, which the writer of shadow mode decides over ([`decide_shadow`]).
    ledger: ShadowLedger,
    /// The inbox, which the jobs of the writer ask what to raise and what falls due (`inbox.rs`).
    inbox: Inbox,
    /// The budgets that the person set and those that were reached, which the enforcement of the router
    /// asks (`hub/spawned.rs`).
    told: budgets::Told,
    /// Which of the open requests of the inbox a rule refused (`inbox/refused.rs`).
    settled: Settled,
    /// The calls that a rule holds of late, with its reason (`inbox/held.rs`).
    holds: Holds,
    /// The calls of late, each with the folder that its hook named (`inbox/called.rs`).
    called: Called,
    /// The position of the five.
    at: Option<Position>,
    /// The position at which the five were built from the whole log though the hub folds, so that
    /// they hold every group that folded, until the projections of the hub reach it.
    whole: Option<Position>,
    /// The workspaces whose checkout the writer asked the registry for, in this run of the daemon
    /// (`router.rs`, The policy of a session).
    asked: BTreeSet<WorkspaceId>,
    /// How many subjects held more than one shadow decision when the daemon last said so.
    twice: u64,
    /// The projections of the hub, where it folds, which the five take again where they would
    /// otherwise be built from the whole log.
    seed: Option<Seed>,
}

/// The projections of a hub that folds, for its writer's view ([`Viewed`]): the five are copied
/// from them again where they lost their place in the log, where a catch up would build them from
/// the whole log, and once the hub swapped in projections that it rebuilt, which it marks here
/// ([`Seed::again`]), so that the search of the fold, which runs over the writer's tree
/// (`Hub::find_ended`), finds every group that the projections hold.
#[derive(Clone)]
struct Seed {
    projections: Apart,
    again: Arc<AtomicBool>,
}

impl Seed {
    /// Marks that the projections were swapped for a rebuild of them: the next catch up of the
    /// writer's view takes them again.
    fn again(&self) {
        self.again.store(true, Ordering::SeqCst);
    }
}

impl Viewed {
    /// The tree, what stands open, the ledger and the inbox as the projections hold them, at their
    /// position, with nothing asked or said yet, and the projections to take again where the hub
    /// folds.
    fn of(followers: &Followers, seed: Option<Seed>) -> Self {
        Self {
            tree: tree_of(followers).clone(),
            open: one_of::<Outstanding>(followers).clone(),
            ledger: one_of::<ShadowLedger>(followers).clone(),
            inbox: one_of::<Inbox>(followers).clone(),
            told: one_of::<budgets::Told>(followers).clone(),
            settled: Settled::default(),
            holds: Holds::default(),
            called: Called::default(),
            at: followers.at().copied(),
            whole: None,
            asked: BTreeSet::new(),
            twice: 0,
            seed,
        }
    }

    /// A copy of the tree, what stands open, the inbox and the ledger of shadow mode of the
    /// projections with their position, under their lock, for [`Viewed::again`].
    fn taken(followers: &Followers) -> Copies {
        Copies {
            tree: tree_of(followers).clone(),
            open: one_of::<Outstanding>(followers).clone(),
            inbox: one_of::<Inbox>(followers).clone(),
            ledger: one_of::<ShadowLedger>(followers).clone(),
            told: one_of::<budgets::Told>(followers).clone(),
            from: followers.at().copied(),
        }
    }

    /// Takes the five again from the projections, as [`Viewed::taken`] copied them, where a group
    /// came back into them or they were rebuilt: the copies are brought up to the writer's own
    /// view, in one read of the log for the five, and take the place of the writer's. The copy of
    /// the ledger holds nothing that a writer has not taken yet, so the writer's next take from it
    /// is a first take, which gives every subject that waits again, as after a rebuild
    /// (`Ledger::take_fresh`), and what it decided since is in its view already. Where the store
    /// fails, the five start again at the next catch up.
    fn again<S>(&mut self, taken: Copies, writer: &S, view: Viewing<S>) -> Result<(), StoreError> {
        let Copies {
            mut tree,
            mut open,
            mut inbox,
            mut ledger,
            mut told,
            from,
        } = taken;
        let mut caught = Ok(UNREAD);
        view(writer, &mut |reader| {
            let five = (&mut tree, &mut open, &mut ledger, &mut inbox, &mut told);
            caught = follow_five(five, reader, from.as_ref());
        });
        match caught {
            Ok(reached) => {
                self.tree = tree;
                self.open = open;
                self.inbox = inbox;
                self.ledger = ledger;
                self.told = told;
                self.at = reached.at;
                self.whole = reached
                    .at
                    .filter(|_| reached.rebuilt && self.seed.is_some());
                Ok(())
            }
            Err(error) => {
                self.lost();
                Err(error)
            }
        }
    }

    /// Takes what the writer holds after the position of the five, through its own view, in one
    /// read of the log for the five. Where they hold no position, or the read built them from the
    /// whole log, or the hub marked its projections rebuilt or took the event for which the five
    /// were built so, and the hub folds, they take the projections of the hub again ([`Seed`]).
    /// Where the store fails, they start again at the next catch up.
    fn catch_up<S>(&mut self, writer: &S, view: Viewing<S>) -> Result<(), StoreError> {
        let marked =
            (self.seed.as_ref()).is_some_and(|seed| seed.again.swap(false, Ordering::SeqCst));
        if (marked || self.at.is_none())
            && let Some(seed) = self.seed.clone()
        {
            let taken = Viewed::taken(&seed.projections.lock());
            return self.again(taken, writer, view);
        }
        if let Some(whole) = self.whole
            && let Some(seed) = self.seed.clone()
        {
            // The hub may hold them for the length of a pass over the log, and a hook waits for
            // the writer: then a later catch up takes them.
            let held = seed.projections.try_lock();
            let taken = held
                .filter(|held| (held.at()).is_some_and(|at| at.change() >= whole.change()))
                .map(|held| Viewed::taken(&held));
            if let Some(taken) = taken {
                return self.again(taken, writer, view);
            }
        }
        let mut caught = Ok(UNREAD);
        let at = self.at;
        view(writer, &mut |reader| {
            let (tree, open) = (&mut self.tree, &mut self.open);
            let five = (
                tree,
                open,
                &mut self.ledger,
                &mut self.inbox,
                &mut self.told,
            );
            caught = follow_five(five, reader, at.as_ref());
        });
        match caught {
            Ok(reached) => {
                if reached.rebuilt
                    && let Some(seed) = self.seed.clone()
                {
                    let taken = Viewed::taken(&seed.projections.lock());
                    return self.again(taken, writer, view);
                }
                self.at = reached.at;
                Ok(())
            }
            Err(error) => {
                self.lost();
                Err(error)
            }
        }
    }

    /// Drops the five and their position after a read that failed, so that the next catch up
    /// starts them again, and keeps what the writer said and the projections to take again.
    fn lost(&mut self) {
        let (twice, seed) = (self.twice, self.seed.take());
        *self = Self::default();
        (self.twice, self.seed) = (twice, seed);
    }
}

/// Takes what the log holds after a position with the five projections of the writer's view, so that
/// a catch up reads each page of it once for them, and an event that comes again costs what the
/// group that it is of costs (`hive_store::log::follow::catch_up_mended`).
fn follow_five(
    (tree, open, ledger, inbox, told): (
        &mut Tree,
        &mut Outstanding,
        &mut ShadowLedger,
        &mut Inbox,
        &mut budgets::Told,
    ),
    reader: &dyn Reader,
    after: Option<&Position>,
) -> Result<CaughtUp, StoreError> {
    let mut five: [&mut dyn Mended; 5] = [tree, open, ledger, inbox, told];
    catch_up_mended(&mut five, reader, after, VIEWED_PAGE)
}

/// How many entries a read of the writer's view asks for.
const VIEWED_PAGE: NonZeroUsize = NonZeroUsize::new(512).expect("512 is not zero");

/// What a catch up reached that read nothing yet.
const UNREAD: CaughtUp = CaughtUp {
    at: None,
    rebuilt: false,
};

/// Appends, in a pass of the writer of shadow mode ([`Hub::decide_shadow`]), the shadow decisions
/// of the subjects that the ledger as the writer sees it holds pending (`router.rs`, The writer
/// of shadow mode), after it catches the projections of the writer's view up with what the jobs
/// before it wrote. Where the decisions are not written, it gives them back to the writer, which
/// asks them again at the next pass. Where the ledger holds more subjects with more than one
/// shadow decision than when the daemon last said so, it says how many
/// ([`ShadowLedger::twice`]).
#[expect(
    clippy::too_many_arguments,
    reason = "the parts of a job of the writer, each of its own kind"
)]
fn write_shadow<S: Store>(
    writer: &mut S,
    view: Viewing<S>,
    viewed: &mut Viewed,
    writing: &Mutex<Writing>,
    checkouts: Option<Asks<'_>>,
    node: NodeId,
    taking: &Taking,
    said: &Diagnostics,
) -> Result<Vec<Appended>, StoreError> {
    viewed.catch_up(writer, view)?;
    let twice = viewed.ledger.twice();
    if twice > viewed.twice {
        said.say(format!(
            "hive daemon: {twice} sessions or workers hold more than one shadow decision, which no writer writes: `hive router` shows the first of each"
        ));
    }
    viewed.twice = twice;
    let decided = decisions(
        &mut lock(writing),
        &mut viewed.ledger,
        (&viewed.tree, &mut viewed.asked),
        checkouts,
        node,
        taking.sources(),
    );
    let (texts, made) = decided?;
    if texts.is_empty() {
        return Ok(Vec::new());
    }
    Appends::new(writer, &taking.through)
        .append(texts)
        .inspect_err(|_| lock(writing).shadow.unwritten(&made))
}

/// What the job of a request gave beside what it wrote, with which the hub answers the request once
/// the job is kept ([`Hub::answer_kept`]).
enum Took {
    /// A hook: its adapter, the name of its harness, and what the adapter made of it, or why the
    /// adapter did not take it, in which case the job wrote nothing.
    Hook {
        adapter: Arc<dyn Adapter>,
        harness: String,
        observed: Result<Box<Read>, ObserveError>,
    },
    /// A hook about whose call the list gave no answer in time. Its job wrote nothing and took nothing, and it is
    /// to be handed in again after this pause (`ruled.rs`, A call that starts workers).
    Again(ruled::Pause),
    /// A body of telemetry, of this content type, of the harness named: what its receiver made of
    /// it, or why it did not read, in which case the job wrote nothing.
    Telemetry {
        content_type: String,
        harness: String,
        received: Result<Told, NotReceived>,
    },
    /// The close of the runs whose sessions ended ([`Hub::close_runs`]).
    Closed,
    /// A pass of the writer of shadow mode ([`Hub::decide_shadow`]).
    Shadow,
    /// The ends of the sessions whose harness is gone ([`Hub::lose_gone`]).
    Lost,
    /// What fell due in the inbox ([`Hub::fall_due`]), with each yes of the person to an entry of `sanitizer.toml`
    /// that it recorded, and each that it recorded as spent.
    Fell(Vec<Yes>, Vec<Yes>),
    /// What the standing rules asked of the writer ([`Hub::settle_rules`]): the body of a
    /// confirmation with its text, where they asked for one.
    Rules(Option<(BodyRef, Option<String>)>),
    /// How the setting steer stands, after its turn where the request was one, or why it was not turned
    /// (`steered.rs`).
    Steer(Result<steered::Stands, NotTurned>),
    /// The word of the person that a session is over: the event that says so, or why it is not taken (`hub/over.rs`).
    Over(SessionId, Result<EventId, NotOver>),
    /// A command by its id, what its job decided and what its answer says beside that, or what the ledger kept of it
    /// (`served.rs`).
    Command {
        id: AnyUuid,
        decided: Decided,
        says: Members,
    },
    /// A step of a read that needs bodies ([`Hub::read_on`]), which wrote nothing: the read, and
    /// whether it may need another one.
    Read(Box<dyn Reading>, bool),
    /// The write of a part ([`Hub::write`]).
    Written,
    /// What the job of a part decided ([`Hub::decide`]).
    Decided(Decided),
    /// A batch of the scheduler, with what the store answered of each of its texts
    /// ([`Hub::look_on_the_clock`]).
    Timers(Vec<Appended>),
    /// The rows of a fold written, or those of groups brought back removed ([`Hub::fold_ended`]).
    Folded,
    /// The end of a search of what passed unchecked, in the words for the person, or `None` where it is no end:
    /// the log took more since than its job reads, or the sanitizer closed again (`hub/search.rs`).
    Searched(Option<String>),
}

/// What the receiver of a body of telemetry made of it beside its events: the readings that the
/// adapter skipped, and what the receiver says of it.
struct Told {
    skipped: Vec<Skipped>,
    said: Vec<String>,
    /// Said only where the hub did not say it before, once the job is kept: a job that is not kept
    /// leaves it to the next that gives it.
    said_once: Vec<String>,
}

/// Where a hook that the hub serves comes from.
#[derive(Clone, Copy)]
enum Origin<'a> {
    /// Its sender posted it, in a request that came then, and may wait for an answer of the rules. Beside it
    /// stand its input as the sanitizer read it and the files of its place, where either was read before the
    /// hub was asked ([`Hub::reads_ahead`]), and how often the list was asked of it before, where whoever
    /// waits for its answer hands it in again. The socket says who its sender is where the route of the
    /// request asks (`inbox/sender.rs`).
    Posted(
        Since,
        Option<&'a AsRead>,
        Option<&'a Arc<Laid>>,
        Option<AskedBefore>,
        &'a Sender,
    ),
    /// The drain handed it from the spool, with what its frame says of it, and with its input and the files of
    /// its place as they stand beside a hook that was posted.
    Spooled(&'a Note, Option<&'a AsRead>, Option<&'a Arc<Laid>>),
    /// It waited for the folder of its session (`waits.rs`), with what its shim said of it, what became of it when it
    /// came, its input as the sanitizer read it now, and the step in which it is handed. The rules, the watch
    /// and the desk of the workers were told of it then, and are told nothing more.
    Waited(&'a Note, &'a Said, Option<&'a AsRead>, &'a InOrder),
}

impl<'a> Origin<'a> {
    /// Its input as the sanitizer read it, where that was done before the hub was asked.
    fn reading(self) -> Option<&'a AsRead> {
        match self {
            Self::Posted(_, reading, ..)
            | Self::Spooled(_, reading, _)
            | Self::Waited(_, _, reading, _) => reading,
        }
    }

    /// The files of its place, where they were read before the hub was asked.
    fn laid(self) -> Option<&'a Arc<Laid>> {
        match self {
            Self::Posted(_, _, laid, ..) | Self::Spooled(_, _, laid) => laid,
            Self::Waited(..) => None,
        }
    }
}

/// What an adapter made of the input of a hook beside its events: the readings that it skipped, and
/// what waits for the answer of the rules, with that answer and the token of the tested version.
struct Read {
    skipped: Vec<Skipped>,
    ask: Option<Ask>,
    /// The answer of the list in force to `ask`, or the one of a list where no rule matches.
    ruled: Ruled,
    /// What is said of an ask that the list did not answer.
    not_reached: Option<NotReached>,
    /// When the answer to `ask` is due.
    due: Option<ruled::Due>,
    /// Why no answer goes out, where none does.
    nothing: Option<NoAnswer>,
    tested: Option<Tested>,
}

/// Why a hook gets no answer of the rules, so that its shim does what it does without a daemon.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum NoAnswer {
    /// The time of the answer had passed (`ruled.rs`, The time of an answer).
    Late,
    /// It is of a session that no launch of this home has (`ruled.rs`, A session that no launch has).
    OfNoLaunch,
    /// It is of a launch, and what the rules would be asked about does not read.
    Unread,
}

impl NoAnswer {
    /// What the shim is answered.
    fn answer(self) -> Answer {
        match self {
            Self::Late => refused(
                ErrorCode::Busy,
                "The rules were not asked in the time of this hook.",
            ),
            // The shim takes it for a daemon that does not answer, and says why by the code.
            Self::OfNoLaunch => Answer {
                status: 503,
                headers: headers(503, &[]),
                ..refused(
                    ErrorCode::NotFound,
                    "No launch of this home has the session that this hook names.",
                )
            },
            Self::Unread => refused(ErrorCode::BadBody, "The input of this hook does not read."),
        }
    }
}

/// The job of a request that the writer of the store runs, as the hub handed it over. The socket
/// waits for it outside the lock of the hub ([`Waiting::kept`]), so that the requests in flight
/// share one commit, and hands what it gave back to the hub ([`Hub::answer_kept`]).
/// The job of a hook that the key of the hooks admitted names its harness, whose answer the hub
/// turns as `hook_key.rs` says (A hook that the key admitted).
#[derive(Debug)]
pub struct Waiting {
    /// The answer of the job.
    answered: oneshot::Receiver<Result<Took, StoreError>>,
    /// The harness of a hook that the key of the hooks admitted.
    by_key: Option<String>,
    /// Whether the job writes that the person turned steer off ([`Hub::steer`]).
    turns_off: bool,
    /// Where the request waits for the job for a short time alone (`steered.rs`, What a turn off waits for), that which
    /// says what is on its way into a session then.
    soon: Option<Withdrawn>,
    /// The log, to read ahead of the lock of the hub once the job is kept (`ahead.rs`), where the
    /// store went to a keeper.
    ahead: Option<Arc<Ahead>>,
}

/// Where the job of an input that a part handed leaves what the adapter gave ([`Hub::hand`]).
pub type Gave = Arc<Mutex<Option<Observed>>>;

/// What the job of [`Hub::gives_still`] found of an answer.
pub type GivesStill = Arc<Mutex<Option<bool>>>;

/// What became of the job of a request: what it gave, once what it wrote is kept, or why it was
/// not, with what goes with it.
pub struct Kept(Result<Took, NotWritten>, Option<Along>);

/// What goes with what became of a job.
#[derive(Default)]
struct Along {
    /// The harness of a hook that the key of the hooks admitted.
    by_key: Option<String>,
    /// Whether the job wrote that the person turned steer off.
    turns_off: bool,
    /// The end of the log as it was read ahead of the lock of the hub since the job was kept, where
    /// it was (`ahead.rs`).
    through: Option<Position>,
    /// Whether the projections caught up with what the job wrote, with the hub free (`follow.rs`).
    followed: bool,
}

impl Kept {
    /// Whether the job is kept.
    pub fn is_kept(&self) -> bool {
        self.0.is_ok()
    }

    /// How steer stands by the log, where the job looked and is kept.
    pub fn steer(&self) -> Option<steered::Stands> {
        match &self.0 {
            Ok(Took::Steer(Ok(stands))) => Some(*stands),
            _ => None,
        }
    }

    /// What the rules answered to the hook whose job this is, where the job kept it.
    pub fn ruled(&self) -> Option<&Ruled> {
        match &self.0 {
            Ok(Took::Hook {
                observed: Ok(read), ..
            }) => Some(&read.ruled),
            _ => None,
        }
    }

    /// The read whose step this job was ([`Hub::read_on`]), and whether it may need another one.
    ///
    /// # Errors
    ///
    /// Why the step was not taken.
    pub fn read(self) -> Result<(Box<dyn Reading>, bool), NotWritten> {
        match self.0? {
            Took::Read(reading, more) => Ok((reading, more)),
            _ => Err(NotWritten::Lost),
        }
    }

    /// The pause after which the hook whose job this is is to be handed in again ([`Hub::serve_laid`]).
    pub fn again(&self) -> Option<&ruled::Pause> {
        match &self.0 {
            Ok(Took::Again(pause)) => Some(pause),
            _ => None,
        }
    }

    /// When the answer of the rules to the hook whose job this is is due, where it asked them.
    pub fn due(&self) -> Option<ruled::Due> {
        match &self.0 {
            Ok(Took::Hook {
                observed: Ok(read), ..
            }) => read.due,
            _ => None,
        }
    }
}

impl Waiting {
    /// Whether the job writes that the person turned steer off.
    pub fn turns_off(&self) -> bool {
        self.turns_off
    }

    /// Whether the request is answered soon, whatever keeps its job ([`Hub::steer_is_late`]).
    pub fn is_soon(&self) -> bool {
        self.soon.is_some()
    }

    /// What says what is on its way into a session as such a request is answered.
    pub fn withdrawn(&self) -> Option<Withdrawn> {
        self.soon.clone()
    }

    /// Waits for the answer of the job, on the runtime of the socket, and then for the read of what
    /// it wrote, which may wait for the disk, on a thread that may block (`ahead.rs`).
    pub async fn kept(self) -> Kept {
        let given = given(self.answered.await);
        let through = match self.ahead.filter(|_| given.is_ok()) {
            Some(ahead) => (tokio::task::spawn_blocking(move || ahead.read()).await)
                .ok()
                .flatten(),
            None => None,
        };
        let along = Along {
            by_key: self.by_key,
            turns_off: self.turns_off,
            through,
            followed: false,
        };
        Kept(given, Some(along))
    }

    /// Waits for the answer of the job on a thread that may block, outside the runtime: the drain
    /// of the spool, and a test without a socket.
    pub fn kept_now(self) -> Kept {
        // The job may want the turn, and who has that the hub.
        comes_to(Rank::Turn);
        let given = given(self.answered.blocking_recv());
        let ahead = self.ahead.filter(|_| given.is_ok());
        let along = Along {
            by_key: self.by_key,
            turns_off: self.turns_off,
            through: ahead.and_then(|ahead| ahead.read()),
            followed: false,
        };
        Kept(given, Some(along))
    }
}

/// What the answer of a job says: a job that panicked dropped its answer without a call.
fn given(
    answered: Result<Result<Took, StoreError>, oneshot::error::RecvError>,
) -> Result<Took, NotWritten> {
    match answered {
        Ok(Ok(took)) => Ok(took),
        Ok(Err(error)) => Err(NotWritten::Store(error)),
        Err(_) => Err(NotWritten::Lost),
    }
}

impl std::fmt::Debug for Took {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Hook { .. } => "Hook",
            Self::Again(_) => "Again",
            Self::Telemetry { .. } => "Telemetry",
            Self::Closed => "Closed",
            Self::Shadow => "Shadow",
            Self::Command { .. } => "Command",
            Self::Written => "Written",
            Self::Decided(_) => "Decided",
            Self::Read(..) => "Read",
            Self::Rules(_) => "Rules",
            Self::Steer(_) => "Steer",
            Self::Over(..) => "Over",
            Self::Lost => "Lost",
            Self::Timers(_) => "Timers",
            Self::Fell(..) => "Fell",
            Self::Folded => "Folded",
            Self::Searched(_) => "Searched",
        })
    }
}

/// The clock and the source of randomness of a take, which the job of the keeper owns: those of
/// the stamp of a hook, the same instance that its observation drew from (`stamp.rs`), or the
/// daemon's own. With them goes the door that each text of the job passes (`through.rs`).
struct Taking {
    drawn: Drawn,
    through: JobDoor,
}

/// The clock and the source of randomness of a [`Taking`].
enum Drawn {
    /// Those of the stamp.
    Stamped(StampClock, StampEntropy),
    /// The daemon's own.
    Daemon(Arc<dyn Clock>, Arc<dyn Entropy>),
}

impl Drawn {
    /// Those of `stamp`, or the daemon's own, `clock` and `entropy`, for a request without one.
    fn of(stamp: Option<Stamp>, clock: &Arc<dyn Clock>, entropy: &Arc<dyn Entropy>) -> Self {
        match Sources::of(stamp, clock.as_ref(), entropy.as_ref()) {
            Sources::Stamped(clock, entropy) => Self::Stamped(clock, entropy),
            Sources::Daemon(..) => Self::Daemon(Arc::clone(clock), Arc::clone(entropy)),
        }
    }

    /// The clock and the source of randomness.
    fn sources(&self) -> (&dyn Clock, &dyn Entropy) {
        match self {
            Self::Stamped(clock, entropy) => (clock, entropy),
            Self::Daemon(clock, entropy) => (clock.as_ref(), entropy.as_ref()),
        }
    }
}

impl Taking {
    /// The sources of `stamp`, or the daemon's own, `clock` and `entropy`, for a request without
    /// one, with the door `through`.
    fn of(
        stamp: Option<Stamp>,
        (clock, entropy): (&Arc<dyn Clock>, &Arc<dyn Entropy>),
        through: JobDoor,
    ) -> Self {
        Self {
            drawn: Drawn::of(stamp, clock, entropy),
            through,
        }
    }

    /// Draws from the start of the sources of `stamp` again, or from the daemon's own, with the
    /// same door.
    fn again(&mut self, stamp: Option<Stamp>, clock: &Arc<dyn Clock>, entropy: &Arc<dyn Entropy>) {
        self.drawn = Drawn::of(stamp, clock, entropy);
    }

    /// The clock and the source of randomness.
    fn sources(&self) -> (&dyn Clock, &dyn Entropy) {
        self.drawn.sources()
    }

    /// What the ingest reads from outside the log with these: the door that each text passes, the
    /// file system of this node, and `declarations`, the folders that declare a project as they
    /// stood when the job was handed off.
    fn around<'a>(&'a self, declarations: &'a dyn Declarations) -> Around<'a> {
        let (clock, entropy) = self.sources();
        Around {
            clock,
            entropy,
            door: &self.through,
            places: &self.through,
            declarations,
        }
    }
}

/// The ingest's own sessions of an observation, field for field.
fn seen_of(seen: hive_adapter::Seen) -> SeenSession {
    SeenSession {
        session: seen.session,
        harness_id: seen.harness_id,
        folder: seen.folder,
    }
}

/// The checkouts of the person, as the registry of the definition files keeps them (`defined.rs`):
/// where a session starts in a folder below a checkout, the registry adds the checkout as a root
/// before the run of the session is filed, so that the run is filed by what the `.hive/` of the
/// checkout declares (B11's `Registry::add_repository_shared`).
pub trait Checkouts: Send + Sync {
    /// The folders that declare a project once the checkout that holds `folder`, a folder of the
    /// node of the home, is a root of the registry, or `None` where no checkout holds it.
    fn below(&self, folder: &hive_core::place::Folder) -> Option<Arc<dyn Declarations>>;

    /// The policies of the snapshot of the registry that stands now, with every checkout added so
    /// far, by which the writer of shadow mode decides (`router.rs`, The policy of a session).
    fn policies(&self) -> Arc<dyn Policies>;

    /// The same as [`Checkouts::below`] for whoever may wait for no disk, and so what a job of the writer asks. What was read
    /// before `since`, the time at which its session began, does not count.
    ///
    /// # Errors
    ///
    /// The first thing of which nobody knows, where they go by a picture of the disk. The registry is as it was then.
    fn known_below(
        &self,
        folder: &Reported,
        _since: Option<Timestamp>,
    ) -> Result<Option<Arc<dyn Declarations>>, NotRead> {
        Ok(self.below(folder.folder()))
    }

    /// Whether [`Checkouts::known_below`] would give an answer now. It changes nothing.
    ///
    /// # Errors
    ///
    /// The first thing of which nobody knows, with what may still come of it.
    fn is_known(&self, _folder: &Reported, _since: Option<Timestamp>) -> Result<(), Unread> {
        Ok(())
    }

    /// Has the checkout that holds `folder`, which the log names, become a root of the registry, where one does. It is asked
    /// for beside `beside`, on `places` where they go by no picture.
    ///
    /// # Errors
    ///
    /// As [`Checkouts::known_below`] does.
    fn of_the_log(
        &self,
        folder: &hive_core::place::Folder,
        beside: &hive_core::place::Folder,
        places: &dyn Resolve,
    ) -> Result<(), NotRead> {
        let folder = places.resolve_named(folder, beside).resolved;
        let folder = folder.map(Reported::by_a_hook);
        folder.map_or(Ok(()), |folder| self.known_below(&folder, None).map(drop))
    }

    /// Whether [`Checkouts::of_the_log`] would do so now.
    fn knows_of_the_log(
        &self,
        _folder: &hive_core::place::Folder,
        _beside: &hive_core::place::Folder,
    ) -> bool {
        true
    }

    /// The same as [`Checkouts::policies`] for whoever may wait for no disk.
    ///
    /// # Errors
    ///
    /// The first folder of the files for which nobody asked yet.
    fn known_policies(&self) -> Result<Arc<dyn Policies>, NotRead> {
        Ok(self.policies())
    }

    /// What the files say once the checkouts that hold `folder`, that of a launch, are roots as
    /// [`Checkouts::known_below`] makes them for a session that starts there now (`defined/tried.rs`). The registry is as it
    /// was. `None` where it has them all, where no checkout holds the folder and where none is there. It has the disk looked at,
    /// so no job of the writer asks.
    ///
    /// # Errors
    ///
    /// The first thing of which nobody knows.
    fn tried(&self, _folder: &Reported) -> Result<Option<Tried>, NotRead> {
        Ok(None)
    }

    /// Where the projects stood, and what takes the word of the person that one moved or is gone
    /// (`defined/moves.rs`), where the checkouts are those of a registry.
    fn moves(&self) -> Option<Arc<Moves>> {
        None
    }
}

/// The folders that declare a project for the job of a hook whose observation starts sessions:
/// those that `checkouts` gives once the checkout of the folder of each session that the log has
/// not started, a folder of the node `node`, is a root of the registry, the last that it gives;
/// `declarations`, those of the last scan, where no such session starts below a checkout. A session that the log started has its
/// run filed already. Each folder is asked about as `through` knows it: as it came, and where the
/// sessions come out of a file, as it resolves beside that file, and one that does not resolve there is
/// not asked about. The workspace of each folder is added to `asked`, so that the writer of shadow mode
/// does not ask for it again (`router.rs`).
///
/// A session whose run the log holds has its project already, so it waits for nothing: where nobody knows its checkouts,
/// that writer asks for them once somebody does.
///
/// # Errors
///
/// Where nobody knows the checkouts of a session that the job would file. Its input waits, or comes again.
fn declared_below(
    of: &waiting::Of<'_>,
    seen: &[SeenSession],
    asked: &mut BTreeSet<WorkspaceId>,
    declarations: Arc<dyn Declarations>,
) -> Result<Arc<dyn Declarations>, StoreError> {
    let Some(checkouts) = of.checkouts else {
        return Ok(declarations);
    };
    let mut declared = None;
    // Every folder is asked about: the snapshot of the last answer holds every checkout added.
    for seen in seen.iter().filter(|seen| !of.tree.started(seen.session)) {
        let Some((folder, workspace)) = seen.folder.as_ref() else {
            continue;
        };
        if *workspace != folder.workspace(of.node) {
            continue;
        }
        let since = of.through.began(folder);
        let below = of.through.asked(folder).and_then(|folder| {
            folder.map_or(Ok(None), |folder| checkouts.known_below(&folder, since))
        });
        match below {
            Ok(below) => {
                asked.insert(*workspace);
                declared = below.or(declared);
            }
            Err(_) if of.is_filed(seen.session) => {}
            Err(not) => {
                // It waited long enough for the checkouts, so it has no project: that of a checkout around it, or of a file
                // that names its folder, may be another one than its own. An input that waited is of one session, so nobody
                // else has none for this. One whose wait is not over does not come here by any way of today, as it is kept
                // before. Should one, it comes again.
                let folder = of.through.asked(folder).map_err(StoreError::new)?;
                let unread = folder.and_then(|folder| checkouts.is_known(&folder, since).err());
                if !unread.is_some_and(|unread| of.through.is_past(&unread)) {
                    return Err(StoreError::new(not));
                }
                asked.insert(*workspace);
                return Ok(Arc::new(OfNoFolder(declarations)));
            }
        }
    }
    Ok(declared.unwrap_or(declarations))
}

/// The declarations for a session of which nobody knows the project: no folder declares one.
struct OfNoFolder(Arc<dyn Declarations>);

impl Declarations for OfNoFolder {
    fn declared(&self, _: NodeId, _: &hive_core::place::Spelling) -> Option<ProjectId> {
        None
    }

    fn defined(&self, project: ProjectId) -> Option<hive_core::event::run::Defined> {
        self.0.defined(project)
    }
}

/// `job`, which fails where it asked through `door` for a folder of which nobody knows, so that the store takes back what
/// it wrote (`hub/waiting.rs`).
fn on_what_is_known<S: Store>(
    door: &JobDoor,
    job: impl FnOnce(&mut S, Viewing<S>) -> Result<Took, StoreError> + Send + 'static,
) -> impl FnOnce(&mut S, Viewing<S>) -> Result<Took, StoreError> + Send + 'static {
    let door = door.clone();
    move |writer: &mut S, view: Viewing<S>| {
        let took = job(writer, view)?;
        door.is_known()?;
        Ok(took)
    }
}

/// A stamp of the time `at` that the daemon draws, for an input that came with none, or `None` where the source of
/// randomness gives nothing.
fn stamp_of(at: Timestamp, entropy: &dyn Entropy) -> Option<Stamp> {
    let bytes = draw_32(entropy)?;
    let seed = bytes[..SEED_BYTES].try_into().ok()?;
    Some(Stamp { at, seed })
}

/// What the daemon answers with `go` to a hook that asks as `ask`: the harness asks the person about a call only where it takes
/// a hold.
fn answered_by(go: &Go, ask: Option<&Ask>) -> waits::Answered {
    match go {
        Go::Refused { .. } => waits::Answered::Refused,
        Go::Held { by, reason, .. } if ask.is_some_and(|ask| ask.can.hold) => {
            waits::Answered::Held {
                by: by.clone(),
                reason: reason.clone(),
            }
        }
        _ => waits::Answered::On,
    }
}

/// The inputs of one session that waited, as the drain hands them one behind the other (`Drain::goes_on`).
#[derive(Clone)]
pub struct InOrder {
    is_over: bool,
    /// How many were handed.
    handed: Arc<AtomicUsize>,
    /// The place of the first of them that was not taken. Those before it may still be on their way.
    first: Arc<AtomicUsize>,
}

impl InOrder {
    /// The next ones of a session. Where `is_over`, it waited long enough for a folder at which nothing is, and has no project
    /// then.
    pub fn new(is_over: bool) -> Self {
        Self {
            is_over,
            handed: Arc::default(),
            first: Arc::new(AtomicUsize::new(usize::MAX)),
        }
    }

    /// The place of the one that is handed now.
    fn next(&self) -> PlaceInOrder {
        PlaceInOrder {
            at: self.handed.fetch_add(1, Ordering::SeqCst),
            first: Arc::clone(&self.first),
        }
    }
}

/// The place of one input among those of [`InOrder`]. Its job takes nothing where one before it was not taken, by its own job or as
/// the store did not keep that, so that the log holds them in their order.
struct PlaceInOrder {
    at: usize,
    /// [`InOrder::first`].
    first: Arc<AtomicUsize>,
}

impl PlaceInOrder {
    /// The job of the input.
    fn job<S: Store>(
        &self,
        job: impl FnOnce(&mut S, Viewing<S>) -> Result<Took, StoreError> + Send + 'static,
    ) -> impl FnOnce(&mut S, Viewing<S>) -> Result<Took, StoreError> + Send + 'static {
        let (at, first) = (self.at, Arc::clone(&self.first));
        move |writer, view| {
            if first.load(Ordering::SeqCst) < at {
                return Err(StoreError::new(waiting::Later));
            }
            let took = job(writer, view);
            if took.is_err() {
                first.fetch_min(at, Ordering::SeqCst);
            }
            took
        }
    }

    /// The settling of that job.
    fn settle(
        self,
        settle: impl FnOnce(bool) + Send + 'static,
    ) -> impl FnOnce(bool) + Send + 'static {
        move |kept| {
            if !kept {
                self.first.fetch_min(self.at, Ordering::SeqCst);
            }
            settle(kept);
        }
    }
}

/// The text of an event as it waits beside the input of which it was decided (`waits.rs`).
fn text_of(event: &Event) -> String {
    serde_json::to_string(event).unwrap_or_default()
}

/// The error of a job of the ingest whose batch was not taken: that of the store, or that of the
/// ingest, said as one of the store, since nothing of the batch was appended either way. A refusal
/// that the same input always gives keeps its kind as the cause ([`Refused`]), so that the request
/// is answered as one that a client may not send again, and not as a fault of the store.
fn not_taken(not: NotTaken) -> StoreError {
    match not {
        NotTaken::Store(error) => error,
        NotTaken::Event(_) => StoreError::new(Refused::Event),
        NotTaken::NoName(_) => StoreError::new(Refused::NoName),
        _ => StoreError::new("the ingest did not take the events of the observation"),
    }
}

/// The checkout of a launch that the daemon does not have yet (`defined/tried.rs`).
#[derive(Clone)]
struct OfALaunch {
    /// What the files say with it, once the job recorded the launch.
    tried: Arc<Mutex<Option<Arc<Tried>>>>,
    checkouts: Option<Arc<dyn Checkouts>>,
    diagnostics: Diagnostics,
}

impl OfALaunch {
    /// The job launched by the reading `laid`. One that is refused, and one that launched nothing, has none, and
    /// leaves the files as they were.
    fn is_of(&self, laid: Option<&Laid>) {
        *lock(&self.tried) = laid.and_then(Laid::tried).cloned();
    }

    /// The checkout counts from here on, before anybody reads that the launch stands. Where nobody knows whether the
    /// log has the launch, the files stay as they were.
    fn settles(&self, kept: bool) {
        if let Some(tried) = lock(&self.tried).take()
            && kept
            && let Some(checkouts) = &self.checkouts
            && let Err(not) = tried.is_taken_up(&**checkouts)
        {
            self.diagnostics.say(format!(
                "hive daemon: the checkout of a launch is taken up once its session started, and not before: {not}"
            ));
        }
    }
}

/// The writer of the store as the job of a command holds it, with the writer's own views, among
/// them its copy of the inbox (`served.rs`, [`Deciding`]).
struct Decides<'a, S> {
    on: On<'a, S>,
    viewed: &'a Mutex<Viewed>,
    /// The enforcement of the router, which places a launch, where the hub has it.
    spawned: Option<&'a Spawned>,
    /// The rules in force.
    rules: Option<&'a Rules>,
    /// The clock and the source of randomness of the events of a placement.
    made: (&'a dyn Clock, &'a dyn Entropy),
    /// What was read of the disk for the launch.
    laid: Option<Arc<Laid>>,
    /// What raises an item of the inbox, where its setting is on.
    switched: Option<&'a Switched>,
    /// The last look of the command at the setting steer, right where it acts.
    last: &'a LastLook,
    /// The place that the job was given for its launch.
    place: Option<Placed>,
}

/// The place of a launch that a job was given.
struct Placed {
    session: SessionId,
    /// The reading by which it was given. The job can name another one since.
    laid: Option<Arc<Laid>>,
    /// How far the log went by then, as the writer sees it.
    from: Option<Position>,
}

/// What a second launch of one job is refused with.
const ONE_LAUNCH: &str = "Hive starts one session with one command, and this one has the place for its session already, so the other one is not started. Start it with a command of its own.";

impl<S: Store> Decides<'_, S> {
    /// The reading by which the job launched what `decided` says, where that brings a checkout: the one by which its
    /// place was given. `None` where the job has no place, or recorded no start of the session of that place.
    fn launches_by(&self, decided: &Decided) -> Option<&Laid> {
        let place =
            (self.place.as_ref()).filter(|_| matches!(decided, Decided::Recorded { .. }))?;
        let laid = place
            .laid
            .as_deref()
            .filter(|laid| laid.tried().is_some())?;
        let is_a_start = |stored: &Stored| {
            matches!(&stored.event, ReadEvent::Read(event)
                if matches!(event.data, Data::SessionLaunched(_) | Data::SessionResumed(_)))
        };
        let mut has_started = false;
        super::served::Writing::view(&self.on, &mut |reader| {
            let scope = Scope::Session(place.session);
            // One that does not read leaves the files as they were. The first hook of the session brings the checkout.
            let page = reader.read(&scope, place.from.as_ref(), VIEWED_PAGE);
            has_started = page
                .is_ok_and(|page| (page.entries.iter().filter_map(Entry::event)).any(is_a_start));
        });
        has_started.then_some(laid)
    }
}

impl<S: Store> super::served::Writing for Decides<'_, S> {
    fn view(&self, read: &mut dyn FnMut(&dyn Reader)) {
        self.on.view(read);
    }

    fn writer(&mut self) -> Appends<'_> {
        self.on.writer().after(self.last)
    }

    fn bodies(&mut self) -> Option<&mut dyn Blobs> {
        self.on.bodies()
    }
}

impl<S: Store> Deciding for Decides<'_, S> {
    fn inbox(&mut self, read: &mut dyn FnMut(&Inbox)) -> Result<(), StoreError> {
        let mut viewed = lock(self.viewed);
        viewed.catch_up(&*self.on.writer, self.on.view)?;
        read(&viewed.inbox);
        Ok(())
    }

    fn runs(&mut self, read: &mut dyn FnMut(Runs<'_>)) -> Result<(), StoreError> {
        let mut viewed = lock(self.viewed);
        viewed.catch_up(&*self.on.writer, self.on.view)?;
        read(Runs {
            tree: &viewed.tree,
            told: &viewed.told,
        });
        Ok(())
    }

    fn blobs(&mut self) -> &mut dyn Blobs {
        self.on.writer
    }

    fn places(&mut self, asked: &ToPlace) -> Result<Became, StoreError> {
        // The second one would let go of the price that is held for the first, of whose session the tree knows nothing
        // yet, and a budget with room for one would let both start.
        if self.place.is_some() {
            return Ok(Became::refused(NoLaunch::saying(ONE_LAUNCH.to_owned())));
        }
        let Some(spawned) = self.spawned else {
            let words =
                "Hive launched nothing, since this daemon has no router that could place it.";
            return Ok(Became::refused(NoLaunch::saying(words.to_owned())));
        };
        let mut viewed = lock(self.viewed);
        viewed.catch_up(&*self.on.writer, self.on.view)?;
        let views = (&viewed.tree, &viewed.told, &viewed.inbox);
        let laid = self.laid.as_deref();
        let became = spawned.launch(asked, self.rules, laid, views, self.made);
        let mut became = became.map_err(StoreError::new)?;
        // The job has it once all of this is done: where an item is not written below, the price is let go again.
        let place = became.placed.is_ok().then(|| Placed {
            session: asked.session,
            laid: self.laid.clone(),
            from: viewed.at,
        });
        let Some(Switched { sanitizer, .. }) = self.switched else {
            self.place = place;
            return Ok(became);
        };
        let (clock, entropy) = self.made;
        let words = items::Around {
            node: asked.node,
            clock,
            entropy,
            sanitizer: sanitizer.as_ref(),
        };
        let reached = spawned.items(Met::Launch, &viewed.tree, self.on.writer, &words);
        if reached.is_err() {
            spawned.refuses();
        }
        became.events.extend(reached.map_err(StoreError::new)?);
        // What the order of the accounts asks the person, also where the launch is refused for it.
        if let Some(item) = became.asks.take() {
            let asked = raised(item, self.on.writer, &words);
            if asked.is_err() {
                spawned.refuses();
            }
            became.events.push(asked.map_err(StoreError::new)?);
        }
        self.place = place;
        Ok(became)
    }

    fn looked(&self) -> Option<&laid::Looked> {
        self.laid.as_deref()?.files().ok()?.looked.as_deref()
    }

    fn goes_by(&mut self, laid: Arc<Laid>) {
        self.laid = Some(laid);
    }
}

/// What a job of the writer is given for the inbox where the setting steer is on ([`Hub::inbox`]):
/// the sanitizer of the words of its items, the standing rules, which are those in force as the job runs,
/// and the clock of the daemon, which says what time it is for a deadline and for the wait of a
/// rule. The job of a hook has another beside it, which says the time that the hook states.
struct Switched {
    sanitizer: Arc<dyn Sanitizer>,
    standing: items::Standing,
    clock: Arc<dyn Clock>,
    withdrawn: Withdrawn,
    /// The send of the answers, which is told of each answer that a rule gives.
    sends: Option<Sends>,
    /// What the job looks at the accounts by, for the items of their order.
    ordered: ordered::ByOrder,
}

/// Raises an item of the inbox for each budget that the job of a hook wrote as reached, where the
/// setting of the inbox is on (`hub/spawned.rs`).
fn over_budget<S: Store>(
    (switched, spawned): (Option<&Switched>, Option<&Spawned>),
    tree: &Tree,
    writer: &mut S,
    (ingest, node): (Ingest, NodeId),
    around: &Around<'_>,
) -> Result<Vec<Appended>, StoreError> {
    let Some((Switched { sanitizer, .. }, spawned)) = switched.zip(spawned) else {
        return Ok(Vec::new());
    };
    let words = items::Around {
        node,
        clock: around.clock,
        entropy: around.entropy,
        sanitizer: sanitizer.as_ref(),
    };
    let raised = spawned.items(Met::Worker, tree, writer, &words);
    let raised = raised.map_err(StoreError::new)?;
    if raised.is_empty() {
        return Ok(Vec::new());
    }
    (ingest.take_given(raised.into(), tree, writer, around)).map_err(not_taken)
}

/// Adds to the events of an observation the reports of what its requests for a permission would do,
/// where the setting of the inbox is on (`inbox.rs`, A call that is not shown). With it off, no
/// words of a call reach the store. The words pass by the door of the job and by `input`, the input as
/// it came and as the adapter read it ([`JobDoor::calls`]).
fn reported<S: Store>(
    switched: Option<&Switched>,
    events: &mut Vec<Event>,
    asked: Vec<hive_adapter::Asked>,
    (through, input): (&JobDoor, (&[u8], &[u8])),
    writer: &mut S,
) -> Result<(), StoreError> {
    if let Some(Switched { sanitizer, .. }) = switched {
        let calls = through.calls(input, sanitizer.as_ref());
        let reports = items::reports(events, asked, writer, &calls).map_err(StoreError::new)?;
        events.extend(reports);
    }
    Ok(())
}

/// What is recorded of the secrets that were `found` in the text of a hook which `became` this and of which the adapter
/// read `observed`, beside those that were `caught` by a decision ([`noticed::Found::events`]): at the time of the clock, with ids
/// of the stamp of the hook, or drawn for one that has none.
fn secrets_told(
    found: Option<&noticed::Found>,
    observed: &[Event],
    (became, caught): (noticed::Became, &[SecretRef]),
    (clock, entropy, stamp): (&dyn Clock, &dyn Entropy, Option<Stamp>),
) -> Result<Noticed, StoreError> {
    let Some(found) = found else {
        return Ok(Noticed::default());
    };
    let ids = match stamp {
        Some(stamp) => FoundIds::Of(stamp.seed),
        None => FoundIds::Drawn(entropy),
    };
    let told = found.events(observed, (became, caught), clock, &ids);
    told.map_err(StoreError::new)
}

/// What the inbox writes after the events of a job, where its setting is on (`inbox.rs`): the
/// items that the writer's own copy of the inbox raises now, at the time of `around`, then the
/// withdrawal of those about the requests of `refusal`, which the shim of the input refused, then
/// what falls due, and then, where `by_tick` says that the job is the one of the tick, the end of each item of the
/// order of the accounts that asks nothing any more (`hub/ordered.rs`), and what the standing rules take, the last three at the time of the clock of the daemon, whatever time the hook of the job
/// states. A rule goes by what was read for the tick, so no hook waits for that. Each goes through
/// the ingest and catches the writer's views up after it, so that what falls due reads the items just
/// raised, and no item that was just withdrawn expires or is taken by a rule. It gives what it appended,
/// which is nothing where the setting is off.
fn inboxed<S: Store>(
    switched: Option<&Switched>,
    viewed: &mut Viewed,
    writer: &mut S,
    view: Viewing<S>,
    (ingest, node): (Ingest, NodeId),
    around: &Around<'_>,
    (refusal, seen, by_tick): (Option<&items::Refusal>, SeenBy<'_>, Option<items::Looked>),
) -> Result<Vec<Appended>, StoreError> {
    let Some(Switched {
        sanitizer,
        standing,
        clock,
        withdrawn,
        sends,
        ordered,
    }) = switched
    else {
        return Ok(Vec::new());
    };
    let now = clock.now();
    let words = items::Around {
        node,
        clock: around.clock,
        entropy: around.entropy,
        sanitizer: sanitizer.as_ref(),
    };
    let unwritten = |error: Unwritten| StoreError::new(error);
    let mut appended = Vec::new();
    viewed.catch_up(writer, view)?;
    viewed.settled.look_up(&viewed.inbox, |request| {
        let mut found = Ok(false);
        view(writer, &mut |reader| {
            found = refused::in_the_log(reader, request);
        });
        found
    })?;
    let raised = items::raises(
        &viewed.inbox,
        &viewed.settled,
        &viewed.holds,
        writer,
        &words,
    )
    .map_err(unwritten)?;
    // The inbox hands the ingest no harness, here and for what it writes below: what it writes
    // names sessions and runs that the log already holds, so its batches open no run and meet no
    // session (`session.met`), and no adapter or receiver read them.
    if !raised.is_empty() {
        let new: Vec<_> = raised
            .iter()
            .filter_map(|event| match &event.data {
                Data::NeedsYouRaised(item) => Some(items::Raised {
                    item: item.id,
                    at: now,
                    folder: event
                        .session
                        .and_then(|of| folder_asked_in(seen, of, node))
                        .or_else(|| folder_of_the_launch(viewed, event, item.id)),
                }),
                _ => None,
            })
            .collect();
        appended.extend(
            ingest
                .take_given(raised.into(), &viewed.tree, writer, around)
                .map_err(not_taken)?,
        );
        viewed.catch_up(writer, view)?;
        standing.raised(new, &viewed.inbox);
    }
    let refused = match refusal {
        Some(refusal) => items::withdraws(&viewed.inbox, refusal, &words).map_err(unwritten)?,
        None => Vec::new(),
    };
    if !refused.is_empty() {
        appended.extend(
            ingest
                .take_given(refused.into(), &viewed.tree, writer, around)
                .map_err(not_taken)?,
        );
        viewed.catch_up(writer, view)?;
    }
    let due = items::falls_due(&viewed.inbox, now, &words).map_err(unwritten)?;
    if !due.is_empty() {
        appended.extend(
            ingest
                .take_given(due.into(), &viewed.tree, writer, around)
                .map_err(not_taken)?,
        );
        viewed.catch_up(writer, view)?;
    }
    let Some(looked) = by_tick else {
        return Ok(appended);
    };
    // Behind what fell due, so that an item that expired is not closed a second time.
    let over = (ordered.closes(&viewed.inbox, now, &words)).map_err(unwritten)?;
    if !over.is_empty() {
        appended.extend(
            ingest
                .take_given(over.into(), &viewed.tree, writer, around)
                .map_err(not_taken)?,
        );
        viewed.catch_up(writer, view)?;
    }
    let taken = items::rule_takes(
        &viewed.inbox,
        (standing, &viewed.tree),
        (now, looked),
        &words,
    )
    .map_err(unwritten)?;
    // Looked at last, right before the answers of the rules go to the log (`steered.rs`).
    if withdrawn.holds() {
        return Ok(appended);
    }
    if let Some(sends) = sends {
        (taken.iter()).for_each(|event| sends.recorded(event.id));
    }
    if !taken.is_empty() {
        appended.extend(
            ingest
                .take_given(taken.into(), &viewed.tree, writer, around)
                .map_err(not_taken)?,
        );
        viewed.catch_up(writer, view)?;
    }
    Ok(appended)
}

/// Takes away what the person was told of an interrupt of each of the sessions `ended`, of which a hook told the end of a
/// turn or of the session, or whose process is gone, where that end came after the interrupt (`inbox/uninterrupted.rs`)
/// and the setting of the inbox is on. The inbox as the writer sees it decides alone whether the log is read: next to no
/// turn that ends was interrupted, and each of them comes here.
fn turned<S: Store>(
    (switched, ended): (Option<&Switched>, &[SessionId]),
    viewed: &mut Viewed,
    writer: &mut S,
    view: Viewing<S>,
    (ingest, node): (Ingest, NodeId),
    around: &Around<'_>,
) -> Result<Vec<Appended>, StoreError> {
    let mut appended = Vec::new();
    let Some(Switched { sanitizer, .. }) = switched else {
        return Ok(appended);
    };
    for session in ended {
        let of = viewed.tree.run_and_agent(*session);
        let waits = of.filter(|(run, _)| unstopped::may_wait(&viewed.inbox, Some(*run)));
        let Some((_, agent)) = waits else {
            continue;
        };
        let mut ends = Ok(unstopped::Ends::default());
        view(writer, &mut |reader| {
            ends = unstopped::Ends::of(reader, *session, agent);
        });
        let ends = ends.map_err(StoreError::new)?;
        let words = items::Around {
            node,
            clock: around.clock,
            entropy: around.entropy,
            sanitizer: sanitizer.as_ref(),
        };
        let gone = uninterrupted::turned(*session, (&ends, &viewed.inbox), &words);
        let gone = gone.map_err(StoreError::new)?;
        if !gone.is_empty() {
            appended.extend(
                ingest
                    .take_given(gone.into(), &viewed.tree, writer, around)
                    .map_err(not_taken)?,
            );
            viewed.catch_up(writer, view)?;
        }
    }
    Ok(appended)
}

/// Records each of `yeses` to an entry of `sanitizer.toml`, and each of `spent` as spent, which the store keeps once
/// where the log has it already, and asks the person about the entries that nobody asked about, where the setting of the
/// inbox is on (`inbox/allowed.rs`). It goes by the inbox as the writer sees it, so that no entry is asked about
/// twice.
fn asks_about_the_allowed<S: Store>(
    (guard, switched, (yeses, spent)): (
        &HomeSanitizer,
        Option<&Switched>,
        (&[allowed::Allowance], &[Yes]),
    ),
    viewed: &mut Viewed,
    writer: &mut S,
    view: Viewing<S>,
    (ingest, node): (Ingest, NodeId),
    around: &Around<'_>,
) -> Result<(), StoreError> {
    viewed.catch_up(writer, view)?;
    let waits = guard.asks().unwrap_or_default();
    let look = allowed::Look::of(waits, &viewed.inbox, around.clock.now(), |asking| {
        allowed::is_shown(asking, guard)
    });
    let words = items::Around {
        node,
        clock: around.clock,
        entropy: around.entropy,
        sanitizer: guard,
    };
    let unwritten = |error: Unwritten| StoreError::new(error);
    let mut events = Vec::new();
    let given = (yeses.iter()).map(|(asking, given)| allowed::records(asking, given, &words));
    // The end of a yes comes behind the yes.
    let ends = spent.iter().map(|yes| allowed::ends(*yes, &words));
    for recorded in given.chain(ends) {
        events.push(recorded.map_err(unwritten)?);
    }
    for entry in look.unasked.into_iter().filter(|_| switched.is_some()) {
        let entry = allowed::told(entry, &viewed.inbox, writer);
        events.push(allowed::asks(&entry, guard, writer, &words).map_err(unwritten)?);
    }
    if !events.is_empty() {
        ingest
            .take_given(events.into(), &viewed.tree, writer, around)
            .map_err(not_taken)?;
        viewed.catch_up(writer, view)?;
    }
    Ok(())
}

/// The sessions that an input names, each with its folder as the log holds it, behind the door that knows the
/// folder as it came.
type SeenBy<'a> = (&'a JobDoor, &'a [SeenSession]);

/// The folder of the node `node` in which `session` worked at an input, as the sessions `seen` that
/// the input names say it. The disk is asked about it later, so it is the one that came and not the one that
/// the log holds, and one that a file names is asked for beside that file alone ([`JobDoor::asked`]).
fn folder_asked_in(seen: SeenBy<'_>, session: SessionId, node: NodeId) -> Option<PathBuf> {
    folder_named(seen, session, node).map(|(_, folder)| folder)
}

/// The same with the workspace by which the log knows that folder.
fn folder_named((through, seen): SeenBy<'_>, session: SessionId, node: NodeId) -> Option<CalledIn> {
    let seen = seen.iter().find(|seen| seen.session == session)?;
    let (folder, workspace) = seen.folder.as_ref()?;
    if *workspace != folder.workspace(node) {
        return None;
    }
    let came = through.leads_to(folder)?;
    Some((*workspace, PathBuf::from(came.as_str())))
}

/// The folder of the launch of the session in which `raised` raises `item`, where that is certainly the one
/// in which the session asks. A line of the stream names its session and no folder. The hook of the call that it
/// asks about came before it, and named the folder in which the session worked as it made the call.
///
/// That one is given where it is the folder in which a session that Hive launched started, and where the agent
/// that made the call is the one that asks, the session's own or a worker in it. In every other case the person is
/// asked: where the session changed its folder since, where a worker works in a worktree of its own, which the
/// hook of its call names, where that hook did not come, and where the log does not hold the launch or the start.
///
/// Who made the call is the word of its hook, also in `raised`, wherever Hive held the call: a worker that the
/// line alone names is read only for a call that Hive did not hold (`observe_unheld` of `hive-claude`).
fn folder_of_the_launch(viewed: &Viewed, raised: &Event, item: NeedsYouId) -> Option<PathBuf> {
    let (session, agent) = raised.session.zip(raised.agent)?;
    if !viewed.tree.launched(session) {
        return None;
    }
    let (called_in, folder) = viewed.called.by(agent, item)?;
    let (_, start) = viewed.tree.placements(session).into_iter().next()?;
    // The tree shows the workspaces of one folder as one.
    let place = viewed.tree.place(called_in);
    let shown = place.map_or(called_in, |place| place.workspace);
    (start.workspace() == shown).then(|| folder.to_owned())
}

/// Why the ingest refused a batch in a way that the same input always gives: the events of a hook
/// or of a body of telemetry that comes again, from its shim or from the spool, are refused again.
/// A request so refused is `400 bad_body`, and a drain of the spool moves its file aside
/// (`spool.rs`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Refused {
    /// An event that the ingest composed breaks a rule of its kind.
    Event,
    /// Other runs of the project hold every name that the ingest gives the run that it opens.
    NoName,
}

impl Refused {
    /// The refusal that the store error of a job holds as its cause, where it holds one.
    fn of(error: &StoreError) -> Option<Self> {
        std::error::Error::source(error)?
            .downcast_ref::<Self>()
            .copied()
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Event => {
                "an event that the ingest composed of the input breaks a rule of its kind"
            }
            Self::NoName => {
                "other runs of the project hold every name that the run of the input could take"
            }
        })
    }
}

impl std::error::Error for Refused {}

/// The projections made again by a price table, to rebuild from the log on the reader apart of the
/// hub with no lock held: by a new table ([`Hub::defined`]), or where they do not follow the log
/// or price by another table than the registry gave last ([`Hub::refold`]).
pub struct Rebuild {
    followers: Followers,
    reader: Arc<dyn Reader + Send + Sync>,
}

impl Rebuild {
    /// Rebuilds the projections from the log. A failure leaves them reset, with its error, which
    /// [`Hub::rebuilt`] says (the module doc, A fold that fails).
    pub fn run(mut self) -> Rebuilt {
        let failed = self.followers.rebuild(self.reader.as_ref()).err();
        Rebuilt {
            followers: self.followers,
            failed,
        }
    }
}

/// The projections that a [`Rebuild`] rebuilt, for [`Hub::rebuilt`], or left reset by a rebuild
/// that failed, with its error.
pub struct Rebuilt {
    followers: Followers,
    failed: Option<StoreError>,
}

/// A reader of its own for one live stream on its way from the writer of the store
/// ([`Hub::open_reader`]).
#[derive(Debug)]
pub struct Opening<R>(oneshot::Receiver<Result<R, StoreError>>);

impl<R> Opening<R> {
    /// Waits for the reader on the runtime of the socket, outside the lock of the hub: the reader,
    /// or why it did not open, and [`NotWritten::Lost`] where the job of the keeper panicked.
    pub async fn opened(self) -> Result<R, NotWritten> {
        match self.0.await {
            Ok(Ok(reader)) => Ok(reader),
            Ok(Err(error)) => Err(NotWritten::Store(error)),
            Err(_) => Err(NotWritten::Lost),
        }
    }

    /// Waits for the reader on the thread that calls it, outside the runtime and outside the lock
    /// of the hub: a part of the daemon opens its reader so at its start (`parts.rs`).
    pub fn waited(self) -> Result<R, NotWritten> {
        match self.0.blocking_recv() {
            Ok(Ok(reader)) => Ok(reader),
            Ok(Err(error)) => Err(NotWritten::Store(error)),
            Err(_) => Err(NotWritten::Lost),
        }
    }
}

/// The log of the hub as a part of the daemon reads it (`parts.rs`): a reader of its own, opened as
/// that of a live stream is, the watch of the growth of the log, and what the hub knows of its
/// installation when the part asks.
impl<S> parts::Log for Mutex<Hub<S>>
where
    S: OwnReader,
    S::Reader: Reader + Send + Sync,
    Hub<S>: Send,
{
    fn reader(&self) -> io::Result<Box<dyn Reader>> {
        let opening = self
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .open_reader()
            .map_err(|error| io::Error::other(error.to_string()))?;
        let reader = opening
            .waited()
            .map_err(|error| io::Error::other(error.to_string()))?;
        Ok(Box::new(reader))
    }

    fn watch(&self) -> Watch {
        self.lock().unwrap_or_else(PoisonError::into_inner).watch()
    }

    fn known(&self) -> parts::Known {
        let hub = self.lock().unwrap_or_else(PoisonError::into_inner);
        parts::Known {
            zone: hub.installation.zone.clone(),
            prices: hub.priced.clone(),
            world: World::clone(&hub.world),
        }
    }
}

/// Why a job of the hub on the writer of the store gave nothing: a write that was not kept, or a
/// reader of a stream that did not open.
#[derive(Debug)]
pub enum NotWritten {
    /// The store refused it, or did not keep what it wrote.
    Store(StoreError),
    /// The keeper took no job: its queue is full, or it stopped.
    Busy(Busy),
    /// The job of the keeper panicked, and its answer went with it, or the store went to a keeper
    /// that did not start.
    Lost,
}

impl NotWritten {
    /// Whether it is taken once a folder answers, or a session waits no more for one (`hub/waiting.rs`).
    pub fn is_taken_later(&self) -> bool {
        use std::error::Error;
        let is_later =
            |why: &(dyn Error + 'static)| why.is::<waiting::Later>() || why.is::<NotRead>();
        matches!(self, Self::Store(error) if error.source().is_some_and(is_later))
    }
}

impl std::fmt::Display for NotWritten {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Store(error) => write!(f, "the store did not keep it: {error}"),
            Self::Busy(busy) => write!(f, "{busy}"),
            Self::Lost => f.write_str("the job of the writer was lost"),
        }
    }
}

/// The one credential that the paths of the daemon's own take: the token of `api.json`, and never
/// the credential of a page (the module doc of `paths.rs`).
#[derive(Clone)]
enum OwnPaths {
    /// The token that the daemon gave its hub ([`Given::token`]), or none, and a hub given none
    /// refuses every such path `403 token_needed`.
    Given(Option<Token>),
    /// The token of the door, as the door judges it for a route that takes the token of `api.json`
    /// alone: the hub of the walking skeleton ([`Hub::new`]), whose door holds the one token that
    /// it was made with, and which is given no other.
    OfTheDoor,
}

/// What the hub answers a request with.
#[derive(Debug)]
pub enum Served {
    /// An answer whole.
    Whole(Answer),
    /// A file of the web UI, sent from the binary with the headers of a page
    /// (`ui::PAGE_HEADERS`).
    Asset(&'static ui::Asset),
    /// The live stream, which the daemon drives on its connection (`live.rs`).
    Stream(Stream),
    /// The list of the events, whose page the daemon reads on the reader apart of the hub with no
    /// lock held, the views lent under the lock for each judgement alone ([`Hub::reader_apart`]).
    List(Listing),
    /// Work of a served resource, which the daemon runs in the room with no lock held (`live.rs`,
    /// Beside the lock).
    Aside(Aside, Room),
    /// A read that needs bodies, which the socket takes in steps ([`Hub::read_on`]), and whose answer
    /// is then made in the room as the work of a served resource is (`served.rs`, A read of bodies).
    Reading(Box<dyn Reading>, Room),
    /// A command with work before it, which the socket runs with no lock held, and then hands its job to
    /// [`Hub::command_of`] (`served.rs`, Work before a command).
    Working(Box<Works>),
    /// The same command as one whose work runs: the socket asks the hub again once this watch ended, for
    /// which the request waits in this room ([`Room::behind`]).
    Behind(tokio::sync::watch::Receiver<()>, Room),
    /// The answer to `POST /daemon/stop`, after which the daemon stops.
    Stop(Answer),
    /// The answer to a hook or to a body of telemetry, once its job on the writer of the store is
    /// kept: the socket waits for it outside the lock of the hub, and hands it back to
    /// [`Hub::answer_kept`].
    Waits(Waiting),
    /// A body of telemetry that its receiver takes, which the socket takes in parts, each handed
    /// by [`Hub::telemetry_part`] and answered by [`Hub::answer_kept`] (the module doc of
    /// `telemetry.rs`, In parts).
    Telemetry(Box<Telemetering>),
}

/// A command with work before it, once its id was judged ([`Served::Working`]).
pub struct Works {
    /// The command, to be handed to [`Hub::command_of`].
    pub(super) named: Commanding,
    /// Its work.
    pub(super) work: Work,
    /// Where the work asks whether the command passes still.
    pub(super) judged: served::Judged,
    /// The answer to its id sent again with another path or body.
    pub(super) conflict: Answer,
    /// Where the work runs.
    pub(super) room: Room,
    /// Its place among the commands under way, held until it is answered.
    pub(super) under: Under,
}

impl core::fmt::Debug for Works {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Works").finish_non_exhaustive()
    }
}

/// What a command is judged by before its job: its id, the digest of what it sent, its route, and whether it
/// is taken by the setting steer alone.
#[derive(Clone, Copy)]
pub(super) struct Commanding {
    id: AnyUuid,
    sent: Sent,
    route: &'static str,
    by_steer: bool,
}

impl Commanding {
    /// The same for a command whose work acted already, as it passed right before (`served.rs`, Work before a
    /// command): what is done is recorded, whatever became of steer since.
    pub(super) fn that_acted(self) -> Self {
        Self {
            by_steer: false,
            ..self
        }
    }
}

/// A body of telemetry that its receiver takes, to be taken in parts ([`Served::Telemetry`]).
pub struct Telemetering {
    /// The receiver of its harness.
    receiver: Arc<dyn Receiver>,
    /// The body.
    body: Vec<u8>,
    /// Its content type.
    content_type: String,
    /// The name of its harness.
    harness: String,
}

impl Telemetering {
    /// The parts of the body, each of at most [`PART_RECORDS`] records, as its receiver makes
    /// them: on a thread that may block, as a body of the bound is read whole to split it.
    pub fn parts(&self) -> Vec<Vec<u8>> {
        self.receiver.parts(&self.body, PART_RECORDS)
    }
}

impl std::fmt::Debug for Telemetering {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Telemetering")
            .field("harness", &self.harness)
            .field("content_type", &self.content_type)
            .field("bytes", &self.body.len())
            .finish_non_exhaustive()
    }
}

/// What the hub is made of.
pub struct Parts<S: Store> {
    /// The store.
    pub store: S,
    /// The ingest of the home.
    pub ingest: Ingest,
    /// The adapters, one for each harness that the daemon reads.
    pub adapters: Vec<Arc<dyn Adapter>>,
    /// The door of the API.
    pub door: Door,
    /// What the daemon says of its installation: its node, its person and its zone. The rest of
    /// what `GET /v1/installation` gives is the server's own.
    pub installation: InstallationFacts,
    /// The clock.
    pub clock: Arc<dyn Clock>,
    /// The source of randomness.
    pub entropy: Arc<dyn Entropy>,
    /// The writer of diagnostics, to which the hub hands what it says.
    pub diagnostics: Diagnostics,
}

impl<S: Store> Hub<S>
where
    S::Reader: Reader + Send + Sync,
{
    /// A hub over a store, with its projections rebuilt from what the store holds, given nothing
    /// beside its parts: the hub of the walking skeleton. Its own paths take the token of its door,
    /// as the door judges it for a route that takes the token of `api.json` alone.
    pub fn new(parts: Parts<S>) -> Self {
        Self::made(parts, Given::default(), OwnPaths::OfTheDoor, None)
    }

    /// A hub over a store, with what the daemon gives it beside its parts. Its own paths take
    /// [`Given::token`] alone, and where it is given none they take nothing.
    pub fn with(parts: Parts<S>, given: Given) -> Self {
        let own = OwnPaths::Given(given.token.clone());
        Self::made(parts, given, own, None)
    }

    /// [`Hub::with`], over a store that keeps the answer rows, through `rows`, the rows of its
    /// writer, and `read`, a reader of them ([`Hub::folding`]).
    fn folding_by(
        parts: Parts<S>,
        given: Given,
        rows: RowsOf<S>,
        read: Box<dyn FoldedRead + Send + Sync>,
    ) -> Self {
        let own = OwnPaths::Given(given.token.clone());
        Self::made(parts, given, own, Some((rows, read)))
    }

    fn made(
        parts: Parts<S>,
        given: Given,
        own: OwnPaths,
        folds: Option<(RowsOf<S>, Box<dyn FoldedRead + Send + Sync>)>,
    ) -> Self {
        let reader = parts.store.reader();
        let apart = Arc::new(parts.store.reader());
        let ahead = Arc::new(Ahead::over(
            Box::new(parts.store.reader()),
            parts.diagnostics.clone(),
        ));
        let back = Arc::new(parts.store.reader());
        let world = homed(given.world, parts.installation.node);
        let says = Says::new(
            &parts.diagnostics,
            parts.installation.node,
            &parts.clock,
            &parts.entropy,
        );
        let priced = given.prices.unwrap_or_else(no_prices);
        let accepted = AcceptedLosses::default();
        let followers = followed(&parts.installation.zone, Some(priced.clone()), &accepted);
        let taken = Arc::new(Mutex::new(Taken::in_memory(parts.clock.now())));
        let watch = Watched::default().saying(&parts.diagnostics);
        let started = parts.clock.now();
        let growth = Growth::new(None);
        let room = Room::new(growth.ending(), parts.diagnostics.clone());
        let once = given.home.as_deref().map(|home| {
            let (once, said) = Once::open(home, started, || once::last_act(&reader));
            for line in said.into_iter().chain(once.fills()) {
                parts.diagnostics.say(line);
            }
            Arc::new(once)
        });
        let sanitizer: Arc<dyn Sanitizer> = match (given.sanitizer, &given.guard) {
            (Some(sanitizer), _) => sanitizer,
            (None, Some(guard)) => Arc::new(guard.clone()),
            (None, None) => Arc::new(NoSanitizer),
        };
        let confirming = Confirming::new(given.standing, Arc::clone(&sanitizer));
        let mut hub = Self {
            writes: Writes::Own(parts.store),
            flight: Arc::default(),
            reader,
            apart,
            ahead,
            followers: Arc::new(Mutex::new(followers)),
            turn: Arc::default(),
            alone: false,
            unfolded: None,
            priced,
            viewed: Arc::default(),
            shadow_due: false,
            shadow_notice: Arc::default(),
            projects: vec![unfiled(parts.ingest.home().unfiled)],
            ingest: parts.ingest,
            adapters: parts.adapters,
            door: parts.door,
            installation: parts.installation,
            clock: parts.clock,
            entropy: parts.entropy,
            diagnostics: parts.diagnostics,
            said: BTreeSet::new(),
            said_of_telemetry: BTreeSet::new(),
            said_once: BTreeSet::new(),
            own,
            world: Arc::new(world),
            declarations: given
                .declarations
                .unwrap_or_else(|| Arc::new(NoDeclarations)),
            checkouts: None,
            resolve: Arc::new(FoldersOnDisk),
            folders: None,
            gone: BTreeMap::new(),
            placing: None,
            dev: given.dev,
            stand_in: given.stand_in,
            routing: Arc::new(Routing {
                using: given.using,
                of_accounts: given.of_accounts,
                ..Routing::new(given.policies.unwrap_or_else(|| Arc::new(NoPolicies)))
            }),
            home: given.home,
            receivers: parts::receivers(),
            gives_back: Arc::new(give_back),
            assets: ui::ASSETS,
            places: Places::new(),
            works: room.one_at_a_time(),
            underway: Underway::default(),
            room,
            growth,
            watch: Arc::new(Mutex::new(watch)),
            quiet: Quiet::default(),
            unseen: Unseen::default(),
            launched: let_go::DueLaunched::default(),
            pass: None,
            records: BTreeMap::new(),
            records_skipped: BTreeSet::new(),
            records_taken: BTreeSet::new(),
            taken,
            twins: Arc::default(),
            ruled: Arc::default(),
            unasked: Unasked::default(),
            late: Arc::default(),
            ends: Arc::new(Mutex::new(Ends::in_memory())),
            hook_keys: given.hook_keys.unwrap_or_else(|| Arc::new(Keys::none())),
            opened: Used::default(),
            serves: parts::serves(),
            steered: None,
            looks: None,
            confirms: Arc::default(),
            #[cfg(test)]
            confirms_until: None,
            start_took: None,
            withdrawn: Withdrawn::default(),
            handed: Vec::new(),
            commands: Arc::default(),
            once,
            scheduling: None,
            rows: None,
            sanitizer,
            guard: given.guard,
            waits_said: None,
            yeses: Vec::new(),
            says,
            rules: given.rules,
            guards: given.guards,
            launches: LaunchesNow::of(given.launches),
            sends: None,
            asks_within: ASK_MOST,
            #[cfg(test)]
            pauses: None,
            standing: items::Standing::new(
                Arc::clone(confirming.in_force()),
                accepted.clone(),
                started,
            ),
            losses: Losses::new(DamagedRows::default(), accepted.clone()),
            accepted,
            confirming: confirmed::Comparisons::new(confirming),
            waits: None,
            stops: None,
            fold: None,
            starting: given.starting,
            log: given.log,
        };
        if let Some((rows, read)) = folds {
            let seed = Seed {
                projections: hub.projections_apart(),
                again: Arc::default(),
            };
            let fold = Fold::new(
                &hub.projections(),
                &hub.installation.zone,
                (rows, read),
                seed,
                back,
            );
            hub.rows = Some(Folds {
                folds: Arc::clone(&fold.joined) as _,
                mark: fold.mark,
                named: Named::default(),
            });
            hub.fold = Some(fold);
        }
        hub.catch_up_under_the_lock();
        // Nobody saw an item while the log was read, so the rules stand from here on.
        let (rules, accepted) = (hub.standing.rules(), hub.accepted.clone());
        hub.standing = items::Standing::new(rules, accepted, hub.clock.now());
        // The writer sees what the projections read, before the first job (the module doc).
        let seed = hub.fold.as_ref().map(|fold| fold.seed.clone());
        let seeded = Viewed::of(&hub.projections(), seed);
        *hub.viewed.lock().unwrap_or_else(PoisonError::into_inner) = seeded;
        hub.settle_rules_at_the_start();
        hub.tell_the_guard();
        hub
    }

    /// Tells the sanitizer which yeses the log holds and which are spent, and what the person said to the words of the
    /// entries, by which alone a yes holds. So a text which they allowed passes from the first hook on and not from the
    /// first tick.
    fn tell_the_guard(&mut self) {
        if let Some(guard) = &self.guard {
            let followers = self.projections();
            let log = one_of::<allowed::Allowances>(&followers);
            guard.log_names(log.given(), log.spent());
        }
        self.take_the_yeses();
    }

    /// Takes `taken`, the record of the hooks that the daemon of the home took (`taken.rs`), in
    /// place of the record in memory with which the hub was made: the daemon gives it before it
    /// serves.
    pub fn record_takes(&mut self, taken: Taken) {
        *lock(&self.taken) = taken;
    }

    /// Takes up the watch of the harnesses that the daemons of `home` kept (`watch/kept.rs`), in
    /// place of the empty one with which the hub was made, and keeps it there from now on: the
    /// daemon asks for it before it serves.
    pub fn keep_watch(&mut self, home: &Path) {
        let watched = Watched::of_home(home, self.clock.as_ref(), &self.diagnostics);
        *lock(&self.watch) = watched;
    }

    /// The record of the hooks that the hub took, which the stop closes once the writer of the
    /// store has ended (`Taken::close`, `listen.rs`).
    pub fn takes(&self) -> Arc<Mutex<Taken>> {
        Arc::clone(&self.taken)
    }

    /// Whether the store knows `at`, the position of a take that the record of the hooks taken
    /// names (`Taken::open`): a read after it is not refused, or is refused for a compaction made
    /// after the position was given ([`Stale::Pruned`]), whose change the store holds all the
    /// same. A position of another store, one after the newest change, and one at which the store
    /// holds another change, as after it was put back from a copy, are not known, and nor is any
    /// position where the read fails, which is the safe side of a second take.
    pub fn knows(&self, at: &Position) -> bool {
        matches!(
            self.reader.read(&Scope::All, Some(at), NonZeroUsize::MIN),
            Ok(_) | Err(ReadError::Stale(Stale::Pruned))
        )
    }

    /// Takes `ends`, the record of the inputs of the ends of turns of the home (`ends.rs`), in
    /// place of the record in memory with which the hub was made: the daemon gives it before it
    /// serves.
    pub fn record_ends(&mut self, ends: Ends) {
        *lock(&self.ends) = ends;
    }

    /// Forgets the takes that no input can come again for, on a tick of the daemon, and says where
    /// a record of the home was not written or a file of it not removed (`Taken::forget`): on the
    /// tick of the ends of the socket (`listen.rs`). The clock of the hub names a generation of the
    /// takes that begins, and does not measure their hold. It gives the forget of the inputs of the
    /// ends of turns of the sessions that ended, which the tick runs off the lock of the hub
    /// ([`ForgetEnds`]).
    pub fn forget_takes(&mut self) -> ForgetEnds {
        let now = self.clock.now();
        // An input that waits may be handed once more, as after a stop in the middle of handing them.
        let waiting = self.waits().map_or_else(
            || Some(HashSet::new()),
            |waits| {
                let waits = lock(&waits);
                // One whose file does not read now may be any of them.
                waits.are_known().then(|| waits.stamps().collect())
            },
        );
        let said = lock(&self.taken).forget(now, waiting);
        for line in said {
            self.diagnostics.say(line);
        }
        ForgetEnds {
            ends: Arc::clone(&self.ends),
            projections: self.projections_apart(),
            now,
            diagnostics: self.diagnostics.clone(),
        }
    }

    /// The write of the count of the asks that no rule answered, which the tick and the stop of the
    /// daemon run off the lock of the hub ([`WriteLate`]), or `None` for a hub with no home.
    pub fn write_late(&self) -> Option<WriteLate> {
        Some(WriteLate {
            late: Arc::clone(&self.late),
            home: self.home.clone()?,
            clock: Arc::clone(&self.clock),
            diagnostics: self.diagnostics.clone(),
        })
    }

    /// The count of the asks that no rule answered, which is written into `home` from now on.
    #[cfg(test)]
    pub fn count_in(&mut self, home: &Path) -> Arc<Late> {
        self.home = Some(home.to_owned());
        Arc::clone(&self.late)
    }

    /// The door of the API, through which the socket passes the head of a request before it reads
    /// the body (the module doc of `listen.rs`, The serving).
    pub fn door(&self) -> &Door {
        &self.door
    }

    /// What a job of the writer needs for the inbox where the installation's setting steer is on
    /// ([`Door::steer`]), which switches on what the daemon does for the needs-you items of phase 2
    /// (`inbox.rs`), and `None` where it is off, as it is until the person turns it on (`steered.rs`).
    fn inbox(&self) -> Option<Switched> {
        self.door.steer.then(|| Switched {
            sanitizer: Arc::clone(&self.sanitizer),
            standing: self.standing.clone(),
            clock: Arc::clone(&self.clock),
            withdrawn: self.withdrawn.clone(),
            sends: self.sends.clone(),
            ordered: ordered::ByOrder {
                followers: self.projections_apart(),
                world: Arc::clone(&self.world),
                routing: Arc::clone(&self.routing),
            },
        })
    }

    /// Asks `processes` what runs, in place of the system, for the watch of the harnesses.
    #[cfg(test)]
    pub(crate) fn watch_with(&mut self, processes: Arc<dyn super::watch::Processes>) {
        *lock(&self.watch) = Watched::new(processes).saying(&self.diagnostics);
    }

    /// Switches the setting steer on, for a daemon of a test that serves.
    #[cfg(test)]
    pub(crate) fn steers(&mut self) {
        self.door.steer = true;
        // The jobs that were handed before a turn off stay without it.
        self.withdrawn = Withdrawn::default();
    }

    /// The watch of the harnesses, under its lock.
    #[cfg(test)]
    pub(crate) fn watched(&self) -> impl core::ops::DerefMut<Target = Watched> + '_ {
        lock(&self.watch)
    }

    /// How many inputs of ends of turns the hub keeps (`ends.rs`).
    #[cfg(test)]
    pub(crate) fn ends_kept(&self) -> usize {
        lock(&self.ends).len()
    }

    /// The record of the inputs of ends of turns that the hub keeps, which the job of a hook holds
    /// across its writes (`ends.rs`).
    #[cfg(test)]
    pub(crate) fn ends_record(&self) -> Arc<Mutex<Ends>> {
        Arc::clone(&self.ends)
    }

    /// Hands the store of the hub to the thread of a keeper that `start` starts with it, and gives
    /// what `start` gives beside the keeper, as the handle that stops that thread: from then on
    /// each write of the hub is a job of that thread, whose answer the hub waits for (the module
    /// doc). The hub keeps its reader and its projections. A hub that handed its store over already
    /// hands nothing, and a `start` that fails leaves the hub writing nothing.
    pub fn hand_over<K, R>(&mut self, start: impl FnOnce(S) -> io::Result<(K, R)>) -> io::Result<R>
    where
        K: Keeper<Writer = S>,
    {
        match std::mem::replace(&mut self.writes, Writes::Gone) {
            Writes::Own(store) => {
                self.log = None;
                let (keeper, handle) = start(store)?;
                self.writes = Writes::Kept(Arc::new(keeper));
                self.turn.jobs_run_apart();
                Ok(handle)
            }
            other => {
                self.writes = other;
                Err(io::Error::other(
                    "the hub handed its store to a keeper already",
                ))
            }
        }
    }

    /// The store of the hub as the start may change it, before the keeper takes it.
    pub fn own_store(&mut self) -> Option<&mut S> {
        match &mut self.writes {
            Writes::Own(store) => Some(store),
            Writes::Kept(_) | Writes::Gone => None,
        }
    }

    /// The store of the hub, where it still writes it itself: the daemon closes it so where its
    /// start ends before the keeper takes it.
    pub fn into_store(self) -> Option<S> {
        match self.writes {
            Writes::Own(store) => Some(store),
            Writes::Kept(_) | Writes::Gone => None,
        }
    }

    /// The tree, as the projections of the hub hold it now.
    #[cfg(test)]
    pub(crate) fn tree(&self) -> TreeNow<'_> {
        TreeNow(self.projections())
    }

    /// The sources and the door of a job: those of `stamp`, or the daemon's own.
    fn taking(&self, stamp: Option<Stamp>) -> Taking {
        let through = self.through().seeing(self.picture());
        Taking::of(stamp, (&self.clock, &self.entropy), through)
    }

    /// What was read of the disk last, where the jobs go by it (`hub/waiting.rs`).
    pub(super) fn picture(&self) -> Option<&Picture> {
        self.folders.as_ref().map(|folders| &folders.picture)
    }

    /// Has the jobs of the writer go by what `picture` says of the disk, and the sessions whose folder it does not know wait
    /// in `waits` (`waits.rs`).
    pub fn go_by(&mut self, picture: &Picture, waits: Waits) {
        let said = self.diagnostics.clone();
        self.folders = Some(Folders::new(picture.clone(), waits, said));
        self.standing.go_by(picture);
    }

    /// What says whether lines of a file that were left before ([`NotWritten::is_taken_later`]) would be left again.
    pub fn leaving(&self) -> Option<waiting::Leaving> {
        Some(waiting::Leaving {
            folders: self.folders.clone()?,
            viewed: Arc::clone(&self.viewed),
            checkouts: self.checkouts.clone(),
            shadow: Arc::clone(&self.routing.shadow),
            node: self.installation.node,
        })
    }

    /// The sessions that wait for their folder, with what is known of the disk.
    pub fn picture_and_waits(&self) -> Option<(Picture, Arc<Mutex<Waits>>)> {
        let picture = self.picture()?.clone();
        Some((picture, self.waits()?))
    }

    /// The sessions that wait for their folder.
    pub fn waits(&self) -> Option<Arc<Mutex<Waits>>> {
        let folders = self.folders.as_ref();
        folders.map(|folders| Arc::clone(&folders.waits))
    }

    /// What reads an input before the hub is asked. Whoever hands the hub a text has it make its matcher
    /// first, off the lock of the hub.
    pub fn doors(&self) -> Doors {
        let launches = self.launches.clone();
        Doors::new(self.guard.clone(), self.says.clone(), launches)
            .seeing(self.picture_and_waits())
            .looking_for(self.checkouts.clone())
    }

    /// The sanitizer of the home.
    pub(crate) fn guard(&self) -> Option<HomeSanitizer> {
        self.guard.clone()
    }

    /// The door of a job (`through.rs`).
    fn through(&self) -> JobDoor {
        JobDoor::of(self.guard.as_ref())
            .saying(&self.says)
            .resolving(&self.resolve)
    }

    /// The position of the log up to which the projections of the hub reflect it.
    #[cfg(test)]
    pub(crate) fn reached(&self) -> Option<Position> {
        self.projections().at().copied()
    }

    /// Appends `texts` to the log as the ingest appends a batch, on the writer of the store, and
    /// brings the projections up to the log: a test grows the log of a daemon by hand so.
    #[cfg(test)]
    pub(crate) fn grow(&mut self, texts: Vec<String>) -> Result<(), NotWritten> {
        self.on_the_writer(move |writer| writer.append(texts).map(|_| ()))?;
        self.catch_up_under_the_lock();
        Ok(())
    }

    /// Reads the answer rows of the groups that folded out of the projections under `mark`
    /// through `reader`, a reader of the store of the hub and never its writer, beside the
    /// projections: each route joins them to what the projections hold
    /// (`hive_api::server::rows`). What the folded groups name of the world is seeded from the
    /// session rows of the mark, a page at a time, and kept.
    pub fn read_rows(&mut self, reader: SqliteReader, mark: Mark) -> Result<(), StoreError> {
        let named = Named::seed(&reader, &mark)?;
        self.rows = Some(Folds {
            folds: Arc::new(reader),
            mark,
            named,
        });
        Ok(())
    }

    /// Adds what the rows of a group that folded name of the world, once the store took them, as
    /// the job that folds a group does, so that the lists of the accounts and of the nodes read
    /// them without a row. Nothing is kept where the hub reads no rows.
    pub fn rows_folded(&mut self, rows: &[Row]) -> Result<(), StoreError> {
        match &mut self.rows {
            Some(folds) => folds.named.add(rows),
            None => Ok(()),
        }
    }

    /// The projections, under their lock, for a call on the hub that has the turn at them
    /// (`turn.rs`).
    fn projections(&self) -> Locked<'_, Followers> {
        self.has_the_turn();
        lock(&self.followers)
    }

    /// Holds in the debug build that the call on the hub that runs, which takes the projections, did
    /// not say that it needs none (`turn.rs`).
    fn has_the_turn(&self) {
        debug_assert!(
            !self.alone,
            "a call on the hub that said that it needs no projections takes them (turn.rs)"
        );
    }

    /// The projections for whoever holds no lock of the hub, such as a job of the writer
    /// (`turn.rs`).
    fn projections_apart(&self) -> Apart {
        Apart::of(&self.followers, &self.turn)
    }

    /// Runs `job` with the writer of the store and gives what it gave, once what it wrote is kept:
    /// at once on the store of the hub, or as a job of the keeper that owns the store, whose answer
    /// it waits for, under the lock of the hub: a test grows the log so.
    #[cfg(test)]
    fn on_the_writer<T: Send + 'static>(
        &mut self,
        job: impl FnOnce(&mut S) -> Result<T, StoreError> + Send + 'static,
    ) -> Result<T, NotWritten> {
        let keeper = match &mut self.writes {
            Writes::Own(store) => return job(store).map_err(NotWritten::Store),
            Writes::Kept(keeper) => Arc::clone(keeper),
            Writes::Gone => return Err(NotWritten::Lost),
        };
        let gave = Arc::new(Mutex::new(None));
        let given = Arc::clone(&gave);
        let (answer, answered) = std::sync::mpsc::sync_channel(1);
        keeper
            .hand(
                Box::new(move |writer: &mut S, _| {
                    let value = job(writer)?;
                    *given.lock().unwrap_or_else(PoisonError::into_inner) = Some(value);
                    Ok(())
                }),
                Box::new(move |kept| {
                    let _ = answer.send(kept);
                }),
                Durability::Synced,
            )
            .map_err(NotWritten::Busy)?;
        match answered.recv() {
            Ok(Ok(())) => gave
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take()
                .ok_or(NotWritten::Lost),
            Ok(Err(error)) => Err(NotWritten::Store(error)),
            // The job panicked, and the keeper dropped its answer without a call.
            Err(_) => Err(NotWritten::Lost),
        }
    }

    /// Hands `job` to the writer of the store with the way to read the writer's own view, and gives
    /// the wait for what it gave, which comes once what it wrote is synced to the disk: at once
    /// where the hub writes its store itself, and from the thread of the keeper otherwise. It never
    /// waits: a full queue is [`Busy::Full`] at once (`keep.rs`, Jobs in flight).
    fn hand_off(
        &mut self,
        job: impl FnOnce(&mut S, Viewing<S>) -> Result<Took, StoreError> + Send + 'static,
    ) -> Result<Waiting, NotWritten> {
        self.hand_off_settled(job, |_| {}, Durability::Synced)
    }

    /// [`Hub::hand_off`], with the wait answered once what the job wrote is as durable as
    /// `durability` asks, and `settle` called once with whether what the job wrote is kept, before
    /// the wait is answered: `true` once the job and its group are kept, and `false` where the job
    /// failed, its group did not commit, the job panicked, or the keeper did not take it. The job
    /// counts among the jobs in flight until it is answered, and an input that a part hands gives
    /// way to it (`served.rs`, A part that hands an input).
    fn hand_off_settled(
        &mut self,
        job: impl FnOnce(&mut S, Viewing<S>) -> Result<Took, StoreError> + Send + 'static,
        settle: impl FnOnce(bool) + Send + 'static,
        durability: Durability,
    ) -> Result<Waiting, NotWritten> {
        self.hand_off_counted(job, settle, durability, true)
    }

    /// [`Hub::hand_off_settled`], with the job counted among the jobs in flight where `counted`
    /// says so: every job of the hub but the input that a part hands.
    fn hand_off_counted(
        &mut self,
        job: impl FnOnce(&mut S, Viewing<S>) -> Result<Took, StoreError> + Send + 'static,
        settle: impl FnOnce(bool) + Send + 'static,
        durability: Durability,
        counted: bool,
    ) -> Result<Waiting, NotWritten> {
        self.hand_off_looked(None, job, settle, durability, counted)
    }

    /// [`Hub::hand_off_counted`], with the look that the job takes at its session before it begins, where
    /// the hub hands its jobs to a keeper: a job whose session folded waits in a line while its events are
    /// read, and so does a later one that may not pass it (`fold/line.rs`).
    fn hand_off_looked(
        &mut self,
        look: Option<line::Look<S>>,
        job: impl FnOnce(&mut S, Viewing<S>) -> Result<Took, StoreError> + Send + 'static,
        settle: impl FnOnce(bool) + Send + 'static,
        durability: Durability,
        counted: bool,
    ) -> Result<Waiting, NotWritten> {
        let (answer, answered) = oneshot::channel();
        let flying = (counted && matches!(self.writes, Writes::Kept(_)))
            .then(|| self.flight.flying(self.clock.now()));
        match &mut self.writes {
            Writes::Own(store) => {
                let took = job(store, read_own::<S>);
                settle(took.is_ok());
                let _ = answer.send(took);
            }
            Writes::Kept(keeper) => {
                // What the keeper drops without a call settles the job as not kept.
                let done = Done {
                    settling: Settling(Some(Box::new(settle))),
                    answer,
                    flying,
                };
                line::hand(keeper, look, (Box::new(job), done), durability)
                    .map_err(NotWritten::Busy)?;
            }
            Writes::Gone => return Err(NotWritten::Lost),
        }
        let ahead = matches!(self.writes, Writes::Kept(_)).then(|| Arc::clone(&self.ahead));
        Ok(Waiting {
            answered,
            by_key: None,
            turns_off: false,
            soon: None,
            ahead,
        })
    }

    /// Calls `then` once the store is synced to the disk through every job that was answered
    /// before this call, on a thread of the store, or at once where it is already, or where the hub
    /// writes its store itself (`keep.rs`): `then` must not block. The close of the store syncs
    /// it and calls what waits, and only a sync that failed drops `then` without a call, as do a
    /// call made once the close has begun and a hub whose store went to a keeper that did not
    /// start. The drain of the spool removes the file of a hook that a job took once it is called
    /// (`listen.rs`, The serving).
    pub fn once_synced(&self, then: Box<dyn FnOnce() + Send>) {
        match &self.writes {
            Writes::Own(_) => then(),
            Writes::Kept(keeper) => keeper.once_synced(then),
            Writes::Gone => drop(then),
        }
    }

    /// Serves the files `assets` as the files of the web UI, in place of those of the build.
    #[cfg(test)]
    pub(crate) fn serving(&mut self, assets: &'static [ui::Asset]) {
        self.assets = assets;
    }

    /// Asks `rules` at each hook, and waits `within` for their answer at most.
    #[cfg(test)]
    pub(crate) fn ruled_by(&mut self, rules: Arc<Rules>, within: core::time::Duration) {
        self.rules = Some(rules);
        self.asks_within = within;
    }

    /// Knows the launches of `launches` from now on, in place of those that it knew.
    pub fn launched_by(&mut self, launches: Arc<dyn Launches>) {
        self.launches.becomes(launches);
    }

    /// Reads once more what the start read by an index of the events before the read of the whole log found one of them
    /// damaged: under which launch each session of `launches` stands whose record did not read, and whether there was a
    /// command to lose where the file of the commands is lost (`once.rs`). It gives what the log of the daemon says of
    /// it.
    pub fn reads_again(&mut self, launches: Option<OfThisHome>) -> Option<String> {
        if let Some(launches) = launches {
            self.launched_by(Arc::new(launches.placed_by(self.apart.as_ref())));
        }
        let once = self.once.as_ref()?;
        once.asks_again(self.clock.now(), || once::last_act(self.apart.as_ref()))
    }

    /// Takes telemetry of a harness through `receiver`, in place of the receiver of
    /// `parts::receivers` of the same harness where it names one.
    #[cfg(test)]
    pub(crate) fn receiving(&mut self, receiver: Arc<dyn Receiver>) {
        self.receivers
            .retain(|standing| standing.harness() != receiver.harness());
        self.receivers.push(receiver);
    }

    /// Hands what the hub says to a writer of diagnostics of its own, and gives the queue of that
    /// writer, which a test reads (`Queue::taken`).
    #[cfg(test)]
    pub(crate) fn own_queue(&mut self) -> super::diagnostics::Queue {
        let (diagnostics, queue) = Diagnostics::new();
        self.diagnostics = diagnostics;
        queue
    }

    /// Answers one request whole, as a test without a socket reads it. It waits for the job of a
    /// hook or of telemetry under the lock of the hub, which the socket and the drain of the spool
    /// do not, and reads the page of a list and does the work of a served resource under it, which
    /// the socket does not. The rows of the folded groups it reads between two calls, as the socket
    /// does (`fold/ready.rs`). Of a stream it gives the frames up to its first wait. Nobody else may call
    /// the hub meanwhile, as the job may wait for one who does (`hub/turn.rs`).
    pub fn handle(&mut self, request: &Request<'_>) -> Answer {
        self.handle_of(request, &UNASKED)
    }

    /// Answers one request as [`Hub::handle`] does, sent by `sender`.
    pub fn handle_of(&mut self, request: &Request<'_>, sender: &Sender) -> Answer {
        let since = self.since_now();
        let mut ready = Ready::default();
        let asked = Asked {
            method: request.method,
            path: request.path,
            headers: request.headers,
        };
        let falls = self.reads_falls(&asked).map(|falls| Arc::new(falls.read()));
        let served = loop {
            let origin = Origin::Posted(since, None, falls.as_ref(), None, sender);
            match self.serve_looking(request, origin, ready) {
                Ok(served) => break served,
                Err(wanted) => ready = wanted.read(),
            }
        };
        match served {
            Served::Whole(answer) | Served::Stop(answer) => answer,
            Served::Asset(asset) => Answer {
                status: 200,
                headers: ui::headers_of(asset),
                body: asset.bytes.to_vec(),
            },
            Served::Stream(stream) => self.caught_up(stream),
            Served::List(listing) => listing.answer(self.apart.as_ref(), &|judge| {
                let mut ready = Ready::default();
                while let Err(wanted) = self.with_views_ready(ready, |views| judge(views)) {
                    ready = wanted.read();
                }
            }),
            Served::Aside(aside, _) => match aside.work() {
                served::Beside::Whole(answer) => answer,
                served::Beside::Stream(mut frames) => {
                    let mut body = String::new();
                    while let served::Next::Frame(frame) = frames.next() {
                        body.push_str(&frame);
                    }
                    of_a_stream(body)
                }
            },
            Served::Reading(mut reading, _) => loop {
                let step = self.read_on(reading);
                match step.and_then(|waiting| waiting.kept_now().read()) {
                    Ok((read, true)) => reading = read,
                    Ok((read, false)) => break read.answer(),
                    Err(not) => break not_written(&not),
                }
            },
            Served::Waits(waiting) => {
                let kept = waiting.kept_now();
                self.answer_kept(kept)
            }
            Served::Telemetry(telemetering) => self.telemetry_whole(&telemetering),
            Served::Working(works) => {
                let Works {
                    named,
                    work,
                    judged,
                    conflict,
                    under,
                    ..
                } = *works;
                judged.by(|| Ok(()));
                let handed = self.command_of(named, Command::worked(work(), conflict), None);
                let answer = match handed {
                    Served::Waits(waiting) => self.answer_kept(waiting.kept_now()),
                    Served::Whole(answer) => answer,
                    _ => server::refuse(ErrorCode::Internal),
                };
                drop(under);
                answer
            }
            // This call holds the hub, so the first of the two cannot end before it.
            Served::Behind(..) => server::refuse(ErrorCode::Busy),
        }
    }

    /// The next thing a live stream does, read from the store on `reader` and from the views as the
    /// hub holds them now, with `newest` the newest position of the log (`Stream::next`).
    pub fn next_of(
        &self,
        stream: &mut Stream,
        reader: &dyn Reader,
        newest: Option<&Position>,
    ) -> Result<Next, StoreError> {
        self.with_views(|views| stream.next(reader, views, newest))
    }

    /// Takes what the registry of block B11 gives at the start and after each scan that changed a
    /// definition: the world of the views, and the price table. Where the table differs from the
    /// one by which cost prices, the projections are made again with the new table and rebuilt from
    /// the log, as a corrected table is a new projection: [`Hub::defined`] gives the rebuild, which
    /// runs here, and [`Hub::rebuilt`] swaps them in. The daemon runs the rebuild with no lock of
    /// the hub held, so that no request waits for a read of the whole log.
    pub fn define(&mut self, world: World, prices: Option<PriceTable>) {
        if let Some(rebuild) = self.defined(world, prices) {
            let rebuilt = rebuild.run();
            self.rebuilt(rebuilt);
        }
    }

    /// Takes the world of the views and the price table as [`Hub::define`] does, and gives the
    /// rebuild of the projections where the table differs from the one by which cost prices, to
    /// run on the reader apart of the hub with no lock held, and then to hand to [`Hub::rebuilt`].
    /// Until then the projections that stand answer, and where the rebuild fails, after it as well,
    /// until the tick rebuilds them by the table ([`Hub::refold`]).
    ///
    /// The project tree at past positions stays, as a history in memory that a restart loses: where
    /// the newest tree of `world` differs from the one that stands, it holds after the newest
    /// position that the projections reached, and the trees that stood hold up to it. A log without
    /// an event takes the new tree from its start.
    pub fn defined(&mut self, world: World, prices: Option<PriceTable>) -> Option<Rebuild> {
        self.catch_up_under_the_lock();
        let world = self.with_history(world);
        self.world = Arc::new(homed(world, self.installation.node));
        // The sums of what was spent are made by the accounts of the world.
        self.keep_up(&self.projections());
        let prices = prices.unwrap_or_else(no_prices);
        self.priced = prices.clone();
        let same = self
            .projections()
            .get::<Cost>()
            .is_some_and(|cost| *cost.prices() == prices);
        (!same).then(|| Rebuild {
            followers: followed(&self.installation.zone, Some(prices), &self.accepted),
            reader: Arc::clone(&self.apart),
        })
    }

    /// Swaps in the projections that a [`Rebuild`] rebuilt, and catches them up with what came
    /// meanwhile. A rebuild that failed where those that stand follow the log, as one for a new
    /// price table, or a refold that a catch up which passed overtook, leaves those that stand,
    /// which answer as before, and is said; the tick rebuilds them where they price by another
    /// table than the registry gave last. One that failed where the last fold failed is swapped in
    /// reset, as those that stand are: the hub keeps its error and says it, and the next tick asks
    /// again ([`Hub::refold`], the module doc, A fold that fails).
    pub fn rebuilt(&mut self, rebuilt: Rebuilt) {
        let Rebuilt { followers, failed } = rebuilt;
        // The projections whose place it takes go, or what it built before it failed.
        if let Some(fold) = &mut self.fold {
            fold.ticks.let_go = true;
        }
        match failed {
            Some(error) if self.unfolded.is_none() => {
                self.diagnostics.say(format!("{UNREBUILT}: {error}"));
            }
            failed => {
                if let (Some(fold), Some(rows)) = (&mut self.fold, &mut self.rows) {
                    fold.mark = fold::mark_of(&followers, &self.installation.zone);
                    rows.mark = fold.mark;
                }
                // What the folded groups name of the world only grows, and is of the world, so a
                // rebuild keeps it, and reads no row under the lock of the hub (`Named::seed`).
                let mut projections = self.projections();
                // The rows that wait go in the same hold, before the writer's view can take the
                // rebuild: the job that holds them would write them and have that view forget their
                // groups, which the projections then hold for good.
                if let Some(fold) = &self.fold {
                    fold.joined.let_all_go();
                }
                *projections = followers;
                drop(projections);
                #[cfg(test)]
                if let Some(between) = self.fold.as_ref().and_then(|fold| fold.between.clone()) {
                    between(fold::Place::Rebuilt);
                }
                // The rebuild holds every group of the log, those that folded among them, and the
                // writer's view takes it at its next catch up, so that the next search of the fold
                // finds every group that ended past the hold, folds it under the mark of the
                // rebuild and forgets it in both copies (`hub/fold.rs`).
                if let Some(fold) = &mut self.fold {
                    fold.seed.again();
                }
                match failed {
                    None => self.catch_up_under_the_lock(),
                    Some(error) => self.record_fold(Err(error)),
                }
            }
        }
    }

    /// The rebuild of the projections where the last fold of the log failed, or where they price by
    /// another table than the registry gave last, as after a rebuild by a new table that failed or
    /// a refold by the table before it that came late; `None` where they follow the log by that
    /// table. It rebuilds by the table that the registry gave last, on the reader apart of the hub
    /// with no lock held, and is then handed to [`Hub::rebuilt`], as the tick of the ends asks for
    /// it (`listen.rs`, the module doc, A fold that fails).
    pub fn refold(&self) -> Option<Rebuild> {
        let priced = self
            .projections()
            .get::<Cost>()
            .is_some_and(|cost| *cost.prices() == self.priced);
        if self.unfolded.is_none() && priced {
            return None;
        }
        Some(Rebuild {
            followers: followed(
                &self.installation.zone,
                Some(self.priced.clone()),
                &self.accepted,
            ),
            reader: Arc::clone(&self.apart),
        })
    }

    /// Brings the projections up to the log, as the catch up after each kept job does: where the
    /// last fold failed, the fold rebuilds them here, under the lock of the hub where one holds it.
    /// The start asks for it while the folds fail, before it serves (`listen.rs`, The start).
    pub fn fold(&mut self) {
        self.catch_up_under_the_lock();
    }

    /// The error of the last fold of the log into the projections, where it failed: they stand
    /// reset until a fold passes (the module doc, A fold that fails).
    pub fn unfolded(&self) -> Option<&StoreError> {
        self.unfolded.as_ref()
    }

    /// The reader apart of the hub, on which the log is read with no lock of the hub held: the
    /// page of a list of the events ([`Served::List`]) and a rebuild of the projections.
    pub fn reader_apart(&self) -> Arc<dyn Reader + Send + Sync> {
        Arc::clone(&self.apart)
    }

    /// Reads apart on `reader` from now on: a test watches the reads apart so.
    #[cfg(test)]
    pub(crate) fn read_apart_on(&mut self, reader: Arc<dyn Reader + Send + Sync>) {
        self.apart = reader;
    }

    /// Reads the log itself on what `reader` gives from now on, wherever it was not read ahead: a
    /// test sees so whether the hub reads the store under its lock, or a catch up reads it with the
    /// turn.
    #[cfg(test)]
    pub(crate) fn read_itself_on(&mut self, reader: impl Fn() -> S::Reader) {
        self.reader = reader();
        match &mut self.fold {
            Some(fold) => fold.log = Arc::new(reader()),
            None => self.apart = Arc::new(reader()),
        }
    }

    /// How many kept jobs had the projections catch up under the lock of the hub, since the jobs of
    /// the writer run on a thread of their own.
    #[cfg(test)]
    pub(crate) fn caught_up_under_the_lock(&self) -> usize {
        self.turn.under_the_lock.load(Ordering::SeqCst)
    }

    /// Reads the log ahead of the lock on `reader` from now on: a test holds or watches the reads so.
    #[cfg(test)]
    pub(crate) fn read_ahead_on(&mut self, reader: Box<dyn Reader + Send + Sync>) {
        self.ahead = Arc::new(Ahead::over(reader, self.diagnostics.clone()));
        self.ahead.stands(self.reached().as_ref());
    }

    /// The folders that declare a project from now on, as the registry gives them after a scan that
    /// changed a definition (`defined.rs`). A job handed off before keeps the folders that stood
    /// when it was, so that a run is filed by the files as they stood at its start.
    pub fn declare(&mut self, declarations: Arc<dyn Declarations>) {
        self.declarations = declarations;
    }

    /// The policies by which the writer of shadow mode decides from now on, as the registry gives
    /// them after a scan that changed a definition: the next pass takes them, and the writer
    /// forgets its refusals and the sessions that had no policy, which a new snapshot may decide
    /// (D16 of B19), so a pass is asked for ([`Hub::shadow_due`]).
    pub fn define_policies(&mut self, policies: Arc<dyn Policies>) {
        {
            let mut writing = lock(&self.routing.shadow);
            writing.policies = policies;
            writing.shadow.forget();
        }
        self.want_shadow();
    }

    /// What the files declare of the standing rules of the inbox from now on, as the registry gives
    /// it after a scan that changed a definition (`inbox/confirmed.rs`). Once this returns no rule answers,
    /// also in a job that was handed off before, until the caller had the rules compared beside the lock of
    /// the hub ([`Hub::rules_to_compare`]). What is to be written of one that went stands then in
    /// [`Hub::settle_rules`]. Where the rules in force are not those that stood, none takes a
    /// recommendation at once.
    pub fn define_standing(&mut self, standing: Arc<Declares>) {
        self.confirming.declare(standing);
        self.came_for_the_rules();
    }

    /// Something came for the standing rules, so none answers before it is compared. A hub that writes its
    /// store itself serves nobody yet, and compares at once.
    fn came_for_the_rules(&mut self) {
        self.standing.hold(self.confirming.is_due());
        if matches!(self.writes, Writes::Own(_)) {
            while let Some(comparing) = self.rules_to_compare() {
                drop(self.rules_compared(comparing.run()));
            }
        }
    }

    /// The comparison of the standing rules with the confirmed ones that is due, for the caller to run
    /// with no lock of the hub held, in its turn ([`Hub::turn_to_compare`]), and to hand back to
    /// [`Hub::rules_compared`]. `None` where nothing came since the last.
    pub fn rules_to_compare(&self) -> Option<confirmed::Comparing> {
        self.confirming.due()
    }

    /// Whether a comparison of the standing rules is due.
    pub fn rules_are_due(&self) -> bool {
        self.confirming.is_due()
    }

    /// Whether a comparison of the standing rules is due and nobody makes one.
    pub fn rules_are_left(&self) -> bool {
        self.confirming.is_left()
    }

    /// The turn of whoever compares the standing rules, which they take before the lock of the hub.
    pub fn turn_to_compare(&self) -> Arc<tokio::sync::Mutex<()>> {
        self.confirming.turn()
    }

    /// Puts what a comparison gave in force, and gives back what the caller drops with no lock held.
    pub fn rules_compared(&mut self, compared: confirmed::Compared) -> impl Send + use<S> {
        let (stands, replaced) = self.confirming.made(compared);
        if stands {
            self.stand();
        }
        self.standing.hold(self.confirming.is_due());
        replaced
    }

    /// Puts in force the standing rules that the last comparison gave ([`Confirming`]), and says which
    /// wait for the person's confirmation where that changed. While the body of a confirmation is not
    /// read, which of them wait is not known.
    fn stand(&mut self) {
        let confirming = self.confirming.now();
        (self.standing).define(Arc::clone(confirming.in_force()), self.clock.now());
        if matches!(confirming.asks(), Some(confirmed::Asks::Body(_))) {
            return;
        }
        let waits = confirming.waits();
        if waits != self.waits.as_deref() {
            if let Some(line) = waits {
                self.diagnostics.say(line.to_owned());
            }
            self.waits = waits.map(str::to_owned);
        }
        if let Some(said) = &self.stops {
            let stops = confirming.stops();
            for (project, line) in stops {
                if said.get(project) != Some(line) {
                    self.diagnostics.say(line.clone());
                }
            }
            self.stops = Some(stops.clone());
        }
    }

    /// The sessions of this node that the tree holds and that are filed under no project, the ended ones among them
    /// until they fold, or `None` where the hub cannot say it now: its projections took nothing of the log yet, or
    /// start again after a failure (`defined/kept.rs`, A checkout whose folder is gone), or what is kept of a session that
    /// waits does not read. A session that waits for its folder is one of them (`waits.rs`): nobody knows its project yet, and
    /// the checkout that holds it is needed once somebody does.
    pub fn unfiled_sessions(&self) -> Option<Vec<Unfiled>> {
        let followers = self.projections();
        followers.at()?;
        let tree = tree_of(&followers);
        let (here, came) = (self.installation.node, self.says.came());
        let mut runs = tree.runs();
        runs.retain(|run| run.project == self.ingest.home().unfiled);
        let agents = runs.iter().flat_map(|run| tree.agents(run.id));
        let sessions = agents.flat_map(|node| tree.sessions(node.agent.id));
        let unfiled = sessions.map(|session| {
            let places = tree.placements(session.id).into_iter();
            let places = places.map(|(_, placement)| tree.place(placement.workspace()));
            let places: Option<Vec<_>> = places.collect();
            let known = places.filter(|places| !places.is_empty());
            Unfiled {
                folders: known.and_then(|places| {
                    let here = places.iter().filter(|place| place.node == here);
                    here.map(|place| came.folder(&place.folder)).collect()
                }),
                began: session.started_at,
                ended: session.end.as_ref().map(|end| end.at),
            }
        });
        let mut unfiled: Vec<_> = unfiled.collect();
        let waiting = match self.waits() {
            Some(waits) => {
                let waits = lock(&waits);
                waits.are_known().then(|| waits.waiting())?
            }
            None => Vec::new(),
        };
        unfiled.extend(waiting.into_iter().map(|one| Unfiled {
            folders: Some(vec![one.folder]),
            began: one.since,
            // Also where its end waits: it is filed only behind that.
            ended: None,
        }));
        Some(unfiled)
    }

    /// The confirmed folders that do not load, for the registry to read them before its next scan, or
    /// `None` where the person confirmed no rules, so that no folder matters.
    pub fn folders_to_load(&self) -> Option<Vec<PathBuf>> {
        let confirming = self.confirming.now();
        (confirming.last().is_some()).then(|| confirming.to_load())
    }

    /// Takes that the registry read the confirmed folders as far as they are there. From now on the
    /// hub says once of each project what stops the rules in it: before, a folder may only not be read
    /// yet.
    pub fn folders_were_read(&mut self) {
        if self.stops.is_none() {
            self.stops = Some(BTreeMap::new());
            self.stand();
        }
    }

    /// Hands the writer what the standing rules ask of it, where they ask anything: to read the body
    /// of the last confirmation, or to write which rules lapsed from it (`inbox/confirmed.rs`). The
    /// caller hands the wait back to [`Hub::rules_settled`]. Where the keeper takes no job now, the
    /// next tick asks again, and the rules stay out of force until then.
    pub fn settle_rules(&mut self) -> Option<Waiting> {
        let asks = self.confirming.now().asks()?;
        let viewed = Arc::clone(&self.viewed);
        let node = self.installation.node;
        let (clock, entropy) = (Arc::clone(&self.clock), Arc::clone(&self.entropy));
        let (sanitizer, through) = (Arc::clone(&self.sanitizer), self.through());
        let job = move |writer: &mut S, view: Viewing<S>| {
            let (confirmation, rules) = match asks {
                confirmed::Asks::Body(body) => {
                    let text = confirmed::text_of(writer, &body)?;
                    return Ok(Took::Rules(Some((body, text))));
                }
                confirmed::Asks::Lapse {
                    confirmation,
                    rules,
                } => (confirmation, rules),
            };
            let mut viewed = lock(&viewed);
            viewed.catch_up(writer, view)?;
            let around = items::Around {
                node,
                clock: clock.as_ref(),
                entropy: entropy.as_ref(),
                sanitizer: sanitizer.as_ref(),
            };
            let events = confirmed::lapses(&viewed.inbox, confirmation, rules, &around)
                .map_err(|error: Unwritten| StoreError::new(error))?;
            let texts: Result<Vec<String>, _> = events.iter().map(serde_json::to_string).collect();
            let texts = texts.map_err(StoreError::new)?;
            if !texts.is_empty() {
                Appends::new(writer, &through).append(texts)?;
            }
            Ok(Took::Rules(None))
        };
        self.hand_off(job).ok()
    }

    /// Takes what the writer gave of [`Hub::settle_rules`], and says why where it was not kept.
    pub fn rules_settled(&mut self, kept: Kept) {
        match self.follow_kept(kept) {
            Ok(Took::Rules(Some((body, text)))) => {
                self.confirming.read(body, text);
                self.came_for_the_rules();
            }
            Ok(_) => {}
            Err(not) => self.diagnostics.say(format!(
                "hive daemon: the standing rules of the inbox were not settled with the store, so none that waits for it answers, and the next tick tries again: {not}"
            )),
        }
    }

    /// Settles the standing rules before the daemon serves: the body of the last confirmation is
    /// read, and then what lapsed while the daemon was off is written. The hub writes its store itself
    /// then, so each job is answered at once.
    fn settle_rules_at_the_start(&mut self) {
        for _ in 0..2 {
            let Some(mut waiting) = self.settle_rules() else {
                break;
            };
            let took = match waiting.answered.try_recv() {
                Ok(Ok(took)) => Ok(took),
                Ok(Err(error)) => Err(NotWritten::Store(error)),
                Err(_) => Err(NotWritten::Lost),
            };
            self.rules_settled(Kept(took, None));
        }
        self.stand();
    }

    /// Puts `standing` in force, whether the person confirmed it or not, until the files or the
    /// confirmation change.
    #[cfg(test)]
    pub(crate) fn put_in_force(&mut self, standing: Arc<items::InForce>) {
        self.standing.define(standing, self.clock.now());
    }

    /// Has `sanitizer` asked for what the standing rules say, of which no file declares any yet.
    #[cfg(test)]
    pub(crate) fn compare_with(&mut self, sanitizer: Arc<dyn Sanitizer>) {
        let confirming = Confirming::new(Arc::default(), sanitizer);
        self.confirming = confirmed::Comparisons::new(confirming);
    }

    /// The person's rules for using their accounts from now on, as the registry gives them after a scan that
    /// changed a definition.
    pub fn define_using(&mut self, using: Using) {
        Arc::make_mut(&mut self.routing).using = using;
    }

    /// What the accounts file says of a launch from now on, as the registry gives it after a scan that changed a
    /// definition.
    pub fn define_accounts(&mut self, accounts: OfFile) {
        Arc::make_mut(&mut self.routing).of_accounts = accounts;
    }

    /// The person's rules for using their accounts, as they are in force.
    #[cfg(test)]
    pub(crate) fn using(&self) -> &Using {
        &self.routing.using
    }

    /// What the file `sanitizer.toml` of the home adds from now on, as the registry gives it after a scan that
    /// changed a definition. The log says where the file does not read, at which lines an entry does not hold, and that
    /// nothing passes of what the file allows, once for each file.
    pub fn define_sanitizer(&mut self, file: InForce) {
        let Some(guard) = &self.guard else {
            return;
        };
        if guard.adds(file) {
            for line in guard.log_lines() {
                self.diagnostics.say(format!("hive daemon: {line}"));
            }
        }
        self.take_the_yeses();
    }

    /// The sanitizer of the home and what the rules ask of it, for a test.
    #[cfg(test)]
    pub(crate) fn guarded_by(&mut self, guard: HomeSanitizer, guards: Arc<HomeGuards>) {
        self.guard = Some(guard);
        self.guards = Some(guards);
        self.tell_the_guard();
    }

    /// The standing rules of the inbox in force.
    #[cfg(test)]
    pub(crate) fn standing(&self) -> Arc<items::InForce> {
        self.standing.rules()
    }

    /// Whether a pass of the writer of shadow mode is asked for and not handed over yet: once a job
    /// that answers a request or a batch of the scheduler is kept, once a part asks after the
    /// inputs that it handed ([`Hub::ask_shadow`]), and once the policies change (`router.rs`, The
    /// writer of shadow mode). The task that runs the passes asks it each time that
    /// [`Hub::shadow_notice`] wakes it.
    pub fn shadow_due(&self) -> bool {
        self.shadow_due
    }

    /// What wakes the task that runs the passes of the writer of shadow mode, once for any number
    /// of asks that came while it did not wait (`listen.rs`, The serving).
    pub fn shadow_notice(&self) -> Arc<Notify> {
        Arc::clone(&self.shadow_notice)
    }

    /// Asks for a pass of the writer of shadow mode, and wakes the task that runs the passes.
    fn want_shadow(&mut self) {
        self.shadow_due = true;
        self.shadow_notice.notify_one();
    }

    /// Asks for a pass of the writer of shadow mode, since something is known that kept the last one from a decision.
    pub fn shadow_knows_more(&mut self) {
        self.want_shadow();
    }

    /// The folders of which nobody knows now and that say whether a standing rule may answer what falls due
    /// ([`items::Standing::unread`]), with what reads them. They are looked at before the job of the tick, with no lock held.
    /// `looked` says since when the tick has it done, and nothing that was read before counts.
    pub fn looks_ahead(
        &self,
        looked: items::Looked,
    ) -> Option<(Picture, Vec<super::picture::Search>)> {
        let picture = self.picture()?.clone();
        let inbox = self.inbox()?;
        let now = self.clock.now();
        let followers = self.projections();
        let (items, tree) = (one_of::<Inbox>(&followers), tree_of(&followers));
        if !inbox.standing.is_due(items, tree, now) {
            return None;
        }
        let confirmed = items.confirmed(self.installation.node);
        let unread = (inbox.standing).unread(items, tree, confirmed.as_ref(), (now, looked));
        (!unread.is_empty()).then_some((picture, unread))
    }

    /// The door that asks the disk where the folders lead that hooks named with a value, where one waits for that
    /// (`through.rs`). A pass looks for the checkout of a session by the folder as it came, and the log may hold the
    /// one behind a link. The task that runs the passes asks before each, with no lock held.
    pub(crate) fn leads_ahead(&self) -> Option<JobDoor> {
        let door = self.through();
        door.has_to_ask().then_some(door)
    }

    /// Decides in shadow mode, in a job of the writer, every subject that came to wait since the
    /// pass before, or that the writer is to ask again (`router.rs`, The writer of shadow mode):
    /// a pass, which the daemon runs over the whole log at its start, for the sessions that ran
    /// while no writer ran, and then each time that one is asked for. The job reads every job
    /// before it, so once it is handed over, no pass is asked for until a later job is kept. It is
    /// `None` where the keeper takes no job now, and the pass stays asked for. A pass waits for no
    /// sync of the disk, as the job of a hook does not (the module doc), so the groups that it
    /// shares with hooks are answered without one: a decision that a crash takes back is made
    /// again by the pass of the next start.
    pub fn decide_shadow(&mut self) -> Option<Waiting> {
        let taking = self.taking(None);
        let viewed = Arc::clone(&self.viewed);
        let shadow = Arc::clone(&self.routing.shadow);
        let checkouts = self.checkouts.clone();
        let (places, came) = (Arc::clone(&self.resolve), Arc::clone(self.says.came()));
        let (node, said) = (self.installation.node, self.diagnostics.clone());
        let job = move |writer: &mut S, view: Viewing<S>| {
            let mut viewed = viewed.lock().unwrap_or_else(PoisonError::into_inner);
            write_shadow(
                writer,
                view,
                &mut viewed,
                &shadow,
                checkouts.as_deref().map(|checkouts| Asks {
                    checkouts,
                    places: places.as_ref(),
                    came: &came,
                }),
                node,
                &taking,
                &said,
            )?;
            Ok(Took::Shadow)
        };
        let waiting = self
            .hand_off_settled(job, |_| {}, Durability::Written)
            .ok()?;
        self.shadow_due = false;
        Some(waiting)
    }

    /// The lost events of the log, whose damaged rows `damaged` counts, beside those that the person accepted by the
    /// log. The routes of the person's word read them from here on (`placing/accepted.rs`).
    pub fn losses(&mut self, damaged: DamagedRows) -> Losses {
        self.losses = Losses::new(damaged, self.accepted.clone());
        self.losses.clone()
    }

    /// Has the word of the person begin the job that `starts` ([`MakesAnew`]).
    pub fn makes_anew(&mut self, starts: MakesAnew) {
        self.losses = self.losses.clone().making_anew(starts);
    }

    /// Has nothing go on by itself while `lost` says that events of the log are lost (`placing/lost.rs`): no standing
    /// rule, and no worker and no launch of the desk that [`Self::place_workers`] gets after it. The log was
    /// read to its end by now, so where steer is on it is judged once more, by `here`: a turn off may be among the
    /// events of which nothing said the kind before. It gives what the log of the daemon says where that turns it off.
    pub fn counts_lost(&mut self, lost: LostEvents, here: &steered::Here) -> Option<String> {
        self.standing.counts_lost(lost);
        if !self.door.steer {
            return None;
        }
        let stands = steered::stands(self.apart.as_ref(), self.installation.node, here);
        let (on, line) = steered::at_start(&stands);
        self.door.steer = on;
        line.filter(|_| !on)
    }

    /// Has the job of each hook lay the facts of a worker on `desk`, which the rule of the router asks,
    /// with the files that `grounds` gives for the place of its session (`hub/spawned.rs`).
    pub fn place_workers(&mut self, desk: Arc<Desk>, grounds: Arc<dyn Grounds>) {
        if let Some(lost) = self.standing.lost() {
            desk.counts_lost(lost.clone());
        }
        self.placing = Some(Placing {
            desk,
            grounds,
            unplaced: Arc::default(),
            untested: Arc::default(),
            held: Arc::default(),
            unlearned: Arc::default(),
            sums: Arc::default(),
            came: Arc::clone(self.says.came()),
            under_way: Arc::default(),
            #[cfg(test)]
            hand: None,
        });
        // What started before the hub places workers is asked for with the first worker of its place.
        one_of::<Moved>(&self.projections()).begun();
        self.keep_up(&self.projections());
    }

    /// What brings the sums of what was spent up to the projections (`hub/spawned.rs`), or `None` where the
    /// hub places no workers. It holds as long as its caller has the turn at the projections.
    fn sums(&self) -> Option<Sums> {
        Some(Sums {
            placing: self.placing.clone()?,
            asked: self.asks_the_router(),
            world: Arc::clone(&self.world),
            here: self.installation.node,
            rows: (self.rows.as_ref()).map(|rows| (Arc::clone(&rows.folds), rows.mark)),
            clock: Arc::clone(&self.clock),
            diagnostics: self.diagnostics.clone(),
        })
    }

    /// Brings the sums of what was spent up to `followers`, the projections of the hub (`hub/spawned.rs`).
    fn keep_up(&self, followers: &Followers) {
        if let Some(sums) = self.sums() {
            sums.keep_up(followers, &self.reader);
        }
    }

    /// The enforcement of the router for one job with the door `through`, or `None` where the hub has none.
    fn spawned(&self, through: &JobDoor) -> Option<Spawned> {
        let taken = spawned::Taken {
            followers: self.projections_apart(),
            world: Arc::clone(&self.world),
            projects: self.projects.clone(),
            adapters: self.adapters.clone(),
            here: self.installation.node,
            rows: (self.rows.as_ref()).map(|rows| (Arc::clone(&rows.folds), rows.mark)),
            log: Arc::clone(&self.apart) as _,
            clock: Arc::clone(&self.clock),
            diagnostics: self.diagnostics.clone(),
            through: through.clone(),
            routing: Arc::clone(&self.routing),
        };
        Some(Spawned::new(self.placing.clone()?, taken))
    }

    /// Asks `checkouts` of the folder of each session that a hook starts, before the run of the
    /// session is filed: the checkout that holds the folder becomes a root of the registry, and
    /// the run is filed by what the files declare with it ([`Checkouts`]).
    pub fn watch_checkouts(&mut self, checkouts: Arc<dyn Checkouts>) {
        self.checkouts = Some(checkouts);
    }

    /// Resolves the folders of the sessions on `places`, and not on the file system of this node: a test
    /// gives one that holds no folder of a machine and says what it was asked.
    pub fn resolve_on(&mut self, places: Arc<dyn Resolve>) {
        self.resolve = places;
    }

    /// The project that the folder `folder` of the node of the home declares by the folders that
    /// stand ([`Hub::declare`]), which the next job of the ingest takes: a test of the daemon holds
    /// through it what a scan of the registry gave.
    pub fn declared(&self, folder: &hive_core::place::Spelling) -> Option<ProjectId> {
        self.declarations.declared(self.installation.node, folder)
    }

    /// `world` with the trees of the projects that stood before it kept, for the positions before
    /// the newest that the projections reached (`Hub::define`).
    fn with_history(&self, mut world: World) -> World {
        let Some((_, now)) = world.projects.last().cloned() else {
            return world;
        };
        let standing = &self.world.projects;
        match (standing.last(), self.projections().at().copied()) {
            (Some((_, was)), _) if *was == now => world.projects.clone_from(standing),
            (Some(_), Some(reached)) => {
                world.projects.clone_from(standing);
                world.projects.push((Some(reached), now));
            }
            _ => {}
        }
        world
    }

    /// The time on the clock of the hub.
    pub fn now(&self) -> Timestamp {
        self.clock.now()
    }

    /// Gives `judge` the views that the hub answers from now: its projections and its world at the
    /// time of its clock, with the node of the home as the node that answers, or the views that
    /// stand in for them. The projections are held under their lock for the time of `judge` alone.
    pub fn with_views<T>(&self, judge: impl FnOnce(&dyn Views) -> T) -> T {
        self.views_by(None, judge)
    }

    /// Gives `judge` the views as [`Hub::with_views`] does, with the rows of the folded groups that
    /// were read before the call (`fold/ready.rs`), or gives what is to be read before the next, and
    /// what `judge` gave is thrown away, where it asked for others.
    pub fn with_views_ready<T>(
        &self,
        ready: Ready,
        judge: impl FnOnce(&dyn Views) -> T,
    ) -> Result<T, Box<Wanted>> {
        let mut call = Call::with(ready);
        let gave = self.views_by(Some(&mut call), judge);
        (call.wanted()).map_or(Ok(gave), |wanted| Err(Box::new(wanted)))
    }

    fn views_by<T>(&self, call: Option<&mut Call>, judge: impl FnOnce(&dyn Views) -> T) -> T {
        if let Some(stand_in) = &self.stand_in {
            return judge(stand_in.as_ref());
        }
        let followers = self.projections();
        let looking = looking_by(call.as_deref(), self.fold.as_ref());
        let rows = rows_by(self.rows.as_ref(), &self.reader, looking.as_ref());
        let beside = Beside::of(&followers, &self.routing, self.home.as_deref(), rows);
        let gave = judge(&Projected {
            rows,
            ..projected(
                &followers,
                &self.projects,
                &self.world,
                self.installation.node,
                self.clock.now(),
                &beside,
            )
        });
        let asks = looking.map(RowsOfCall::missed).unwrap_or_default();
        if let Some(call) = call {
            call.wants(self.fold.as_ref(), asks);
        }
        gave
    }

    /// The opening of a reader of its own for one live stream (`live.rs`, The reader): opened at
    /// once on the store of the hub, or, once the hub handed its store over, handed to the keeper
    /// as a job, which owns the store and writes nothing for it. It never waits: the caller waits
    /// for the reader outside the lock of the hub ([`Opening::opened`]), as the socket waits for
    /// the job of a hook, so that no request waits for the writer of the store behind that lock.
    /// A keeper whose queue is full, or that stopped, is [`NotWritten::Busy`] at once.
    pub fn open_reader(&mut self) -> Result<Opening<S::Reader>, NotWritten>
    where
        S: OwnReader,
        S::Reader: Send,
    {
        let (answer, answered) = oneshot::channel();
        match &mut self.writes {
            Writes::Own(store) => {
                let _ = answer.send(store.own_reader());
            }
            Writes::Kept(keeper) => {
                let gave = Arc::new(Mutex::new(None));
                let given = Arc::clone(&gave);
                keeper
                    .hand(
                        Box::new(move |writer: &mut S, _| {
                            let reader = writer.own_reader()?;
                            *given.lock().unwrap_or_else(PoisonError::into_inner) = Some(reader);
                            Ok(())
                        }),
                        // It completes the channel and never blocks (`keep.rs`).
                        Box::new(move |kept| {
                            let opened = kept.and_then(|()| {
                                gave.lock()
                                    .unwrap_or_else(PoisonError::into_inner)
                                    .take()
                                    .ok_or_else(|| StoreError::new("the reader did not open"))
                            });
                            let _ = answer.send(opened);
                        }),
                        // It writes nothing, so it asks for no sync, and holds the hooks of its
                        // group to none.
                        Durability::Written,
                    )
                    .map_err(NotWritten::Busy)?;
            }
            Writes::Gone => return Err(NotWritten::Lost),
        }
        Ok(Opening(answered))
    }

    /// A reader of its own for one live stream, opened as [`Hub::open_reader`] opens one and
    /// waited for here, under the lock of the hub: a test without a socket opens one so.
    #[cfg(test)]
    pub(crate) fn stream_reader(&mut self) -> Result<S::Reader, NotWritten>
    where
        S: OwnReader,
        S::Reader: Send,
    {
        self.on_the_writer(|store| store.own_reader())
    }

    /// A place for a live stream, or `None` where every place is held.
    pub fn place(&self) -> Option<Place> {
        self.places.take()
    }

    /// The room in which the work of the served resources runs, for a test that counts its places.
    #[cfg(test)]
    pub(crate) fn room(&self) -> Room {
        self.room.clone()
    }

    /// A watch of the growth of the log and of the end of the streams, for one live stream.
    pub fn watch(&self) -> Watch {
        self.growth.watch()
    }

    /// Where each open live stream is, and the newest position of the log, for a test that grows
    /// the log by hand (`live::Waits`).
    #[cfg(test)]
    pub(crate) fn stream_waits(&self) -> (Arc<super::live::Waits>, Option<Position>) {
        self.growth.waits()
    }

    /// The commands whose work runs or waits, for which the stop of the daemon waits (`listen.rs`, The
    /// stop).
    pub(crate) fn underway(&self) -> Underway {
        self.underway.clone()
    }

    /// The end of every live stream after the frame under way, which the stop of the daemon takes
    /// at the start of the serving and sends without the lock of the hub (`listen.rs`, The stop).
    pub fn ending(&self) -> Ending {
        self.growth.ending()
    }

    /// The door of the stop, which the socket of the daemon takes at the start of the serving and
    /// asks without the lock of the hub (`listen.rs`, The stop).
    pub fn door_of_the_stop(&self) -> StopDoor {
        StopDoor {
            door: self.door.clone(),
            own: self.own.clone(),
        }
    }

    /// The door of the hooks, which the socket of the daemon takes at the start of the serving and
    /// asks without the lock of the hub (`listen.rs`, The serving).
    pub fn door_of_the_hooks(&self) -> DoorOfHooks {
        DoorOfHooks {
            door: self.door.clone(),
            keys: Arc::clone(&self.hook_keys),
            clock: Arc::clone(&self.clock),
        }
    }

    /// The frames of a stream up to its `caught_up`, as a test without a socket reads them: the
    /// answer `200` of a stream, whose body ends there.
    fn caught_up(&self, mut stream: Stream) -> Answer {
        let mut body = String::new();
        let reached = self.projections().at().copied();
        loop {
            match self.next_of(&mut stream, &self.reader, reached.as_ref()) {
                Ok(Next::Frame(frame)) => {
                    body.push_str(&frame.text());
                    if matches!(frame, Frame::CaughtUp(_)) {
                        break;
                    }
                }
                Ok(Next::Wait) => break,
                Err(_) => return refused(ErrorCode::Internal, "The log could not be read."),
            }
        }
        of_a_stream(body)
    }

    /// Answers one request: every request passes the door first, whatever its path.
    pub fn serve(&mut self, request: &Request<'_>) -> Served {
        let since = self.since_now();
        self.serve_since(request, since, None)
    }

    /// A request that comes now.
    fn since_now(&self) -> Since {
        Since {
            at: self.clock.now(),
            most: self.asks_within,
        }
    }

    /// Serves `request`, which came at `since`, as [`Hub::serve`] serves one that comes now: the time
    /// of an answer of the rules counts from then (`ruled.rs`, The time of an answer). `reading` is
    /// the body of a hook as the sanitizer read it with no lock of the hub held (`through.rs`), or
    /// `None` to read it now.
    pub fn serve_since(
        &mut self,
        request: &Request<'_>,
        since: Since,
        reading: Option<&AsRead>,
    ) -> Served {
        let origin = Origin::Posted(since, reading, None, None, &UNASKED);
        self.serve_from(request, origin, None)
    }

    /// Serves `request` as [`Hub::serve_since`] does, with the rows of the folded groups that were read
    /// before the call (`fold/ready.rs`), or gives what is to be read before the next where the
    /// answer to a request that only reads asked for others. The first call has read none. `sender` is
    /// what [`Hub::sender`] said of it.
    pub fn serve_ready(
        &mut self,
        request: &Request<'_>,
        since: Since,
        reading: Option<&AsRead>,
        (ready, sender): (Ready, &Sender),
    ) -> Result<Served, Box<Wanted>> {
        let origin = Origin::Posted(since, reading, None, None, sender);
        self.serve_looking(request, origin, ready)
    }

    /// [`Hub::serve_ready`], with what was read of the disk for the hook in `request`
    /// ([`Hub::reads_ahead`]). The list was asked of it `asks` times before: where it gives no answer in time
    /// to a call that starts workers, or that a rule closes, the job says after which pause to hand the hook in
    /// again ([`Kept::again`]).
    pub fn serve_laid(
        &mut self,
        request: &Request<'_>,
        since: Since,
        reading: Option<&AsRead>,
        (laid, asks): (Option<&Arc<Laid>>, AskedBefore),
        (ready, sender): (Ready, &Sender),
    ) -> Result<Served, Box<Wanted>> {
        let origin = Origin::Posted(since, reading, laid, Some(asks), sender);
        self.serve_looking(request, origin, ready)
    }

    fn serve_looking(
        &mut self,
        request: &Request<'_>,
        origin: Origin<'_>,
        ready: Ready,
    ) -> Result<Served, Box<Wanted>> {
        let mut call = Call::with(ready);
        let served = self.serve_from(request, origin, Some(&mut call));
        call.wanted()
            .map_or(Ok(served), |wanted| Err(Box::new(wanted)))
    }

    /// What is to be read of the disk for `call`, a call of a worker in a session of `harness`, before the
    /// hub takes its hook and with no lock held (`placing/laid.rs`), and how long the hook waits for it, whose
    /// request came at `since` and whose shim says that it `waits` for so long
    /// ([`ruled::waited_by_the_shim`]). `None` where the list in force holds neither the rule of the router nor one
    /// that reads what a worker starts on, which alone ask for it, and for a session about whose calls no
    /// list is asked: one that the person started, and one in a version that Hive was not tested with. A hook
    /// of the spool gives what its frame states of that version as `framed`, and a hook that is posted gives
    /// `None` ([`ruled::known`]).
    pub fn reads_ahead(
        &self,
        harness: &str,
        call: laid::Call,
        (since, waits): (Since, Option<core::time::Duration>),
        framed: Option<&Option<HarnessVersion>>,
    ) -> Option<laid::Ahead> {
        let of = self.asked_about(harness, &call, framed)?;
        let (asker, placing) = (self.rules.as_ref()?.asker(), self.placing.as_ref()?);
        let here = self.installation.node;
        let known = SessionTree::by_hand(&of.harness, of.session_ids, here, &call.session);
        let projections = self.projections();
        let tree = one_of(&projections);
        // What a worker starts on asks for no project, and so for no other place.
        let holds = step::holds(&asker.in_force());
        let learning = holds.then(|| placing.learning(self.through(), tree, here));
        let reading = laid::Reading::new(
            (Arc::clone(&placing.grounds), self.through()),
            learning.flatten(),
            spawned::place_of(tree, known.session, here),
            call,
        );
        let point = Point::ToolAboutToRun;
        let is_closed = ruled::closes(asker, point, point.most());
        let due = ruled::Due::of(since, harness, (point, true), is_closed).within(waits);
        Some(laid::Ahead {
            reading: reading.counted(&placing.under_way),
            within: due.reads_within(self.clock.now()),
            #[cfg(test)]
            hand: placing.hand.clone(),
        })
    }

    /// Whether anything is read ahead for `call` ([`Hub::reads_ahead`]), which takes the projections. The
    /// answer takes none, so a call in a session that the person started waits for no turn at them.
    pub fn reads_for(
        &self,
        harness: &str,
        call: &laid::Call,
        framed: Option<&Option<HarnessVersion>>,
    ) -> bool {
        self.asked_about(harness, call, framed).is_some()
    }

    /// What the adapter of `harness` declares, where files are read ahead for `call`: the list in force holds the
    /// rule of the router, or one that can match the call and reads what a worker starts on, and Hive launched the
    /// session of the call, in a version that it was tested with.
    fn asked_about(
        &self,
        harness: &str,
        call: &laid::Call,
        framed: Option<&Option<HarnessVersion>>,
    ) -> Option<&Declaration> {
        let list = self.rules.as_ref()?.asker().in_force();
        if !(step::holds(&list) || step::reads_the_start(&list, harness, &call.tool)) {
            return None;
        }
        let mut adapters = self.adapters.iter().map(|adapter| adapter.declaration());
        let of = adapters.find(|of| of.harness.as_str() == harness)?;
        let launches = self.launches.now()?;
        let session = call.session.as_str();
        of.tested(&ruled::launched_with(harness, session, framed, &*launches)?)
            .ok()?;
        Some(of)
    }

    /// No time ends the pause before a call is asked about again from now on, but `pauses` does.
    #[cfg(test)]
    pub(crate) fn pauses_by(&mut self, pauses: ruled::Pauses) {
        self.pauses = Some(pauses);
    }

    /// What is to be read of the disk for the launch that `asked` with the body `body` asks for, before the
    /// hub takes it and with no lock held (`placing/laid.rs`), at every level of the router. `None` for any other
    /// request, for one that is refused before a launch is placed, and in a hub that has no router.
    pub fn reads_launch(&self, asked: &Asked<'_>, body: &[u8]) -> Option<laid::Ahead> {
        let passed = admit(&self.door, asked).ok()?;
        let Reached::Credential { route, .. } = passed.reach() else {
            return None;
        };
        if route.id != laid::LAUNCHES.2 || self.steered.is_none() {
            return None;
        }
        self.reads_for_launch(&serde_json::from_slice(body).ok()?)
    }

    /// What is to be read of the disk for the launch that `launch` asks for, as [`Self::reads_launch`] has it
    /// read for the one of a request.
    pub fn reads_for_launch(&self, launch: &launch::LaunchBody) -> Option<laid::Ahead> {
        let placing = self.placing.as_ref()?;
        let here = self.installation.node;
        // The places of the other runs are for the budgets, which shadow does not ask.
        let others = self.asks_the_router().then(|| {
            let projections = self.projections();
            let above = launch
                .run
                .map(|run| placing.unread_above(run, &projections));
            laid::Others {
                above: above.unwrap_or_default(),
                learning: placing.learning(self.through(), one_of(&projections), here),
            }
        });
        // The record of the folder is read with no lock held.
        let named = launch.workspace.map(|workspace| {
            let place = one_of::<Tree>(&self.projections()).place(workspace);
            let is_here = place.is_some_and(|place| place.node == here);
            laid::Named {
                workspace,
                log: is_here.then(|| self.reader_apart()),
            }
        });
        let reading = laid::Reading::of_launch(
            (Arc::clone(&placing.grounds), self.through()),
            others,
            (launch.project, here),
            named,
        );
        let reading = reading.looked_at_by(self.looks.clone(), launch.tier);
        let reading = reading.tried_by(self.checkouts.clone());
        Some(laid::Ahead {
            reading: reading.counted(&placing.under_way),
            within: laid::LAUNCH_WAITS,
            #[cfg(test)]
            hand: placing.hand.clone(),
        })
    }

    /// The folders to be asked for before the hub takes the confirmation of the standing rules that `asked` asks for, with no lock
    /// held (`placing/laid.rs`). `None` for any other request, for one that the door refuses, and where none is confirmed yet.
    pub fn reads_falls(&self, asked: &Asked<'_>) -> Option<laid::Falls> {
        let passed = admit(&self.door, asked).ok()?;
        let Reached::Credential { route, .. } = passed.reach() else {
            return None;
        };
        let falling = (route.id == CONFIRMS.2).then(|| self.confirming.now().falling())?;
        let places = Arc::clone(&self.resolve);
        #[cfg_attr(
            not(test),
            expect(unused_mut, reason = "a test ends the wait by its hand")
        )]
        let mut falls = laid::Falls::counted(falling?, places, &self.confirms);
        #[cfg(test)]
        falls.hand.clone_from(&self.confirms_until);
        Some(falls)
    }

    /// From now on a job of the writer that asks the disk panics, as in a debug build (`disk.rs`).
    #[cfg(test)]
    pub(crate) fn asks_no_disk(&mut self) {
        let held = |_: &mut S| {
            super::disk::is_held_here();
            Ok(())
        };
        self.on_the_writer(held).expect("the writer runs the job");
    }

    /// No time ends the wait for a reading ahead from now on, but `hand` does.
    #[cfg(test)]
    pub(crate) fn reads_ahead_until(&mut self, hand: Hand) {
        self.confirms_until = Some(hand.clone());
        if let Some(placing) = &mut self.placing {
            placing.hand = Some(hand);
        }
    }

    /// The places that are to be read as the daemon begins to serve, with no lock held, so that the first
    /// call of a worker finds them read (`placing/learning.rs`). `None` where the list in force does not hold
    /// the rule of the router, or no run has a place that nobody asked.
    pub fn learns_ahead(&self) -> Option<Learning> {
        let placing = self.placing.as_ref().filter(|_| self.asks_the_router())?;
        let here = self.installation.node;
        placing.learning(self.through(), one_of(&self.projections()), here)
    }

    /// Whether the list in force holds the rule of the router. Only then do the calls that read ahead for it
    /// take the projections.
    pub fn asks_the_router(&self) -> bool {
        let rules = self.rules.as_ref();
        rules.is_some_and(|rules| step::holds(&rules.asker().in_force()))
    }

    /// Whether serving `asked` needs the projections (`turn.rs`): not what a harness posts, a hook, a
    /// status line or telemetry, which a job of the writer takes, but where a hook comes with the
    /// previous key of the hooks within its grace, which asks for the sessions that stand
    /// ([`Hub::stands_before`]).
    pub fn needs_projections(&self, asked: &Asked<'_>) -> bool {
        let by_the_key = matches!(Own::of(asked.path), Some(Own::Hook { .. }));
        match Own::of(asked.path) {
            Some(Own::Hook { .. } | Own::StatusLine { .. } | Own::Telemetry { .. }) => {
                let mut asks = false;
                if by_the_key && admit(&self.door, asked).is_err() {
                    let _ = (self.hook_keys).judge(asked.headers, self.clock.now(), |_| {
                        asks = true;
                        true
                    });
                }
                asks
            }
            // Its answer takes them once its job is kept, if it may wait for them.
            Some(Own::Steer { .. }) => false,
            _ => true,
        }
    }

    /// Whether the door of the socket needs the projections for `asked` (`turn.rs`): for a hook as
    /// [`Hub::needs_projections`] says, and for a command on an item of the inbox, since what the item is about says
    /// whether the command comes after the spool ([`Hub::comes_after_the_spool`]).
    pub fn door_needs_projections(&self, asked: &Asked<'_>) -> bool {
        if matches!(Own::of(asked.path), Some(Own::Hook { .. })) {
            return self.needs_projections(asked);
        }
        let passed = admit(&self.door, asked).ok();
        let persons = passed.and_then(|passed| self.persons(&passed, None));
        matches!(persons, Some(Persons::Item(_)))
    }

    /// Serves the hook of the spool in `request`, which its frame says `note` of, as
    /// [`Hub::serve`] serves the hook that the shim posts: but no rule is asked, since the shim
    /// answered the harness and the harness has gone on (the module doc, The rules). `reading` is as
    /// in [`Hub::serve_since`], and `laid` is what was read of the disk for it ([`Hub::reads_ahead`]).
    pub fn serve_spooled(
        &mut self,
        request: &Request<'_>,
        note: &Note,
        reading: Option<&AsRead>,
        laid: Option<&Arc<Laid>>,
    ) -> Served {
        self.serve_from(request, Origin::Spooled(note, reading, laid), None)
    }

    /// Takes `input`, one of `session` that waited for its folder, as the hook of the spool or the telemetry that it is.
    /// `reading` is what the sanitizer read of it, and `step` holds it behind those before it.
    pub fn serve_waiting(
        &mut self,
        (harness, session): (&str, SessionId),
        input: &waits::Input,
        reading: Option<&AsRead>,
        step: &InOrder,
    ) -> Served {
        let source = match &input.said.kind {
            Kind::Hook => Source::Hook,
            Kind::StatusLine => Source::StatusLine,
            Kind::Telemetry(content_type) => {
                let receiver = self
                    .receivers
                    .iter()
                    .find(|receiver| receiver.harness() == harness);
                let Some(receiver) = receiver.cloned() else {
                    let why = "No receiver takes the telemetry of a harness of this name.";
                    return Served::Whole(refused(ErrorCode::NotFound, why));
                };
                let telemetering = Telemetering {
                    receiver,
                    body: Vec::new(),
                    content_type: content_type.clone(),
                    harness: harness.to_owned(),
                };
                let body = input.body.clone();
                return match self.telemetry_of(&telemetering, body, true, Some((session, step))) {
                    Ok(waiting) => Served::Waits(waiting),
                    Err(answer) => Served::Whole(answer),
                };
            }
        };
        let stamp = input.stamp.text();
        let request = Request {
            method: "POST",
            path: "",
            query: "",
            headers: &[(STAMP, &stamp)],
            body: &input.body,
        };
        let drawn = input.said.by_key.then_some(Some(input.stamp));
        let origin = Origin::Waited(&input.note, &input.said, reading, step);
        self.hook("POST", harness, &source, &request, drawn, origin)
    }

    /// Serves `request`, a hook of the spool where `spooled` is what its frame says. What it gives is
    /// no answer where `call` wants rows of the folded groups that were not read before it.
    fn serve_from(
        &mut self,
        request: &Request<'_>,
        origin: Origin<'_>,
        call: Option<&mut Call>,
    ) -> Served {
        let asked = Asked {
            method: request.method,
            path: request.path,
            headers: request.headers,
        };
        let admitted = admit(&self.door, &asked);
        if let Some(Own::Page { path }) = Own::of(request.path) {
            return self.page(&asked, path, request.query, &admitted);
        }
        let passed = match admitted {
            Ok(passed) => passed,
            // The door refused an unknown token: the key of the hooks admits the path of a hook
            // after it (`hook_key.rs`, What it admits).
            Err(ErrorCode::TokenRefused) => {
                return match self.by_the_hook_key(request.method, request.path, request.headers) {
                    Some(harness) => self.hook_by_key(harness, request, origin),
                    None => Served::Whole(server::refuse(ErrorCode::TokenRefused)),
                };
            }
            Err(code) => return Served::Whole(server::refuse(code)),
        };
        if let Some(own) = Own::of(passed.path()) {
            if let Err(code) = self.token_of_api_json(request.headers) {
                return Served::Whole(server::refuse(code));
            }
            return match own {
                Own::Hook { harness } => self.hook(
                    passed.method(),
                    harness,
                    &Source::Hook,
                    request,
                    None,
                    origin,
                ),
                Own::StatusLine { harness } => self.hook(
                    passed.method(),
                    harness,
                    &Source::StatusLine,
                    request,
                    None,
                    origin,
                ),
                Own::Telemetry { harness, signal } => {
                    self.telemetry(passed.method(), harness, signal, request)
                }
                Own::Stop => stop(passed.method(), request.query),
                Own::HookKey => self.give_hook_key(passed.method(), request.query, request.body),
                Own::Code => Served::Whole(self.opened.answer(
                    passed.method(),
                    request.query,
                    request.body,
                )),
                Own::Steer { turn } => {
                    self.steer(passed.method(), turn, request.query, request.body)
                }
                Own::Over => self.over(passed.method(), request.query, request.body, origin),
                Own::Page { .. } => unreachable!("a page is served before the door's answer"),
            };
        }
        let at = self.clock.now();
        // The answer reads the projections under their lock, and its cursor is the position that
        // they reflect. A handle of their own leaves the door of the hub free to change.
        self.has_the_turn();
        let followers = Arc::clone(&self.followers);
        let followers = lock(&followers);
        let cursor = self.cursor_at(followers.at());
        let mut call = call.filter(|_| request.method == "GET");
        let looking = looking_by(call.as_deref(), self.fold.as_ref());
        let rows = rows_by(self.rows.as_ref(), &self.reader, looking.as_ref());
        let beside = Beside::of(&followers, &self.routing, self.home.as_deref(), rows);
        let projected = Projected {
            rows,
            ..projected(
                &followers,
                &self.projects,
                &self.world,
                self.installation.node,
                at,
                &beside,
            )
        };
        let (world, projects) = (&self.world, &self.projects);
        let lines = (self.placing.as_ref())
            .map(|placing| move |stands: &files::Stands| placing.lines(world, projects, stands));
        let views: &dyn Views = match &self.stand_in {
            Some(stand_in) => stand_in.as_ref(),
            None => &projected,
        };
        let state = State {
            installation: &self.installation,
            views,
            reader: &self.reader,
            store: self.reader.store(),
            cursor: &cursor,
            at,
        };
        let entropy = &self.entropy;
        let mut draw = || draw_32(entropy.as_ref());
        let reached = passed.clone().reach();
        let asking = Asking {
            passed,
            query: request.query,
            headers: request.headers,
            body: request.body,
        };
        if let Some((serve, route)) = self.served_by(&reached) {
            let by_steer = !serve.stands(false) || launch::needs_setting(route);
            let actor = match &reached {
                Reached::Credential { actor, .. } => Some(actor),
                _ => None,
            };
            let reply = serve.answer(
                asking,
                &Serving {
                    state: &state,
                    actor,
                    sender: match origin {
                        Origin::Posted(.., sender) => sender,
                        Origin::Spooled(..) | Origin::Waited(..) => &UNASKED,
                    },
                    tasks: projected.tasks,
                    moves: self
                        .checkouts
                        .as_ref()
                        .and_then(|checkouts| checkouts.moves()),
                    inbox: Shown {
                        inbox: one_of(&followers),
                        facts: facts_of(&projected),
                        standing: &self.standing,
                        confirming: self.confirming.now(),
                        sanitizer: &self.sanitizer,
                        entropy: &self.entropy,
                        sends: self.sends.as_ref(),
                        falls: origin.laid().and_then(|laid| laid.falls()),
                    },
                    budgets: setting::Shown {
                        told: one_of(&followers),
                        placed: self.placing.as_ref().zip(lines.as_ref()).map(
                            |(placing, lines)| setting::Placed {
                                grounds: placing.grounds.as_ref(),
                                lines,
                                unlearned: placing.unlearned.as_ref(),
                            },
                        ),
                    },
                    losses: &self.losses,
                },
            );
            let asks = looking.map(RowsOfCall::missed).unwrap_or_default();
            drop(followers);
            if call.is_some_and(|call| call.wants(self.fold.as_ref(), asks)) {
                return Served::Whole(server::refuse(ErrorCode::Internal));
            }
            return match reply {
                Reply::Whole(answer) if once::ACTS.contains(&route.id) => {
                    let conflict = server::refuse(ErrorCode::CommandConflict);
                    self.command(
                        request,
                        route.id,
                        Command::refused(answer, conflict),
                        origin,
                        by_steer,
                    )
                }
                Reply::Whole(answer) => Served::Whole(answer),
                Reply::Command(command) => {
                    self.command(request, route.id, command, origin, by_steer)
                }
                Reply::Aside(aside) => Served::Aside(aside, self.room.of(route.id)),
                Reply::Reading(reading) => Served::Reading(reading, self.room.of(route.id)),
                Reply::Working(working) => self.working(request, route.id, working, by_steer),
            };
        }
        let answered = server::answer(asking, &state, &mut self.door, &mut draw);
        let asks = looking.map(RowsOfCall::missed).unwrap_or_default();
        if (call.as_mut()).is_some_and(|call| call.wants(self.fold.as_ref(), asks)) {
            return Served::Whole(server::refuse(ErrorCode::Internal));
        }
        match answered {
            Answered::Whole(answer) => {
                // The one route that takes a code gave a credential for it.
                if matches!(reached, Reached::Code { .. }) && answer.status == 200 {
                    self.opened.note(request.body);
                }
                Served::Whole(self.naming_the_served(&reached, answer, &followers))
            }
            Answered::Stream(stream) => Served::Stream(stream),
            Answered::List(listing) => Served::List(listing),
        }
    }

    /// The `Serve` that answers what `reached` reaches (`served.rs`), and its route: the one that names
    /// its resource, where the server of phase 1 does not serve that resource or a test handed it to a
    /// `Serve`. A command of a session is answered by the part that holds the sessions, once it runs, as is a
    /// resource that this part names, and the other routes of the sessions stay the server's. A message of an agent needs the setting
    /// steer as those commands do, and is none of them. `None` for any other route, and where
    /// no `Serve` names it that stands with the setting steer as it is.
    fn served_by(&self, reached: &Reached<'_>) -> Option<(&dyn Serve, &'static Route)> {
        let (Reached::Credential { route, .. } | Reached::Code { route, .. }) = reached else {
            return None;
        };
        if let (Reached::Credential { .. }, Some(steered)) = (reached, &self.steered)
            && launch::COMMANDS.contains(&route.id)
            && route.id != launch::MESSAGE
        {
            return Some((steered.as_ref(), *route));
        }
        let resource = &route.resource;
        if server::SERVES.contains(resource) && !self.handed.contains(resource) {
            return None;
        }
        self.serves
            .iter()
            .chain(&self.steered)
            .filter(|serve| serve.stands(self.door.steer))
            .find(|serve| serve.resources().contains(resource))
            .map(|serve| (serve.as_ref(), *route))
    }

    /// Whether `reached` is a route that no process of a session may read: every read that the daemon serves
    /// and that [`TOLD_TO_A_SESSION`] does not name, and what the `Serve` that answers it says is the person's
    /// (`parts.rs`, `Serve::the_persons`). A route that asks who sent the request judges that itself, and one that
    /// nothing serves is answered so to everybody.
    fn is_the_persons(&self, reached: &Reached<'_>) -> bool {
        let Reached::Credential { route, .. } = reached else {
            return false;
        };
        let serve = self.served_by(reached).map(|(serve, _)| serve);
        if serve.is_some_and(|serve| serve.the_persons(route.id)) {
            return true;
        }
        let is_served = serve.is_some() || server::SERVES.contains(&route.resource);
        is_served
            && route.method == Method::Get
            && !serve.is_some_and(|serve| serve.asks_sender(route.id))
            && !TOLD_TO_A_SESSION.contains(&route.id)
    }

    /// `GET /v1/installation`, once the server answered it `200`, names beside the resources of
    /// the server of phase 1 the resource of every `Serve` (`parts::serves`), so that a block that
    /// adds its line there is named with no other change. It says since when the sanitizer of the home is
    /// closed, where it is (`through.rs`), and names the secrets that wait to be rotated (`to_rotate.rs`) and
    /// the sessions that wait for their folder (`waits.rs`), which are in no list before that answers. One look
    /// at the vault, taken before the lock of the hub, serves the first and the last (`Doors::asks`). Any other
    /// answer is the server's.
    fn naming_the_served(
        &self,
        reached: &Reached<'_>,
        answer: Answer,
        followers: &Followers,
    ) -> Answer {
        let installation =
            matches!(reached, Reached::Credential { route, .. } if route.id == "installation.get");
        if !installation || answer.status != 200 {
            return answer;
        }
        let beside: Vec<Resource> = self
            .serves
            .iter()
            .chain(&self.steered)
            .filter(|serve| serve.stands(self.door.steer))
            .flat_map(|serve| serve.resources().iter().copied())
            .collect();
        let (known, closed) = self.says.found();
        let waits = self.folders.as_ref();
        let waits = waits.and_then(|folders| folders.to_the_person(known.as_ref()));
        let rotate = one_of::<ToRotate>(followers).told();
        let is_said = closed.is_some() || rotate.is_some();
        let sanitizer = is_said.then_some(SanitizerState { closed, rotate });
        let unknown = self.standing.unknown_events();
        server::installation_beside(&self.installation, &beside, sanitizer, waits, unknown)
    }

    /// Hands the job of `command` to the writer of the store ([`Hub::command_of`]) with what was read ahead
    /// for the request, which `origin` has. A command without its id is answered at once, and one whose id is
    /// that of a command under way by that one ([`Hub::behind`]).
    fn command(
        &mut self,
        request: &Request<'_>,
        route: &'static str,
        command: Command,
        origin: Origin<'_>,
        by_steer: bool,
    ) -> Served {
        let named = match commanding(request, route, by_steer) {
            Ok(named) => named,
            Err(refused) => return Served::Whole(refused),
        };
        match self.underway.knows(named.id, named.sent) {
            Some(earlier) => self.behind(earlier, route, command.conflict),
            None => self.command_of(named, command, origin.laid().cloned()),
        }
    }

    /// What a command is served whose id is under way (`served.rs`, Work before a command): the wait for the
    /// first where it is the same command, or else `conflict`.
    fn behind(&self, earlier: Earlier, route: &'static str, conflict: Answer) -> Served {
        match earlier {
            Earlier::Same(first) => Served::Behind(first, self.works.of(route)),
            Earlier::Other => Served::Whole(conflict),
        }
    }

    /// Judges the id of a command with work before it (`served.rs`, Work before a command): the work for
    /// the socket to run, the answer to a command that came before, or the wait for one under way.
    fn working(
        &mut self,
        request: &Request<'_>,
        route: &'static str,
        Working {
            work,
            judged,
            conflict,
        }: Working,
        by_steer: bool,
    ) -> Served {
        let named = match commanding(request, route, by_steer) {
            Ok(named) => named,
            Err(refused) => return Served::Whole(refused),
        };
        // It is taken off those under way once the ledger holds what it decided, so it is asked first.
        let under = match self.underway.begin(named.id, named.sent) {
            Ok(under) => under,
            Err(earlier) => return self.behind(earlier, route, conflict),
        };
        let found = lock(&self.commands).find(named.id, named.sent, self.clock.now());
        if found != Found::New {
            // The answer waits until what the first wrote is kept, as that to any command does. The job
            // runs only where that was rolled back meanwhile.
            let gone =
                |_: &mut dyn Deciding| Err(StoreError::new("the first command was not kept"));
            return self.command_of(named, Command::deciding(gone, conflict), None);
        }
        Served::Working(Box::new(Works {
            named,
            work,
            judged,
            conflict,
            room: self.works.of(route),
            under,
        }))
    }

    /// The refusal of a command whose work ran meanwhile, before its job is handed over (`served.rs`, Work
    /// before a command), given `whose` the system says now that its connection is: the door does not
    /// pass it any more, its route is not served any more as the setting went off, or it is a session's by
    /// now, and the person's by the first judgement, `sender` where its route asks who sent it.
    pub(super) fn refused_since(
        &self,
        asked: &Asked<'_>,
        body: &[u8],
        whose: Whose,
        sender: &Sender,
    ) -> Option<Answer> {
        let reached = match admit(&self.door, asked) {
            Ok(passed) => passed.reach(),
            Err(code) => return Some(server::refuse(code)),
        };
        if self.served_by(&reached).is_none() {
            let says = "The setting that this command needs was switched off while its work ran. Its \
                        event is not written.";
            return Some(refused(ErrorCode::CommandRefused, says));
        }
        // Of any other the first judgement holds: a session that began since is not known to have sent it.
        if !matches!(whose, Whose::Session(..)) {
            return None;
        }
        self.not_the_persons(asked, body, whose).or_else(|| {
            let says =
                "The process that sent this command is a session's. Its event is not written.";
            (*sender == Sender::Person).then(|| refused(ErrorCode::CommandRefused, says))
        })
    }

    /// Hands the job of `command` to the writer of the store, judged first by the ledger of the
    /// commands by its id (`served.rs`, A command): the wait for what it decided, which
    /// [`Hub::answer_kept`] answers `202` once it is kept, or the answer at once where the keeper does not
    /// take the job. The command of a route that acts each time that it runs is judged by the file of the home
    /// as well (`once.rs`). The job places a launch by `laid`, what was read ahead for the request
    /// (`hub/spawned.rs`). One that is taken by the setting steer alone is refused where the person turned steer
    /// off before its job.
    pub(super) fn command_of(
        &mut self,
        named: Commanding,
        command: Command,
        laid: Option<Arc<Laid>>,
    ) -> Served {
        let Commanding {
            id,
            sent,
            route,
            by_steer,
        } = named;
        let at = self.clock.now();
        let Command {
            job,
            conflict,
            refused: refused_at_once,
            mut says,
        } = command;
        let (ledger, settled) = (Arc::clone(&self.commands), Arc::clone(&self.commands));
        let wrote = Arc::new(AtomicBool::new(false));
        let kept_by_this = Arc::clone(&wrote);
        let (viewed, through) = (Arc::clone(&self.viewed), self.through());
        let once = self.once.clone().filter(|_| once::ACTS.contains(&route));
        let is_stop = route == "sessions.stop";
        let drawn = once.as_ref().map(|_| self.entropy.draw());
        // Whether the file says that the command began, with the event that records it once there is one.
        let began: Arc<Mutex<Option<Option<EventId>>>> = Arc::default();
        let (ends, begins) = (once.clone(), Arc::clone(&began));
        let (unwritten, unended) = (self.diagnostics.clone(), self.diagnostics.clone());
        let last = LastLook::of(by_steer.then(|| self.withdrawn.clone()));
        let rules = self.rules.clone();
        let (clock, entropy) = (Arc::clone(&self.clock), Arc::clone(&self.entropy));
        let (spawned, inbox) = (self.spawned(&through), self.inbox());
        let checkout = self.checkout_of_a_launch();
        let brings = checkout.clone();
        let job = move |writer: &mut S, view: Viewing<S>| {
            let found = lock(&ledger).find(id, sent, at);
            let decided = match found {
                Found::Again(decided, said) => {
                    says = said;
                    decided
                }
                Found::Conflict => Decided::Refused(conflict),
                Found::New if last.finds_it_off() => Decided::Refused(steer_went_off()),
                Found::New => {
                    if let Some((once, drawn)) = once.zip(drawn) {
                        // Where nobody knows, the code is that of a write whose end is not known.
                        let unknown =
                            |says: &str| Decided::Refused(refused(ErrorCode::Internal, says));
                        let unsaid = || unknown(once::UNSAID);
                        let before = match once.before(id, &sent, at) {
                            Before::New => None,
                            Before::Conflict => Some(Decided::Refused(conflict)),
                            Before::Unsaid => Some(unsaid()),
                            Before::NotWhole(to) if to > at => {
                                Some(unknown(&format!("{} {to}.", once::NOT_YET)))
                            }
                            Before::NotWhole(to) | Before::Lost(to) => {
                                Some(unknown(&format!("{} {to}.", once::NOT_WHOLE)))
                            }
                            Before::Unread => Some(unknown(once::UNREAD)),
                            Before::Ahead => Some(Decided::Refused(refused(
                                ErrorCode::CommandRefused,
                                &format!("{} {at}.", once::MADE_AHEAD),
                            ))),
                            Before::Took(event) => {
                                let mut stands = Ok(None);
                                view(writer, &mut |reader| {
                                    stands = reader.get(uuid::Uuid::from_bytes(*event.as_bytes()))
                                });
                                Some(stands?.map_or_else(unsaid, |stored| Decided::Recorded {
                                    event,
                                    at: stored.position,
                                }))
                            }
                        };
                        if let Some(decided) = before {
                            return Ok(Took::Command { id, decided, says });
                        }
                        let written = if refused_at_once {
                            Ok(())
                        } else {
                            drawn
                                .map_err(io::Error::other)
                                .and_then(|drawn| once.begins(id, &sent, at, drawn))
                        };
                        if let Err(why) = written {
                            unwritten.say(format!(
                                "hive daemon: the command {} was refused, since the file {} does not take it: {why}",
                                id.0,
                                once::FILE
                            ));
                            let mut words = once::NOT_WRITTEN.to_owned();
                            if is_stop {
                                words = format!("{words} {}", once::STOP_BY_HAND);
                            }
                            let decided =
                                Decided::Refused(refused(ErrorCode::CommandRefused, &words));
                            return Ok(Took::Command { id, decided, says });
                        }
                        if !refused_at_once {
                            *lock(&begins) = Some(None);
                        }
                    }
                    let made: (&dyn Clock, &dyn Entropy) = (clock.as_ref(), entropy.as_ref());
                    let mut decides = Decides {
                        on: On {
                            writer,
                            view,
                            through: &through,
                        },
                        viewed: &viewed,
                        spawned: spawned.as_ref(),
                        rules: rules.as_deref(),
                        made,
                        laid,
                        switched: inbox.as_ref(),
                        last: &last,
                        place: None,
                    };
                    let decided = job(&mut decides);
                    // It came to the log after the turn off and was not let to it. The store takes back whatever
                    // the job did there, and nothing of it is left anywhere else.
                    if last.refused() {
                        if let Some(spawned) = &spawned {
                            spawned.refuses();
                        }
                        return Err(StoreError::new(WentOff));
                    }
                    let decided = decided?;
                    brings.is_of(decides.launches_by(&decided));
                    // What was held for a launch that a later check refused is given back.
                    if let (Decided::Refused(_), Some(spawned)) = (&decided, &spawned) {
                        spawned.refuses();
                    }
                    if let (Decided::Recorded { event, .. }, Some(began)) =
                        (&decided, lock(&begins).as_mut())
                    {
                        *began = Some(*event);
                    }
                    if !refused_at_once {
                        lock(&ledger).keep(id, sent, (decided.clone(), says.clone()), at);
                        kept_by_this.store(true, Ordering::Release);
                    }
                    decided
                }
            };
            Ok(Took::Command { id, decided, says })
        };
        // A write that is not kept leaves no answer under its id. What is held for a launch stays, as the log may
        // have it all the same (`hub/spawned.rs`).
        let settle = move |kept: bool| {
            // The event is named also where the store does not say that it kept it: the next start may find
            // it in the log all the same, and whoever reads the line asks the log.
            if let (Some(once), Some(event)) = (ends, lock(&began).take())
                && let Err(why) = once.ends(id, event)
            {
                let from = if once.writes_again() {
                    "The daemon tries again within a minute, and after a restart before that"
                } else {
                    "From the next start on"
                };
                unended.say(format!(
                    "hive daemon: the file {} does not take what became of the command {}. {from} it is not known whether the command was done: {why}",
                    once::FILE,
                    id.0
                ));
            }
            if !kept && wrote.load(Ordering::Acquire) {
                lock(&settled).forget(id, at);
            }
            checkout.settles(kept);
        };
        // A command is answered `202` once what it decided is kept, so it waits for the sync.
        match self.hand_off_settled(job, settle, Durability::Synced) {
            Ok(waiting) => Served::Waits(waiting),
            Err(not) => Served::Whole(not_written(&not)),
        }
    }

    /// The checkout that the launch of a job may bring, for the job and for what settles it.
    fn checkout_of_a_launch(&self) -> OfALaunch {
        OfALaunch {
            tried: Arc::default(),
            checkouts: self.checkouts.clone(),
            diagnostics: self.diagnostics.clone(),
        }
    }

    /// Hands the next step of a read that needs bodies to the writer of the store, which alone reads
    /// them (`served.rs`, A read of bodies): the wait for it, whose [`Kept::read`] gives the read back.
    ///
    /// # Errors
    ///
    /// Why the keeper took no job.
    pub fn read_on(&mut self, mut reading: Box<dyn Reading>) -> Result<Waiting, NotWritten> {
        let job = move |writer: &mut S, _view: Viewing<S>| {
            let more = served::step(reading.as_mut(), writer);
            Ok(Took::Read(reading, more))
        };
        // It writes nothing, so it waits for no sync, nothing of the log is read after it, and what a
        // part hands need not give way to it.
        let waiting = self.hand_off_counted(job, |_| {}, Durability::Written, false)?;
        Ok(Waiting {
            ahead: None,
            ..waiting
        })
    }

    /// Hands `job` of a part to the writer of the store (`served.rs`, A part that writes): the
    /// wait for it, which [`Hub::written`] takes back once it is kept.
    ///
    /// # Errors
    ///
    /// Why the keeper took no job.
    pub fn write(&mut self, job: PartJob) -> Result<Waiting, NotWritten> {
        let through = self.through();
        self.hand_off(move |writer: &mut S, view: Viewing<S>| {
            job(&mut On {
                writer,
                view,
                through: &through,
            })?;
            Ok(Took::Written)
        })
    }

    /// How many events of the log are lost that something waits for, as the installation says it.
    pub fn unknown_events(&self) -> Option<NonZeroU32> {
        self.standing.unknown_events()
    }

    /// Runs `look` with what the daemon shows now, as a route that reads is given it: with the rows of the folded
    /// groups that were read before the call (`fold/ready.rs`).
    ///
    /// # Errors
    ///
    /// What is to be read before the next call, where `look` asked for other rows. What it was shown was not whole
    /// then.
    pub fn shows(&self, ready: Ready, look: &mut Sees<'_>) -> Result<(), Box<Wanted>> {
        let mut call = Call::with(ready);
        let at = self.clock.now();
        let followers = self.projections();
        let looking = looking_by(Some(&call), self.fold.as_ref());
        let rows = rows_by(self.rows.as_ref(), &self.reader, looking.as_ref());
        let beside = Beside::of(&followers, &self.routing, self.home.as_deref(), rows);
        let here = self.installation.node;
        let projected = Projected {
            rows,
            ..projected(&followers, &self.projects, &self.world, here, at, &beside)
        };
        look(&projected, &facts_of(&projected), one_of(&followers));
        let asks = looking.map(RowsOfCall::missed).unwrap_or_default();
        call.wants(self.fold.as_ref(), asks);
        (call.wanted()).map_or(Ok(()), |wanted| Err(Box::new(wanted)))
    }

    /// Hands `job` of a part to the writer of the store as the job of a command (`served.rs`, A part that
    /// decides): the wait for it, which [`Hub::decided`] takes back once it is kept. It decides nothing
    /// where the person turned steer off before it acted (`steered.rs`, What a turn off waits for).
    ///
    /// # Errors
    ///
    /// Why the keeper took no job.
    pub fn decide(&mut self, job: Job) -> Result<Waiting, NotWritten> {
        let (viewed, through) = (Arc::clone(&self.viewed), self.through());
        let (spawned, inbox) = (self.spawned(&through), self.inbox());
        let (steer, last) = (self.door.steer, LastLook::of(Some(self.withdrawn.clone())));
        let rules = self.rules.clone();
        let (clock, entropy) = (Arc::clone(&self.clock), Arc::clone(&self.entropy));
        let checkout = self.checkout_of_a_launch();
        let brings = checkout.clone();
        let job = move |writer: &mut S, view: Viewing<S>| {
            if !steer || last.finds_it_off() {
                return Ok(Took::Decided(Decided::Refused(steer_went_off())));
            }
            let mut decides = Decides {
                on: On {
                    writer,
                    view,
                    through: &through,
                },
                viewed: &viewed,
                spawned: spawned.as_ref(),
                rules: rules.as_deref(),
                made: (clock.as_ref(), entropy.as_ref()),
                laid: None,
                switched: inbox.as_ref(),
                last: &last,
                place: None,
            };
            let decided = job(&mut decides);
            // As of a command: the store takes back what the job did there, and nothing of it is left.
            if last.refused() {
                if let Some(spawned) = &spawned {
                    spawned.refuses();
                }
                return Err(StoreError::new(WentOff));
            }
            let decided = decided?;
            brings.is_of(decides.launches_by(&decided));
            if let (Decided::Refused(_), Some(spawned)) = (&decided, &spawned) {
                spawned.refuses();
            }
            Ok(Took::Decided(decided))
        };
        let settle = move |kept: bool| checkout.settles(kept);
        self.hand_off_settled(job, settle, Durability::Synced)
    }

    /// Brings the projections up to the job of a part that decided, once it is kept, and gives what it
    /// decided. It may have started a session, which a pass of shadow mode decides, as after a command.
    ///
    /// # Errors
    ///
    /// Why what it wrote is not kept.
    pub fn decided(&mut self, kept: Kept) -> Result<Decided, NotWritten> {
        match self.follow_kept(kept) {
            Ok(Took::Decided(decided)) => {
                self.want_shadow();
                Ok(decided)
            }
            Ok(_) => Err(NotWritten::Lost),
            Err(NotWritten::Store(error)) if WentOff::is(&error) => {
                Ok(Decided::Refused(steer_went_off()))
            }
            Err(not) => Err(not),
        }
    }

    /// Brings the projections up to the write of a part, once its job is kept.
    ///
    /// # Errors
    ///
    /// Why what it wrote is not kept.
    pub fn written(&mut self, kept: Kept) -> Result<(), NotWritten> {
        self.follow_kept(kept).map(drop)
    }

    /// Asks for a pass of the writer of shadow mode after inputs that a part handed ([`Hub::hand`])
    /// and that were kept, as a kept job of a hook asks: what they wrote may start a session, which
    /// the pass decides with no start of the daemon again (`router.rs`, The writer of shadow mode).
    /// A part asks once after a run of inputs, as the importer of transcripts asks once after a
    /// tick that handed some, and not once for each input (`served.rs`, A part that hands an
    /// input).
    pub fn ask_shadow(&mut self) {
        self.want_shadow();
    }

    /// Hands the input of a part to the adapter of its harness on the writer of the store
    /// (`served.rs`, A part that hands an input), as the job of a hook hands its input: over the
    /// tree and what stands open as the writer sees them, by `reading`, which its caller took off the
    /// lock of the hub ([`Hub::doors`]), with the clock and the source of randomness of the daemon, and filed by the folders that declare a project as they stand
    /// when the job is handed off. What the part adds is appended after the events of the adapter,
    /// in the same batch. It gives the wait for the job, which [`Hub::written`] takes back once it
    /// is kept, and where the job leaves what the adapter gave. The job is not counted among the
    /// jobs in flight, to which it gives way, and its batch asks only to be written where it holds
    /// an input, and for the sync where it holds none (`served.rs`, A part that hands an input).
    ///
    /// # Errors
    ///
    /// Why the keeper took no job, or that no adapter of the hub reads the harness.
    pub fn hand(
        &mut self,
        handing: Handing,
        reading: AsRead,
    ) -> Result<(Waiting, Gave), NotWritten> {
        let Handing {
            harness,
            source,
            bytes,
            file,
            resume,
            adding,
        } = handing;
        // An input asks only to be written, as a hook does: a crash of the node before the sync
        // loses its events and the progress in its batch together, and the part is read again.
        // A batch with no input, as a progress alone, asks for the sync.
        let durability = if bytes.is_empty() {
            Durability::Synced
        } else {
            Durability::Written
        };
        let Some(adapter) = self
            .adapters
            .iter()
            .find(|adapter| adapter.declaration().harness.as_str() == harness)
            .cloned()
        else {
            return Err(NotWritten::Store(StoreError::new(format!(
                "no adapter of the daemon reads the harness {harness}"
            ))));
        };
        let (through, masked) = reading.into_parts();
        let withheld = masked.as_ref().and_then(|masked| masked.withheld.as_ref());
        let withheld = withheld.map(|withheld| withheld_line(&harness, withheld));
        let through = through
            .resolving(&self.resolve)
            .beside(file)
            .seeing(self.picture());
        let asks = through.clone();
        let part = self.folders.clone().map(waiting::InItsJob::new);
        let taken = part.clone();
        let taking = Taking::of(None, (&self.clock, &self.entropy), through);
        let declarations = Arc::clone(&self.declarations);
        let checkouts = self.checkouts.clone();
        let (node, person) = (self.installation.node, self.installation.person);
        let (ingest, viewed) = (self.ingest, Arc::clone(&self.viewed));
        let inbox = self.inbox();
        let gave: Gave = Arc::default();
        let giving = Arc::clone(&gave);
        let back = self.back();
        let diagnostics = self.diagnostics.clone();
        // A part that is left comes again, so it is said of the one that was taken.
        let settle = fold::Back::settle(back.as_ref(), move |is_taken| {
            if let Some(line) = withheld.filter(|_| is_taken) {
                diagnostics.say(line);
            }
            if let Some(part) = taken.filter(|_| is_taken) {
                part.is_taken();
            }
        });
        let (hub_clock, hub_entropy) = (Arc::clone(&self.clock), Arc::clone(&self.entropy));
        let launches = self.launches.now();
        let job = move |writer: &mut S, view: Viewing<S>| {
            let mut viewed = viewed.lock().unwrap_or_else(PoisonError::into_inner);
            viewed.catch_up(writer, view)?;
            let mut taking = taking;
            let read = masked.as_ref().map_or(&bytes[..], |masked| &masked.text);
            let input = |bytes| match &resume {
                Some(resume) => Input::resumed(&source, bytes, resume),
                None => Input::new(&source, bytes),
            };
            let mut brought = false;
            let mut observed = loop {
                let (clock, entropy) = taking.sources();
                let known = KnownSessions {
                    tree: &viewed.tree,
                    open: &viewed.open,
                    at: clock.now(),
                    hiding: None,
                    beside: None,
                    launched: Some(LaunchedOf::new(
                        &adapter.declaration().harness,
                        launches.as_deref(),
                    )),
                };
                let cx = Cx::new(node, clock, entropy, &known).with_person(Some(person));
                let observed = adapter.observe(input(read), &cx).map_err(StoreError::new)?;
                // A group that folded and that the input names comes back into the writer's tree
                // before the input is taken, which is then observed again, as for a hook
                // (`fold.rs`, one door back).
                if let (Some(back), false) = (&back, brought) {
                    brought = true;
                    if back.door(&mut viewed, writer, view, &observed.events)? {
                        taking.again(None, &hub_clock, &hub_entropy);
                        continue;
                    }
                }
                break observed;
            };
            if masked.is_some() {
                let sources = Drawn::of(None, &hub_clock, &hub_entropy);
                as_it_came(
                    &mut observed,
                    &mut taking,
                    (adapter.as_ref(), input(&bytes)),
                    &sources,
                    &viewed,
                    (node, person),
                    launches.as_deref(),
                );
            }
            let mut events = observed.events.clone();
            let searched = (&taking.through, (&bytes[..], read));
            reported(
                inbox.as_ref(),
                &mut events,
                observed.asked.clone(),
                searched,
                writer,
            )?;
            let (clock, entropy) = taking.sources();
            for data in adding(&observed)? {
                let id = draw(clock, entropy)
                    .map_err(StoreError::new)?
                    .id(EventId::new);
                let event = Event::new(EventFields {
                    id,
                    at: clock.now(),
                    node,
                    source: Source::Hive,
                    run: None,
                    agent: None,
                    session: None,
                    turn: None,
                    actor: None,
                    data,
                })
                .map_err(StoreError::new)?;
                events.push(event);
            }
            let mut asked_in: Vec<SeenSession> =
                observed.seen.iter().cloned().map(seen_of).collect();
            if let Some(part) = &part {
                let of = waiting::Of {
                    tree: &viewed.tree,
                    through: &taking.through,
                    checkouts: checkouts.as_deref(),
                    node,
                    runs: &waiting::runs_of(&observed.events),
                };
                // The lines say when each session began.
                let since = |session| {
                    let own = |event: &&Event| event.session == Some(session);
                    let own = observed.events.iter().filter(own);
                    own.map(|event| event.at).min()
                };
                of.begin(&asked_in, since);
                part.leaves(&bytes, &mut asked_in, &of)?;
            }
            // A session that starts below a checkout has the registry add the checkout before its
            // run is filed, as for a hook (`Checkouts`).
            let declarations = {
                let viewed = &mut *viewed;
                let of = waiting::Of {
                    tree: &viewed.tree,
                    through: &taking.through,
                    checkouts: checkouts.as_deref(),
                    node,
                    runs: &waiting::runs_of(&observed.events),
                };
                declared_below(&of, &asked_in, &mut viewed.asked, declarations)?
            };
            let around = taking.around(declarations.as_ref());
            ingest
                .take_given_of(
                    Some(&adapter.declaration().harness),
                    Handed {
                        events,
                        seen: asked_in.clone(),
                    },
                    &viewed.tree,
                    writer,
                    &around,
                )
                .map_err(not_taken)?;
            // What the inbox raises and what falls due, after the events of the input
            // (`inbox.rs`), as in the job of a hook: a part that hands an input in which a session
            // asks for a permission has its item raised in the same job.
            inboxed(
                inbox.as_ref(),
                &mut viewed,
                writer,
                view,
                (ingest, node),
                &around,
                (None, (&taking.through, &asked_in), None),
            )?;
            *lock(&giving) = Some(observed);
            Ok(Took::Written)
        };
        let job = on_what_is_known(&asks, job);
        Ok((self.hand_off_counted(job, settle, durability, false)?, gave))
    }

    /// The rules that the daemon keeps, which it gave the hub at the start, or `None` for a hub
    /// without a list.
    pub fn rules(&self) -> Option<Arc<Rules>> {
        self.rules.clone()
    }

    /// Hands what the control of a part made of one line of a session of `harness` to the ingest
    /// on the writer of the store (`served.rs`, A part that controls sessions), filed as the events
    /// of an input that a part hands are filed ([`Hub::hand`]), with the words of each request for a
    /// permission and the item that asks the person. It gives the wait for the job, which
    /// [`Hub::written`] takes back once it is kept. The batch asks only to be written, as that of a
    /// hook: a crash of the node loses it together with what came after it, and the stream is read
    /// again from its start. The events pass the door by which the line was `read`, as those of a hook, and
    /// that of the hub's own jobs where none is given.
    ///
    /// # Errors
    ///
    /// Why the keeper took no job.
    pub fn take(
        &mut self,
        harness: &HarnessName,
        mut observed: Observed,
        read: Option<LineRead>,
    ) -> Result<Waiting, NotWritten> {
        let harness = harness.clone();
        let (through, withheld) = read.map_or_else(|| (self.through(), None), LineRead::into_parts);
        if let Some(withheld) = withheld {
            self.diagnostics
                .say(withheld_line(harness.as_str(), &withheld));
        }
        // The harness that Hive started says its own folder, as a hook does.
        let through = through
            .resolving(&self.resolve)
            .seeing(self.picture())
            .of_a_session();
        let (asks, goes_by) = (through.clone(), self.folders.is_some());
        let taking = Taking::of(None, (&self.clock, &self.entropy), through);
        let declarations = Arc::clone(&self.declarations);
        let checkouts = self.checkouts.clone();
        let node = self.installation.node;
        let (ingest, viewed) = (self.ingest, Arc::clone(&self.viewed));
        let inbox = self.inbox();
        let back = self.back();
        let settle = fold::Back::settle(back.as_ref(), |_| {});
        let job = move |writer: &mut S, view: Viewing<S>| {
            let mut viewed = viewed.lock().unwrap_or_else(PoisonError::into_inner);
            viewed.catch_up(writer, view)?;
            // A group that folded and that the events name comes back into the writer's tree before
            // they are taken (`fold.rs`, one door back). They were observed before the job, and
            // their ids are those that the harness's own ids derive, so what the store holds
            // already is taken once.
            if let Some(back) = &back {
                back.door(&mut viewed, writer, view, &observed.events)?;
            }
            // What the session asks to do in a request goes with it, for the person to read before they
            // answer, as for a hook.
            let asked = std::mem::take(&mut observed.asked);
            // The line does not come with what was made of it, so its words are searched here, on the writer.
            let searched = (&taking.through, (&[][..], &[][..]));
            reported(
                inbox.as_ref(),
                &mut observed.events,
                asked,
                searched,
                writer,
            )?;
            let mut seen: Vec<SeenSession> = observed.seen.iter().cloned().map(seen_of).collect();
            if goes_by {
                // The launch opened its run, so nothing of it waits.
                let of = waiting::Of {
                    tree: &viewed.tree,
                    through: &taking.through,
                    checkouts: checkouts.as_deref(),
                    node,
                    runs: &waiting::runs_of(&observed.events),
                };
                waiting::goes_on(&mut seen, &of);
            }
            let declarations = {
                let viewed = &mut *viewed;
                let of = waiting::Of {
                    tree: &viewed.tree,
                    through: &taking.through,
                    checkouts: checkouts.as_deref(),
                    node,
                    runs: &waiting::runs_of(&observed.events),
                };
                declared_below(&of, &seen, &mut viewed.asked, declarations)?
            };
            let around = taking.around(declarations.as_ref());
            ingest
                .take_given_of(
                    Some(&harness),
                    Handed {
                        events: observed.events,
                        seen: seen.clone(),
                    },
                    &viewed.tree,
                    writer,
                    &around,
                )
                .map_err(not_taken)?;
            // The item of a request is raised in the job that writes the request: a session that waits
            // for its answer has no later hook that would raise it.
            inboxed(
                inbox.as_ref(),
                &mut viewed,
                writer,
                view,
                (ingest, node),
                &around,
                (None, (&taking.through, &seen), None),
            )?;
            Ok(Took::Written)
        };
        let job = on_what_is_known(&asks, job);
        self.hand_off_counted(job, settle, Durability::Written, false)
    }

    /// What an observation of a part's own reads of the daemon now ([`ObservedNow::with`]).
    pub fn now_observed(&self) -> ObservedNow {
        ObservedNow {
            node: self.installation.node,
            person: self.installation.person,
            clock: Arc::clone(&self.clock),
            entropy: Arc::clone(&self.entropy),
            projections: self.projections_apart(),
        }
    }

    /// Takes what looks at the folder and the profiles of a launch before its job.
    pub fn looked_at_by(&mut self, looks: Arc<dyn laid::Looks>) {
        self.looks = Some(looks);
    }

    /// Takes what answers the commands of the sessions that Hive launched.
    pub fn steered_by(&mut self, commands: Box<dyn Serve>) {
        self.steered = Some(commands);
    }

    /// Takes what gives an answer to a permission to the session that asked, in place of what did before,
    /// and hands it those that the log says are to be given (`inbox/send.rs`).
    pub fn answers_into(&mut self, sessions: Arc<dyn HeldSessions>) {
        match &mut self.sends {
            Some(sends) => sends.now_into(sessions),
            None => self.sends = Some(Sends::new(sessions)),
        }
        self.give_answers(true);
    }

    /// The jobs of the hub that the keeper holds, to which an input of a part gives way.
    pub fn flight(&self) -> Arc<Flight> {
        Arc::clone(&self.flight)
    }

    /// The clock of the daemon, which a part is given at its start (`parts.rs`).
    pub fn clock(&self) -> Arc<dyn Clock> {
        Arc::clone(&self.clock)
    }

    /// Serves `serve` beside those of `parts::serves`.
    #[cfg(test)]
    pub(crate) fn serving_resource(&mut self, serve: Box<dyn Serve>) {
        self.serves.push(serve);
    }

    /// Serves `serve` in place of the server of phase 1, for the routes of the resources that it
    /// names: the tests of `served.rs` stand a route of phase 1 in for the route of a command.
    #[cfg(test)]
    pub(crate) fn serving_in_place_of_the_server(&mut self, serve: Box<dyn Serve>) {
        self.handed.extend_from_slice(serve.resources());
        self.serves.insert(0, serve);
    }

    /// What looks at the file of the commands that act and drops the old ones from it (`once.rs`), for the
    /// tick of the ends, off the lock of the hub, as it waits for the disk.
    pub(crate) fn tidies_once(&self) -> Option<impl FnOnce() + Send + use<S>> {
        let once = Arc::clone(self.once.as_ref()?);
        let (now, diagnostics) = (self.clock.now(), self.diagnostics.clone());
        Some(move || {
            if let Some(line) = once.tidies(now) {
                diagnostics.say(line);
            }
        })
    }

    /// Takes the commands of a session from now on, as with the setting steer on.
    #[cfg(test)]
    pub(crate) fn steered(&mut self) {
        self.door.steer = true;
    }

    /// The rule of a path of the daemon's own, after the door passed its request: the credential of
    /// the request is the token of `api.json`, or the path is refused `403 token_needed`, as a
    /// route that takes that token alone refuses the credential of a page (the module doc of
    /// `paths.rs`).
    fn token_of_api_json(&self, headers: &[(&str, &str)]) -> Result<(), ErrorCode> {
        token_of_api_json(&self.own, &self.door, headers)
    }

    /// The harnesses against which the system is asked whose a request with the body `body` is, where
    /// the request is for what only the person does or reads and does not carry the credential of a
    /// page, or is asked about with that credential too (`Persons::asked_of_a_page`), or `None` for any
    /// other request (`inbox/sender.rs`), and for one that hands in a code that does not wait to be
    /// used, which its route refuses. A request to a route that asks who sent it is asked about with
    /// either credential ([`Hub::asks_sender`]). The socket asks the system outside the lock of the hub,
    /// and hands what it said to [`Hub::not_the_persons`] and to [`Hub::sender`].
    pub fn asks_whose(&self, asked: &Asked<'_>, body: &[u8]) -> Option<Vec<(SessionId, Held)>> {
        let passed = admit(&self.door, asked).ok()?;
        let persons = self.persons(&passed, Some(body));
        if says_over(&passed) {
            // A page does not say it, and its request is refused for its credential.
            self.token_of_api_json(asked.headers).ok()?;
        }
        let asks_sender = self.asks_its_sender(&passed);
        if !asks_sender && !persons?.asked_of_a_page() {
            self.token_of_api_json(asked.headers).ok()?;
        }
        if persons == Some(Persons::Page) {
            // Read as its route reads it, so no body is a code there and none here.
            let given: OpenRequest = read_body(body).ok()?;
            // It is used on a copy, so the code still waits for the request that may use it.
            let mut waiting = self.door.codes.clone();
            waiting.redeem(&given.code, self.clock.now()).ok()?;
        }
        Some(self.harnesses())
    }

    /// The processes that count as those of the sessions. Where nothing told of the process of a session, the
    /// records of the keepers are read first: of each that Hive launched and of which something may run, whatever
    /// the log says of it, as one that sent no hook yet or that counts as ended while it runs. Before them comes how
    /// far each launch is: one that is over since has its record by then. A call that takes no projections, as the
    /// turn of steer off, asks of those that Hive launched alone: the records are of no other session.
    fn harnesses(&self) -> Vec<(SessionId, Held)> {
        let launches = self.launches.now();
        let beginning = launches.as_ref().map(|launches| launches.beginning());
        let launched = launches.and_then(|launches| launches.held());
        // Any live session may have sent a request, whatever it is about, and the record of a keeper may name
        // the process of each that Hive launched. So they are asked of every live session, also of one that
        // counts as ended with the system: what comes from there is then found by the climb all the same.
        let live = if self.alone { Vec::new() } else { self.live() };
        let mut watch = lock(&self.watch);
        watch.are_beginning(beginning.unwrap_or_default());
        // One look at the records of the keepers tells of every session that Hive launched.
        if let Some(home) = &self.home
            && watch.needs_the_keepers(&live, launched.as_ref())
        {
            watch.ask_the_keepers(home);
        }
        let harnesses = watch.harnesses();
        if let Some(launched) = &launched {
            watch.says_the_unplaced(launched, &harnesses);
        }
        harnesses
    }

    /// The refusal of a request for what only the person does that is not the person's, given
    /// `whose` the system said that its connection is, or `None` where it is the person's, which its
    /// route then answers. Whose it is comes first, so a session is refused on an item that the view
    /// does not hold as well. A command for the budget of a place that nothing names is about nobody, so it is
    /// answered here, and no route is asked after it: the place may come back before that, and nobody was looked
    /// for of whom its budget is. One that names no id goes on, since its route refuses it whatever it asks.
    pub fn not_the_persons(&self, asked: &Asked<'_>, body: &[u8], whose: Whose) -> Option<Answer> {
        let persons = self.persons(&admit(&self.door, asked).ok()?, Some(body))?;
        let by_a_page = self.token_of_api_json(asked.headers).is_err();
        if by_a_page && !persons.asked_of_a_page() {
            // It is the person's by its credential, and was asked about for its sender alone.
            return None;
        }
        let unheld = self.unheld(persons);
        let is_nowhere = unheld.is_none();
        let unheld = unheld.unwrap_or_default();
        let closed = lock(&self.watch).closed();
        let first = unheld.first().copied();
        let not = if by_a_page {
            sender::not_the_persons_by_a_page(whose, persons, first, closed)
        } else {
            sender::not_the_persons(whose, persons, first, closed)
        };
        if not.is_none() && is_nowhere {
            let id = commanded(asked.headers)?;
            let sent = Sent::of(asked.path, body);
            let found = lock(&self.commands).find(id, sent, self.clock.now());
            return Some(setting::not_there(found));
        }
        let line = if by_a_page {
            sender::not_named(whose, persons)
        } else {
            sender::not_placed(whose, persons)
        };
        if let Some(line) = line.filter(|_| not.is_none()) {
            self.diagnostics.say(line);
        }
        not.map(|not| server::problem(&self.refusal_of(not, &persons, &unheld), &[]))
    }

    /// The words of the refusal `not` of `persons`, while the watch knows no process of `unheld`: the person sees
    /// to all of them at once, and is not sent back for the next one.
    fn refusal_of(&self, not: NotThePersons, persons: &Persons, unheld: &[SessionId]) -> Problem {
        let refusal = match not {
            NotThePersons::StartUnheld(command, _) => {
                sender::start_unheld(command, unheld, self.learns())
            }
            NotThePersons::SteerUnheld(_) => sender::steer_unheld(unheld, self.learns()),
            NotThePersons::ConfirmsUnheld(Confirms::Losses, _) => {
                sender::losses_unheld(unheld, self.learns())
            }
            // No session asked it, and each of them may have written the entry.
            NotThePersons::AskerUnheld(_) if self.is_about_any_session(persons) => {
                sender::allowed_unheld(unheld, self.learns())
            }
            NotThePersons::HeldUnheld(_) => sender::budget_unheld(unheld, self.learns()),
            NotThePersons::DecisionUnheld(_) => sender::decision_unheld(unheld, self.learns()),
            NotThePersons::OrderUnheld(command, _) => {
                sender::order_unheld(command, unheld, self.learns())
            }
            not => not.refuses(),
        };
        self.says_who_waits(refusal, unheld)
    }

    /// How a session of which the watch knows no process comes to be known now: soon and by itself while the
    /// records of the live processes of a harness whose importer runs were not taken in since the start, where
    /// they tell of a process on this system at all, and else by its use (`watch.rs`, The records).
    fn learns(&self) -> Learns {
        let waits = |harness: &str| !self.records_taken.contains(harness);
        if hive_claude::sessions::PROC_START_KNOWN && self.unseen.importers().any(waits) {
            Learns::Soon
        } else {
            Learns::ByUse
        }
    }

    /// Whether a process counts as a session's now that was not among `against`, those that the system
    /// was asked about for `asked` ([`Hub::asks_whose`]): a hook that named it came since, or Hive launched
    /// the session since and its keeper named it. What the system said of a request of that session is then
    /// that no session sent it, while the watch knows the session by now. The records of the keepers are read
    /// again for it, so a session that began in between is not taken for one whose process nobody knows.
    pub fn named_since(&self, asked: &Asked<'_>, against: &[(SessionId, Held)]) -> bool {
        let is_asked = admit(&self.door, asked)
            .is_ok_and(|passed| self.for_the_person(&passed) || self.asks_its_sender(&passed));
        is_asked && (self.harnesses().iter()).any(|named| !against.contains(named))
    }

    /// The live sessions that `persons` is about and of which the watch knows no process, or `None` where
    /// [`Hub::about`] gives none. For a command that starts a session, and for a budget, one that the file
    /// of the home holds under a process that runs is none of them: what comes from there is found by the
    /// climb.
    fn unheld(&self, persons: Persons) -> Option<Vec<SessionId>> {
        let about = self.about(persons)?;
        let watch = lock(&self.watch);
        let held = |about| {
            watch.knows(about) || (persons.judged_as_a_start() && watch.runs_by_the_file(about))
        };
        Some(about.into_iter().filter(|about| !held(*about)).collect())
    }

    /// Who sent a request that passed the door to a route that asks it ([`Hub::asks_sender`]), given
    /// what the system said of its connection, `told`. Unknown for any other request.
    pub fn sender(&self, asked: &Asked<'_>, told: impl Into<holder::Told>) -> Sender {
        let told = told.into();
        if !self.asks_for_a_name(asked) {
            return UNASKED.clone();
        }
        let is_about_them = admit(&self.door, asked).is_ok_and(|passed| says_over(&passed));
        // What a session of which no process is known has to do with it is what the person says.
        let unheld = (!is_about_them).then(|| self.unheld(Persons::Command(Commanded::Launch)));
        let unheld = unheld.flatten().unwrap_or_default();
        let closed = lock(&self.watch).closed();
        let known = Sessions {
            runs: match told.whose {
                Whose::Session(_, process) => self.live_in(process),
                _ => Vec::new(),
            },
            unheld,
            learns: self.learns(),
            closed,
        };
        sender::sender_of(told, self.token_of_api_json(asked.headers).is_err(), known)
    }

    /// Whether a request that passed the door goes to a route that asks who sent it, whose answer writes a
    /// name.
    pub fn asks_for_a_name(&self, asked: &Asked<'_>) -> bool {
        admit(&self.door, asked).is_ok_and(|passed| self.asks_its_sender(&passed))
    }

    /// Whether the answer to `passed` depends on who sent it: a route that asks it ([`Hub::asks_sender`]), or the word of
    /// the person that a session is over (`hub/over.rs`).
    pub fn asks_its_sender(&self, passed: &Passed<'_>) -> bool {
        says_over(passed) || self.asks_sender(&passed.clone().reach())
    }

    /// The live sessions that the process `process` of a harness runs now ([`Watched::run_by`]). One whose
    /// start the tree does not hold yet, or that no hook named ([`Watched::hooked`]), is none that could be
    /// named: where it is the only one there is none, and beside another it leaves both, so that the other is not
    /// named in its place.
    fn live_in(&self, process: u32) -> Vec<SessionId> {
        // One that waits and whose end is among what is kept is over, though the log says nothing of it yet.
        let ended: BTreeSet<SessionId> = self.waits().map_or_else(BTreeSet::new, |waits| {
            let waits = lock(&waits);
            let unended = waits.unended();
            let waiting = waits.waiting().into_iter().map(|one| one.session);
            waiting.filter(|one| !unended.contains(one)).collect()
        });
        let (run_by, known): (Vec<_>, Vec<_>) = {
            let watch = lock(&self.watch);
            let run_by = watch.run_by(process);
            let known =
                (run_by.iter().copied()).filter(|one| watch.told_of(*one) && watch.hooked(*one));
            let known = known.collect();
            (run_by, known)
        };
        let followers = self.projections();
        let tree = tree_of(&followers);
        let runs: Vec<_> = (run_by.into_iter())
            .filter(|session| end_of(tree, *session).is_none() && !ended.contains(session))
            .collect();
        match *runs.as_slice() {
            [one] if done(tree, one) || !known.contains(&one) => Vec::new(),
            _ => runs,
        }
    }

    /// The live sessions that `persons` is about: the one that asked the item, where the view holds
    /// the item and one asked it, the one that a prompt goes to, for a command that starts a session every
    /// one that may have sent it ([`Hub::may_have_sent_it`]), and so for the decision of a proposal and for a command on the order of the
    /// accounts, for a budget each of those whose work it holds or may hold ([`Hub::held_by`]), and for a confirmation every live one, since any of them may
    /// have written the files that it is about. So it is for a turn of the setting steer that turns it on,
    /// which any of them may have sent. A yes to lost events is about none of them while nothing waits for one.
    /// `None` where it is for the budget of a place that nothing in the log or in the files names (`placing/setting.rs`).
    fn about(&self, persons: Persons) -> Option<Vec<SessionId>> {
        if let Persons::Budget(place) = persons {
            // The route refuses a body that does not read, whoever sent it.
            return place.map_or(Some(Vec::new()), |place| self.held_by(place));
        }
        if persons == (Persons::Steer { on: false }) {
            return Some(Vec::new());
        }
        if persons == Persons::Confirms(Confirms::Losses) && self.losses.listed().held == 0 {
            // Nothing waits for the word, so no list is there that it could name: the route refuses it, whoever sent it.
            return Some(Vec::new());
        }
        if persons.judged_as_a_start() {
            return Some(self.may_have_sent_it());
        }
        if self.is_about_any_session(&persons) {
            return Some(self.live());
        }
        let followers = self.projections();
        let session = match persons {
            Persons::Item(item) => {
                let entry = one_of::<Inbox>(&followers).entry(item);
                entry.and_then(|entry| entry.session)
            }
            Persons::Prompt(session) => Some(session),
            Persons::Confirms(_)
            | Persons::Steer { .. }
            | Persons::Command(_)
            | Persons::Budget(_)
            | Persons::Code
            | Persons::Page
            | Persons::Conversation => None,
        };
        let live = session.filter(|session| !done(tree_of(&followers), *session));
        Some(live.into_iter().collect())
    }

    /// Every live session, also one that waits for its folder, of which the log holds nothing ([`Hub::waiting_live`]).
    fn live(&self) -> Vec<SessionId> {
        // They are asked for first: what goes to the log meanwhile is in the projections by the next line.
        let waiting = self.waiting_live();
        let mut live = one_of::<Unended>(&self.projections()).between(None, NonZeroU64::MAX);
        let held: BTreeSet<SessionId> = live.iter().copied().collect();
        live.extend(waiting.into_keys().filter(|one| !held.contains(one)));
        live
    }

    /// The sessions that wait for their folder and may run now, each with the time at which it was heard last, or with none where
    /// what is kept of it does not read (`waits.rs`). One whose harness the ticks found gone is none of them, unless it was heard
    /// since: the log would hold its end.
    fn waiting_live(&self) -> BTreeMap<SessionId, Option<Timestamp>> {
        let Some(waits) = self.waits() else {
            return BTreeMap::new();
        };
        let mut waits = lock(&waits);
        let running = waits.running(self.clock.now());
        let unread: Vec<SessionId> = waits.unread().map(|(session, _)| session).collect();
        drop(waits);
        let watch = lock(&self.watch);
        let is_gone = |session: &SessionId, heard: Timestamp| {
            (self.gone.get(session))
                .is_some_and(|(held, last)| heard <= *last && watch.still(*session, *held))
        };
        let running = running
            .into_iter()
            .filter(|(one, heard)| !is_gone(one, *heard));
        let running = running.map(|(session, heard)| (session, Some(heard)));
        running
            .chain(unread.into_iter().map(|one| (one, None)))
            .collect()
    }

    /// What the drain sets once it took all that waited in the spool: from the next tick on the hour runs after which a session
    /// of the log that nothing sees may end (`unseen.rs`, After a start).
    pub fn spool_taken(&self) -> Arc<AtomicBool> {
        self.unseen.spool()
    }

    /// Those of `sessions` which the log holds, so that nothing of them has to wait for their folder (`hub/waiting.rs`).
    pub fn filed(&self, sessions: impl IntoIterator<Item = SessionId>) -> BTreeSet<SessionId> {
        let followers = self.projections();
        let tree = tree_of(&followers);
        let is_filed = |session: &SessionId| tree.run_and_agent(*session).is_some();
        sessions.into_iter().filter(is_filed).collect()
    }

    /// `refusal`, with what the person can do now about each of `sessions`, which are in its way: of which of them they can say
    /// that it is over, by which command, and what they can see of those that wait for their folder, which no list shows.
    pub fn says_who_waits(&self, mut refusal: Problem, sessions: &[SessionId]) -> Problem {
        if !sessions.is_empty() {
            let mut silents = self.silent();
            (silents.sessions).retain(|one| sessions.contains(&one.session));
            refusal.message.push_str(&sender::who_is_silent(&silents));
            // Before the words on every session, which do not hold for one of these.
            let let_go = self.launched_and_let_go(sessions);
            (refusal.message).insert_str(0, &sender::who_was_launched(&let_go));
        }
        let Some(waits) = self.waits() else {
            return refusal;
        };
        let waits = lock(&waits);
        let through = self.through();
        let folders = waits.waiting().into_iter();
        let folders: Vec<_> = folders
            .filter(|one| sessions.contains(&one.session))
            .map(|one| (one.session, through.named(&one.folder)))
            .collect();
        let files: Vec<_> = waits
            .unread()
            .filter(|(one, _)| sessions.contains(one))
            .collect();
        refusal
            .message
            .push_str(&sender::who_waits(&folders, &files));
        refusal
    }

    /// The live sessions but those that ended with the system: whose last event lies before its start,
    /// and which no hook named since ([`Watched::heard_since_the_start`]). Nothing of them runs. Where the system was
    /// paused or its clock set forward before the daemon started, a session that runs counts as one of
    /// those until its next hook ([`Watched::system_started`]).
    fn may_have_sent_it(&self) -> Vec<SessionId> {
        let waiting = self.waiting_live();
        let live = self.live();
        let last: Vec<Option<Timestamp>> = {
            let followers = self.projections();
            let tree = tree_of(&followers);
            let heard = |session| waiting.get(session).copied().flatten();
            (live.iter())
                .map(|session| tree.lost_at(*session).max(heard(session)))
                .collect()
        };
        let mut watch = lock(&self.watch);
        let started = watch.system_started(self.clock.now());
        let ended = |last: Option<Timestamp>| {
            last.zip(started)
                .is_some_and(|(last, started)| last < started)
        };
        (live.into_iter().zip(last))
            .filter(|(session, last)| watch.heard_since_the_start(*session) || !ended(*last))
            .map(|(session, _)| session)
            .collect()
    }

    /// Those of [`Hub::may_have_sent_it`] whose work the budget of `place` holds or may hold, or `None`
    /// where nothing in the log or in the files names that place (`placing/setting.rs`).
    fn held_by(&self, place: BudgetOf) -> Option<Vec<SessionId>> {
        let accounts = &self.world.accounts;
        let projects = standing_tree(&self.world, &self.projects);
        // Before the sessions are listed, so that one that starts in between counts.
        if !setting::stands(place, runs_of(&self.projections()), projects, accounts) {
            return None;
        }
        let waiting = self.waiting_live();
        let mut sessions = self.may_have_sent_it();
        let placing = self.placing.as_ref();
        let stands = placing.map(|placing| placing.grounds.stands(None));
        let followers = self.projections();
        let runs = runs_of(&followers);
        // By the files and the trees of now, and not by those that the last worker was weighed by.
        let held = placing.zip(stands.as_ref()).map(|(placing, stands)| {
            let held = placing.lines(&self.world, &self.projects, stands);
            (held, lock(&placing.unlearned))
        });
        let is_asked = |run| {
            let asked = held.as_ref().map(|(_, unlearned)| unlearned);
            asked.is_some_and(|one| one.is_asked(run, runs.tree, self.installation.node))
        };
        let held = held.as_ref().map(|(held, _)| (&**held, &is_asked as _));
        sessions.retain(|session| {
            (waiting.contains_key(session) || !done(runs.tree, *session))
                && setting::may_hold(place, *session, runs, held, accounts)
        });
        Some(sessions)
    }

    /// Whether `passed` is a command that starts a session or sets a budget, a confirmation of the standing rules, the turn
    /// of the setting steer on, the answer to a question about an allowed text, a route that asks who sent it, or the word that
    /// a session is over, which come after every hook that the spool holds (`listen.rs`, The serving): the question whose it is looks at the live
    /// sessions, and one whose start waits there is none of them. It takes the projections where
    /// [`Hub::door_needs_projections`] says so.
    pub fn comes_after_the_spool(&self, passed: &Passed<'_>) -> bool {
        self.asks_its_sender(passed)
            || self.persons(passed, None).is_some_and(|persons| {
                self.is_about_any_session(&persons) || persons.judged_as_a_start()
            })
    }

    /// Whether `persons` is about what any live session may have written: what a confirmation is about, the turn of
    /// the setting steer on, and the answer to a question about a text that `sanitizer.toml` allows
    /// (`inbox/allowed.rs`).
    fn is_about_any_session(&self, persons: &Persons) -> bool {
        match persons {
            Persons::Confirms(_) | Persons::Steer { on: true } => true,
            Persons::Item(item) => {
                let entry = one_of::<Inbox>(&self.projections()).entry(*item);
                entry.is_some_and(|entry| allowed::is_about_one(&entry))
            }
            _ => false,
        }
    }

    /// Whether the socket asks the system whose a request is that the door passed as `passed`: it is for what
    /// only the person does or reads. The socket asks this at the door of each request and keeps no list of
    /// its own, so what is named in [`Hub::persons`] is asked about, and nothing else.
    pub fn for_the_person(&self, passed: &Passed<'_>) -> bool {
        self.persons(passed, None).is_some()
    }

    /// Whether `reached` is a route whose answer depends on who sent the request, by the word of the
    /// `Serve` that answers it (`parts.rs`, `Serve::asks_sender`). The socket asks the system about it
    /// as about what only the person does.
    pub fn asks_sender(&self, reached: &Reached<'_>) -> bool {
        matches!(reached, Reached::Credential { .. })
            && self
                .served_by(reached)
                .is_some_and(|(serve, route)| serve.asks_sender(route.id))
    }

    /// What of that which only the person does or reads `passed` asks for, or `None` for any other request.
    /// While the setting steer is off, an answer, a confirmation of the standing rules, a prompt and the
    /// other commands on a session do nothing, and nobody is asked about them. The way to a page, the
    /// reads of [`Hub::is_the_persons`], the command that sets a budget, the decision of a proposal and the yes to lost
    /// events stand without it, and so does the question. So does the turn of the setting itself, which is no command of the contract but a path of the
    /// daemon. The place of the budget stands in the `body` of the request, and nobody is told of it before that
    /// was read.
    ///
    /// So do the two commands on the order of the accounts, once a part of the daemon serves them. Until then
    /// they do nothing, and are `501 not_built` to everybody.
    ///
    /// A command that it does not name is let through as the person's. So a test reads the commands of the
    /// contract and is red for one that stands neither here nor in its list of those that nobody is asked about
    /// (`listen/tests/aside.rs`).
    fn persons(&self, passed: &Passed<'_>, body: Option<&[u8]>) -> Option<Persons> {
        if let Some(Own::Steer { turn: Some(on) }) = Own::of(passed.path()) {
            return Some(Persons::Steer { on });
        }
        let reached = &passed.clone().reach();
        if self.is_the_persons(reached) {
            return Some(Persons::Conversation);
        }
        let steer = self.door.steer;
        match reached {
            Reached::Credential { route, params, .. } => match route.id {
                "inbox.answer" | "inbox.defer" if steer => {
                    path_value(params, "item").ok().map(Persons::Item)
                }
                "sessions.prompt" if steer => {
                    path_value(params, "session").ok().map(Persons::Prompt)
                }
                "sessions.launch" if steer => Some(Persons::Command(Commanded::Launch)),
                "agents.rotate" if steer => (path_value(params, "agent").ok())
                    .map(|agent| Persons::Command(Commanded::Rotate(agent))),
                "sessions.continue" if steer => (path_value(params, "session").ok())
                    .map(|session| Persons::Command(Commanded::Continue(session))),
                "sessions.interrupt" if steer => (path_value(params, "session").ok())
                    .map(|session| Persons::Command(Commanded::Interrupt(session))),
                "sessions.stop" if steer => (path_value(params, "session").ok())
                    .map(|session| Persons::Command(Commanded::Stop(session))),
                "inbox.rules.confirm" if steer => Some(Persons::Confirms(Confirms::Rules)),
                "project-moves.confirm" if steer => Some(Persons::Confirms(Confirms::Moves)),
                "unknown-events.accept" => Some(Persons::Confirms(Confirms::Losses)),
                "budgets.set" => {
                    let body = body.and_then(|body| read_body::<BudgetBody>(body).ok());
                    Some(Persons::Budget(body.map(|body| body.place)))
                }
                "codes.make" => Some(Persons::Code),
                // It makes a commit in a repository of the person, and no session is steered by it. One that
                // nothing serves is answered so to everybody, as a read is.
                "proposals.decide" if self.served_by(reached).is_some() => {
                    (path_value(params, "proposal").ok())
                        .map(|proposal| Persons::Command(Commanded::Decide(proposal)))
                }
                "account-order.skip" if self.served_by(reached).is_some() => {
                    Some(Persons::Command(Commanded::SkipAccount))
                }
                "account-order.set" if self.served_by(reached).is_some() => {
                    Some(Persons::Command(Commanded::OrderAccounts))
                }
                _ => None,
            },
            Reached::Code { route, .. } => (route.id == "open.redeem").then_some(Persons::Page),
            _ => None,
        }
    }

    /// Whether the key of the hooks admits a request that the door refused for an unknown token,
    /// and the harness of its path where it does: a `POST` to the path of a hook, with the key or
    /// the previous key within its grace (`hook_key.rs`, What it admits). It counts nothing: the
    /// socket asks it of the head of a request, before its body, for whether the connection is
    /// kept.
    pub fn admits_by_key<'p>(
        &self,
        method: &str,
        path: &'p str,
        headers: &[(&str, &str)],
    ) -> Option<&'p str> {
        let Some(Own::Hook { harness }) = Own::of(path).filter(|_| method == "POST") else {
            return None;
        };
        let judged = self.hook_keys.judge(headers, self.clock.now(), |turned| {
            self.stands_before(turned)
        });
        matches!(judged, Judged::Key | Judged::Previous).then_some(harness)
    }

    /// [`Hub::admits_by_key`], which counts a previous key that came after its grace and says the
    /// first.
    fn by_the_hook_key<'p>(
        &self,
        method: &str,
        path: &'p str,
        headers: &[(&str, &str)],
    ) -> Option<&'p str> {
        let admitted = self.admits_by_key(method, path, headers);
        if admitted.is_none()
            && Own::of(path).is_some_and(|own| matches!(own, Own::Hook { .. }))
            && method == "POST"
            && self.hook_keys.judge(headers, self.clock.now(), |turned| {
                self.stands_before(turned)
            }) == Judged::PreviousAfterGrace
            && let Some(line) = self.hook_keys.refuse_previous()
        {
            self.diagnostics.say(line);
        }
        admitted
    }

    /// Whether a session that started before `turned`, or at its moment, stands, neither ended nor
    /// lost: the grace of the previous key of the hooks (`hook_key.rs`, The previous key).
    fn stands_before(&self, turned: Timestamp) -> bool {
        let followers = self.projections();
        let tree = tree_of(&followers);
        tree.runs().iter().any(|run| {
            tree.agents(run.id).iter().any(|node| {
                tree.sessions(node.agent.id)
                    .iter()
                    .any(|session| session.started_at <= turned && session.end.is_none())
            })
        })
    }

    /// A hook that the key of the hooks admitted (`hook_key.rs`, A hook that the key admitted):
    /// it names no stamp and no process of its harness, its stamp is drawn at the time at which its
    /// request came, by which the time of an answer of the rules counts as well, and an input that
    /// does not read, one over the bound and one that the ingest refuses are answered `200` with an
    /// empty body and counted.
    fn hook_by_key(&mut self, harness: &str, request: &Request<'_>, origin: Origin<'_>) -> Served {
        let named = request.headers.iter().any(|(name, _)| {
            name.eq_ignore_ascii_case(STAMP) || name.eq_ignore_ascii_case(HARNESS_PROCESS)
        });
        if named {
            return Served::Whole(refused(
                ErrorCode::BadParameter,
                "A hook that the key of the hooks admitted names no stamp and no process of its harness: the daemon draws its stamp as it comes, and the start of the session names its process.",
            ));
        }
        let object = matches!(
            serde_json::from_slice::<serde_json::Value>(request.body),
            Ok(serde_json::Value::Object(_))
        );
        if !object && request.body.len() <= HOOK_MOST {
            self.hook_keys.count(harness, Dropped::Unread);
            return Served::Whole(gone_on());
        }
        // The socket gives the time at which the hook came whole, however long it then waited for
        // the hub (`listen.rs`, The serving).
        let at = match origin {
            Origin::Posted(since, ..) => since.at,
            Origin::Spooled(..) | Origin::Waited(..) => self.clock.now(),
        };
        let drawn = Some(stamp_of(at, self.entropy.as_ref()));
        match self.hook("POST", harness, &Source::Hook, request, drawn, origin) {
            Served::Waits(waiting) => Served::Waits(Waiting {
                by_key: Some(harness.to_owned()),
                ..waiting
            }),
            Served::Whole(answer) => Served::Whole(self.hook_keys.answered(answer, harness)),
            served => served,
        }
    }

    /// Takes how long the start of the daemon took, which the setting steer says beside itself: to turn it
    /// takes a start.
    pub fn started_in(&mut self, took: Option<Duration>) {
        self.start_took = took;
    }

    /// A path of the setting steer, which passed the door with the token of `api.json`, and a turn of
    /// which the socket found that it is the person's (`steered.rs`, How it is turned). The log is read,
    /// and the turn written, by a job of the writer. A `GET` of the turn on turns nothing.
    fn steer(&mut self, method: &str, turn: Option<bool>, query: &str, body: &[u8]) -> Served {
        let (takes, says): (&[Method], _) = match turn {
            Some(true) => (
                &[Method::Get, Method::Post],
                "Steer is turned on with POST, and GET says whether that would be taken.",
            ),
            Some(false) => (&[Method::Post], "Steer is turned off with POST."),
            None => (&[Method::Get], "How steer stands is asked with GET."),
        };
        if !takes.iter().any(|one| one.name() == method) {
            return Served::Whole(server::problem(
                &Problem::new(ErrorCode::MethodNotAllowed, says),
                takes,
            ));
        }
        // Whose it is was asked before this, as of the turn itself.
        let turn = turn.filter(|_| method != Method::Get.name());
        if !query.is_empty() {
            return Served::Whole(refused(
                ErrorCode::BadParameter,
                "The setting steer takes no query.",
            ));
        }
        if !body.is_empty() {
            return Served::Whole(refused(
                ErrorCode::BadBody,
                "The setting steer takes no body: its path says all of it.",
            ));
        }
        // Off holds from here on, also where its event is not kept: nothing more is given by a right that
        // the person takes away. No job is waited for: each looks at this right before it acts
        // (`steered.rs`). On holds from the next start.
        let turns_off = turn == Some(false);
        if turns_off {
            self.withdrawn.says();
            self.door.steer = false;
        }
        let Some(home) = self.home.clone() else {
            return Served::Whole(if turns_off {
                self.off_at_once(off_not_written(ErrorCode::Internal))
            } else {
                server::refuse(ErrorCode::Internal)
            });
        };
        let (node, person) = (self.installation.node, self.installation.person);
        let (clock, entropy) = (Arc::clone(&self.clock), Arc::clone(&self.entropy));
        let through = self.through();
        let job = move |writer: &mut S, view: Viewing<S>| {
            let here = steered::Here::of(&home);
            let look = |writer: &S| {
                let mut stands = Err(StoreError::new("the view of the writer read nothing"));
                view(writer, &mut |reader| {
                    stands = steered::stands(reader, node, &here).map_err(StoreError::new);
                });
                stands
            };
            let stands = look(writer)?;
            let Some(on) = turn else {
                return Ok(Took::Steer(Ok(stands)));
            };
            let turning = steered::Turning {
                node,
                person,
                here: &here,
                clock: clock.as_ref(),
                entropy: entropy.as_ref(),
            };
            match steered::turn(on, &stands, &turning) {
                Ok(None) => Ok(Took::Steer(Ok(stands))),
                Ok(Some(event)) => {
                    let text = serde_json::to_string(&event).map_err(StoreError::new)?;
                    Appends::new(writer, &through).append(vec![text])?;
                    Ok(Took::Steer(Ok(look(writer)?)))
                }
                Err(NotTurned::Store(error)) => Err(error),
                Err(not) => Ok(Took::Steer(Err(not))),
            }
        };
        match self.hand_off(job) {
            Ok(waiting) => Served::Waits(Waiting {
                turns_off,
                soon: (turn != Some(true)).then(|| self.withdrawn.clone()),
                ..waiting
            }),
            Err(not) if turns_off => Served::Whole(self.off_at_once(off_unwritten(&not))),
            Err(not) => Served::Whole(not_written(&not)),
        }
    }

    /// The answer to a request about the setting steer whose job is kept.
    fn answer_steer(&self, took: Result<steered::Stands, NotTurned>) -> Answer {
        match took {
            Ok(stands) => {
                // The log first, so that a launch that goes on meanwhile is in one of the two. The part is asked
                // outside the lock of the projections.
                let by_the_log = steered::ByTheLog::of(&self.projections());
                let launches = self.launches.now();
                let held = launches.as_ref().and_then(|launches| launches.held());
                let are_kept = launches.is_some_and(|launches| launches.are_kept());
                let is_known =
                    held.is_some() && (are_kept || !steered::launched_one(&self.projections()));
                let launched = by_the_log.launched(held);
                let knows = if is_known { Knows::All } else { Knows::NotAll };
                self.says_steer(&stands, (&launched, knows))
            }
            Err(NotTurned::NoPlace) => refused(
                ErrorCode::CommandRefused,
                "Steer is not turned on: the system does not say which machine this is, or where the home of Hive lies, and without that a copy of the home would be on as well.",
            ),
            Err(NotTurned::Store(_)) => server::refuse(ErrorCode::Internal),
        }
    }

    /// The answer `answer` to a turn off that waits for nothing, with what is on its way into a session by now.
    fn off_at_once(&self, mut answer: Answer) -> Answer {
        self.withdrawn.still_out_beside(&mut answer.body);
        answer
    }

    /// The answer that says how steer `stands` by the log, with the sessions that Hive launched and whether they
    /// are known.
    fn says_steer(&self, stands: &steered::Stands, launched: (&[SessionId], Knows)) -> Answer {
        let mut headers = headers(200, &[]);
        headers.push(("Content-Type", "application/json".to_owned()));
        let said = steered::said(self.door.steer, stands, self.start_took, launched);
        Answer {
            status: 200,
            headers,
            body: said.to_string().into_bytes(),
        }
    }

    /// The answer to a request about the setting steer that waited as long as it may (`steered.rs`, What a turn
    /// off waits for): how steer `stands` where its job is kept by now and the projections are late, and
    /// otherwise that the log does not hold the turn off, or does not say how steer stands. It takes no projections.
    pub fn steer_is_late(&self, stands: Option<steered::Stands>, turns_off: bool) -> Answer {
        match stands {
            Some(stands) => self.says_steer(&stands, (&[], Knows::Late)),
            None if turns_off => off_not_written(ErrorCode::Busy),
            None => refused(
                ErrorCode::Busy,
                "The log does not say now how steer stands: its writer is at other work.",
            ),
        }
    }

    /// `POST /daemon/hook-key`, which passed the door with the token of `api.json` (`hook_key.rs`,
    /// The path that gives it).
    fn give_hook_key(&self, method: &str, query: &str, body: &[u8]) -> Served {
        if method != "POST" {
            return Served::Whole(server::problem(
                &Problem::new(
                    ErrorCode::MethodNotAllowed,
                    "The key of the hooks is posted.",
                ),
                &[Method::Post],
            ));
        }
        if !query.is_empty() {
            return Served::Whole(refused(
                ErrorCode::BadParameter,
                "The key of the hooks takes no query.",
            ));
        }
        let Some(ask) = KeyAsk::of(body) else {
            return Served::Whole(refused(
                ErrorCode::BadBody,
                "The key of the hooks is asked with {}, turned with {\"turn\":true} and forgotten with {\"forget\":true}.",
            ));
        };
        let entropy = Arc::clone(&self.entropy);
        match self
            .hook_keys
            .give(ask, self.clock.now(), self.door.port, || {
                draw_32(entropy.as_ref())
            }) {
            Ok(key) => {
                let mut headers = headers(200, &[]);
                headers.push(("Content-Type", "application/json".to_owned()));
                Served::Whole(Answer {
                    status: 200,
                    headers,
                    body: hook_key::answer_body(key.as_ref(), self.door.port),
                })
            }
            Err(NotGiven::NoRandomness) => Served::Whole(refused(
                ErrorCode::Internal,
                "The system gave no randomness for a key of the hooks.",
            )),
            Err(NotGiven::File(_)) => Served::Whole(refused(
                ErrorCode::Internal,
                "The file of the key of the hooks could not be written, and the key that stood stands.",
            )),
        }
    }

    /// A page of the web UI: served where the door passed it, or where a page is served after the
    /// door's refusal ([`ui::served_after`]).
    fn page(&self, asked: &Asked<'_>, path: &str, query: &str, admitted: &Admitted<'_>) -> Served {
        match admitted {
            Err(code) if !ui::served_after(*code, asked) => {
                return Served::Whole(server::refuse(*code));
            }
            _ => {}
        }
        if asked.method != "GET" {
            return Served::Whole(server::problem(
                &Problem::new(ErrorCode::MethodNotAllowed, "A page is got."),
                &[Method::Get],
            ));
        }
        match ui::page_of(self.assets, path, self.dev.as_deref()) {
            ui::Served::Asset(asset) => Served::Asset(asset),
            ui::Served::Dev { origin } => Served::Whole(ui::to_dev(origin, path, query)),
            ui::Served::Nothing if self.assets.is_empty() => {
                Served::Whole(refused(ErrorCode::NotFound, ui::NO_WEB_UI))
            }
            ui::Served::Nothing => {
                Served::Whole(refused(ErrorCode::NotFound, "No page has this path."))
            }
        }
    }

    /// Takes the input of one hook of a harness, or of its status line, which comes as a hook
    /// comes and is handed to the adapter with its own `source`. After the path, the method, the
    /// query, the stamp and the bound of the body, the input goes to the writer of the store as one
    /// job, which observes it and hands what the adapter made of it to the ingest, both over the
    /// tree as the writer sees it (the module doc), and the hub gives the wait for that job. A hook
    /// with a stamp is observed and taken with the clock and the source of randomness of its stamp,
    /// so that its ids are drawn from its stamp (`stamp.rs`), and it is taken once: a job that
    /// finds its stamp taken, or the same input taken from the other hook of its firing
    /// (`twins.rs`), writes nothing, and the answer of the writer settles the take of a job that took
    /// it (the module doc, `taken.rs`). A keeper whose queue is full, or that stopped, answers
    /// `503 busy`, which a harness takes as a daemon that does not answer now: its shim keeps the
    /// hook in the spool, which the daemon drains.
    fn hook(
        &mut self,
        method: &str,
        harness: &str,
        source: &Source,
        request: &Request<'_>,
        drawn: Option<Option<Stamp>>,
        origin: Origin<'_>,
    ) -> Served {
        let adapter = self
            .adapters
            .iter()
            .find(|adapter| adapter.declaration().harness.as_str() == harness)
            .cloned();
        let Some(adapter) = adapter else {
            return Served::Whole(refused(
                ErrorCode::NotFound,
                "No adapter reads a harness of this name.",
            ));
        };
        if method != "POST" {
            return Served::Whole(server::problem(
                &Problem::new(ErrorCode::MethodNotAllowed, "A hook is posted."),
                &[Method::Post],
            ));
        }
        if !request.query.is_empty() {
            return Served::Whole(refused(ErrorCode::BadParameter, "A hook takes no query."));
        }
        // A hook that the key of the hooks admitted has the stamp that the daemon drew as it came,
        // and no process of its harness (`hook_key.rs`).
        let (stamp, process) = match drawn {
            Some(stamp) => (stamp, None),
            None => {
                let stamp = match Stamp::read(request.headers) {
                    Ok(stamp) => stamp,
                    Err(why) => {
                        return Served::Whole(refused(ErrorCode::BadParameter, &format!("{why}.")));
                    }
                };
                match harness_process(request.headers) {
                    Ok(process) => (stamp, process),
                    Err(why) => {
                        return Served::Whole(refused(ErrorCode::BadParameter, &format!("{why}.")));
                    }
                }
            }
        };
        if request.body.len() > HOOK_MOST {
            return Served::Whole(refused(
                ErrorCode::BodyTooLarge,
                "The input of a hook is too large.",
            ));
        }
        // What the log and the record of the ends take is read from the masked input, and what decides
        // from the input as it came (`through.rs`).
        let is_live = matches!(origin, Origin::Posted(..));
        let is_of_a_launch = is_live && ruled::is_of_a_launch(request.headers);
        let stated_by_the_shim = ruled::stated_by_the_shim(request.headers);
        let shim_waits = ruled::waited_by_the_shim(request.headers);
        let reading = match origin.reading() {
            Some(reading) => reading.clone(),
            None if is_live => {
                AsRead::posted(self.through(), (harness, request.body), &self.launches)
            }
            None => AsRead::of(self.through(), request.body),
        };
        let (in_text, launched) = (reading.seen(), reading.launched());
        let (found, unplaced) = (reading.found(), reading.unplaced());
        let (through, masked) = reading.into_parts();
        if let Some(withheld) = masked.as_ref().and_then(|masked| masked.withheld.as_ref()) {
            self.diagnostics.say(withheld_line(harness, withheld));
        }
        let through = through
            .resolving(&self.resolve)
            .seeing(self.picture())
            .of_a_session()
            .past_its_wait(matches!(origin, Origin::Waited(.., step) if step.is_over));
        // What waits is known by a stamp, so an input that came with none has one of its own here, of which its ids are drawn: they
        // are the same once it goes to the log, and what is decided of it names them.
        let drawn_for_it = || stamp_of(self.clock.now(), self.entropy.as_ref());
        let own = stamp.or_else(|| self.folders.as_ref().and_then(|_| drawn_for_it()));
        let taking = Taking::of(own, (&self.clock, &self.entropy), through);
        // When the harness fired the hook, by which the watch orders the hooks of a session where
        // the system does not (`watch.rs`): the time of its stamp, or now for a hook with none.
        let fired = own.map_or_else(|| self.clock.now(), |stamp| stamp.at);
        let declarations = Arc::clone(&self.declarations);
        let checkouts = self.checkouts.clone();
        let (source, body) = (source.clone(), Arc::new(request.body.to_vec()));
        let (node, person) = (self.installation.node, self.installation.person);
        let (ingest, viewed) = (self.ingest, Arc::clone(&self.viewed));
        let back = self.back();
        let harness = harness.to_owned();
        // A stamp that the daemon drew is that of an input that the key of the hooks admitted.
        let door = if drawn.is_some() {
            HookDoor::Key
        } else {
            HookDoor::Token
        };
        let taken = Arc::clone(&self.taken);
        let twins = Arc::clone(&self.twins);
        let answers = Arc::clone(&self.ruled);
        let ends = Arc::clone(&self.ends);
        let (hub_clock, hub_entropy) = (Arc::clone(&self.clock), Arc::clone(&self.entropy));
        // The stamp that the job took, which the answer of the writer settles.
        let recorded: Arc<Mutex<Option<Stamp>>> = Arc::default();
        let settle = {
            let (taken, recorded) = (Arc::clone(&taken), Arc::clone(&recorded));
            let (twins, answers) = (Arc::clone(&twins), Arc::clone(&answers));
            let clock = Arc::clone(&self.clock);
            move |kept: bool| {
                if let Some(stamp) = lock(&recorded).take() {
                    let mut taken = lock(&taken);
                    if kept {
                        taken.kept(&stamp, clock.now());
                    } else {
                        taken.not_kept(&stamp);
                        lock(&twins).not_kept(&stamp);
                        lock(&answers).not_kept(&stamp);
                    }
                }
            }
        };
        let spawned = self.spawned(&taking.through);
        let settle = {
            let give_back = spawned.as_ref().map(Spawned::settle);
            move |kept: bool| {
                settle(kept);
                if let Some(give_back) = give_back {
                    give_back(kept);
                }
            }
        };
        let settle = fold::Back::settle(back.as_ref(), settle);
        let inbox = self.inbox();
        let watch = Arc::clone(&self.watch);
        let (framed, since, before) = match origin {
            Origin::Spooled(note, ..) | Origin::Waited(note, ..) => {
                (Some(ruled::stated_in(note)), None, None)
            }
            Origin::Posted(since, _, _, before, _) => (None, Some(since), before),
        };
        let laid = origin.laid().cloned();
        // The frame of the spool says the process of the harness, or that the harness named none, where its
        // shim wrote it (`spool.rs`): one that does not say it may be of a harness that names itself. A hook that
        // comes live says so where a command of Hive posts it and names no process, and neither the status line
        // nor what the harness posts itself does (`watch.rs`, An act that names no harness).
        let (process, names_none) = match origin {
            // The watch was told as it came.
            Origin::Waited(..) => (None, false),
            Origin::Spooled(Note { process: said, .. }, ..) => match said {
                Some(spool::Named::One(process, boot)) => {
                    (Some(watch::Called::framed(*process, *boot)), false)
                }
                Some(spool::Named::None) => (None, true),
                None => (None, false),
            },
            Origin::Posted(..) => {
                let is_told = source == Source::Hook && door != HookDoor::Key;
                (
                    process.map(watch::Called::from),
                    is_told && process.is_none(),
                )
            }
        };
        // A hook of the spool was answered by its shim, so no rule is asked of it (the module
        // doc, The rules).
        let rules = self.rules.clone().zip(since);
        let list = self.rules.clone();
        let guards = self.guards.clone();
        let shim = match origin {
            Origin::Spooled(note, ..) => Some(ruled::Shim::of(note)),
            Origin::Waited(note, said, ..) => {
                (said.answered.is_none()).then(|| ruled::Shim::of(note))
            }
            Origin::Posted(..) => None,
        };
        // What an input says of itself where it is to wait for the folder of its session (`hub/waiting.rs`), and what was
        // said of one that did.
        let folders = self.folders.clone();
        let (noted, waited) = match origin {
            Origin::Posted(..) => (None, None),
            Origin::Spooled(note, ..) => (Some(note.clone()), None),
            Origin::Waited(_, said, ..) => (None, Some(said.clone())),
        };
        // The launch of its session may be forgotten by now, so its version is the one of when it came.
        let stated_then = waited.as_ref().map(|said| {
            let stated = said.stated.as_deref()?;
            HarnessVersion::from_reported(stated).ok()
        });
        let projections = self.projections_apart();
        let asks_within = self.asks_within;
        #[cfg(test)]
        let pauses = self.pauses.clone();
        let launches = self.launches.now();
        // The version of the launch that the adapter and the rules are told. Of a hook that was posted it is the one
        // that was asked for as its input was read, by which the text was searched for the rules or was not.
        let stated_by = {
            let (harness, body) = (harness.clone(), Arc::clone(&body));
            let launches = launches.clone();
            move || match &framed {
                _ if stated_then.is_some() => stated_then.clone().flatten(),
                Some(_) => ruled::known(&harness, &body, framed.as_ref(), launches.as_deref()),
                None => launched.clone(),
            }
        };
        // Whether the input gives an event or a question, with ids that nobody keeps: one that gives neither
        // brings no session back.
        let gives = {
            let (adapter, stated_by) = (Arc::clone(&adapter), stated_by.clone());
            let (source, body) = (source.clone(), Arc::clone(&body));
            let launches = launches.clone();
            let seed = stamp.map_or([0; 16], |stamp| stamp.seed);
            let sources = Drawn::of(Some(Stamp { at: fired, seed }), &hub_clock, &hub_entropy);
            move |viewed: &Viewed| {
                let stated = stated_by();
                let input = Input::new(&source, &body).with_stated(stated.as_ref());
                observed_beside(
                    (adapter.as_ref(), input),
                    &sources,
                    viewed,
                    (node, person),
                    launches.as_deref(),
                )
                .is_ok_and(|seen| !seen.events.is_empty() || seen.ask.is_some())
            }
        };
        let look = back.as_ref().and_then(|back| {
            let harness = &adapter.declaration().harness;
            self.look_at(back, harness, &body, Box::new(gives))
        });
        let job = move |writer: &mut S, view: Viewing<S>| {
            let stated = stated_by();
            let mut taking = taking;
            let read = masked.as_ref().map_or(&body[..], |masked| &masked.text);
            let mut viewed = viewed.lock().unwrap_or_else(PoisonError::into_inner);
            viewed.catch_up(writer, view)?;
            // An input that the hub took is observed for its answer alone, and so is one whose twin it
            // took, from the other hook of the same firing (`twins.rs`).
            let is_taken = stamp.is_some_and(|stamp| lock(&taken).holds(&stamp));
            // One that waits is taken as well, though not in the log.
            let is_waiting = waited.is_none()
                && !is_taken
                && (stamp.as_ref().zip(folders.as_ref()))
                    .is_some_and(|(stamp, folders)| folders.has(stamp));
            let held = is_taken || is_waiting;
            let named_by = stamp
                .filter(|_| !held)
                .and_then(|stamp| Some((stamp, Name::of(&harness, &body)?)));
            let twin = named_by.as_ref().and_then(|(stamp, name)| {
                let mut twins = lock(&twins);
                match &waited {
                    Some(_) => twins.found_in_the_log(name, door, stamp),
                    None => twins.found(name, door, stamp),
                }
            });
            let again = held || twin.is_some();
            let kept_ends = lock(&ends);
            // A stamped input is not told the ends after it whose inputs the hub keeps (the module
            // doc, The ends taken again).
            let hiding = stamp
                .filter(|_| !again)
                .map(|stamp| Hiding::new(&kept_ends, stamp.at));
            let mut brought = false;
            let (observed, late) = loop {
                let known = KnownSessions {
                    tree: &viewed.tree,
                    open: &viewed.open,
                    at: taking.sources().0.now(),
                    hiding: hiding.as_ref(),
                    beside: None,
                    launched: Some(LaunchedOf::new(
                        &adapter.declaration().harness,
                        launches.as_deref(),
                    )),
                };
                let mut observed = {
                    let (clock, entropy) = taking.sources();
                    let cx = Cx::new(node, clock, entropy, &known).with_person(Some(person));
                    let input = Input::new(&source, read).with_stated(stated.as_ref());
                    adapter.observe(input, &cx)
                };
                let mut late = None;
                if let (Ok(seen), Some(hiding)) = (&observed, &hiding) {
                    late = hiding.late(&seen.events);
                    if late.is_none() && hiding.hid() {
                        // The input opens nothing before an end that it was not told: it is taken
                        // as though it was told every end, under its stamp again, and the ingest
                        // draws on from the sources of this observation, as the take of any input
                        // does.
                        taking.again(stamp, &hub_clock, &hub_entropy);
                        let known = KnownSessions {
                            hiding: None,
                            ..known
                        };
                        let (clock, entropy) = taking.sources();
                        let cx = Cx::new(node, clock, entropy, &known).with_person(Some(person));
                        let input = Input::new(&source, read).with_stated(stated.as_ref());
                        observed = adapter.observe(input, &cx);
                    }
                }
                // A group that folded and that the input names comes back into the writer's tree
                // before the input is taken, which is then observed again (`fold.rs`).
                if let (Some(back), Ok(seen), false) = (&back, &observed, brought) {
                    brought = true;
                    if back.door(&mut viewed, writer, view, &seen.events)? {
                        taking.again(stamp, &hub_clock, &hub_entropy);
                        continue;
                    }
                }
                break (observed, late);
            };
            let mut observed = match observed {
                Ok(observed) => observed,
                Err(not) => {
                    return Ok(Took::Hook {
                        adapter,
                        harness,
                        observed: Err(not),
                    });
                }
            };
            if masked.is_some() {
                let sources = Drawn::of(stamp, &hub_clock, &hub_entropy);
                let came = Input::new(&source, &body).with_stated(stated.as_ref());
                as_it_came(
                    &mut observed,
                    &mut taking,
                    (adapter.as_ref(), came),
                    &sources,
                    &viewed,
                    (node, person),
                    launches.as_deref(),
                );
            }
            let Observed {
                mut events,
                ask,
                tested,
                skipped,
                seen,
                asked: calls,
                ..
            } = observed;
            // Of one that waited everything was told and decided as it came.
            let is_new_here = waited.is_none();
            if let (Some(spawned), Some((rules, _)), Some(version)) = (&spawned, &rules, &stated) {
                if tested.is_none() {
                    spawned.untested(rules, (&harness, version), &events);
                } else {
                    spawned.tested(&events);
                }
            }
            // The sessions that the input came from, also where it writes no event of one.
            let came_from: Vec<SessionId> = seen.iter().map(|seen| seen.session).collect();
            // The list in force answers before the batch is kept, and an input that it answered
            // before is answered as it was then (the module doc, The rules).
            let known = twin
                .filter(|twin| twin.same)
                .map(|twin| twin.stamp)
                .or(stamp.filter(|_| held))
                .and_then(|first| lock(&answers).of(&first));
            let closed = (rules.as_ref().zip(ask.as_ref()))
                .and_then(|((rules, _), ask)| ruled::closed_by(rules.asker(), ask.point, ask.can));
            // A hook of a launch whose session no launch has: its point, of which no rule is asked, and the rule for
            // which its shim holds what passes.
            let of_no_launch = (rules.as_ref())
                .filter(|_| is_of_a_launch && stated.is_none())
                .and_then(|(rules, _)| {
                    let (point, _) = adapter.hooked(&body, None)?;
                    Some((point, ruled::of_no_launch(rules.asker(), point)?))
                });
            // The rule of the sanitizer that searches the text of the ask, which goes on by no silence.
            let searched = (rules.as_ref().zip(ask.as_ref())).and_then(|((rules, _), ask)| {
                ruled::searched_by(rules.asker(), ask.point, ask.can)
            });
            let due = since.zip(ask.as_ref()).map(|(since, ask)| {
                let point = (ask.point, step::is_of_workers(ask) || searched.is_some());
                ruled::Due::of(since, &harness, point, closed.is_some()).within(shim_waits)
            });
            let mut not_reached: Option<NotReached> = None;
            // How often the list was asked of this hook and gave no answer.
            let mut without_answer = before.unwrap_or_default();
            let does_not_read =
                is_of_a_launch && ask.is_none() && home_guards::does_not_read(&body);
            // Of a hook that nobody judges the harness reads what the shim says by itself, or nothing. That
            // matters where there is something to tell.
            let is_held_alone = (found.is_some() || unplaced > 0)
                && (does_not_read || of_no_launch.is_some())
                && rules.as_ref().is_some_and(|(rules, _)| {
                    let version = stated_by_the_shim.as_ref();
                    ruled::holds_alone(rules.asker(), adapter.as_ref(), &body, version)
                });
            let mut nothing = does_not_read.then_some(NoAnswer::Unread);
            let mut asked_again = None;
            // At which level the router asks about the call, and the rule that closes it, where no other does.
            let level = (spawned.as_ref().zip(rules.as_ref()).zip(ask.as_ref()))
                .and_then(|((spawned, (rules, _)), ask)| spawned.level_of(ask, rules));
            let closed_at = closed.clone().or_else(|| step::closed_at(level));
            // Whether no rule was asked about the call: of a hook of the spool its shim says whether it went
            // on. A call that the harness names is found where it stands on the desk already.
            let mut unasked = match &shim {
                Some(shim) => {
                    let is_new = !again || held && step::called(&events).is_some();
                    is_new_here
                        && is_new
                        && shim.closed.is_none()
                        && step::holds_from(fired, hub_clock.now())
                }
                None => rules.is_some() && known.is_none(),
            };
            if let (Some(spawned), Some(Some(_)), true) = (
                &spawned,
                shim.as_ref().map(|shim| &shim.closed),
                is_new_here,
            ) {
                spawned.refused_by_its_shim(&events);
            }
            // The shim of a launch keeps a hook only where it handed no answer to its harness.
            if let Some(spawned) = spawned
                .as_ref()
                .filter(|_| shim.is_some() && stated.is_some())
            {
                spawned.had_no_answer(&events);
            }
            let asks = rules
                .filter(|_| known.is_none() && of_no_launch.is_none())
                .zip(due)
                .zip(ask.clone());
            let mut decided = asks.and_then(|(((rules, _), due), mut ask)| {
                let point = ask.point;
                let now = hub_clock.now();
                let of_router = step::is_asked(&ask, &rules.asker().in_force());
                // What becomes of a call that nobody answered goes out as long as its shim may read it.
                let is_held = closed.is_some() || searched.is_some();
                let says = of_router && !is_held && !due.is_over(now);
                let next = due.next(now, is_held);
                let decided = if next == ruled::Next::Late && !says {
                    None
                } else if next != ruled::Next::Asks {
                    // No rule closes the point, so this refuses no end that would have to go ([`ruled::let_go`]).
                    let mut decided = ruled::unasked(rules.asker(), ask, now);
                    if of_router {
                        step::unanswered(&mut decided, level);
                        if let Some(spawned) = &spawned {
                            spawned.asks_the_person(&mut decided, &events);
                        }
                    }
                    ruled::refuses_what_nobody_is_asked(&mut decided, &harness, &body);
                    not_reached = NotReached::of(&decided, None);
                    Some(decided)
                } else {
                    let cache = ruled::reads_the_cache(&ask)
                        .then(|| ruled::cache_now(&projections.lock(), &ask))
                        .flatten();
                    // The facts of a worker, laid out before the list asks its router.
                    unasked = false;
                    if let Some(spawned) = &spawned {
                        let laid = laid.as_deref();
                        let input = (stated.is_some(), tested.as_ref(), laid);
                        let views = (&viewed.tree, &viewed.told);
                        ask.starts_on = spawned.open(&ask, &rules, input, &events, views);
                    }
                    // What takes time for the sanitizer is done here, and the ask has what is left.
                    let guards = guards.as_ref().filter(|_| stated.is_some());
                    if let Some(guards) = guards {
                        let before = in_text.clone();
                        let beside = home_guards::Beside::of(&viewed.tree, &ask, before);
                        guards.put(beside, &ask);
                    }
                    let within = due.asks_within(hub_clock.now(), asks_within);
                    let mut decided = rules.decide(ask, cache, within, hub_clock.as_ref());
                    without_answer = without_answer.next();
                    ruled::let_go(&mut decided, &harness, &body);
                    // A call that a rule closes would be refused for want of an answer alone, and so would a
                    // text that is searched be held back.
                    let is_closed = closed.is_some() && point == Point::ToolAboutToRun;
                    let is_asked_again = of_router || is_closed || searched.is_some();
                    if is_asked_again && step::is_missed(&decided.asked) {
                        asked_again = before.and_then(|asks| due.asks_again(hub_clock.now(), asks));
                    }
                    if of_router {
                        step::unanswered(&mut decided, level);
                        if let Some(spawned) = &spawned {
                            spawned.words(&mut decided);
                            // Last of all, so that whatever refuses the call comes first.
                            spawned.asks_the_person(&mut decided, &events);
                        }
                    }
                    ruled::refuses_what_nobody_is_asked(&mut decided, &harness, &body);
                    // What the sanitizer knew before the ask is said all the same.
                    if let Some(guards) = guards {
                        ruled::heard::heard_after_all(guards, &mut decided);
                    }
                    not_reached = NotReached::of(&decided, rules.asker().last_asked());
                    // The shim gave up while the list was asked, or holds back a text that nobody judged.
                    let is_unjudged = guards.is_none()
                        && searched.is_some()
                        && matches!(decided.asked, RulesAsked::Unreached { .. });
                    (!is_unjudged && !due.is_over(hub_clock.now())).then_some(decided)
                };
                if decided.is_none() {
                    nothing = Some(NoAnswer::Late);
                    let is_let_go = ruled::is_let_go(point, &harness, &body);
                    not_reached = Some(match (closed_at, searched.clone()) {
                        (None, Some(searches)) => NotReached::unsearched(point, searches),
                        (closed_at, _) => NotReached::too_late(point, closed_at, is_let_go),
                    });
                }
                decided
            });
            if let Some((not, due)) = not_reached.as_mut().zip(due) {
                not.after(due.gone(hub_clock.now()), without_answer);
            }
            if let Some((point, rule)) = of_no_launch {
                nothing = Some(NoAnswer::OfNoLaunch);
                not_reached = Some(NotReached::of_no_launch(point, rule));
            }
            if let Some(decided) = &mut decided {
                where_logged(&mut decided.ask);
            }
            // Nothing is written, held or taken of a hook of which the list is asked again.
            if let Some(lasts) = asked_again {
                if let Some(spawned) = &spawned {
                    spawned.leaves();
                }
                return Ok(Took::Again(ruled::Pause {
                    lasts,
                    #[cfg(test)]
                    by: pauses.clone(),
                }));
            }
            // A worker starts by such a call as well where it goes on, and what it is about to spend is held.
            // The answer stands by now, so this takes no time from it.
            unasked &= step::went(
                decided.as_ref().map(|decided| &decided.asked),
                not_reached.as_ref(),
            ) == Went::Unanswered;
            if let (Some(spawned), Some(list), Some(ask), true) = (&spawned, &list, &ask, unasked)
                && step::is_asked(ask, &list.asker().in_force())
            {
                let laid = laid.as_deref();
                let input = (stated.is_some(), tested.as_ref(), laid);
                spawned.open(ask, list, input, &events, (&viewed.tree, &viewed.told));
            }
            // The decisions stand after the events of the input, in its batch. An input whose stamp
            // the hub took and whose answer it knows no more is asked again, and decides nothing:
            // its first take wrote what was decided then.
            let of_the_stamp = own.map(|stamp| RuleEntropy::of(stamp.seed));
            let ids = match &of_the_stamp {
                Some(ids) => ids as &dyn Entropy,
                None => hub_entropy.as_ref(),
            };
            let mut decisions = match (decided.as_ref(), &waited) {
                _ if held => Vec::new(),
                (Some(decided), _) => way_back::events(decided, &events, taking.sources().0, ids)
                    .map_err(StoreError::new)?,
                (None, Some(said)) => said.decided()?,
                (None, None) => Vec::new(),
            };
            let decides = !decisions.is_empty();
            // What became of the worker that the call spawns, and the worker that a result names
            // (`hub/spawned.rs`). No answer waits for the sync of either: a refusal holds back what
            // passes, and a result only says what ran.
            if let Some(spawned) = spawned.as_ref().filter(|_| is_new_here) {
                let made = (taking.sources().0, ids);
                let runs = Runs {
                    tree: &viewed.tree,
                    told: &viewed.told,
                };
                let of_call = spawned.close((decided.as_ref(), not_reached.as_ref()), runs, made);
                let of_call = of_call.map_err(StoreError::new)?;
                if !held {
                    decisions.extend(of_call);
                    let of_results = spawned.results(ask.as_ref(), &events, made);
                    decisions.extend(of_results.map_err(StoreError::new)?);
                } else {
                    spawned.writes_nothing();
                }
            }
            let asked = known.is_some() || decided.is_some();
            let ruled = known.unwrap_or_else(|| Ruled {
                answer: decided
                    .as_ref()
                    .map_or_else(RuleAnswer::go_on, |decided| decided.asked.answer().clone()),
                decides,
            });
            // The harness asks the person about a call only where it takes a hold.
            let went = match waited.as_ref().and_then(|said| said.answered.clone()) {
                Some(answered) => answered,
                None => answered_by(&ruled.answer.go, ask.as_ref()),
            };
            if let waits::Answered::Held { by, reason } = &went {
                let (by, reason) = (by.clone(), reason.clone());
                let item = None;
                viewed.holds.take(&events, &Go::Held { by, reason, item });
            }
            // Also of an input that came again, which may be another hook of the same call.
            let seen: Vec<SeenSession> = seen.into_iter().map(seen_of).collect();
            let named_in = |session| folder_named((&taking.through, &seen), session, node);
            viewed.called.take(&events, named_in);
            let answered = stamp.filter(|_| asked).map(|stamp| (stamp, ruled.clone()));
            let kept_by = shim.clone();
            // What the shim did of a hook of the spool, with ids apart from those of a daemon that
            // decided on the same input too late.
            let mut by_the_shim = Ok(ByTheShim::default());
            if let Some(((shim, ask), stamp)) = shim.zip(ask.clone()).zip(stamp) {
                view(writer, &mut |reader| {
                    let (mut ask, shim) = (ask.clone(), shim.clone());
                    where_logged(&mut ask);
                    by_the_shim = ruled::by_the_shim(ask, shim, stamp, &events, reader);
                });
            }
            let ByTheShim {
                events: by_the_shim,
                refusal,
                mut caught,
            } = by_the_shim?;
            // What is recorded of the secrets in the text follows from what became of it. Those that a decision
            // names have its event.
            let became = {
                let answered = (&ruled.answer, not_reached.as_ref(), is_held_alone);
                ruled::became(answered, kept_by.as_ref())
            };
            caught.extend(decisions.iter().filter_map(|event| match &event.data {
                Data::SecretCaught(caught) => Some(caught.secret.clone()),
                _ => None,
            }));
            let refusal = refusal.map(|decision| items::Refusal::of(&events, decision));
            // The process of the harness that the hook named, with the sessions that its events
            // name, which the job watches once it took the input (`watch.rs`).
            let mut sessions: Vec<SessionId> =
                events.iter().filter_map(|event| event.session).collect();
            sessions.sort_unstable();
            sessions.dedup();
            // Those that start or go on in it, or in one that it did not name.
            let started: Vec<Start> = (events.iter())
                .filter_map(|event| {
                    let resumed = match event.data {
                        Data::SessionStarted(_) => false,
                        Data::SessionResumed(_) => true,
                        _ => return None,
                    };
                    event.session.map(|session| Start { session, resumed })
                })
                .collect();
            // And those that end, for the process that says so.
            let ended: Vec<(SessionId, Timestamp)> = (events.iter())
                .filter(|event| matches!(event.data, Data::SessionEnded(_)))
                .filter_map(|event| Some((event.session?, event.at)))
                .collect();
            // Those that a harness ended which nobody names, and those in which one acts, by a hook that says so
            // (`watch.rs`, An act that names no harness).
            let (over, unnamed): (Vec<SessionId>, Vec<SessionId>) = (sessions.iter().copied())
                .filter(|_| names_none)
                .partition(|session| ended.iter().any(|(one, _)| one == session));
            let watched = || {
                if !is_new_here {
                    return;
                }
                let mut watch = lock(&watch);
                watch.hears(&came_from, (fired, is_live), hub_clock.now());
                // An input that was taken before was told to the watch then, with the process that it names,
                // where the hook of that take named it.
                if process.is_some() || !again {
                    watch.clock_is_at(hub_clock.now());
                    if is_live {
                        watch.come_live(&sessions, fired, hub_clock.now());
                    }
                    // First what the hook says of its harness, so that the file is written once.
                    watch.acts_unnamed(&unnamed, fired);
                    watch.ends_unnamed(&over, fired);
                    if !(started.is_empty() || unnamed.is_empty()) {
                        watch.none_named(fired);
                    }
                    watch.started(&started, process, fired);
                }
                if let Some(called) = process {
                    watch.watch(&sessions, called, fired);
                    for &(session, at) in &ended {
                        watch.reported_end(session, called, at);
                    }
                }
            };
            // What is told of the secrets in its text, and with it the person of those that have no event. Of an input that came
            // again it is told where it went on without the answer of the take before, which was to keep it back.
            let tells = |ids: Option<Stamp>| {
                // An input that waited says what is told, also where it comes again. Of two hooks of one firing the one that came
                // first does, and it may go to the log behind the other, whose stamp is older. What one that is handed twice says
                // has the same ids, so the log takes it once.
                if let Some(said) = &waited {
                    let told = said.secrets()?.into_iter();
                    // Those that a decision of a daemon names which the log holds have its event.
                    let has_its_event = |event: &Event| match &event.data {
                        Data::SecretCaught(one) => caught.contains(&one.secret),
                        _ => false,
                    };
                    return Ok(told.filter(|event| !has_its_event(event)).collect());
                }
                let went_on = became == noticed::Became::WentOn;
                if again && !(held && kept_by.is_some() && went_on) {
                    return Ok(Vec::new());
                }
                let made = (taking.sources().0, hub_entropy.as_ref(), ids);
                let told = secrets_told(found.as_ref(), &events, (became, &caught), made)?;
                taking.through.untold(told.untold, stamp);
                if went_on {
                    taking.through.unread(unplaced, stamp);
                }
                Ok::<_, StoreError>(told.events)
            };
            let mut seen = seen;
            if let Some(folders) = folders.as_ref().filter(|_| !is_taken) {
                let of = waiting::Of {
                    tree: &viewed.tree,
                    through: &taking.through,
                    checkouts: checkouts.as_deref(),
                    node,
                    runs: &waiting::runs_of(&events),
                };
                // A session whose run is not open began with this input at the latest, or before the look at its folder. Where the
                // clock was set back since the stamp, that look came first by it.
                let since = [stamp.map(|stamp| stamp.at), taking.through.came()];
                let since = since.into_iter().flatten().min();
                of.begin(&seen, |_| since);
                let input = |folder| {
                    let own = own.ok_or_else(|| StoreError::new(hive_core::clock::NoEntropy))?;
                    let kind = match source {
                        Source::StatusLine => Kind::StatusLine,
                        _ => Kind::Hook,
                    };
                    let secrets = tells(Some(own))?;
                    Ok(waits::Input {
                        stamp: own,
                        said: Said {
                            by_key: door == HookDoor::Key,
                            decided: decisions.iter().map(text_of).collect(),
                            secrets: secrets.iter().map(text_of).collect(),
                            answered: kept_by.is_none().then(|| went.clone()),
                            stated: stated.as_ref().map(|version| version.as_str().to_owned()),
                            life: Life::of(&events),
                            order: is_live.then_some(own.at),
                            ..Said::of(kind, folder)
                        },
                        note: noted.clone().unwrap_or_default(),
                        body: body.to_vec(),
                    })
                };
                if waited.is_some() {
                    waiting::goes_on(&mut seen, &of);
                } else if let Some(kept) = folders.keeps(&harness, &mut seen, &of, input)? {
                    watched();
                    match (&twin, named_by) {
                        // Nothing of it comes to the log, so what its twin says counts by itself.
                        _ if kept == waits::Kept::Lost => {}
                        (Some(twin), _) => lock(&twins).back(&twin.stamp),
                        (None, Some((stamp, name))) => lock(&twins).waits(name, door, stamp),
                        (None, None) => {}
                    }
                    if let Some((stamp, ruled)) = answered.filter(|_| !held) {
                        lock(&answers).keep(stamp, ruled);
                    }
                    return Ok(Took::Hook {
                        adapter,
                        harness,
                        observed: Ok(Box::new(Read {
                            skipped: if again { Vec::new() } else { skipped },
                            ask,
                            ruled,
                            not_reached,
                            due,
                            nothing,
                            tested,
                        })),
                    });
                }
            }
            if again {
                // What was decided of the input is all that its batch holds: the take before it, of
                // this input or of the other hook of its firing, wrote what the harness did.
                let mut decided = decisions;
                let mut corrected = !by_the_shim.is_empty();
                decided.extend(by_the_shim);
                // A text that went on without the answer of the take before, which was to keep it back.
                let told = tells(stamp)?;
                corrected |= !told.is_empty();
                decided.extend(told);
                let mut decided = if decided.is_empty() {
                    Vec::new()
                } else {
                    let handed = Handed {
                        events: decided,
                        seen: Vec::new(),
                    };
                    let named = &adapter.declaration().harness;
                    let around = taking.around(declarations.as_ref());
                    ingest
                        .take_given_of(Some(named), handed, &viewed.tree, writer, &around)
                        .map_err(not_taken)?
                };
                let around = taking.around(declarations.as_ref());
                decided.extend(over_budget(
                    (inbox.as_ref(), spawned.as_ref()),
                    &viewed.tree,
                    writer,
                    (ingest, node),
                    &around,
                )?);
                // The answer of the daemon did not reach the harness: a permission that it refused
                // waits for the person, unless the shim refused it too.
                if corrected {
                    viewed.settled.take(&events, refusal.is_some());
                    let around = taking.around(declarations.as_ref());
                    decided.extend(inboxed(
                        inbox.as_ref(),
                        &mut viewed,
                        writer,
                        view,
                        (ingest, node),
                        &around,
                        (refusal.as_ref(), (&taking.through, &[]), None),
                    )?);
                }
                watched();
                if let Some(stamp) = stamp.filter(|_| twin.is_some()) {
                    // Its shim may have kept it in the spool as well, and its twin is known no more.
                    *lock(&recorded) = Some(stamp);
                    let at = decided
                        .iter()
                        .filter_map(changed_at)
                        .max_by_key(Position::change)
                        .or(viewed.at);
                    lock(&taken).take(stamp, at);
                    if let Some((stamp, ruled)) = answered {
                        lock(&answers).keep(stamp, ruled);
                    }
                }
                return Ok(Took::Hook {
                    adapter,
                    harness,
                    observed: Ok(Box::new(Read {
                        skipped: Vec::new(),
                        ask,
                        ruled,
                        not_reached,
                        due,
                        nothing,
                        tested,
                    })),
                });
            }
            let is_refused = refusal.is_some() || went == waits::Answered::Refused;
            viewed.settled.take(&events, is_refused);
            let told = tells(own)?;
            events.extend(told);
            events.extend(decisions);
            events.extend(by_the_shim);
            // A session that starts below a checkout has the registry add the checkout before
            // its run is filed (`Checkouts`).
            let declarations = {
                let viewed = &mut *viewed;
                let of = waiting::Of {
                    tree: &viewed.tree,
                    through: &taking.through,
                    checkouts: checkouts.as_deref(),
                    node,
                    runs: &waiting::runs_of(&events),
                };
                let declarations = declared_below(&of, &seen, &mut viewed.asked, declarations)?;
                of.files(&seen);
                declarations
            };
            let around = taking.around(declarations.as_ref());
            let ended =
                stamp.map(|stamp| ends_of(&events, stamp, &harness, (&taking.through, read)));
            let searched = (&taking.through, (&body[..], read));
            reported(inbox.as_ref(), &mut events, calls, searched, writer)?;
            // The harness of the adapter that read the input, which a session that the batch opens
            // and does not start is met under (`session.met`).
            let named = &adapter.declaration().harness;
            let asked_in = seen.clone();
            let turns = events
                .iter()
                .filter(|event| matches!(event.data, Data::TurnEnded(_) | Data::SessionEnded(_)));
            let turns: Vec<_> = turns.filter_map(|event| event.session).collect();
            let handed = Handed { events, seen };
            let mut appended = ingest
                .take_given_of(Some(named), handed, &viewed.tree, writer, &around)
                .map_err(not_taken)?;
            if let Some((session, end, opened)) = late {
                // The end that the late input came before, taken again after it (the module doc,
                // The ends taken again).
                let taking = Taking::of(
                    Some(end.stamp),
                    (&hub_clock, &hub_entropy),
                    taking.through.clone(),
                );
                let (clock, entropy) = taking.sources();
                let known = KnownSessions {
                    tree: &viewed.tree,
                    open: &viewed.open,
                    at: clock.now(),
                    hiding: None,
                    beside: Some((session, opened.as_slice())),
                    launched: Some(LaunchedOf::new(named, launches.as_deref())),
                };
                let cx = Cx::new(node, clock, entropy, &known).with_person(Some(person));
                if end.harness == harness
                    && let Ok(observed) = adapter.observe(Input::new(&source, &end.input), &cx)
                {
                    let seen: Vec<SeenSession> = observed.seen.into_iter().map(seen_of).collect();
                    let handed = Handed {
                        events: observed.events,
                        seen,
                    };
                    let around = taking.around(declarations.as_ref());
                    // Its changes are of this job: the record of the take holds the newest.
                    appended.extend(
                        ingest
                            .take_given_of(Some(named), handed, &viewed.tree, writer, &around)
                            .map_err(not_taken)?,
                    );
                }
            }
            // What the inbox raises and what falls due, after the events of the input (`inbox.rs`).
            let around = taking.around(declarations.as_ref());
            appended.extend(over_budget(
                (inbox.as_ref(), spawned.as_ref()),
                &viewed.tree,
                writer,
                (ingest, node),
                &around,
            )?);
            appended.extend(inboxed(
                inbox.as_ref(),
                &mut viewed,
                writer,
                view,
                (ingest, node),
                &around,
                (refusal.as_ref(), (&taking.through, &asked_in), None),
            )?);
            appended.extend(turned(
                (inbox.as_ref(), &turns),
                &mut viewed,
                writer,
                view,
                (ingest, node),
                &around,
            )?);
            drop(hiding);
            drop(kept_ends);
            // Before anything is noted that is not of the store, which takes back what it wrote.
            taking.through.is_known()?;
            if let Some(ended) = ended {
                let mut kept = lock(&ends);
                for (session, end) in ended {
                    kept.keep(session, end);
                }
            }
            if let Some(stamp) = stamp {
                // The settling is told before the stamp is recorded, so that no stamp is held
                // whose job no settling lets go.
                *lock(&recorded) = Some(stamp);
                let at = appended
                    .iter()
                    .filter_map(changed_at)
                    .max_by_key(Position::change)
                    .or(viewed.at);
                lock(&taken).take(stamp, at);
            }
            if let Some((stamp, name)) = named_by {
                lock(&twins).take(name, door, stamp);
            }
            if let Some((stamp, ruled)) = answered {
                lock(&answers).keep(stamp, ruled);
            }
            watched();
            Ok(Took::Hook {
                adapter,
                harness,
                observed: Ok(Box::new(Read {
                    // Of one that waited it was said as it came.
                    skipped: if waited.is_some() {
                        Vec::new()
                    } else {
                        skipped
                    },
                    ask,
                    ruled,
                    not_reached,
                    due,
                    nothing,
                    tested,
                })),
            })
        };
        // The answer of a hook that no rule decided is given once what its job wrote is written,
        // and waits for no sync of the disk. Whether a rule decides is known in the job alone, so
        // the wait for the sync of a decision comes after it ([`Kept::ruled`], the module doc,
        // The rules).
        let step = match origin {
            Origin::Waited(.., step) => step.clone(),
            _ => InOrder::new(false),
        };
        let place = step.next();
        let (job, settle) = (place.job(job), place.settle(settle));
        match self.hand_off_looked(look, job, settle, Durability::Written, true) {
            Ok(waiting) => Served::Waits(waiting),
            Err(not) => {
                let is_full = matches!(not, NotWritten::Busy(Busy::Full));
                if is_full
                    && since.is_some()
                    && self.rules.is_some()
                    && let Some(line) = self.unasked.refused(self.clock.now())
                {
                    self.diagnostics.say(line);
                }
                Served::Whole(not_written(&not))
            }
        }
    }

    /// Takes a body of telemetry of a harness, in the order of a route: the path, where a harness
    /// without a receiver or a signal that OpenTelemetry does not name is `404`; the method, `POST`
    /// alone; the query, which telemetry does not take; the body, of at most [`TELEMETRY_MOST`]
    /// bytes; whether the receiver takes its signal and its content type; and then what the
    /// receiver makes of it, in parts, each handed by [`Hub::telemetry_part`] (the module doc of
    /// `telemetry.rs`, In parts).
    fn telemetry(
        &mut self,
        method: &str,
        harness: &str,
        signal: &str,
        request: &Request<'_>,
    ) -> Served {
        let receiver = self
            .receivers
            .iter()
            .find(|receiver| receiver.harness() == harness)
            .cloned();
        let (Some(receiver), Some(signal)) = (receiver, Signal::of(signal)) else {
            return Served::Whole(refused(
                ErrorCode::NotFound,
                "No receiver takes this signal of telemetry of a harness of this name.",
            ));
        };
        if method != "POST" {
            return Served::Whole(server::problem(
                &Problem::new(ErrorCode::MethodNotAllowed, "Telemetry is posted."),
                &[Method::Post],
            ));
        }
        if !request.query.is_empty() {
            return Served::Whole(refused(
                ErrorCode::BadParameter,
                "Telemetry takes no query.",
            ));
        }
        if request.body.len() > TELEMETRY_MOST {
            return Served::Whole(refused(
                ErrorCode::BodyTooLarge,
                &format!("A body of telemetry is at most {TELEMETRY_MOST} bytes."),
            ));
        }
        let content_type = request
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
            .map_or("", |(_, value)| *value)
            .to_owned();
        if let Err(not) = receiver.takes(signal, &content_type) {
            return Served::Whole(telemetry::not_received(&not));
        }
        Served::Telemetry(Box::new(Telemetering {
            receiver,
            body: request.body.to_vec(),
            content_type,
            harness: harness.to_owned(),
        }))
    }

    /// Hands the part `body` of a body of telemetry that [`Hub::telemetry`] took to the writer of
    /// the store as one job, as [`Hub::hand`] hands the input of a part: the receiver reads it over
    /// the tree and what stands open as the writer sees them, with the clock and the source of
    /// randomness of the daemon, and the ingest takes what it observed in the same job, filed by
    /// the folders that declare a project as they stand when the job is handed off. The job is not
    /// among the jobs of the hub in flight, and it asks only to be written, but for the `last`
    /// part, which asks for the sync (the module doc of `telemetry.rs`, In parts). A keeper whose
    /// queue is full, or that stopped, is answered `503` with `Retry-After`.
    ///
    /// # Errors
    ///
    /// The answer to the body where the keeper does not take the job.
    pub fn telemetry_part(
        &mut self,
        telemetering: &Telemetering,
        body: Vec<u8>,
        last: bool,
    ) -> Result<Waiting, Answer> {
        self.telemetry_of(telemetering, body, last, None)
    }

    /// [`Hub::telemetry_part`], of the session `only` alone where one is given, which waited for its folder, in its step.
    fn telemetry_of(
        &mut self,
        telemetering: &Telemetering,
        body: Vec<u8>,
        last: bool,
        only: Option<(SessionId, &InOrder)>,
    ) -> Result<Waiting, Answer> {
        let step = only.map_or_else(|| InOrder::new(false), |(_, step)| step.clone());
        let only = only.map(|(session, _)| session);
        let receiver = Arc::clone(&telemetering.receiver);
        let content_type = telemetering.content_type.clone();
        let harness = telemetering.harness.clone();
        // The harness of the receiver that reads the body, which a session that telemetry alone
        // names is met under (`session.met`). A name that is not one of a harness meets nobody.
        let named: Option<HarnessName> = harness.parse().ok();
        let folders = self.folders.clone();
        let (hub_clock, hub_entropy) = (Arc::clone(&self.clock), Arc::clone(&self.entropy));
        let taking = self.taking(None);
        let asks = taking.through.clone();
        let declarations = Arc::clone(&self.declarations);
        let checkouts = self.checkouts.clone();
        let (node, person) = (self.installation.node, self.installation.person);
        let (ingest, viewed) = (self.ingest, Arc::clone(&self.viewed));
        let back = self.back();
        let settle = fold::Back::settle(back.as_ref(), |_| {});
        let launches = self.launches.now();
        let job = move |writer: &mut S, view: Viewing<S>| {
            let mut viewed = viewed.lock().unwrap_or_else(PoisonError::into_inner);
            viewed.catch_up(writer, view)?;
            let mut brought = false;
            let (observed, said, said_once) = loop {
                let (clock, entropy) = taking.sources();
                let known = KnownSessions {
                    tree: &viewed.tree,
                    open: &viewed.open,
                    at: clock.now(),
                    hiding: None,
                    beside: None,
                    launched: named
                        .as_ref()
                        .map(|harness| LaunchedOf::new(harness, launches.as_deref())),
                };
                let cx = Cx::new(node, clock, entropy, &known).with_person(Some(person));
                let Received {
                    observed,
                    said,
                    said_once,
                } = match receiver.receive(&body, &cx) {
                    Ok(received) => received,
                    // A body that does not read writes nothing.
                    Err(not) => {
                        return Ok(Took::Telemetry {
                            content_type,
                            harness,
                            received: Err(not),
                        });
                    }
                };
                // A folded group that the events name comes back before they are taken, and the
                // body is read again over the tree that holds it, as for a hook (`fold.rs`).
                if let (Some(back), false) = (&back, brought) {
                    brought = true;
                    if back.door(&mut viewed, writer, view, &observed.events)? {
                        continue;
                    }
                }
                break (observed, said, said_once);
            };
            let Observed {
                mut events,
                skipped,
                seen,
                ..
            } = observed;
            let seen: Vec<SeenSession> = seen.into_iter().map(seen_of).collect();
            if let Some(session) = only {
                events.retain(|event| event.session == Some(session));
            } else if let Some(folders) = &folders {
                let at = hub_clock.now();
                let stamp = stamp_of(at, hub_entropy.as_ref());
                let stamp = stamp.ok_or_else(|| StoreError::new(hive_core::clock::NoEntropy))?;
                let input = |folder, life| waits::Input {
                    stamp,
                    said: Said {
                        life,
                        order: Some(stamp.at),
                        ..Said::of(Kind::Telemetry(content_type.clone()), folder)
                    },
                    note: Note::default(),
                    body: body.clone(),
                };
                folders.keeps_telemetry(&harness, &mut events, input, checkouts.as_deref())?;
            }
            // A session that starts below a checkout has the registry add the checkout before its
            // run is filed, as for a hook (`Checkouts`).
            let declarations = {
                let viewed = &mut *viewed;
                let of = waiting::Of {
                    tree: &viewed.tree,
                    through: &taking.through,
                    checkouts: checkouts.as_deref(),
                    node,
                    runs: &waiting::runs_of(&events),
                };
                declared_below(&of, &seen, &mut viewed.asked, declarations)?
            };
            ingest
                .take_given_of(
                    named.as_ref(),
                    Handed { events, seen },
                    &viewed.tree,
                    writer,
                    &taking.around(declarations.as_ref()),
                )
                .map_err(not_taken)?;
            Ok(Took::Telemetry {
                content_type,
                harness,
                received: Ok(Told {
                    skipped,
                    said,
                    said_once,
                }),
            })
        };
        let durability = if last {
            Durability::Synced
        } else {
            Durability::Written
        };
        let place = step.next();
        let job = place.job(on_what_is_known(&asks, job));
        let settle = place.settle(settle);
        match self.hand_off_counted(job, settle, durability, false) {
            Ok(waiting) => Ok(waiting),
            Err(NotWritten::Busy(busy)) => Err(telemetry::busy(busy)),
            Err(not) => Err(not_written(&not)),
        }
    }

    /// Takes a body of telemetry whole, its parts one after another on this thread under the lock
    /// of the hub, giving way to nothing, as a test without a socket reads it ([`Hub::handle`]).
    fn telemetry_whole(&mut self, telemetering: &Telemetering) -> Answer {
        let parts = telemetering.parts();
        let count = parts.len();
        let mut answer = refused(ErrorCode::Internal, "A body of telemetry had no part.");
        for (n, part) in parts.into_iter().enumerate() {
            let waiting = match self.telemetry_part(telemetering, part, n + 1 == count) {
                Ok(waiting) => waiting,
                Err(answer) => return answer,
            };
            answer = self.answer_kept(waiting.kept_now());
            if answer.status != 200 {
                return answer;
            }
        }
        answer
    }

    /// Closes each run that the ingest opened, or that a launch opened by itself, whose
    /// sessions all ended [`CLOSE_AFTER_MS`](hive_store::ingest::CLOSE_AFTER_MS) ago or more, by the clock of the
    /// daemon: B09's close of a run, which the socket calls on its tick (`listen.rs`). The close is
    /// written at the time that its rule names, whenever the tick comes. It is `None` where the
    /// projections hold no run to close, or where the keeper takes no job now, and the next tick
    /// looks again; otherwise it is the wait for the job of the close, which reads the tree as the
    /// writer sees it, and which the caller hands back to [`Hub::closed`].
    ///
    /// The job asks for a sync of the journal, but on a tick that comes back to back after a tick
    /// that folded and does not count (`Hub::back_to_back`), where it asks only that the close be
    /// written, as the job of a hook does, so that the hooks committed with it do not wait for a
    /// sync up to thirty times a minute while the fold runs. The answer of the close decides
    /// nothing: its job catches the projections up. Its time is the one that its rule names and
    /// not the time of the tick, so a close that a loss of power takes is written again, the same,
    /// by the first tick after the start that finds the run due; and a job that decides on it asks
    /// for a sync of its own, which takes the journal to the disk through the close, as the
    /// journal is synced in its order. A tick that counts, once a minute, asks for the sync as the
    /// tick did before the fold.
    pub fn close_runs(&mut self) -> Option<Waiting> {
        let now = self.clock.now();
        if tree_of(&self.projections()).to_close(now).is_empty() {
            return None;
        }
        let taking = self.taking(None);
        let declarations = Arc::clone(&self.declarations);
        let (ingest, viewed) = (self.ingest, Arc::clone(&self.viewed));
        let job = move |writer: &mut S, view: Viewing<S>| {
            let mut viewed = viewed.lock().unwrap_or_else(PoisonError::into_inner);
            viewed.catch_up(writer, view)?;
            ingest
                .close_runs(&viewed.tree, writer, &taking.around(declarations.as_ref()))
                .map_err(not_taken)?;
            Ok(Took::Closed)
        };
        let durability = if self.back_to_back() {
            Durability::Written
        } else {
            Durability::Synced
        };
        self.hand_off_settled(job, |_| {}, durability).ok()
    }

    /// Ends `lost` each session that the watch of the harnesses holds whose harness this tick and
    /// the tick before found gone and whose end the tree does not hold (`watch.rs`): the end that
    /// the ingest writes for a session whose process is gone, which the socket asks for on the tick
    /// of the ends (`listen.rs`). The hub looks at the watch with the tree of its projections, and
    /// hands what it found to a job of the writer, which reads the tree as the writer sees it,
    /// after the jobs of the hooks handed before it: the job lets go of each session that both
    /// trees hold no start of, or an end of, and ends each session whose harness is gone that the
    /// watch still holds as gone, or under the process that the look found gone (`Watched::still`).
    /// It is `None` where the look found nothing to let go of or to end, or where the keeper takes
    /// no job now, and the next tick looks again; otherwise it is the wait for the job, which the
    /// caller hands back to [`Hub::lost`]. Once the keeper keeps the job, the watch lets go of each
    /// session that it ended so (`Watched::ended`), and a later tick of one that ended otherwise;
    /// a job that is not kept, as one that failed after an end, whose end the store then took
    /// back, leaves each session in the watch as it found it, for the next tick. Before it looks,
    /// it watches the process of each record of a live process that the last look of the importer
    /// handed (`watch.rs`, The records).
    pub fn lose_gone(&mut self) -> Option<Waiting> {
        // Before the trees are asked: what goes to the log meanwhile is in them by then.
        let waits = self.waits();
        let waiting = waits.as_ref().map(|waits| lock(waits).unended());
        let waiting = waiting.unwrap_or_default();
        self.watch_records(&waiting);
        self.records_taken.extend(self.records.keys().cloned());
        let mut looked = {
            let followers = self.projections();
            let tree = tree_of(&followers);
            let mut watch = lock(&self.watch);
            let looked = watch.look(|session| !waiting.contains(&session) && done(tree, session));
            watch.forget_starts(|session| match tree.run_and_agent(session) {
                Some(_) => Some(end_of(tree, session)),
                None => waiting.contains(&session).then_some(None),
            });
            looked
        };
        self.waiting_gone(&waiting, &mut looked);
        if looked.is_empty() {
            return None;
        }
        let taking = self.taking(None);
        let declarations = Arc::clone(&self.declarations);
        let (ingest, viewed) = (self.ingest, Arc::clone(&self.viewed));
        let (inbox, node) = (self.inbox(), self.installation.node);
        let (watch, settled) = (Arc::clone(&self.watch), Arc::clone(&self.watch));
        // The sessions that the job ended, as the watch held each, which the watch lets go of once
        // the keeper keeps the job.
        let ending: Arc<Mutex<Vec<Lost>>> = Arc::default();
        let ended = Arc::clone(&ending);
        let job = move |writer: &mut S, view: Viewing<S>| {
            let waiting = waits
                .map(|waits| lock(&waits).unended())
                .unwrap_or_default();
            let mut viewed = viewed.lock().unwrap_or_else(PoisonError::into_inner);
            viewed.catch_up(writer, view)?;
            let done = |tree: &Tree, session| !waiting.contains(&session) && done(tree, session);
            let lose: Vec<SessionId> = {
                let mut watch = lock(&watch);
                for session in looked.done {
                    if done(&viewed.tree, session) {
                        watch.let_go(session);
                    }
                }
                let mut lose = Vec::new();
                for (session, held) in looked.gone {
                    if !watch.still(session, held) {
                        // A hook moved it to another process after the look.
                        continue;
                    }
                    if done(&viewed.tree, session) {
                        watch.let_go(session);
                    } else {
                        lose.push(session);
                    }
                }
                lose
            };
            let around = taking.around(declarations.as_ref());
            for session in lose.iter().copied() {
                ingest
                    .lost(session, &viewed.tree, writer, &around)
                    .map_err(not_taken)?;
                // Once the job is kept, the watch lets go of it, and a record of the process that
                // it ended under holds it no more: a later step that fails, or a group that does
                // not commit, takes the end back from the store, and the watch keeps it for the
                // next tick.
                lock(&ending).extend(lock(&watch).ending(session));
                // The tree of the writer takes the end before the next one, so that each reads it.
                viewed.catch_up(writer, view)?;
            }
            // An end takes the cause of an item of its session away (`inbox.rs`).
            inboxed(
                inbox.as_ref(),
                &mut viewed,
                writer,
                view,
                (ingest, node),
                &around,
                (None, (&taking.through, &[]), None),
            )?;
            turned(
                (inbox.as_ref(), &lose),
                &mut viewed,
                writer,
                view,
                (ingest, node),
                &around,
            )?;
            Ok(Took::Lost)
        };
        let settle = move |kept: bool| {
            if kept {
                let mut watch = lock(&settled);
                for lost in lock(&ended).drain(..) {
                    watch.ended(lost);
                }
            }
        };
        self.hand_off_settled(job, settle, Durability::Synced).ok()
    }

    /// Takes those of `waiting`, the sessions that wait for their folder, out of what the tick found gone, and keeps them: the log
    /// holds no start of such a one that could end, and it counts as live no more (`Hub::waiting_live`). The watch holds it on, so
    /// that a tick ends it once it is in the log.
    fn waiting_gone(&mut self, waiting: &BTreeSet<SessionId>, looked: &mut watch::Looked) {
        let gone = (looked.gone).extract_if(.., |(session, _)| waiting.contains(session));
        let gone: Vec<_> = gone.collect();
        if gone.is_empty() && self.gone.is_empty() {
            return;
        }
        let now = self.clock.now();
        let heard = self.waits().map(|waits| lock(&waits).running(now));
        let heard = heard.unwrap_or_default();
        let watch = lock(&self.watch);
        (self.gone).retain(|one, (held, _)| waiting.contains(one) && watch.still(*one, *held));
        for (session, held) in gone {
            let last = heard.get(&session).copied().unwrap_or(now);
            self.gone.entry(session).or_insert((held, last));
        }
    }

    /// Brings the projections up to the ends of the sessions whose harness is gone that the tick
    /// asked for, once their job is kept, and says why where it was not: the next tick asks again.
    pub fn lost(&mut self, kept: Kept) {
        if let Err(not) = self.follow_kept(kept) {
            self.diagnostics.say(format!(
                "hive daemon: the sessions whose harness is gone were not ended, and the next tick tries again: {not}"
            ));
        }
    }

    /// Keeps whether the importer of transcripts of `harness` runs: no session that nothing sees
    /// ends before the first whole look of each importer that runs (`unseen.rs`, The first looks).
    pub fn importing(&mut self, harness: &str, runs: bool) {
        self.unseen.importing(harness, runs);
    }

    /// Takes in what a look of the importer of transcripts found (`quiet.rs`).
    pub fn looked(&mut self, mut look: Look) {
        if let Some(folders) = &self.folders {
            folders.looked(look.is_cut);
        }
        let read = std::mem::take(&mut look.records);
        if !read.skipped.keys().eq(self.records_skipped.iter()) {
            if !read.skipped.is_empty() {
                let counts: Vec<String> = read
                    .skipped
                    .iter()
                    .map(|(version, count)| format!("{count} of version {version}"))
                    .collect();
                self.diagnostics.say(format!(
                    "hive daemon: records of live processes of {} that this node cannot judge, of a shape that no tested release wrote or whose time of the start of the process is of no form known on this system, are skipped, and their sessions end as quiet ones: {}",
                    look.harness,
                    counts.join(", ")
                ));
            }
            self.records_skipped = read.skipped.into_keys().collect();
        }
        self.records.insert(look.harness.clone(), read.records);
        self.quiet.take(look);
    }

    /// Watches the process of each record of a live process of a harness that the last look
    /// handed, whose session the tree of the projections holds the start of and no end of, and
    /// that Hive did not launch, unless the watch ended that session under that process before; and
    /// lets go of each other session that the watch holds under that process (`watch.rs`, The
    /// records). One of `waiting`, those that wait for their folder, is watched as well. The tick of the ends does so before it
    /// looks at the watch.
    fn watch_records(&self, waiting: &BTreeSet<SessionId>) {
        if self.records.values().all(Vec::is_empty) {
            return;
        }
        let followers = self.projections();
        let tree = tree_of(&followers);
        let now = self.clock.now();
        let mut watch = lock(&self.watch);
        for (harness, records) in &self.records {
            let Ok(named) = harness.parse::<HarnessName>() else {
                continue;
            };
            for record in records {
                let session = tree
                    .session_of(&named, &record.session)
                    .map(|(_, _, session)| session)
                    .or_else(|| {
                        let session = SessionId::derived(&named, None, &record.session);
                        waiting.contains(&session).then_some(session)
                    });
                // Its process runs the session that it names now, and no other.
                watch.moved_on(record, session);
                let Some(session) = session else {
                    continue;
                };
                let written = record
                    .updated_ms
                    .and_then(|millis| Timestamp::from_unix_millis(millis).ok())
                    .unwrap_or(now);
                let is_done = !waiting.contains(&session) && done(tree, session);
                if is_done || tree.launched(session) {
                    // The watch does not follow it by this record, and its process is a session's
                    // all the same while it runs.
                    watch.name_record(session, record, written);
                    continue;
                }
                watch.watch_record(session, record, written);
            }
        }
    }

    /// Ends `lost` each session that the looks of the importer found quiet (`quiet.rs`): read whole,
    /// and its last event and the last growth of its transcripts that a look saw an hour or more
    /// before the clock of the daemon, or its transcripts found quiet by the whole looks of an
    /// hour. The socket asks for it on the tick of the ends (`listen.rs`). It ends one that the
    /// tree of the projections holds the start of and no end of, in which no harness that the watch
    /// knows may still wait (`Watched::may_wait`), and that Hive did not launch, as many as the
    /// budget of the job lets it ([`Spent`]), and the next ticks the rest (`quiet.rs`, The end). After the quiet sessions,
    /// within the same budget, it ends each session that nothing sees once its last event and the
    /// last take of it lie a day before the clock, or an hour after the start for the sessions of the log, after the
    /// first whole look of each importer that runs ([`judged`], `unseen.rs`). Such a one that Hive launched it ends not
    /// here: it keeps it for what the tick asks next, beside the lock ([`Hub::asks_of_the_launched`]). It forgets each quiet session whose end the tree holds, and
    /// keeps one whose start it does not hold yet. It gives the job, with each session to end, the
    /// last time that the session showed life as the tree of the projections holds it
    /// (`Tree::lost_at`). The job of the writer reads the tree as the writer sees it and the watch
    /// again, after the jobs handed before it, and ends through `Ingest::lost` each session that
    /// still has no end, that no hook moved into the watch meanwhile, and whose last sign of life
    /// the tree of the writer holds no later than the hub saw it, whatever made it due, at that
    /// time: a line that a part wrote since the hub looked keeps its session. It is `None` where no
    /// session is to end or where the keeper takes no job now, and the next tick looks again;
    /// otherwise it is the wait for the job, which the caller hands back to [`Hub::lost_quiet`].
    pub fn lose_quiet(&mut self) -> Option<Waiting> {
        let now = self.clock.now();
        let (lose, ended, launched) = {
            let followers = self
                .followers
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let tree = tree_of(&followers);
            let session_of = |harness: &str, id: &str| {
                let named = harness.parse::<HarnessName>().ok()?;
                let reported = ExternalId::from_reported(id).ok()?;
                tree.session_of(&named, &reported)
                    .map(|(_, _, session)| session)
            };
            let due = self.quiet.due(now, |harness, id| {
                session_of(harness, id).and_then(|session| tree.lost_at(session))
            });
            let watch = lock(&self.watch);
            let mut lose = Vec::new();
            let mut ended = Vec::new();
            let mut launched = Vec::new();
            for Due {
                harness,
                session: id,
                ..
            } in due
            {
                let Some(session) = session_of(&harness, &id) else {
                    // No start of it yet: it waits for one.
                    continue;
                };
                if done(tree, session) {
                    ended.push((harness, id));
                } else if !watch.may_wait(session) && !tree.launched(session) {
                    // With the last sign of life that the hub saw, which the job holds it to.
                    if let Some(at) = tree.lost_at(session) {
                        lose.push((session, at));
                    }
                }
            }
            // After the quiet ones, the sessions that nothing sees (`unseen.rs`), once each
            // importer that runs had a whole look.
            if let Some(at) = followers.at() {
                self.unseen.took(now, at.change());
            }
            let quiet = &self.quiet;
            let looked = (self.unseen.importers()).all(|harness| quiet.had_a_whole_look(harness));
            if looked {
                let unended = one_of::<Unended>(&followers);
                let ending: BTreeSet<SessionId> =
                    lose.iter().map(|(session, _)| *session).collect();
                let due = self.unseen.due(unended, now);
                let read = self.unseen.read();
                for session in due {
                    match judged(tree, (unended, read), quiet, &watch, session, now) {
                        Fate::LetGo => self.unseen.let_go(session),
                        Fate::Held => {}
                        Fate::Launched(at) => launched.push((session, at)),
                        Fate::Ends(at) => {
                            if !ending.contains(&session) {
                                lose.push((session, at));
                            }
                        }
                    }
                }
            }
            (lose, ended, launched)
        };
        for (harness, id) in ended {
            self.quiet.forget(&harness, &id);
        }
        self.launched.found = launched;
        self.lose(lose)
    }

    /// Hands the writer the job that ends each session of `lose` as lost at its last sign of life, which stands beside it
    /// ([`Hub::lose_quiet`]). `None` where there is none, or where the keeper takes no job now.
    fn lose(&mut self, lose: Vec<(SessionId, Timestamp)>) -> Option<Waiting> {
        if lose.is_empty() {
            return None;
        }
        let taking = self.taking(None);
        let declarations = Arc::clone(&self.declarations);
        let (ingest, viewed) = (self.ingest, Arc::clone(&self.viewed));
        let (inbox, node) = (self.inbox(), self.installation.node);
        let watch = Arc::clone(&self.watch);
        let job = move |writer: &mut S, view: Viewing<S>| {
            let around = taking.around(declarations.as_ref());
            let mut spent = Spent::began(around.clock.now());
            let mut viewed = viewed.lock().unwrap_or_else(PoisonError::into_inner);
            viewed.catch_up(writer, view)?;
            for (session, at) in lose {
                let before = around.clock.now();
                if !spent.more(before) {
                    // The budget is spent: the next tick ends the rest.
                    break;
                }
                // A hook that named its process since the look moved it into the watch, or says that
                // a harness of it runs.
                if lock(&watch).may_wait(session) {
                    continue;
                }
                // A line that a part wrote since the hub looked: the session went on.
                if viewed.tree.lost_at(session).is_some_and(|last| last > at) {
                    continue;
                }
                ingest
                    .lost(session, &viewed.tree, writer, &around)
                    .map_err(not_taken)?;
                // The tree of the writer takes the end before the next one, so that each reads it.
                viewed.catch_up(writer, view)?;
                spent.ended(before, around.clock.now());
            }
            // An end takes the cause of an item of its session away (`inbox.rs`).
            inboxed(
                inbox.as_ref(),
                &mut viewed,
                writer,
                view,
                (ingest, node),
                &around,
                (None, (&taking.through, &[]), None),
            )?;
            Ok(Took::Lost)
        };
        self.hand_off(job).ok()
    }

    /// Brings the projections up to the ends of the quiet sessions that the tick asked for, once
    /// their job is kept, and says why where it was not: the next tick asks again.
    pub fn lost_quiet(&mut self, kept: Kept) {
        if let Err(not) = self.follow_kept(kept) {
            self.diagnostics.say(format!(
                "hive daemon: the sessions whose transcripts stay quiet were not ended, and the next tick tries again: {not}"
            ));
        }
    }

    /// What the looks of the importer found, as the hub keeps it.
    #[cfg(test)]
    pub(crate) fn quiet(&mut self) -> &mut Quiet {
        &mut self.quiet
    }

    /// Opens the scheduler of a daemon that opened at `opened`, with the jobs that `jobs.toml` in
    /// `home` switches on, whose asks go to `seams` (the module doc, The scheduler). Where the file
    /// does not read, every job is off, and the daemon says why.
    pub fn schedule(&mut self, home: &Path, opened: Timestamp, seams: Arc<dyn Seams>) {
        let scheduler = Scheduler::open(home, opened, self.installation.node);
        if let Some(unread) = scheduler.unread() {
            self.diagnostics.say(format!("hive daemon: {unread}"));
        }
        self.scheduling = Some(Scheduling {
            scheduler: Arc::new(Mutex::new(scheduler)),
            home: home.to_path_buf(),
            opened,
            seams,
        });
    }

    /// Has the asks of the jobs go to what `over` makes of their seams. A hub without a scheduler asks nothing.
    pub fn jobs_ask(&mut self, over: &mut OverSeams<'_>) {
        if let Some(scheduling) = &mut self.scheduling {
            scheduling.seams = over(Arc::clone(&scheduling.seams));
        }
    }

    /// How long the tick of the scheduler waits before its next look: until the next timer is
    /// due, at least [`LEAST_WAIT`] and never more than [`LOOK_EVERY`], and [`LOOK_EVERY`] while
    /// the scheduler stands stopped (the module doc, The scheduler).
    pub fn schedule_wait(&self) -> core::time::Duration {
        let Some(scheduling) = &self.scheduling else {
            return LOOK_EVERY;
        };
        let followers = self.projections();
        let scheduler = lock(&scheduling.scheduler);
        if scheduler.stopped() {
            return LOOK_EVERY;
        }
        followers.get::<Book>().map_or(LOOK_EVERY, |book| {
            scheduler.wait(book, self.clock.now()).max(LEAST_WAIT)
        })
    }

    /// The look of the scheduler at the time of the clock, read once: each batch is handed to the
    /// writer in its order, and the firings whose jobs ask outside are given back, with the seams
    /// that answer them (the module doc, The scheduler). It looks at nothing where the hub has no
    /// scheduler, or where its projections do not follow the log. A scheduler that stopped is
    /// opened again first, over the book that the projections read from the log and with
    /// `jobs.toml` read again, and where that file does not read the daemon says why. It says as well
    /// what became of a start by hand that started nothing.
    pub fn look_on_the_clock(&mut self) -> Looking {
        let Some(scheduling) = &self.scheduling else {
            return Looking {
                waits: Vec::new(),
                outside: Vec::new(),
                seams: Arc::new(scheduler::NotJoined),
            };
        };
        let mut looking = Looking {
            waits: Vec::new(),
            outside: Vec::new(),
            seams: Arc::clone(&scheduling.seams),
        };
        let stopped = lock(&scheduling.scheduler).stopped();
        if stopped {
            self.catch_up_under_the_lock();
        }
        if self.unfolded.is_some() {
            return looking;
        }
        let node = self.installation.node;
        let now = self.clock.now();
        self.has_the_turn();
        let looked = {
            let Some(scheduling) = &self.scheduling else {
                return looking;
            };
            let followers = lock(&self.followers);
            let mut scheduler = lock(&scheduling.scheduler);
            if scheduler.stopped() {
                *scheduler = Scheduler::open(&scheduling.home, scheduling.opened, node);
                if let Some(unread) = scheduler.unread() {
                    self.diagnostics.say(format!("hive daemon: {unread}"));
                }
            }
            let Some(book) = followers.get::<Book>() else {
                return looking;
            };
            let looked = scheduler.look(
                book,
                &followers,
                now,
                (self.clock.as_ref(), self.entropy.as_ref()),
            );
            for line in scheduler.news() {
                self.diagnostics.say(format!("hive daemon: {line}"));
            }
            looked
        };
        match looked {
            Ok(looked) => {
                for pending in looked.batches {
                    looking.waits.extend(self.hand_timers(pending));
                }
                looking.outside = looked.outside;
            }
            Err(stopped) => self.say_stopped(&stopped),
        }
        looking
    }

    /// Ends a firing whose job asked outside, with what its seam answered, at the time of the
    /// clock: the wait for its batch, which the caller hands back to [`Hub::timers_written`], or
    /// `None` where the hub has no scheduler, or the scheduler stopped or the writer took no job.
    pub fn fired_outside(&mut self, outside: Outside, answer: JobAnswer) -> Option<Waiting> {
        let now = self.clock.now();
        let finished = {
            let scheduling = self.scheduling.as_ref()?;
            let followers = lock(&self.followers);
            lock(&scheduling.scheduler).finish(outside, answer, &followers, now)
        };
        match finished {
            Ok(pending) => self.hand_timers(pending),
            Err(stopped) => {
                self.say_stopped(&stopped);
                None
            }
        }
    }

    /// Gives the scheduler what the writer answered of one of its batches, and brings the
    /// projections up to it where it was kept. An answer that is no commit stops the scheduler
    /// until the next look (the module doc, The scheduler).
    pub fn timers_written(&mut self, kept: Kept) {
        let answer = match self.follow_kept(kept) {
            Ok(Took::Timers(appended)) => Ok(appended),
            Ok(other) => Err(StoreError::new(format!(
                "the job of a batch of the timers gave {other:?}"
            ))),
            Err(NotWritten::Store(error)) => Err(error),
            Err(not) => Err(StoreError::new(not.to_string())),
        };
        if answer.is_ok() {
            self.want_shadow();
        }
        let Some(scheduling) = &self.scheduling else {
            return;
        };
        let written = lock(&scheduling.scheduler).written(answer);
        if let Err(stopped) = written {
            self.say_stopped(&stopped);
        }
    }

    /// Hands a batch of the scheduler to the writer, and gives the wait for it. Where the writer
    /// takes no job, nothing was written, and the scheduler stops as at any answer that is no
    /// commit.
    fn hand_timers(&mut self, pending: Pending) -> Option<Waiting> {
        let texts = pending.batch.texts;
        let through = self.through();
        let handed = self.hand_off(move |writer: &mut S, _view: Viewing<S>| {
            Appends::new(writer, &through)
                .append(texts)
                .map(Took::Timers)
        });
        match handed {
            Ok(waiting) => Some(waiting),
            Err(not) => {
                self.timers_written(Kept(Err(not), None));
                None
            }
        }
    }

    /// Says why the scheduler stopped, once: a scheduler that had stopped before says nothing
    /// more.
    fn say_stopped(&self, stopped: &Stopped) {
        let why = match stopped {
            Stopped::Before => return,
            Stopped::Store(error) => error.to_string(),
            Stopped::Refused(refusal) => format!("{refusal:?}"),
            Stopped::NotMade(not) => format!("{not:?}"),
        };
        self.diagnostics.say(format!(
            "hive daemon: the scheduler stopped, as a batch of its timers is not known to be kept, and the next look opens it again over the log: {why}"
        ));
    }

    /// Brings the projections up to the shadow decisions of a pass ([`Hub::decide_shadow`]) once
    /// its job is kept, and says why where it was not: the writer asks them again at the next pass,
    /// which the next job that is kept asks for.
    pub fn shadow_decided(&mut self, kept: Kept) {
        if let Err(not) = self.follow_kept(kept) {
            self.diagnostics.say(format!(
                "hive daemon: the shadow decisions of a pass were not written, and the next pass decides them: {not}"
            ));
        }
    }

    /// Brings the projections up to the close of runs that the tick asked for, once its job is
    /// kept, and says why where it was not: the next tick asks again.
    pub fn closed(&mut self, kept: Kept) {
        if let Err(not) = self.follow_kept(kept) {
            self.diagnostics.say(format!(
                "hive daemon: the runs whose sessions ended were not closed, and the next tick tries again: {not}"
            ));
        }
    }

    /// Writes what falls due in the inbox at the time of the clock of the daemon, where its setting
    /// is on (`inbox.rs`): the expiry of an item whose deadline passed with no answer, at its
    /// deadline, the withdrawal of an item whose cause went away, at the time of that cause, and
    /// the answer of a standing rule that takes the recommendation of an item after its wait. It asks the person about
    /// what `sanitizer.toml` allows, too, and records what they said yes to, also where the setting is off
    /// ([`asks_about_the_allowed`]). Each
    /// answer that did not arrive in its session is given again first ([`Hub::give_answers`]). The
    /// socket asks for it on the tick of the ends (`listen.rs`), so the tick bounds only how late
    /// it is written; the job of each hook writes the expiries and the withdrawals after its events, and
    /// leaves the rules to the tick. It is
    /// `None` where the setting is off and nothing is taken in, where the projections hold nothing due, or where the keeper
    /// takes no job now, and the next tick looks again; otherwise it is the wait for the job, which
    /// reads the inbox as the writer sees it, and which the caller hands back to [`Hub::fell_due`].
    /// Whether a rule may answer where an item was asked is asked of the disk, so the job asks it and not
    /// the hub, and goes by what the tick had looked at before ([`Hub::looks_ahead`]). Here it had nothing looked at.
    pub fn fall_due(&mut self) -> Option<Waiting> {
        self.fall_due_by(items::Looked(None))
    }

    /// The same, where the tick `looked` at the folders.
    pub fn fall_due_by(&mut self, looked: items::Looked) -> Option<Waiting> {
        self.give_answers(true);
        if let Some(guard) = &self.guard
            && guard.reads_the_key()
            && let Some(line) = guard.lifts_nothing()
        {
            self.diagnostics.say(format!("hive daemon: {line}"));
        }
        self.take_the_yeses();
        let inbox = self.inbox();
        let now = self.clock.now();
        let guard = self.guard.clone();
        let waits = guard.as_ref().map(HomeSanitizer::waits).unwrap_or_default();
        let line = without_a_yes(waits.iter());
        let spent = guard
            .as_ref()
            .map(HomeSanitizer::unwritten)
            .unwrap_or_default();
        let (waits, line) = match guard.as_ref().map(HomeSanitizer::asks).transpose() {
            Ok(asks) => (asks.unwrap_or_default(), line),
            // Nobody can say the code of an entry, so nobody is asked about one.
            Err(why) => (Vec::new(), line.map(|line| format!("{line}: {why}"))),
        };
        let yeses = self.yeses.clone();
        let mut hidden = Vec::new();
        let full;
        let (guard, falls) = {
            let followers = self.projections();
            let items = one_of::<Inbox>(&followers);
            let look = allowed::Look::of(waits, items, now, |asking| {
                (guard.as_ref()).is_some_and(|guard| allowed::is_shown(asking, guard))
            });
            full = look.full.filter(|_| inbox.is_some());
            // A closed sanitizer passes no words, and says so itself.
            if guard.as_ref().is_some_and(|guard| guard.closed().is_none()) {
                hidden = look.hidden;
            }
            let asks = inbox.is_some() && !look.unasked.is_empty();
            let guard = guard.filter(|_| asks || !yeses.is_empty() || !spent.is_empty());
            let falls = inbox.as_ref().is_some_and(|inbox| {
                !hive_orch::inbox::due::due(items, now).is_empty()
                    || inbox.standing.is_due(items, tree_of(&followers), now)
                    || ordered::looked(&followers, (&self.world, &self.routing), now, |look| {
                        !over(look, items).is_empty()
                    })
            });
            (guard, falls)
        };
        let line = line.map(|line| {
            if hidden.is_empty() {
                return line;
            }
            format!(
                "{line}: nobody can be asked about the entry {}, since the sanitizer masks a part of its note, of the name \
                 of its pattern or of the question",
                at_lines(hidden.into_iter())
            )
        });
        let line = line.map(|line| match full {
            None => line,
            Some(allowed::Full::Most) => format!(
                "{line}. {} questions about entries wait in the inbox already, so the next one waits for an answer to one \
                 of them",
                allowed::ASKED_MOST
            ),
            Some(allowed::Full::Day) => format!(
                "{line}. The person was asked about {} entries within a day, so the next question waits: something may be \
                 filling the file",
                allowed::ASKED_A_DAY
            ),
        });
        if line != self.waits_said {
            if let Some(line) = &line {
                self.diagnostics.say(format!("hive daemon: {line}"));
            }
            self.waits_said = line;
        }
        if !falls && guard.is_none() {
            return None;
        }
        let taking = self.taking(None);
        let declarations = Arc::clone(&self.declarations);
        let (ingest, viewed) = (self.ingest, Arc::clone(&self.viewed));
        let node = self.installation.node;
        let job = move |writer: &mut S, view: Viewing<S>| {
            let mut viewed = viewed.lock().unwrap_or_else(PoisonError::into_inner);
            let around = taking.around(declarations.as_ref());
            if let Some(guard) = &guard {
                let to = (ingest, node);
                let asks = (guard, inbox.as_ref(), (yeses.as_slice(), spent.as_slice()));
                asks_about_the_allowed(asks, &mut viewed, writer, view, to, &around)?;
            }
            inboxed(
                inbox.as_ref(),
                &mut viewed,
                writer,
                view,
                (ingest, node),
                &around,
                (None, (&taking.through, &[]), Some(looked)),
            )?;
            let recorded = yeses.iter().map(|(asking, _)| asking.yes);
            Ok(Took::Fell(recorded.collect(), spent))
        };
        self.hand_off(job).ok()
    }

    /// [`Hub::fall_due`] at once, where the file that the hub took last had the entry of a yes no more, so that a daemon
    /// that stops before the next tick does not forget the end. `None` where no yes ended.
    pub fn end_yeses(&mut self) -> Option<Waiting> {
        let ends = |guard: &HomeSanitizer| !guard.unwritten().is_empty();
        let ends = self.guard.as_ref().is_some_and(ends);
        ends.then(|| self.fall_due()).flatten()
    }

    /// Brings the projections up to what fell due in the inbox, once its job is kept, and says why
    /// where it was not: the next tick asks again.
    pub fn fell_due(&mut self, kept: Kept) {
        match self.follow_kept(kept) {
            Ok(Took::Fell(recorded, spent)) => {
                (self.yeses).retain(|(asking, _)| !recorded.contains(&asking.yes));
                for yes in spent {
                    if let Some(guard) = &self.guard {
                        guard.is_written(yes);
                    }
                }
            }
            Ok(_) => {}
            Err(not) => self.diagnostics.say(format!(
                "hive daemon: what fell due in the inbox was not written, and the next tick tries again: {not}"
            )),
        }
    }

    /// Has each entry of `sanitizer.toml` hold from here on to which the person said yes in the inbox, as the log says
    /// it (`inbox/allowed.rs`), and keeps a yes that is new for the next tick, which records it ([`Hub::fall_due`]). An answer
    /// that was kept comes here before it is told to whoever gave it, so what they do next is judged by it.
    fn take_the_yeses(&mut self) {
        let Some(guard) = self.guard.clone() else {
            return;
        };
        let waits = guard.asks().unwrap_or_default();
        if waits.is_empty() {
            return;
        }
        let (given, new) = {
            let followers = self.projections();
            let given = allowed::given(waits, one_of::<Inbox>(&followers));
            let log = one_of::<allowed::Allowances>(&followers);
            let new = given.iter().filter(|(asking, _)| !log.has(asking.yes));
            let new: Vec<allowed::Allowance> = new.cloned().collect();
            (given, new)
        };
        if given.is_empty() {
            return;
        }
        let said = given
            .iter()
            .map(|(asking, given)| (asking, given.answer.at));
        if guard.said_to(said)
            && let Some(line) = guard.lifts_nothing()
        {
            self.diagnostics.say(format!("hive daemon: {line}"));
        }
        self.yeses.extend(new);
    }

    /// The answer to a request whose job on the writer of the store is kept, or why it was not:
    /// once the job is kept, the projections catch up, so that a read that follows the answer sees
    /// what it wrote, and then what the hook took is answered as its harness reads an answer, or
    /// the body of telemetry as an exporter reads one. A reading that the adapter skipped is said
    /// here (the module doc).
    pub fn answer_kept(&mut self, mut kept: Kept) -> Answer {
        let by_key = (kept.1.as_mut()).and_then(|along| along.by_key.take());
        let turns_off = kept.1.as_ref().is_some_and(|along| along.turns_off);
        let took = self.follow_kept(kept);
        if turns_off && let Err(not) = &took {
            return off_unwritten(not);
        }
        let answer = self.answer_took(took);
        match by_key {
            Some(harness) => self.hook_keys.answered(answer, &harness),
            None => answer,
        }
    }

    /// Counts an ask that no rule answered, where a rule of the list in force stands at its point.
    /// It counts in memory alone, as the answer of a hook waits for no file ([`WriteLate`]).
    fn count_late(&self, not: &NotReached) {
        let stands = self.rules.as_ref().is_some_and(|rules| {
            let list = rules.asker().in_force();
            (list.rules()).any(|(rule, _)| rule.points().contains(&not.point()))
        });
        if stands {
            self.late.count(not.point(), not.went(), self.clock.now());
        }
    }

    /// The answer of what a job gave, or of why it was not kept.
    fn answer_took(&mut self, kept: Result<Took, NotWritten>) -> Answer {
        let took = match kept {
            Ok(took) => took,
            Err(not) => return not_written(&not),
        };
        // What the job wrote may start a session or a worker, which a pass decides after this
        // answer (`router.rs`, The writer of shadow mode).
        self.want_shadow();
        match took {
            Took::Hook {
                adapter,
                harness,
                observed: Ok(read),
            } => {
                let read = *read;
                for skipped in &read.skipped {
                    // A point that the adapter does not read is said once (the module doc).
                    if let Skipped::PointNotRead { point } = skipped {
                        let point = skips::known(&skips::POINTS, point.as_str());
                        if self.said.insert((harness.clone(), point)) {
                            self.diagnostics.say(skips::point_line(&harness, point));
                        }
                        continue;
                    }
                    self.diagnostics.say(skip_line(&harness, skipped));
                }
                if let Some(line) = read
                    .not_reached
                    .as_ref()
                    .and_then(|not| self.unasked.line(not, self.clock.now()))
                {
                    self.diagnostics.say(line);
                }
                if let Some(not) = &read.not_reached {
                    self.count_late(not);
                }
                // The input is taken all the same.
                if let Some(nothing) = read.nothing {
                    return nothing.answer();
                }
                // A hook that waits is answered with what the list in force answered, in the form
                // of its harness, and a hook that waits for nothing is answered with nothing.
                let reply = read.ask.map_or_else(Vec::new, |ask| {
                    adapter.reply(ask.point, &read.ruled.answer, read.tested.as_ref())
                });
                Answer {
                    status: 200,
                    headers: headers(200, &[]),
                    body: reply,
                }
            }
            Took::Hook {
                observed: Err(ObserveError::NotMySource),
                ..
            } => refused(
                ErrorCode::NotFound,
                "The adapter of this harness reads nothing of this source.",
            ),
            Took::Hook {
                observed: Err(_), ..
            } => refused(ErrorCode::Internal, "The adapter did not take the hook."),
            Took::Telemetry {
                received: Err(not), ..
            } => telemetry::not_received(&not),
            Took::Telemetry {
                content_type,
                harness,
                received: Ok(told),
            } => {
                for line in told.said {
                    self.diagnostics.say(line);
                }
                for line in told.said_once {
                    if self.said_once.insert(line.clone()) {
                        self.diagnostics.say(line);
                    }
                }
                for skipped in &told.skipped {
                    // An event that the adapter does not read is said once (the module doc of
                    // `telemetry.rs`).
                    if let Skipped::PointNotRead { point } = skipped {
                        let event = skips::known(&skips::EVENTS, point.as_str());
                        if self.said_of_telemetry.insert((harness.clone(), event)) {
                            self.diagnostics.say(skips::event_line(&harness, event));
                        }
                        continue;
                    }
                    self.diagnostics
                        .say(telemetry::skip_line(&harness, skipped));
                }
                telemetry::received(&content_type)
            }
            // Whoever hands a hook in again answers it by the last of its jobs.
            Took::Again(_) => refused(
                ErrorCode::Busy,
                "The rules gave no answer in the time of this hook.",
            ),
            // The close of the tick answers no request ([`Hub::closed`]), nor its ends
            // ([`Hub::lost`]).
            Took::Closed => refused(ErrorCode::Internal, "A close of runs answers no request."),
            Took::Shadow => refused(
                ErrorCode::Internal,
                "A pass of shadow mode answers no request.",
            ),
            Took::Command { id, decided, says } => match decided {
                Decided::Recorded { event, at } => {
                    self.take_the_yeses();
                    let accepted = Accepted {
                        command: id,
                        event,
                        cursor: self.cursor_at(Some(&at)),
                    };
                    server::json(202, &Saying { accepted, says })
                }
                Decided::Refused(answer) => answer,
            },
            Took::Read(..) => refused(ErrorCode::Internal, "A step of a read answers no request."),
            Took::Written | Took::Decided(_) => {
                refused(ErrorCode::Internal, "A write of a part answers no request.")
            }
            Took::Timers(_) => refused(
                ErrorCode::Internal,
                "A batch of the scheduler answers no request.",
            ),
            Took::Lost => refused(
                ErrorCode::Internal,
                "An end of the sessions whose harness is gone answers no request.",
            ),
            Took::Fell(..) => refused(
                ErrorCode::Internal,
                "What fell due in the inbox answers no request.",
            ),
            Took::Rules(_) => refused(
                ErrorCode::Internal,
                "What the standing rules asked of the writer answers no request.",
            ),
            Took::Folded => refused(ErrorCode::Internal, "A fold answers no request."),
            Took::Searched(_) => refused(
                ErrorCode::Internal,
                "A search of what passed unchecked answers no request.",
            ),
            Took::Steer(took) => self.answer_steer(took),
            Took::Over(session, took) => Self::answer_over(session, took),
        }
    }

    /// Hands the answers that the log says are to be given to their sessions, where the setting of the
    /// inbox is on and a part takes them (`inbox/send.rs`): each that was not handed yet, and with
    /// `again` those that did not arrive. A job of the writer hands them, as it alone reads the words
    /// that their items showed; it writes nothing, and nobody waits for it. Where the person turned steer
    /// off before that job it hands none, and they stay with those that did not arrive.
    fn give_answers(&mut self, again: bool) {
        let Some(sends) = self.sends.clone().filter(|_| self.door.steer) else {
            return;
        };
        let due = {
            let followers = self.projections();
            sends.due(gives(one_of::<Inbox>(&followers)), again)
        };
        if due.is_empty() {
            return;
        }
        let (back, records) = (
            sends.clone(),
            due.iter().map(|give| give.record).collect::<Vec<_>>(),
        );
        let diagnostics = self.diagnostics.clone();
        let (viewed, withdrawn) = (Arc::clone(&self.viewed), self.withdrawn.clone());
        let (standing, node) = (self.standing.clone(), self.installation.node);
        let job = move |writer: &mut S, view: Viewing<S>| {
            let mut viewed = lock(&viewed);
            viewed.catch_up(writer, view)?;
            let now = Now {
                inbox: &viewed.inbox,
                standing: &standing,
                node,
            };
            // The part asks once more before each is given ([`Hub::gives_still`]).
            if !withdrawn.holds() {
                sends.hand(due, &now, writer, &diagnostics);
            }
            Ok(Took::Written)
        };
        // Whatever the job came to, also where the writer did not keep what it wrote beside it.
        let settle = move |_kept: bool| back.put_back(&records);
        let _ = self.hand_off_counted(job, settle, Durability::Written, false);
    }

    /// Asks the writer whether the answer that `record` records may go into its session still: the log says so
    /// ([`Now::still`]), steer is on, and the rule stands that gave a yes. The part that
    /// holds the session asks before each try, since an answer may wait there for a keeper that does not
    /// answer (`launched/part.rs`). The job writes nothing. What it leaves is `None` where it cannot tell.
    ///
    /// # Errors
    ///
    /// Where the writer takes no job.
    pub fn gives_still(&mut self, record: EventId) -> Result<(Waiting, GivesStill), NotWritten> {
        let says: GivesStill = Arc::default();
        let (is_on, told) = (self.door.steer, Arc::clone(&says));
        let (viewed, withdrawn) = (Arc::clone(&self.viewed), self.withdrawn.clone());
        let (standing, node) = (self.standing.clone(), self.installation.node);
        let job = move |writer: &mut S, view: Viewing<S>| {
            let mut viewed = lock(&viewed);
            viewed.catch_up(writer, view)?;
            let now = Now {
                inbox: &viewed.inbox,
                standing: &standing,
                node,
            };
            let is_on = is_on && !withdrawn.holds();
            *lock(&told) = if is_on {
                now.still(record)
            } else {
                Some(false)
            };
            Ok(Took::Written)
        };
        let waiting = self.hand_off_counted(job, |_| {}, Durability::Written, false)?;
        Ok((waiting, says))
    }

    /// Writes what a part found of a session whose stop it could not carry out (`inbox/unstopped.rs`), where `still`
    /// says in the job that it holds. It gives the wait for the job, which [`Hub::written`] takes back.
    ///
    /// # Errors
    ///
    /// Where the writer takes no job.
    pub fn not_stopped(&mut self, told: NotStopped, still: Still) -> Result<Waiting, NotWritten> {
        let raises = self.door.steer;
        let of = (told.session, told.agent);
        self.on_a_stop(
            of,
            |_| true,
            move |by, blobs, around| {
                if !still() {
                    return Ok(Vec::new());
                }
                unstopped::told(told, by, (raises, blobs), around)
            },
        )
    }

    /// Takes away each item about a stop of a session, given with its agent, that waits, once `cause` settled what
    /// became of it. It gives the wait for the job, which [`Hub::written`] takes back.
    ///
    /// # Errors
    ///
    /// Where the writer takes no job.
    pub fn stop_over(
        &mut self,
        of: (SessionId, AgentId),
        cause: EventId,
    ) -> Result<Waiting, NotWritten> {
        // Each stop that is done comes here, and next to none of them was told before.
        let waits = |inbox: &Inbox| unstopped::may_wait(inbox, None);
        self.on_a_stop(of, waits, move |by, _, around| {
            unstopped::over(of.0, cause, by, around)
        })
    }

    /// Writes that an interrupt of a session was not carried out, or that nobody knows it (`inbox/uninterrupted.rs`). It
    /// gives the wait for the job, which [`Hub::written`] takes back.
    ///
    /// # Errors
    ///
    /// Where the writer takes no job.
    pub fn not_interrupted(&mut self, told: NotInterrupted) -> Result<Waiting, NotWritten> {
        let raises = self.door.steer;
        self.on_a_stop(
            (told.session, told.agent),
            move |_| raises,
            move |by, blobs, around| uninterrupted::told(told, by, blobs, around),
        )
    }

    /// Takes away each item about an interrupt of a session, given with its agent, that waits, once `cause` records a
    /// later one that reached it. It gives the wait for the job, which [`Hub::written`] takes back.
    ///
    /// # Errors
    ///
    /// Where the writer takes no job.
    pub fn interrupt_over(
        &mut self,
        of: (SessionId, AgentId),
        cause: EventId,
    ) -> Result<Waiting, NotWritten> {
        let waits = |inbox: &Inbox| unstopped::may_wait(inbox, None);
        self.on_a_stop(of, waits, move |by, _, around| {
            uninterrupted::over(of.0, cause, by, around)
        })
    }

    /// Writes that a session never had its brief, since the daemon ended as it launched it (`inbox/unbriefed.rs`). It gives
    /// the wait for the job, which [`Hub::written`] takes back.
    ///
    /// # Errors
    ///
    /// Where the writer takes no job.
    pub fn not_briefed(&mut self, told: NotBriefed) -> Result<Waiting, NotWritten> {
        let raises = self.door.steer;
        self.on_a_stop(
            (told.session, told.agent),
            move |_| raises,
            move |by, blobs, around| unbriefed::told(told, by, blobs, around),
        )
    }

    /// Writes that Hive did not go on with a session, though the log holds the record that it does
    /// (`inbox/unresumed.rs`). It gives the wait for the job, which [`Hub::written`] takes back.
    ///
    /// # Errors
    ///
    /// Where the writer takes no job.
    pub fn not_resumed(&mut self, told: NotResumed) -> Result<Waiting, NotWritten> {
        let raises = self.door.steer;
        self.on_a_stop(
            (told.session, told.agent),
            move |_| raises,
            move |(_, inbox), blobs, around| unresumed::told(told, inbox, blobs, around),
        )
    }

    /// Runs `makes` in a job of the writer, by the ends of the session, given with its agent, and the inbox as the
    /// writer sees them, and appends the events that it makes. It reads nothing where `looks` finds that the inbox
    /// gives it nothing to do.
    fn on_a_stop(
        &mut self,
        (session, agent): (SessionId, AgentId),
        looks: impl FnOnce(&Inbox) -> bool + Send + 'static,
        makes: impl FnOnce(
            (&unstopped::Ends, &Inbox),
            &mut dyn Blobs,
            &items::Around<'_>,
        ) -> Result<Vec<Event>, Unwritten>
        + Send
        + 'static,
    ) -> Result<Waiting, NotWritten> {
        let (taking, sanitizer) = (self.taking(None), Arc::clone(&self.sanitizer));
        let (declarations, viewed) = (Arc::clone(&self.declarations), Arc::clone(&self.viewed));
        let (ingest, node) = (self.ingest, self.installation.node);
        let back = self.back();
        let settle = fold::Back::settle(back.as_ref(), |_| {});
        let job = move |writer: &mut S, view: Viewing<S>| {
            let mut viewed = lock(&viewed);
            viewed.catch_up(writer, view)?;
            if !looks(&viewed.inbox) {
                return Ok(Took::Written);
            }
            // A session that folded since its stop comes back with what the person was told of it.
            if let Some(back) = &back {
                let keys = vec![Key::Agent(agent), Key::Session(session)];
                back.door_of(&mut viewed, writer, view, &keys)?;
            }
            let around = taking.around(declarations.as_ref());
            let words = items::Around {
                node,
                clock: around.clock,
                entropy: around.entropy,
                sanitizer: sanitizer.as_ref(),
            };
            let mut ends = Ok(unstopped::Ends::default());
            view(writer, &mut |reader| {
                ends = unstopped::Ends::of(reader, session, agent);
            });
            let ends = ends.map_err(StoreError::new)?;
            let events = makes((&ends, &viewed.inbox), writer, &words);
            let events = events.map_err(StoreError::new)?;
            if !events.is_empty() {
                ingest
                    .take_given(events.into(), &viewed.tree, writer, &around)
                    .map_err(not_taken)?;
                viewed.catch_up(writer, view)?;
            }
            Ok(Took::Written)
        };
        self.hand_off_settled(job, settle, Durability::Synced)
    }

    /// Whether steer is on in this daemon, and the person did not turn it off.
    pub fn steer_is_on(&self) -> bool {
        self.lets_act().is_some()
    }

    /// What gives the guard of each act by steer, where it is on ([`Withdrawn::acts`]).
    pub fn lets_act(&self) -> Option<Withdrawn> {
        let is_on = self.door.steer && !self.withdrawn.holds();
        is_on.then(|| self.withdrawn.clone())
    }

    /// Brings the projections up to the log, and settles what they took of the sessions with no end
    /// against their tree ([`settled`]). Where the store fails, the projections stand reset and
    /// start again from the beginning of the log at the next fold (`Followers::catch_up`), and the
    /// hub keeps the error and says it (the module doc, A fold that fails).
    ///
    /// Where the hub folds (`fold.rs`), the projections take the log by the rebuild that folds as
    /// it goes where they hold no position and the hub writes its store itself, as at the start,
    /// and otherwise through the net of the fold, whose groups brought back leave the rows; and
    /// where the hub writes its store itself and its clock moved an hour since the last fold, the
    /// groups that ended fold.
    ///
    /// Its reads of the store run under the lock of the hub, so it is for the start and for what no
    /// job stands behind: what a scan of the definitions changed, a rebuild and a scheduler that
    /// opens again. After a job the hub catches up by [`Hub::follow_kept`].
    fn catch_up_under_the_lock(&mut self) {
        self.catch_up_through(None);
    }

    /// What a job gave, once the projections caught up with what it wrote where it was kept: the one
    /// way in which the hub takes what became of a job. Whoever waited for the job outside the lock of
    /// the hub has the projections catch up with the hub free first ([`with_the_log_followed`]), and
    /// then nothing of the log is read here.
    fn follow_kept(&mut self, kept: Kept) -> Result<Took, NotWritten> {
        let Kept(given, along) = kept;
        let took = given?;
        let along = along.unwrap_or_default();
        if !along.followed {
            #[cfg(test)]
            if self.turn.has_jobs_apart() {
                let _ = self.turn.under_the_lock.fetch_add(1, Ordering::SeqCst);
            }
            self.catch_up_through(along.through);
        }
        Ok(took)
    }

    /// [`Hub::catch_up_under_the_lock`], or with what was read ahead up to `through`.
    fn catch_up_through(&mut self, through: Option<Position>) {
        let mut wrote = false;
        let pages = through.map(|through| Pages::new(&self.reader, &self.ahead, through));
        let reader: &dyn Reader = match &pages {
            Some(pages) => pages,
            None => &self.reader,
        };
        self.has_the_turn();
        let sums = self.sums();
        let followed = {
            let mut followers = lock(&self.followers);
            let back = match (&mut self.fold, &mut self.writes) {
                (Some(fold), Writes::Own(store)) if followers.at().is_none() => {
                    let world = (
                        self.projects.as_slice(),
                        self.world.as_ref(),
                        self.installation.node,
                        self.clock.now(),
                    );
                    let mut wholes = fold::Wholes::default();
                    wrote = true;
                    let log: &(dyn Reader + Sync) = match &self.log {
                        Some(log) => log.as_ref(),
                        None => &self.reader,
                    };
                    // At the start of the daemon the read of the log says how far it is.
                    let says = (self.starting.as_ref()).map(|word| word.reading(log));
                    let reader: &dyn Reader = match &says {
                        Some(says) => says,
                        None => log,
                    };
                    followers
                        .rebuild_folded(
                            reader,
                            self.clock.as_ref(),
                            &mut fold.folding,
                            &fold.mark,
                            (fold.rows_of)(store),
                            |followers, group| {
                                wholes.answers(followers, group, world, &self.routing)
                            },
                        )
                        .map(|refolded| {
                            let failed = refolded.failed.into_iter();
                            for (run, error) in failed.filter(|(run, _)| !wholes.waits.contains(run)) {
                                self.diagnostics.say(format!(
                                    "hive daemon: the group of the run {run} did not fold at the start, and the next fold tries it again: {error}"
                                ));
                            }
                            Vec::new()
                        })
                }
                (fold, _) => {
                    let folded = (fold.as_ref()).map(|fold| (fold.joined.as_ref(), &fold.mark));
                    takes_the_log(&mut followers, reader, folded)
                }
            };
            Followed::of(&followers, back, sums.as_ref(), &self.reader)
        };
        self.followed(followed);
        // The rebuild that folds as it goes wrote and removed rows of the store itself, and not
        // through the jobs of the writer, which hand the screen of the keys what they changed:
        // the keys and what the folded groups name are read again, whether or not it passed.
        if wrote {
            self.name_again();
        }
        // Where the writer runs apart, the tick of the ends folds within a minute, with the hub free
        // while a step works (`fold.rs`), and no hook's answer folds a group under the hub.
        if !self.turn.has_jobs_apart()
            && (self.fold.as_ref()).is_some_and(|fold| fold.folding.due(self.clock.as_ref()))
        {
            self.fold_ended();
        }
    }

    /// Keeps what became of a fold of the log into the projections, and says it where that changed:
    /// the first fold that failed after one that passed, and the first that passed after one that
    /// failed (the module doc, A fold that fails). A failure that follows a failure is kept and not
    /// said again, as every kept job asks for a fold.
    fn record_fold(&mut self, fold: Result<(), StoreError>) {
        match fold {
            Ok(()) => {
                if self.unfolded.take().is_some() {
                    self.diagnostics.say(FOLLOWS_AGAIN.to_owned());
                }
            }
            Err(error) => {
                if self.unfolded.is_none() {
                    self.diagnostics.say(format!("{UNFOLDED}: {error}"));
                }
                self.unfolded = Some(error);
            }
        }
    }

    /// The cursor of the last event that the projections reflect, which they reached at `reached`:
    /// the text of its position in the store, which is the cursor of the API (block B04). Before
    /// its first event the store has no position, and the cursor of an answer over an empty log is
    /// the server's own: the id of the store and the change 0, which no position of a store holds
    /// (`contract/cursor.rs`).
    fn cursor_at(&self, reached: Option<&Position>) -> Cursor {
        let text = reached.map_or_else(
            || format!("{}.0", self.reader.store()),
            |position| position.to_string(),
        );
        Cursor::try_from(text)
            .unwrap_or_else(|_| unreachable!("a position or the id of a store makes a cursor"))
    }
}

/// How long a node counts as online after its last report, in milliseconds: an hour, as in every
/// world of the test kit. No file of the registry names it, so the daemon states it.
pub const ONLINE_AFTER_REPORT_MS: u64 = 3_600_000;

/// The world of a daemon before the registry gives one, on which the world that it gives is built
/// (`defined.rs`): no project, account or window, the node of the home (which [`Hub::with`] adds),
/// and a node online for [`ONLINE_AFTER_REPORT_MS`] after its last report.
pub fn first_world() -> World {
    World {
        online_after: Duration::from_millis(ONLINE_AFTER_REPORT_MS)
            .unwrap_or_else(|_| unreachable!("an hour is a duration")),
        ..World::default()
    }
}

/// A world that names the node of the home: the world as it is where it names nodes, and the home's
/// node alone where it names none, until the files of the person name the nodes (block B11).
fn homed(mut world: World, home: NodeId) -> World {
    if world.nodes.is_empty() {
        world.nodes.push((home, None));
    }
    world
}

/// A price table that prices nothing: every request stays unpriced.
fn no_prices() -> PriceTable {
    PriceTable::new(PriceTableFields {
        as_of: Timestamp::MIN,
        neutral: Vec::new(),
        tokens: Vec::new(),
        uses: Vec::new(),
    })
    .unwrap_or_else(|_| unreachable!("a table without rows is a price table"))
}

/// The projections of the daemon, before the first event: the tree, the activity and every decision
/// of a placement, cost, time, limits and tasks, the ledger of shadow mode (block B19), the
/// findings that the analyser recorded (block B20), what stands open in each session and the ends
/// of its turns, and those of the scheduler (`scheduler::follow`): the book of the timers and what
/// its jobs read, the secrets that wait to be rotated (`to_rotate.rs`), what passed unchecked and was
/// not searched (`unsearched.rs`), and the lost events that the person accepted, which every copy keeps in
/// `accepted`. Cost counts its days in the zone of the installation, or in UTC where
/// that is no zone it knows, and prices with `prices`, or with a table that prices nothing where there is
/// none: every request stays unpriced. Those that the fold forgets by group are added as parted,
/// and the others hold what they took (`fold.rs`).
fn followed(zone: &str, prices: Option<PriceTable>, accepted: &AcceptedLosses) -> Followers {
    let zone = Zone::named(zone).unwrap_or_else(|_| Zone::utc());
    let prices = prices.unwrap_or_else(no_prices);
    let mut followers = Followers::new();
    let added: Result<(), Twice> = (|| {
        followers.add_parted(Tree::default())?;
        followers.add_parted(Activity::default())?;
        followers.add_parted(Decisions::default())?;
        followers.add_parted(Cost::new(prices, zone))?;
        followers.add_parted(Time::default())?;
        followers.add_parted(Limits::default())?;
        followers.add(Tasks::default())?;
        followers.add_parted(ShadowLedger::new())?;
        followers.add(Recorded::default())?;
        followers.add_parted(Outstanding::default())?;
        followers.add_parted(Unended::default())?;
        followers.add_parted(Inbox::new())?;
        followers.add(Skips::default())?;
        followers.add(Lasts::default())?;
        followers.add(budgets::Told::default())?;
        followers.add(Moved::default())?;
        followers.add(allowed::Allowances::default())?;
        followers.add(ToRotate::default())?;
        followers.add(accepted.clone())?;
        followers.add(Unsearched::default())?;
        scheduler::follow(&mut followers)
    })();
    added.unwrap_or_else(|Twice(name)| unreachable!("the projection {name} is added once"));
    followers
}

/// The id of the command that `headers` name, or `None` where they name none.
fn commanded(headers: &[(&str, &str)]) -> Option<AnyUuid> {
    let mut headers = headers.iter();
    let (_, id) = headers.find(|(name, _)| name.eq_ignore_ascii_case(COMMAND))?;
    command_id(id)
}

/// The project tree that stands: the newest tree of the world where the registry gives one, and `projects`,
/// the hub's own, where it gives none.
fn standing_tree<'a>(world: &'a World, projects: &'a [Project]) -> &'a [Project] {
    let newest = world.projects.last();
    newest.map_or(projects, |(_, tree)| tree.as_slice())
}

/// The daemon's views over its projections and its world at `at`, with `here` the node of the home,
/// which counts as online for as long as it answers (`Projected::here`), and `made` the lists that
/// it makes beside them, over the project tree that stands ([`standing_tree`]).
fn projected<'a>(
    followers: &'a Followers,
    projects: &'a [Project],
    world: &'a World,
    here: NodeId,
    at: Timestamp,
    made: &'a dyn Made,
) -> Projected<'a> {
    let projects = standing_tree(world, projects);
    Projected {
        tree: tree_of(followers),
        activity: one_of(followers),
        decisions: one_of(followers),
        cost: one_of(followers),
        time: one_of(followers),
        limits: one_of(followers),
        tasks: one_of(followers),
        projects,
        world,
        made,
        here: Some(here),
        at,
        rows: None,
    }
}

/// The facts of the projections that a route is given beside the views `projected`.
fn facts_of<'a>(projected: &Projected<'a>) -> StoreFacts<'a> {
    StoreFacts {
        tree: projected.tree,
        activity: projected.activity,
        cost: projected.cost,
        limits: projected.limits,
        accounts: &projected.world.accounts,
        online: Online {
            after_report: projected.world.online_after,
            here: projected.here,
        },
    }
}

/// The answer rows that the views read where the hub reads any ([`Hub::read_rows`]), with the
/// log of the hub, its reader, beside them.
fn rows_over<'h>(rows: Option<&'h Folds>, log: &'h dyn Reader) -> Option<Rows<'h>> {
    rows.map(|held| Rows {
        folds: held.folds.as_ref(),
        mark: held.mark,
        log,
        named: &held.named,
    })
}

/// The rows as `call` reads them where `fold` reads rows before its calls (`fold/ready.rs`), or
/// `None` where the call reads the store itself.
fn looking_by<'h, S>(call: Option<&'h Call>, fold: Option<&'h Fold<S>>) -> Option<RowsOfCall<'h>> {
    call?.looking(fold?)
}

/// The answer rows of [`rows_over`], read by `looking` where the call has it.
fn rows_by<'h>(
    rows: Option<&'h Folds>,
    log: &'h dyn Reader,
    looking: Option<&'h RowsOfCall<'h>>,
) -> Option<Rows<'h>> {
    let rows = rows_over(rows, log)?;
    Some(match looking {
        Some(looking) => Rows {
            folds: looking,
            ..rows
        },
        None => rows,
    })
}

/// The answer rows that the hub reads: a reader of its store, the mark of the rows that the
/// answers read, and what the folded groups name of the world.
struct Folds {
    /// The reader of the rows: of the store, or, where the hub folds, of the store and the rows
    /// that wait for its writer (`fold.rs`).
    folds: Arc<dyn FoldedRead + Send + Sync>,
    /// The mark.
    mark: Mark,
    /// What the folded groups name.
    named: Named,
}

/// The lists that the hub makes beside its projections, over them and what the hub keeps for them.
struct Beside<'a> {
    /// The list of the router (`router.rs`).
    routed: Routed<'a>,
    /// The list of the findings (`findings.rs`).
    found: Findings<'a>,
    /// What the order of the person makes of the accounts (block B31).
    shown: ShownAccounts<'a>,
}

impl<'a> Beside<'a> {
    /// The lists beside the projections, with the answer rows that the hub reads, where it reads
    /// any, which give the project of a run of a finding that folded.
    fn of(
        followers: &'a Followers,
        routing: &'a Routing,
        home: Option<&'a Path>,
        rows: Option<Rows<'a>>,
    ) -> Self {
        Self {
            routed: Routed {
                ledger: one_of(followers),
                cost: one_of(followers),
                routing,
            },
            found: Findings {
                recorded: one_of(followers),
                tree: tree_of(followers),
                rows: rows.map(|rows| (rows.folds, rows.mark)),
                home,
            },
            shown: ShownAccounts {
                using: &routing.using,
                limits: one_of(followers),
                skips: one_of(followers),
                lasts: one_of(followers),
                inbox: one_of(followers),
            },
        }
    }
}

impl Made for Beside<'_> {
    fn router_sessions(&self) -> Result<Vec<RouterSessionView>, Problem> {
        self.routed.items()
    }

    fn router_session(&self, session: SessionId) -> Result<Option<RouterSessionView>, Problem> {
        self.routed.item(session)
    }

    fn findings(&self) -> Result<Vec<FindingView>, Problem> {
        self.found.items()
    }

    fn ordered(
        &self,
        listed: KnownAccounts<'_>,
        live: &dyn Fn(AccountId) -> bool,
        at: Timestamp,
    ) -> Vec<Ordered> {
        self.shown.ordered(listed, live, at)
    }
}

/// The projection of the type `P` among the projections of the hub, which hold one of each type
/// that [`followed`] adds.
pub(super) fn one_of<P: std::any::Any>(followers: &Followers) -> &P {
    followers.get::<P>().unwrap_or_else(|| {
        unreachable!(
            "the projections of the hub hold {}",
            std::any::type_name::<P>()
        )
    })
}

/// The answer to a command whose route says more than the command, its event and the cursor
/// ([`Command::saying`]).
#[derive(serde::Serialize)]
struct Saying {
    #[serde(flatten)]
    accepted: Accepted,
    #[serde(flatten)]
    says: serde_json::Map<String, serde_json::Value>,
}

/// Whether the watch of the harnesses lets go of a session: the tree holds no start of it, which
/// no end of the ingest could end, or an end of it that stands.
fn done(tree: &Tree, session: SessionId) -> bool {
    tree.run_and_agent(session).is_none() || end_of(tree, session).is_some()
}

/// The end of a session that stands, where the tree holds one.
fn end_of(tree: &Tree, session: SessionId) -> Option<&SessionEnd> {
    let (_, agent) = tree.run_and_agent(session)?;
    let mut records = tree.sessions(agent).into_iter();
    records.find(|record| record.id == session)?.end.as_ref()
}

/// Settles the sessions that the projection of the sessions with no end took since the last catch
/// up against the tree of the same projections, as the watch lets a session go ([`done`]): each
/// that the tree holds an end of that stands, or no start of, leaves it (`Unended::settle`).
fn settled(followers: &Followers) {
    let tree = tree_of(followers);
    one_of::<Unended>(followers).settle(|session| done(tree, session));
}

/// What the tick makes of a session that came due among those that nothing sees (`unseen.rs`):
/// it lets it go where it ended, where an event of it came after the change up to which the tick
/// read (`read`), or where the tree holds no session of it or an end of it;
/// it holds it where a harness may still wait in it by the watch, where its last event lies within the day before `now`, or
/// where a look of the importer read on in its transcripts within the day; and otherwise it ends
/// it at its last event, or has the launches and the log asked first where Hive launched it.
fn judged(
    tree: &Tree,
    (unended, read): (&Unended, Option<NonZeroU64>),
    quiet: &Quiet,
    watch: &Watched,
    session: SessionId,
    now: Timestamp,
) -> Fate {
    let taken_since = unended
        .last(session)
        .is_none_or(|last| read.is_none_or(|read| last > read));
    if taken_since || done(tree, session) {
        return Fate::LetGo;
    }
    let last = tree.lost_at(session);
    let day = i64::try_from(UNSEEN_FOR_MS).unwrap_or(i64::MAX);
    let since = Timestamp::from_unix_millis(now.unix_millis().saturating_sub(day)).ok();
    let moved = tree
        .run_and_agent(session)
        .and_then(|(_, agent)| {
            tree.sessions(agent)
                .into_iter()
                .find(|record| record.id == session)
        })
        .and_then(|record| Some((record.placement.harness(), record.harness_id.as_ref()?)))
        .zip(since)
        .is_some_and(|((harness, id), since)| {
            quiet.moved_since(harness.as_str(), id.as_str(), since)
        });
    match last {
        Some(at) if !watch.may_wait(session) && held_past(last, now) && !moved => {
            if tree.launched(session) {
                Fate::Launched(at)
            } else {
                Fate::Ends(at)
            }
        }
        _ => Fate::Held,
    }
}

/// The tree of the projections.
fn tree_of(followers: &Followers) -> &Tree {
    followers
        .get::<Tree>()
        .unwrap_or_else(|| unreachable!("the projections of the hub hold the tree"))
}

/// The runs of `followers`, with what the log tells of the budgets.
fn runs_of(followers: &Followers) -> Runs<'_> {
    Runs {
        tree: tree_of(followers),
        told: one_of(followers),
    }
}

/// The tree of a hub, read under the lock of its projections.
#[cfg(test)]
pub(crate) struct TreeNow<'h>(Locked<'h, Followers>);

#[cfg(test)]
impl std::ops::Deref for TreeNow<'_> {
    type Target = Tree;

    fn deref(&self) -> &Tree {
        tree_of(&self.0)
    }
}

/// The project that the home keeps for a folder that no project declares: the first project of the
/// project tree, before the projects of the registry (`defined.rs`).
pub(crate) fn unfiled(id: ProjectId) -> Project {
    let name = UNFILED
        .parse()
        .unwrap_or_else(|_| unreachable!("the name of the unfiled project reads"));
    Project::new(ProjectFields {
        id,
        name,
        parent: None,
        sealed: false,
    })
    .unwrap_or_else(|_| unreachable!("a project at the top of the tree is a project"))
}

/// 32 bytes of the source of randomness, for a one-time code or the credential of a page: four
/// draws, of which the first 32 bytes are kept.
fn draw_32(entropy: &dyn Entropy) -> Option<[u8; 32]> {
    let mut bytes = Vec::with_capacity(40);
    while bytes.len() < 32 {
        bytes.extend_from_slice(&entropy.draw().ok()?);
    }
    bytes.truncate(32);
    bytes.try_into().ok()
}

/// Whether `passed` is the word of the person that a session is over (`hub/over.rs`).
fn says_over(passed: &Passed<'_>) -> bool {
    passed.method() == Method::Post.name() && Own::of(passed.path()) == Some(Own::Over)
}

fn refused(code: ErrorCode, message: &str) -> Answer {
    server::problem(&Problem::new(code, message), &[])
}

/// The id of the command that `request` sends and the digest of what it sent, or the refusal of one
/// without its id. The ledger keeps the digest and no copy of the body, which may hold a secret
/// (`served.rs`, A command).
fn commanding(
    request: &Request<'_>,
    route: &'static str,
    by_steer: bool,
) -> Result<Commanding, Answer> {
    let id = commanded(request.headers).ok_or_else(|| {
        refused(
            ErrorCode::BadParameter,
            "A command carries the header Hive-Command: a UUID of version 7 that its client made for it.",
        )
    })?;
    let sent = Sent::of(request.path, request.body);
    Ok(Commanding {
        id,
        sent,
        route,
        by_steer,
    })
}

/// The answer to a request whose job on the writer of the store was not kept: `503 busy` where the
/// keeper took no job, which a harness takes as a daemon that does not answer now; `400 bad_body`
/// where the ingest refused what the input gave in a way that the same input always gives
/// ([`Refused`]); and `500` where the store did not keep what the job wrote or the job was lost.
pub(super) fn not_written(not: &NotWritten) -> Answer {
    match not {
        NotWritten::Busy(busy) => refused(
            ErrorCode::Busy,
            match busy {
                Busy::Full => "The writer of the log has too many jobs waiting.",
                Busy::Stopped => "The writer of the log stopped.",
            },
        ),
        NotWritten::Store(error) if WentOff::is(error) => steer_went_off(),
        NotWritten::Store(error) if waiting::is_not_kept(error) => refused(
            ErrorCode::Busy,
            "What comes of a session that waits for its folder is not kept now.",
        ),
        NotWritten::Store(error) => match Refused::of(error) {
            Some(Refused::Event) => refused(
                ErrorCode::BadBody,
                "An event that this input gives breaks a rule of its kind, and the log takes none of them.",
            ),
            Some(Refused::NoName) => refused(
                ErrorCode::BadBody,
                "Other runs of the project hold every name that the run of this input could take, and the log takes none of its events.",
            ),
            None => refused(ErrorCode::Internal, "The log could not be written."),
        },
        NotWritten::Lost => refused(ErrorCode::Internal, "The log could not be written."),
    }
}

/// The refusal of a command by steer that had not acted as the person turned steer off.
fn steer_went_off() -> Answer {
    refused(
        ErrorCode::CommandRefused,
        "Steer was turned off, so nothing goes through Hive into a session. hive steer on turns it on.",
    )
}

/// The answer to a turn off of steer that the log does not hold, since `not`.
fn off_unwritten(not: &NotWritten) -> Answer {
    off_not_written(match not {
        NotWritten::Busy(_) => ErrorCode::Busy,
        NotWritten::Store(_) | NotWritten::Lost => ErrorCode::Internal,
    })
}

/// The answer to a turn off of steer that holds in this daemon and that the log does not hold, with the
/// error `code`: the next start reads the turn before it.
fn off_not_written(code: ErrorCode) -> Answer {
    refused(code, steered::OFF_NOT_WRITTEN)
}

/// The rule of a path of the daemon's own under `own`, after `door` passed its request: the
/// credential of the request is the token of `api.json`, or the path is refused
/// `403 token_needed` ([`Hub::token_of_api_json`]).
fn token_of_api_json(
    own: &OwnPaths,
    door: &Door,
    headers: &[(&str, &str)],
) -> Result<(), ErrorCode> {
    match own {
        OwnPaths::Given(Some(token)) => installation_only(headers, token),
        OwnPaths::Given(None) => Err(ErrorCode::TokenNeeded),
        OwnPaths::OfTheDoor => {
            // The door judges the credential as it judges it for a route that takes the token of
            // `api.json` alone. A table of routes without one takes no credential here.
            let Some(route) = ROUTES
                .iter()
                .find(|route| route.takes == Takes::Installation)
            else {
                return Err(ErrorCode::TokenNeeded);
            };
            let path = route.example_path();
            let asked = Asked {
                method: route.method.name(),
                path: &path,
                headers,
            };
            admit(door, &asked).map(|_| ())
        }
    }
}

/// The answer `200` of a stream whose frames are `body`, as a test without a socket reads it.
fn of_a_stream(body: String) -> Answer {
    let mut headers = headers(200, &[]);
    headers.push(("Content-Type", CONTENT_TYPE.to_owned()));
    Answer {
        status: 200,
        headers,
        body: body.into_bytes(),
    }
}

/// The door of the stop: the door of the hub as it stood at the start of the serving, with the rule
/// of the paths of the daemon's own, which the socket asks without the lock of the hub, so that a
/// call that holds that lock holds no stop (`listen.rs`, The stop). What it judges of a stop with
/// the token of `api.json` never changes while the daemon serves: the port, the origins and that
/// token, which never gives way. So it answers such a stop as the hub answers it, and leaves every
/// other request to the hub, as one with the credential of a page, whose list changes.
#[derive(Clone)]
pub struct StopDoor {
    door: Door,
    own: OwnPaths,
}

impl StopDoor {
    /// The answer of the hub to `request` where it is a stop with the token of `api.json`, which
    /// passes the door and the rule of the paths of the daemon's own ([`Hub::serve`]): `202`, or
    /// `405` or `400` as [`stop`] answers. `None` for any other request, which the hub answers.
    pub fn serve(&self, request: &Request<'_>) -> Option<Served> {
        if Own::of(request.path) != Some(Own::Stop) {
            return None;
        }
        let asked = Asked {
            method: request.method,
            path: request.path,
            headers: request.headers,
        };
        let passed = admit(&self.door, &asked).ok()?;
        token_of_api_json(&self.own, &self.door, request.headers).ok()?;
        Some(stop(passed.method(), request.query))
    }
}

/// The door of the hooks of the key: the door of the hub as it stood at the start of the serving, and
/// the key of the hooks, which the socket asks without the lock of the hub, so that a call that holds
/// that lock keeps no hook of the form `http` at the door (`listen.rs`, The serving). It admits a
/// hook with the key that stands, or with the previous key within the time of its grace. The hub
/// judges an admitted hook again, and whether a session of the previous key stands. Every other
/// request is left to the hub, a hook with the token of `api.json` among them.
#[derive(Clone)]
pub struct DoorOfHooks {
    door: Door,
    keys: Arc<Keys>,
    clock: Arc<dyn Clock>,
}

impl DoorOfHooks {
    /// Has the keys of the hooks ask `stands` at each change of a file of the home (`hook_key.rs`).
    pub fn while_stands(&self, stands: Stands) {
        self.keys.while_stands(stands);
    }

    /// Whether `asked` is a hook that passes the door with a key of the hooks. It waits for nothing.
    pub fn admits(&self, asked: &Asked<'_>) -> bool {
        asked.method == "POST"
            && matches!(Own::of(asked.path), Some(Own::Hook { .. }))
            && matches!(admit(&self.door, asked), Err(ErrorCode::TokenRefused))
            && matches!(
                (self.keys).judge(asked.headers, self.clock.now(), |_| true),
                Judged::Key | Judged::Previous
            )
    }

    /// The time at which a hook came whole now.
    pub fn now(&self) -> Timestamp {
        self.clock.now()
    }
}

/// The answer to `POST /daemon/stop`, which passed the door with the token of `api.json`: `202`
/// with no body, after which the socket stops the daemon (`listen.rs`, The stop). It is answered in
/// the order of a route: a method other than `POST` is `405` with `Allow: POST`, and a query
/// `400 bad_parameter`, and neither stops anything.
fn stop(method: &str, query: &str) -> Served {
    if method != "POST" {
        return Served::Whole(server::problem(
            &Problem::new(ErrorCode::MethodNotAllowed, "A stop is posted."),
            &[Method::Post],
        ));
    }
    if !query.is_empty() {
        return Served::Whole(refused(ErrorCode::BadParameter, "A stop takes no query."));
    }
    Served::Stop(Answer {
        status: 202,
        headers: headers(202, &[]),
        body: Vec::new(),
    })
}

/// The line that the daemon says for an input of `harness` of which something was withheld
/// (`through.rs`), in the words that stood for it, which hold no value.
fn withheld_line(harness: &str, withheld: &str) -> String {
    format!("hive daemon: an input of {harness} was read in part: {withheld}")
}

/// The line that the daemon says for a reading that the adapter of `harness` skipped: what it was
/// and why, in the adapter's words, and no text of the input. A point that the adapter does not read
/// is said by [`skips::point_line`].
fn skip_line(harness: &str, skipped: &Skipped) -> String {
    let why = match skipped {
        Skipped::BadId { what } => format!("{what} is no external id"),
        Skipped::Unreadable { what } => format!("{what} is not read"),
        Skipped::NoId { what } => format!("no id could be made for {what}"),
        // Any other is said with none of its words, which may be of the input.
        _ => "a reading for which this build has no words".to_owned(),
    };
    format!("hive daemon: a hook of {harness} was skipped in part: {why}")
}

/// What the daemon knows of the sessions, for an adapter: those that Hive launched and ended, and
/// those whose start the log holds.
///
/// A session that Hive launched is answered with the run and the agent of its launch, so that its
/// hooks, its transcript and its telemetry say the same of it as its stream does, and a request of
/// which a hook and the stream both tell is one ([`LaunchedOf`]). The tree
/// holds the sessions that the person started by hand too, but the contract asks for the sessions
/// that Hive launched, and an adapter, or a later block, may read a tree that it is given as a
/// launch. So such a session is answered `None` whatever the tree holds of it, and the adapter derives
/// its tree from the harness's own id of it. Whether a session
/// started is the tree's to answer, for a session by hand as for any: the log holds its start.
///
/// When a session ended ([`Known::ended_at`]) is the end of it that stands in that tree, from any
/// source, a presumed loss included, so that an adapter tells a session that starts anew under its
/// old id from one that goes on.
///
/// What stands open in a session ([`Known::standing`]) is what the log holds open as the writer
/// sees it (`open.rs`), beside the tree: every hook taken before this one, those of its own group
/// that are not yet committed among them, in the order of their times and not of their arrival. It
/// is answered as of the time of the input, the time of its stamp: the calls and the requests at or
/// before it, so that an end of a turn that reaches Hive after a later call of its turn closes
/// nothing of that call. The ends of a turn ([`Known::turn_ends`]) are answered from the same view.
struct KnownSessions<'t> {
    tree: &'t Tree,
    open: &'t Outstanding,
    /// The time of the input, by the clock of its take.
    at: Timestamp,
    /// The ends that the input is not told, where it is stamped (the module doc of the hub, The
    /// ends taken again).
    hiding: Option<&'t Hiding<'t>>,
    /// What a late input opened in a session, told as standing beside what the log holds, where
    /// the input is that of an end taken again.
    beside: Option<(SessionId, &'t [Opens])>,
    /// The sessions of the harness of the input that Hive launched, or `None` for an observation of
    /// the part that holds them, which answers them itself (`launched/part.rs`).
    launched: Option<LaunchedOf<'t>>,
}

/// The sessions of one harness that Hive launched. The log knows one by its `session.launched`, once
/// it holds the starts of the session and of its agent, also after the session ended or the person
/// took it up by hand. Until then the part knows it, which held it before its process began.
#[derive(Clone, Copy)]
struct LaunchedOf<'t> {
    harness: &'t HarnessName,
    launches: Option<&'t dyn Launches>,
}

impl<'t> LaunchedOf<'t> {
    fn new(harness: &'t HarnessName, launches: Option<&'t dyn Launches>) -> Self {
        Self { harness, launches }
    }

    /// The run, the agent and the session of the session that the harness names `id`, where Hive
    /// launched it.
    fn session(&self, tree: &Tree, id: &ExternalId) -> Option<SessionTree> {
        tree.session_of(self.harness, id)
            .filter(|(_, _, session)| tree.launched(*session))
            .map(|(run, agent, session)| SessionTree::new(run, agent, session))
            .or_else(|| self.launches?.tree(self.harness.as_str(), &id.reported()))
    }
}

/// What an observation of a part's own reads of the daemon (`served.rs`, A part that controls
/// sessions), taken under the lock of the hub and read without it.
pub struct ObservedNow {
    node: NodeId,
    person: PersonId,
    clock: Arc<dyn Clock>,
    entropy: Arc<dyn Entropy>,
    projections: Apart,
}

impl ObservedNow {
    /// Runs `observe` once over the projections of the hub as they stand, under their lock and with the
    /// turn at them (`turn.rs`), as whoever holds no lock of the hub.
    pub fn with(&self, observe: &mut dyn FnMut(&Cx<'_>)) {
        let followers = self.projections.lock();
        let known = KnownSessions {
            tree: tree_of(&followers),
            open: one_of::<Outstanding>(&followers),
            at: self.clock.now(),
            hiding: None,
            beside: None,
            launched: None,
        };
        let cx = Cx::new(
            self.node,
            self.clock.as_ref(),
            self.entropy.as_ref(),
            &known,
        );
        observe(&cx.with_person(Some(self.person)));
    }
}

/// The ends of turns that a stamped input is not told, since the hub keeps their inputs and takes
/// them again after it: those at or after the time of the input (the module doc, The ends taken
/// again).
struct Hiding<'e> {
    ends: &'e Ends,
    /// The time of the input.
    at: Timestamp,
    /// Each end that the input was not told, with its session and its turn.
    hid: Mutex<Vec<(SessionId, TurnId, EndedTurn)>>,
}

impl<'e> Hiding<'e> {
    fn new(ends: &'e Ends, at: Timestamp) -> Self {
        Self {
            ends,
            at,
            hid: Mutex::new(Vec::new()),
        }
    }

    /// The ends of `turn` of `session` that the input is told: `ends`, but those at or after its
    /// time whose inputs the hub keeps, which it notes.
    fn told(&self, session: SessionId, turn: TurnId, ends: Vec<EndedTurn>) -> Vec<EndedTurn> {
        let mut hid = lock(&self.hid);
        ends.into_iter()
            .filter(|ended| {
                let hidden = self.at <= ended.end.at
                    && self.ends.holds(session, turn, ended.agent, ended.end.at);
                if hidden {
                    hid.push((session, turn, ended.clone()));
                }
                !hidden
            })
            .collect()
    }

    /// Whether the input was not told an end.
    fn hid(&self) -> bool {
        !lock(&self.hid).is_empty()
    }

    /// The first end that the input was not told before which `events` open a call or a request
    /// of its turn and its agent that they do not close, with its session and what they open
    /// there: the end to take again after the input.
    fn late(&self, events: &[Event]) -> Option<(SessionId, KeptEnd, Vec<Opens>)> {
        let hid = lock(&self.hid);
        let mut first: Option<(SessionId, KeptEnd, Vec<Opens>)> = None;
        for (session, turn, ended) in hid.iter() {
            let opened: Vec<Opens> = events
                .iter()
                .filter(|event| {
                    event.session == Some(*session)
                        && event.turn == Some(*turn)
                        && event.agent == Some(ended.agent)
                        && event.at <= ended.end.at
                })
                .filter_map(opens)
                .filter(|opened| match opened {
                    Opens::Call(call) => !closes(events, call),
                    Opens::Request(_) => true,
                })
                .collect();
            let Some(end) = self.ends.of(*session, *turn, ended.agent, ended.end.at) else {
                continue;
            };
            if opened.is_empty() || first.as_ref().is_some_and(|(_, kept, _)| kept.at <= end.at) {
                continue;
            }
            first = Some((*session, end.clone(), opened));
        }
        first
    }
}

/// Whether `events` end `call`, by the harness's id of the call.
fn closes(events: &[Event], call: &OpenCall) -> bool {
    call.harness_id.as_ref().is_some_and(|id| {
        events.iter().any(|event| match &event.data {
            Data::ToolFinished(finished) => finished.harness_id.as_ref() == Some(id),
            _ => false,
        })
    })
}

/// Has the adapter read `came`, an input as it came, for what is read from that alone, and gives it
/// to `observed`, what the adapter read of the masked input, and to the door of `taking`
/// (`through.rs`).
fn as_it_came(
    observed: &mut Observed,
    taking: &mut Taking,
    (adapter, came): (&dyn Adapter, Input<'_>),
    sources: &Drawn,
    viewed: &Viewed,
    (node, person): (NodeId, PersonId),
    launches: Option<&dyn Launches>,
) {
    let read = observed_beside((adapter, came), sources, viewed, (node, person), launches);
    if let Ok(came) = read {
        taking.through.as_it_came(observed, came);
    }
}

/// What the adapter reads of `input` beside the take of it, over the view of the writer, with ids and
/// times of `sources`.
fn observed_beside(
    (adapter, input): (&dyn Adapter, Input<'_>),
    sources: &Drawn,
    viewed: &Viewed,
    (node, person): (NodeId, PersonId),
    launches: Option<&dyn Launches>,
) -> Result<Observed, ObserveError> {
    let (clock, entropy) = sources.sources();
    let known = KnownSessions {
        tree: &viewed.tree,
        open: &viewed.open,
        at: clock.now(),
        hiding: None,
        beside: None,
        launched: Some(LaunchedOf::new(&adapter.declaration().harness, launches)),
    };
    let cx = Cx::new(node, clock, entropy, &known).with_person(Some(person));
    adapter.observe(input, &cx)
}

/// The ends of turns that `events` write, each with its session, as the hub keeps them for an
/// input under `stamp` (`ends.rs`). The input is cut to what is kept of it before it passes the door of
/// the job, which may search it.
fn ends_of(
    events: &[Event],
    stamp: Stamp,
    harness: &str,
    (through, input): (&JobDoor, &[u8]),
) -> Vec<(SessionId, KeptEnd)> {
    events
        .iter()
        .filter(|event| matches!(event.data, Data::TurnEnded(_)))
        .filter_map(|event| {
            let (session, turn, agent) = (event.session?, event.turn?, event.agent?);
            let input = needed(harness, input)?;
            let end = KeptEnd {
                turn,
                agent,
                at: event.at,
                stamp,
                harness: harness.to_owned(),
                input: through.kept(&input),
            };
            Some((session, end))
        })
        .collect()
}

impl Known for KnownSessions<'_> {
    fn session(&self, harness_id: &ExternalId) -> Option<SessionTree> {
        self.launched?.session(self.tree, harness_id)
    }

    /// The control that ends a launched session writes its end from its stream.
    fn ended(&self, _session: SessionId) -> Option<EndCause> {
        None
    }

    /// The log holds a start of the session, as the tree reads it. The tree of a hook is the tree
    /// as the writer sees it, which holds every hook taken before this one, those of its own group
    /// that are not yet committed among them, so the start of one hook is held at the next.
    fn started(&self, session: SessionId) -> bool {
        self.tree.started(session)
    }

    /// The end of the session that stands, as the writer sees the log: a resume took back every one
    /// before it.
    fn ended_at(&self, session: SessionId) -> Option<Timestamp> {
        end_of(self.tree, session).map(|end| end.at)
    }

    /// The calls and the requests that stand open in the session, as the writer sees the log, as
    /// of the time of the input.
    fn standing(&self, session: SessionId) -> Standing {
        let standing = self.open.standing_at(session, self.at);
        match self.beside {
            Some((of, opened)) if of == session => {
                let (mut calls, mut requests) = (standing.calls, standing.requests);
                for opened in opened {
                    match opened {
                        Opens::Call(call) => calls.push(call.clone()),
                        Opens::Request(request) => requests.push(request.clone()),
                    }
                }
                Standing::new(calls, requests)
            }
            _ => standing,
        }
    }

    /// The ends of a turn of the session, as the writer sees the log, but those that a stamped
    /// input is not told (`Hiding`).
    fn turn_ends(&self, session: SessionId, turn: TurnId) -> Vec<EndedTurn> {
        let ends = self.open.turn_ends(session, turn);
        match self.hiding {
            Some(hiding) => hiding.told(session, turn, ends),
            None => ends,
        }
    }
}

/// A hub of a test without a socket, for the tests of the paths of the daemon's own.
#[cfg(test)]
pub(crate) mod testing {
    use std::num::NonZeroUsize;
    use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex, PoisonError};

    use hive_api::contract::door::{Door, OpenRequest, Token};
    use hive_api::contract::error::{ErrorCode, Problem};
    use hive_api::contract::resource::Resource;
    use hive_api::server::{self, Answer, Asking, InstallationFacts};
    use hive_claude::adapter::ClaudeCode;
    use hive_core::actor::Actor;
    use hive_core::body::BodyRef;
    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::id::{NodeId, PersonId, ProjectId, RunId};
    use hive_core::name::RunName;
    use hive_core::place::links::Stands;
    use hive_core::place::{Folder, System};
    use hive_core::time::Timestamp;
    use hive_store::contract::{
        Appended, BlobError, Blobs, Claim, Counts, Difference, Entry, MemoryReader, MemoryStore,
        Page, Passed, Position, ReadError, Reader, Scope, Store, StoreError, StoreId, Stored,
        Writer, rebuild,
    };
    use hive_store::ingest::places::{Resolution, Resolve};
    use hive_store::ingest::{Home, Ingest};
    use hive_store::log::fold::{FoldedWrite, MemoryFolds};
    use uuid::Uuid;

    use super::{Hub, Outstanding, Parts, Request, Unended};
    use crate::daemon::diagnostics::Diagnostics;
    use crate::daemon::keep::{Busy, Keeper};
    use crate::daemon::parts::Serve;
    use crate::daemon::placing::accepted::AcceptedLosses;
    use crate::daemon::served::{Reply, Serving};

    /// The port of the daemon of a test.
    pub(crate) const PORT: u16 = 4317;

    /// A part that serves the commands on the order of the accounts, for a test of whose a request is: what
    /// reaches it is answered `404`.
    pub(crate) struct Orders;

    impl Serve for Orders {
        fn resources(&self) -> &'static [Resource] {
            &[Resource::AccountOrder]
        }

        fn answer(&self, _asking: Asking<'_>, _serving: &Serving<'_>) -> Reply {
            Reply::Whole(server::refuse(ErrorCode::NotFound))
        }
    }

    /// The file system of a node of a test, of any system: every folder stands there as itself, but for
    /// the links, each with its text, and every path that it is asked for in any way is noted. It asks
    /// no disk, so a test gives it the folders of other machines.
    pub(crate) struct Noted {
        system: System,
        links: Vec<(&'static str, &'static str)>,
        asked: Mutex<Vec<String>>,
    }

    impl Noted {
        pub(crate) fn new(system: System, links: &[(&'static str, &'static str)]) -> Self {
            Self {
                system,
                links: links.to_vec(),
                asked: Mutex::default(),
            }
        }

        /// The paths that it was asked for, in their order.
        pub(crate) fn asked(&self) -> Vec<String> {
            (self.asked.lock().unwrap_or_else(PoisonError::into_inner)).clone()
        }

        fn note(&self, path: &str) {
            let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
            asked.push(path.to_owned());
        }
    }

    impl Resolve for Noted {
        fn system(&self) -> System {
            self.system
        }

        fn resolve(&self, folder: &Folder) -> Resolution {
            self.note(folder.as_str());
            Resolution {
                resolved: Some(folder.clone()),
                ..Resolution::default()
            }
        }

        fn stands(&self, path: &str) -> Stands {
            self.note(path);
            (self.links.iter())
                .find(|(at, _)| *at == path)
                .map_or(Stands::Folder, |(_, text)| Stands::Link((*text).to_owned()))
        }
    }

    /// A hub of a test, with the bearer of the token of `api.json` and of the credential of a page.
    pub(crate) struct Hubbed<S: Store = MemoryStore> {
        pub(crate) hub: Hub<S>,
        pub(crate) token: String,
        pub(crate) page: String,
    }

    /// A hub whose door knows the token of `api.json`, `[7; 32]`, and the credential of a page that
    /// a code opened on it, made by `make` from its parts and that token, with the ids that the
    /// seed `seed` draws.
    pub(crate) fn hub_with(
        seed: u64,
        make: impl FnOnce(Parts<MemoryStore>, Token) -> Hub<MemoryStore>,
    ) -> Hubbed {
        hub_over(seed, |store| store, make)
    }

    /// [`hub_with`], over the store that `over` makes of the store in memory of the test.
    pub(crate) fn hub_over<S: Store>(
        seed: u64,
        over: impl FnOnce(MemoryStore) -> S,
        make: impl FnOnce(Parts<S>, Token) -> Hub<S>,
    ) -> Hubbed<S> {
        let at = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
        let clock = Arc::new(SimulatedClock::new(at));
        let entropy = Arc::new(SeededEntropy::new(seed));
        let made = || draw(clock.as_ref(), entropy.as_ref()).expect("seeded entropy draws");
        let (node, person, unfiled) = (
            made().id(NodeId::new),
            made().id(PersonId::new),
            made().id(ProjectId::new),
        );
        let token = Token::from_bytes([7; 32]);
        let actor = Actor::Person { person };
        let mut door = Door::new(PORT, token.clone(), actor.clone(), Vec::new());
        let code = door.codes.make(actor, [8; 32], at).code;
        let page = door
            .open(&OpenRequest { code }, [9; 32], at)
            .expect("the code opens a page")
            .token;
        let parts = Parts {
            store: over(MemoryStore::new(StoreId::new(made()))),
            ingest: Ingest::new(Home {
                node,
                person,
                unfiled,
            }),
            adapters: vec![Arc::new(ClaudeCode::observing())],
            door,
            installation: InstallationFacts {
                node,
                person,
                zone: "UTC".to_owned(),
            },
            clock,
            entropy,
            diagnostics: Diagnostics::new().0,
        };
        Hubbed {
            hub: make(parts, token.clone()),
            token: format!("Bearer {}", token.as_str()),
            page: format!("Bearer {}", page.as_str()),
        }
    }

    impl<S: Store> Hubbed<S>
    where
        S::Reader: Reader + Send + Sync,
    {
        /// The answer to `method target`, a path with its query, with the host of the daemon,
        /// `bearer` and the headers `more`.
        pub(crate) fn ask(
            &mut self,
            method: &str,
            target: &str,
            bearer: &str,
            more: &[(&str, &str)],
            body: &[u8],
        ) -> Answer {
            let host = format!("127.0.0.1:{PORT}");
            let mut headers = vec![("Host", host.as_str()), ("Authorization", bearer)];
            headers.extend_from_slice(more);
            let (path, query) = target.split_once('?').unwrap_or((target, ""));
            self.hub.handle(&Request {
                method,
                path,
                query,
                headers: &headers,
                body,
            })
        }

        /// The texts of the log, in its order, page by page.
        pub(crate) fn texts(&self) -> Vec<String> {
            let mut texts = Vec::new();
            let mut after = None;
            loop {
                let read = self
                    .hub
                    .reader
                    .read(
                        &Scope::All,
                        after.as_ref(),
                        NonZeroUsize::MIN.saturating_add(4095),
                    )
                    .expect("the store reads");
                texts.extend(read.entries.iter().filter_map(|entry| match entry {
                    Entry::Event(stored) => Some(stored.text.get().to_owned()),
                    Entry::Left { .. } => None,
                }));
                if !read.more {
                    return texts;
                }
                after = read.until;
            }
        }

        /// What the store counted of the texts that came to it.
        pub(crate) fn counts(&self) -> Counts {
            self.hub.reader.counts().expect("the store counts")
        }

        /// The three views of what stands open (`open.rs`): the projection that the hub follows,
        /// the writer's view of it as the last job left it, and a rebuild of it from the log.
        pub(crate) fn outstanding(&self) -> [Outstanding; 3] {
            let live = super::one_of::<Outstanding>(&self.hub.projections()).clone();
            let writer = self
                .hub
                .viewed
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .open
                .clone();
            let mut rebuilt = Outstanding::default();
            rebuild(&mut rebuilt, &self.hub.reader).expect("the store reads");
            [live, writer, rebuilt]
        }

        /// The two views of the sessions with no end (`unseen.rs`): the projection that the hub
        /// keeps up, and the one of the projections of the hub rebuilt from the log and settled
        /// against their tree, as at a start.
        pub(crate) fn unended(&self) -> [Unended; 2] {
            let kept = super::one_of::<Unended>(&self.hub.projections()).clone();
            let mut followers = super::followed(
                &self.hub.installation.zone,
                Some(self.hub.priced.clone()),
                &AcceptedLosses::default(),
            );
            followers
                .rebuild(&self.hub.reader)
                .expect("the store reads");
            super::settled(&followers);
            [kept, super::one_of::<Unended>(&followers).clone()]
        }
    }

    /// The code of a refusal, or `None` for an answer whose body is no problem.
    pub(crate) fn code(answer: &Answer) -> Option<ErrorCode> {
        serde_json::from_slice::<Problem>(&answer.body)
            .ok()
            .map(|problem| problem.error)
    }

    /// A store in memory whose readers fail the next reads of the log, as many as `fails` holds,
    /// as a read of a store on SQLite fails: the seam of the tests of a fold that fails (the module
    /// doc, A fold that fails). Its writer fails the next appends alike, as many as `appends_fail`
    /// holds. The rest it does as the store in memory.
    pub(crate) struct ReadsFail {
        pub(crate) store: MemoryStore,
        /// How many reads of the log its readers fail next, one fewer at each.
        pub(crate) fails: Arc<AtomicUsize>,
        /// How many appends its writer fails next, one fewer at each.
        pub(crate) appends_fail: Arc<AtomicUsize>,
        /// The rows of the groups that a hub over it folded ([`folded_of`]).
        pub(crate) rows: MemoryFolds,
    }

    /// The rows of a [`ReadsFail`] store, for a hub over it that folds.
    pub(crate) fn folded_of(store: &mut ReadsFail) -> &mut dyn FoldedWrite {
        &mut store.rows
    }

    /// A reader of a [`ReadsFail`] store.
    pub(crate) struct ReadsFailReader {
        reader: MemoryReader,
        fails: Arc<AtomicUsize>,
    }

    impl Writer for ReadsFail {
        fn store(&self) -> StoreId {
            Writer::store(&self.store)
        }

        fn append(&mut self, batch: Vec<String>) -> Result<Vec<Appended>, StoreError> {
            let failed = self
                .appends_fail
                .try_update(Ordering::SeqCst, Ordering::SeqCst, |fails| {
                    fails.checked_sub(1)
                })
                .is_ok();
            if failed {
                return Err(StoreError::new("the test fails the append"));
            }
            self.store.append(batch)
        }

        fn claim(
            &mut self,
            project: ProjectId,
            name: &RunName,
            run: RunId,
        ) -> Result<Claim, StoreError> {
            self.store.claim(project, name, run)
        }
    }

    impl Blobs for ReadsFail {
        fn put(&mut self, body: Passed) -> Result<BodyRef, BlobError> {
            self.store.put(body)
        }

        fn get(&self, body: &BodyRef) -> Result<Vec<u8>, BlobError> {
            self.store.get(body)
        }
    }

    impl Store for ReadsFail {
        type Reader = ReadsFailReader;

        fn reader(&self) -> ReadsFailReader {
            ReadsFailReader {
                reader: self.store.reader(),
                fails: Arc::clone(&self.fails),
            }
        }
    }

    impl Reader for ReadsFailReader {
        fn store(&self) -> StoreId {
            self.reader.store()
        }

        fn read(
            &self,
            scope: &Scope,
            after: Option<&Position>,
            limit: NonZeroUsize,
        ) -> Result<Page, ReadError> {
            let failed = self
                .fails
                .try_update(Ordering::SeqCst, Ordering::SeqCst, |fails| {
                    fails.checked_sub(1)
                })
                .is_ok();
            if failed {
                return Err(ReadError::Store(StoreError::new("the test fails the read")));
            }
            self.reader.read(scope, after, limit)
        }

        fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError> {
            self.reader.get(id)
        }

        fn counts(&self) -> Result<Counts, StoreError> {
            self.reader.counts()
        }

        fn difference(&self, id: Uuid) -> Result<Option<Difference>, StoreError> {
            self.reader.difference(id)
        }

        fn run_named(
            &self,
            project: ProjectId,
            name: &RunName,
        ) -> Result<Option<RunId>, StoreError> {
            self.reader.run_named(project, name)
        }
    }

    /// A store in memory each of whose appends moves a simulated clock on by `cost`: the time that
    /// the writer takes for a batch, as the clock of the daemon of a test sees it, where that clock
    /// is `clock`. The rest it does as the store in memory.
    pub(crate) struct Costly {
        pub(crate) store: MemoryStore,
        /// The clock that each append moves on.
        pub(crate) clock: Arc<SimulatedClock>,
        /// What each append costs.
        pub(crate) cost: hive_core::time::Duration,
    }

    impl Writer for Costly {
        fn store(&self) -> StoreId {
            Writer::store(&self.store)
        }

        fn append(&mut self, batch: Vec<String>) -> Result<Vec<Appended>, StoreError> {
            self.clock.advance(self.cost);
            self.store.append(batch)
        }

        fn claim(
            &mut self,
            project: ProjectId,
            name: &RunName,
            run: RunId,
        ) -> Result<Claim, StoreError> {
            self.store.claim(project, name, run)
        }
    }

    impl Blobs for Costly {
        fn put(&mut self, body: Passed) -> Result<BodyRef, BlobError> {
            self.store.put(body)
        }

        fn get(&self, body: &BodyRef) -> Result<Vec<u8>, BlobError> {
            self.store.get(body)
        }
    }

    impl Store for Costly {
        type Reader = MemoryReader;

        fn reader(&self) -> MemoryReader {
            self.store.reader()
        }
    }

    /// A keeper of a test over the store in memory that runs each job at once, and, where it is told
    /// to, cuts the job before its commit: it runs it on a copy of the store, which it drops, and
    /// answers that the group did not commit, or drops the answer without a call, as a keeper drops
    /// that of a job that panicked.
    #[derive(Clone)]
    pub(crate) struct Cutting {
        pub(crate) store: Arc<Mutex<MemoryStore>>,
        pub(crate) cut: Arc<AtomicU8>,
    }

    /// The jobs commit.
    pub(crate) const COMMITS: u8 = 0;
    /// The group of the next job does not commit.
    pub(crate) const NOT_COMMITTED: u8 = 1;
    /// The answer of the next job is dropped without a call.
    pub(crate) const DROPPED: u8 = 2;
    /// The queue is full, so the next job is not taken.
    pub(crate) const FULL: u8 = 3;

    impl Keeper for Cutting {
        type Writer = MemoryStore;

        fn try_run<R, J, D>(&self, job: J, done: D) -> Result<(), Busy>
        where
            R: Send + 'static,
            J: FnOnce(&mut MemoryStore) -> Result<R, StoreError> + Send + 'static,
            D: FnOnce(Result<R, StoreError>) + Send + 'static,
        {
            let mut store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
            match self.cut.swap(COMMITS, Ordering::SeqCst) {
                COMMITS => done(job(&mut store)),
                FULL => return Err(Busy::Full),
                NOT_COMMITTED => {
                    let mut copy = store.copy();
                    let gave = job(&mut copy).map(|_| ());
                    drop(copy);
                    done(Err(gave.err().unwrap_or_else(|| {
                        StoreError::new("the group of the job did not commit")
                    })));
                }
                _ => {
                    let mut copy = store.copy();
                    let _ = job(&mut copy);
                    drop((copy, done));
                }
            }
            Ok(())
        }

        fn own_view(writer: &MemoryStore, read: &mut dyn FnMut(&dyn Reader)) {
            read(&writer.reader());
        }
    }
}

mod fold;
mod follow;
mod let_go;
pub(super) mod order;
mod ordered;
pub mod over;
pub mod own;
pub mod search;
mod spawned;
mod turn;
mod waiting;

#[cfg(test)]
pub(crate) mod asked;

#[cfg(test)]
pub(crate) mod closer;

#[cfg(test)]
pub(crate) mod inboxed;

#[cfg(test)]
mod again;

#[cfg(test)]
mod allows;

#[cfg(test)]
mod found;

#[cfg(test)]
mod late;

#[cfg(test)]
mod masked;

#[cfg(test)]
mod timers;

#[cfg(test)]
mod reads;

#[cfg(test)]
mod rows;

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::num::NonZeroUsize;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex, PoisonError};

    use hive_adapter::Known;
    use hive_api::contract::cursor::Cursor;
    use hive_api::contract::document::document;
    use hive_api::contract::door::{Door, Token};
    use hive_api::contract::error::{ErrorCode, Problem};
    use hive_api::contract::launch;
    use hive_api::contract::resource::Resource;
    use hive_api::contract::routes::ROUTES;
    use hive_api::contract::views::{
        AccountView, ApiVersion, Installation, NodeState, NodeView, One, Page, RunTree, RunView,
        SessionView, Uses,
    };
    use hive_api::contract::{MAJOR, REVISION};
    use hive_api::server::read::World;
    use hive_api::server::{Answer, InstallationFacts, SERVES};
    use hive_claude::adapter::{ClaudeCode, harness};
    use hive_core::actor::Actor;
    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::id::{AgentId, ExternalId, NodeId, PersonId, ProjectId, RunId};
    use hive_core::spine::{Agent, AgentOutcome, check_agents};
    use hive_core::time::{Duration, Timestamp};
    use hive_router::shadow::writer::OfRoutes;
    use hive_store::contract::{
        Entry, MemoryStore, Position, Reader, Scope, Store, StoreError, StoreId,
    };
    use hive_store::ingest::{Home, Ingest};
    use hive_store::log::fold::MemoryFolds;
    use hive_testkit::canary::Canary;
    use hive_testkit::mock_api::golden::GoldenLog;

    use super::testing::{ReadsFail, folded_of};
    use super::{
        FOLLOWS_AGAIN, HOOK_MOST, Hub, KnownSessions, Parts, Request, UNFOLDED, UNREBUILT, Writes,
    };
    use crate::cli::tree::render;
    use crate::daemon::diagnostics::Diagnostics;

    const PORT: u16 = 4317;

    fn hub(clock: &Arc<SimulatedClock>) -> (Hub<MemoryStore>, String) {
        hub_of(clock, 7)
    }

    /// A hub whose ids come from the source of randomness of `seed`.
    fn hub_of(clock: &Arc<SimulatedClock>, seed: u64) -> (Hub<MemoryStore>, String) {
        let entropy = Arc::new(SeededEntropy::new(seed));
        let made = || draw(clock.as_ref(), entropy.as_ref()).expect("seeded entropy draws");
        let (node, person, unfiled) = (
            made().id(NodeId::new),
            made().id(PersonId::new),
            made().id(ProjectId::new),
        );
        let token = Token::from_bytes([7; 32]);
        let bearer = format!("Bearer {}", token.as_str());
        let hub = Hub::new(Parts {
            store: MemoryStore::new(StoreId::new(made())),
            ingest: Ingest::new(Home {
                node,
                person,
                unfiled,
            }),
            adapters: vec![Arc::new(ClaudeCode::observing())],
            door: Door::new(PORT, token, Actor::Person { person }, Vec::new()),
            installation: InstallationFacts {
                node,
                person,
                zone: "UTC".to_owned(),
            },
            clock: Arc::clone(clock) as _,
            entropy,
            // A test that reads what the hub says gives it a queue of its own (`own_queue`).
            diagnostics: Diagnostics::new().0,
        });
        (hub, bearer)
    }

    /// A hub given `world`, whose ids come from the source of randomness of `seed`.
    fn hub_in(clock: &Arc<SimulatedClock>, seed: u64, world: World) -> (Hub<MemoryStore>, String) {
        let hubbed = super::testing::hub_with(seed, |parts, token| {
            let parts = Parts {
                clock: Arc::clone(clock) as _,
                ..parts
            };
            Hub::with(
                parts,
                super::Given {
                    token: Some(token),
                    world,
                    ..super::Given::default()
                },
            )
        });
        (hubbed.hub, hubbed.token)
    }

    fn start() -> Timestamp {
        Timestamp::from_unix_millis(1_893_484_800_000).expect("a time")
    }

    fn seconds(n: u64) -> Duration {
        Duration::from_millis(n * 1000).expect("a duration")
    }

    fn host() -> String {
        format!("127.0.0.1:{PORT}")
    }

    /// Asks the hub with the host of the daemon and `bearer`, and nothing else in the head.
    fn ask<S: Store>(
        hub: &mut Hub<S>,
        bearer: &str,
        method: &str,
        path: &str,
        body: &str,
    ) -> (u16, Vec<u8>)
    where
        S::Reader: Reader + Send + Sync,
    {
        let host = host();
        let answer = ask_with(
            hub,
            &[("Host", &host), ("Authorization", bearer)],
            method,
            path,
            body.as_bytes(),
        );
        (answer.status, answer.body)
    }

    /// Asks the hub with these headers. A query comes after the path, as a client writes it.
    fn ask_with<S: Store>(
        hub: &mut Hub<S>,
        headers: &[(&str, &str)],
        method: &str,
        target: &str,
        body: &[u8],
    ) -> Answer
    where
        S::Reader: Reader + Send + Sync,
    {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        hub.handle(&Request {
            method,
            path,
            query,
            headers,
            body,
        })
    }

    /// The code of a refusal, or `None` for an answer whose body is no problem, so that a request
    /// that passed where it should have been refused fails its assertion with its case.
    fn code(answer: &Answer) -> Option<ErrorCode> {
        serde_json::from_slice::<Problem>(&answer.body)
            .ok()
            .map(|problem| problem.error)
    }

    fn header<'a>(answer: &'a Answer, name: &str) -> Option<&'a str> {
        answer
            .headers
            .iter()
            .find(|(given, _)| given.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    fn held(hub: &Hub<MemoryStore>) -> u64 {
        hub.reader.counts().expect("the store counts").held
    }

    /// The body of a `GET` that is answered `200`.
    fn got<S: Store>(hub: &mut Hub<S>, bearer: &str, target: &str) -> Vec<u8>
    where
        S::Reader: Reader + Send + Sync,
    {
        let (status, body) = ask(hub, bearer, "GET", target, "");
        assert_eq!(
            status,
            200,
            "GET {target}: {}",
            String::from_utf8_lossy(&body)
        );
        body
    }

    /// The answer of a `GET` that is answered `200`, read as the type that the caller names.
    macro_rules! get {
        ($hub:expr, $bearer:expr, $target:expr $(,)?) => {{
            let target: &str = &$target;
            serde_json::from_slice(&got($hub, $bearer, target))
                .unwrap_or_else(|why| panic!("GET {target}: {why}"))
        }};
    }

    fn session_start(id: &str) -> String {
        format!(
            r#"{{"hook_event_name":"SessionStart","session_id":"{id}","cwd":"/work/shop","source":"startup"}}"#
        )
    }

    fn worker(event: &str, session: &str, agent: &str, kind: &str) -> String {
        format!(
            r#"{{"hook_event_name":"{event}","session_id":"{session}","agent_id":"{agent}","agent_type":"{kind}"}}"#
        )
    }

    /// Posts each hook, a second apart on the clock, and holds each to an empty answer.
    fn post(hub: &mut Hub<MemoryStore>, bearer: &str, clock: &SimulatedClock, hooks: &[String]) {
        for hook in hooks {
            let (status, body) = ask(hub, bearer, "POST", "/hooks/claude-code", hook);
            assert_eq!((status, body.as_slice()), (200, &b""[..]), "{hook}");
            clock.advance(seconds(1));
        }
    }

    fn newest_tree(hub: &mut Hub<MemoryStore>, bearer: &str) -> RunTree {
        let runs: Page<RunView> = get!(hub, bearer, "/v1/runs");
        let run = runs.items[0].run.id;
        let tree: One<RunTree> = get!(hub, bearer, format!("/v1/runs/{run}/tree"));
        tree.item
    }

    /// The path of the skeleton without a socket: four hooks of one coordinator and two workers
    /// go in, and the tree that `hive tree` prints comes out.
    #[test]
    fn hooks_of_one_coordinator_and_two_workers_print_the_tree() {
        let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
        let clock = Arc::new(SimulatedClock::new(start));
        let (mut hub, bearer) = hub(&clock);
        let second = Duration::from_millis(1000).expect("a second");
        for hook in [
            r#"{"hook_event_name":"SessionStart","session_id":"coordinator","cwd":"/work/shop","source":"startup"}"#,
            r#"{"hook_event_name":"SubagentStart","session_id":"coordinator","agent_id":"a1","agent_type":"Explore"}"#,
            r#"{"hook_event_name":"SubagentStart","session_id":"coordinator","agent_id":"a2","agent_type":"reviewer"}"#,
            r#"{"hook_event_name":"UserPromptSubmit","session_id":"coordinator","prompt":"x"}"#,
            r#"{"hook_event_name":"SubagentStop","session_id":"coordinator","agent_id":"a1"}"#,
        ] {
            let (status, body) = ask(&mut hub, &bearer, "POST", "/hooks/claude-code", hook);
            assert_eq!((status, body.as_slice()), (200, &b""[..]), "{hook}");
            clock.advance(second);
        }
        let (status, body) = ask(&mut hub, &bearer, "GET", "/v1/runs", "");
        assert_eq!(status, 200);
        let runs: Page<RunView> = serde_json::from_slice(&body).expect("a page of runs");
        let run = runs.items[0].run.id;
        let (status, body) = ask(
            &mut hub,
            &bearer,
            "GET",
            &format!("/v1/runs/{run}/tree"),
            "",
        );
        assert_eq!(status, 200);
        let tree: One<RunTree> = serde_json::from_slice(&body).expect("a tree");
        assert_eq!(
            render(&tree.item),
            "session-coordina · unfiled · 3 agents · needs you: 0\n\
             \x20 coordinator  claude-code  g1  starting\n\
             \x20 |- explore   in-session       done\n\
             \x20 `- reviewer  in-session       running\n"
        );
        let (status, _) = ask(&mut hub, "Bearer wrong", "POST", "/hooks/claude-code", "{}");
        assert_eq!(status, 401);
        let (status, _) = ask(&mut hub, &bearer, "GET", "/v1/inbox", "");
        assert_eq!(status, 501);
    }

    /// Policies of a test: a policy whose default tier `standard` has a dial on the harness of each
    /// session where `dial`, and on no harness where not.
    struct Dialled(bool);

    impl super::Policies for Dialled {
        fn policy(
            &self,
            facts: &hive_router::shadow::decide::Facts,
            _: Option<&hive_core::place::Folder>,
        ) -> OfRoutes {
            let tier = hive_core::placement::Tier::Standard;
            let dials = if self.0 {
                vec![hive_router::contract::Dial::new(
                    facts.found.harness().clone(),
                    tier,
                    hive_core::placement::DialSetting::from_reported("made-up-model")
                        .expect("a model"),
                    None,
                    1,
                )]
            } else {
                Vec::new()
            };
            OfRoutes::By(hive_router::contract::Policy::new(tier, dials))
        }
    }

    /// The ids of the shadow decisions that the log of the hub holds.
    fn shadow_decisions<S: Store>(hub: &mut Hub<S>, bearer: &str) -> Vec<String>
    where
        S::Reader: Reader + Send + Sync,
    {
        let page: Page<serde_json::Value> =
            get!(hub, bearer, "/v1/events?kind=placement.decided&limit=1000");
        page.items
            .iter()
            .filter(|item| item["event"]["data"]["level"] == "shadow")
            .map(|item| item["event"]["id"].as_str().unwrap_or_default().to_owned())
            .collect()
    }

    /// The decisions of the list of the router: the kind of the session's own, and then the level of
    /// the decision of each of its workers, which the list holds only once it is decided.
    fn router_kinds(hub: &mut Hub<MemoryStore>, bearer: &str) -> Vec<String> {
        let page: Page<serde_json::Value> = get!(hub, bearer, "/v1/router/sessions");
        page.items
            .iter()
            .flat_map(|item| {
                let mut kinds = vec![
                    item["decision"]["kind"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned(),
                ];
                kinds.extend(
                    item["workers"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|worker| {
                            worker["decided"]["level"]
                                .as_str()
                                .unwrap_or_default()
                                .to_owned()
                        }),
                );
                kinds
            })
            .collect()
    }

    /// Runs the pass of the writer of shadow mode where the hub asks for one, as the task of the
    /// serving does once the hub wakes it (`listen.rs`, The serving), and gives whether one was
    /// asked for.
    fn pass<S: Store>(hub: &mut Hub<S>) -> bool
    where
        S::Reader: Reader + Send + Sync,
    {
        if !hub.shadow_due() {
            return false;
        }
        let waiting = hub.decide_shadow().expect("the keeper takes the pass");
        hub.shadow_decided(waiting.kept_now());
        true
    }

    /// Policies of a test that count how often the writer asks: no policy while `none`, and
    /// otherwise the policy of [`Dialled`] with a dial.
    #[derive(Default)]
    struct Counted {
        none: std::sync::atomic::AtomicBool,
        asked: AtomicUsize,
    }

    impl super::Policies for Counted {
        fn policy(
            &self,
            facts: &hive_router::shadow::decide::Facts,
            checkout: Option<&hive_core::place::Folder>,
        ) -> OfRoutes {
            self.asked.fetch_add(1, Ordering::SeqCst);
            if self.none.load(Ordering::SeqCst) {
                return OfRoutes::NoRoutes;
            }
            super::Policies::policy(&Dialled(true), facts, checkout)
        }
    }

    /// The job of a hook holds no work of the writer of shadow mode: the hook is answered before
    /// the pass that decides what it started, which the hub asks for once the job is kept, and the
    /// pass asks only the session that came since the pass before, with 8 or 200 sessions decided
    /// or waiting without a policy from before, so neither costs more as they grow (the module doc
    /// of `router.rs`, The writer of shadow mode). A pass that was handed over is asked for again
    /// only by a later job.
    #[test]
    fn a_hook_is_answered_before_its_pass_which_asks_only_what_came_since_the_pass_before() {
        for before in [8_usize, 200] {
            let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
            let clock = Arc::new(SimulatedClock::new(start));
            let (mut hub, bearer) = hub(&clock);
            let policies = Arc::new(Counted::default());
            hub.define_policies(Arc::clone(&policies) as Arc<dyn super::Policies>);
            assert!(hub.shadow_due(), "new policies ask for a pass");
            let send = |hub: &mut Hub<MemoryStore>, session: usize| {
                let hook = format!(
                    r#"{{"hook_event_name":"SessionStart","session_id":"s{session}","cwd":"/work/shop","source":"startup"}}"#
                );
                let (status, body) = ask(hub, &bearer, "POST", "/hooks/claude-code", &hook);
                assert_eq!((status, body.as_slice()), (200, &b""[..]), "{hook}");
                clock.advance(seconds(1));
            };
            for session in 0..before {
                // The first half is decided, and the second half has no policy and waits.
                policies.none.store(session >= before / 2, Ordering::SeqCst);
                send(&mut hub, session);
                assert!(pass(&mut hub), "a kept hook asks for a pass");
            }
            assert_eq!(policies.asked.load(Ordering::SeqCst), before);
            let decided = shadow_decisions(&mut hub, &bearer);
            assert_eq!(decided.len(), before / 2);

            policies.none.store(false, Ordering::SeqCst);
            send(&mut hub, before);
            assert!(hub.shadow_due(), "the kept hook asks for a pass");
            assert_eq!(
                (
                    shadow_decisions(&mut hub, &bearer),
                    policies.asked.load(Ordering::SeqCst)
                ),
                (decided.clone(), before),
                "the hook is answered before the pass, and its job asks nothing"
            );
            assert!(pass(&mut hub));
            assert_eq!(
                policies.asked.load(Ordering::SeqCst),
                before + 1,
                "the pass asks the session that came alone, with {before} decided or waiting from before"
            );
            assert_eq!(shadow_decisions(&mut hub, &bearer).len(), before / 2 + 1);
            assert!(
                !pass(&mut hub),
                "a pass that was handed over is asked for again only by a later job"
            );
        }
    }

    /// Policies of a test by which every launch would wait.
    struct Waiting(hive_router::rules::ways::Why);

    impl super::Policies for Waiting {
        fn policy(
            &self,
            _: &hive_router::shadow::decide::Facts,
            _: Option<&hive_core::place::Folder>,
        ) -> OfRoutes {
            OfRoutes::Waits(self.0.clone())
        }
    }

    /// A session whose launch would wait is decided by nothing, and the writer keeps why. Once the
    /// policies change, the next pass decides it (the module doc of `router.rs`, The policy of a
    /// session).
    #[test]
    fn a_session_whose_launch_would_wait_is_kept_with_the_reason_until_the_policies_change() {
        let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
        let clock = Arc::new(SimulatedClock::new(start));
        let (mut hub, bearer) = hub(&clock);
        let why = hive_router::rules::ways::Why::NeverLoaded {
            file: "/work/shop/.hive/router.toml".to_owned(),
        };
        hub.define_policies(Arc::new(Waiting(why.clone())));
        let hook = r#"{"hook_event_name":"SessionStart","session_id":"s1","cwd":"/work/shop","source":"startup"}"#;
        let (status, _) = ask(&mut hub, &bearer, "POST", "/hooks/claude-code", hook);
        assert_eq!(status, 200);
        assert!(pass(&mut hub), "the hook asks for a pass");
        let kept: Vec<_> = (super::lock(&hub.routing.shadow).shadow.waiting().values())
            .cloned()
            .collect();
        assert_eq!(kept.as_slice(), std::slice::from_ref(&why));
        let page: Page<serde_json::Value> = get!(&mut hub, &bearer, "/v1/router/sessions");
        let shown: Vec<_> = (page.items.iter())
            .map(|item| item["decision"].clone())
            .collect();
        let file = "/work/shop/.hive/router.toml";
        let waits = serde_json::json!({ "kind": "waits", "file": file, "said": why.to_string() });
        assert_eq!(
            shown,
            [serde_json::json!({ "kind": "refused", "why": waits })]
        );
        assert_eq!(shadow_decisions(&mut hub, &bearer).len(), 0);

        hub.define_policies(Arc::new(Dialled(true)));
        assert!(pass(&mut hub), "new policies ask for a pass");
        assert_eq!(router_kinds(&mut hub, &bearer), ["decided"]);
        assert_eq!(super::lock(&hub.routing.shadow).shadow.waiting().len(), 0);
    }

    /// Checkouts of a test, with a policy that decides. Nobody knows now what `.0` names.
    struct Away(std::sync::Mutex<Option<&'static str>>);

    impl Away {
        fn knows(&self, what: &str) -> Result<(), super::NotRead> {
            let away = super::lock(&self.0);
            if away.is_some_and(|away| away == what) {
                return Err(super::NotRead {
                    at: "/work/shop".into(),
                    why: None,
                });
            }
            Ok(())
        }
    }

    impl super::Checkouts for Away {
        fn below(&self, _: &hive_core::place::Folder) -> Option<Arc<dyn super::Declarations>> {
            None
        }

        fn policies(&self) -> Arc<dyn super::Policies> {
            Arc::new(Dialled(true))
        }

        fn of_the_log(
            &self,
            _: &hive_core::place::Folder,
            _: &hive_core::place::Folder,
            _: &dyn super::Resolve,
        ) -> Result<(), super::NotRead> {
            self.knows("the checkouts")
        }

        fn knows_of_the_log(
            &self,
            _: &hive_core::place::Folder,
            _: &hive_core::place::Folder,
        ) -> bool {
            self.knows("the checkouts").is_ok()
        }

        fn known_policies(&self) -> Result<Arc<dyn super::Policies>, super::NotRead> {
            self.knows("the policies")?;
            Ok(self.policies())
        }
    }

    /// While nobody knows the checkouts of the folder of a session, or what the files say of the policies, nothing is decided of
    /// it, also not that it has no policy. A pass comes for it once that is known, and none before (the module doc of
    /// `router.rs`).
    #[test]
    fn nothing_is_decided_by_files_of_which_nobody_knows() {
        for what in ["the checkouts", "the policies"] {
            let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
            let clock = Arc::new(SimulatedClock::new(start));
            let (mut hub, bearer) = hub(&clock);
            let case = crate::daemon::picture::tests::Case::with(["/work/shop"]);
            let home = hive_testkit::runner::home::Home::new("shadow").expect("a home");
            let bounds = crate::daemon::waits::BOUNDS;
            let (waits, _) = crate::daemon::waits::Waits::open(home.folder(), bounds);
            hub.go_by(&case.picture, waits);
            let shop = hive_core::event::workspace::Folder::new("/work/shop").expect("a folder");
            let shop = super::Reported::by_a_hook(shop);
            case.picture.look_at(&shop, std::time::Duration::MAX);
            let hook = session_start("coordinator");
            let (status, _) = ask(&mut hub, &bearer, "POST", "/hooks/claude-code", &hook);
            assert_eq!(status, 200);
            // The session is in the log, and nobody asked for its checkouts, as in a daemon that starts again.
            let away = Arc::new(Away(std::sync::Mutex::new(Some(what))));
            hub.watch_checkouts(Arc::clone(&away) as _);
            let drains = |hub: &mut Hub<MemoryStore>| {
                let leaving = hub.leaving().expect("the hub has a picture");
                if leaving.has_shadow_know_more() {
                    hub.shadow_knows_more();
                }
                pass(hub)
            };
            assert!(pass(&mut hub), "the hook asks for a pass");
            for _ in 0..2 {
                assert_eq!(shadow_decisions(&mut hub, &bearer).len(), 0, "{what}");
                assert_ne!(router_kinds(&mut hub, &bearer), ["decided"], "{what}");
                assert!(!drains(&mut hub), "nothing more is known of {what}");
            }
            *super::lock(&away.0) = None;
            assert!(drains(&mut hub), "{what} are known");
            assert_eq!(router_kinds(&mut hub, &bearer), ["decided"], "{what}");
            assert!(!drains(&mut hub), "all of it is decided: {what}");
        }
    }

    /// A source of randomness of a test that gives nothing while `dry`.
    struct Drying {
        seeded: SeededEntropy,
        dry: Arc<std::sync::atomic::AtomicBool>,
    }

    impl hive_core::clock::Entropy for Drying {
        fn draw(&self) -> Result<[u8; hive_core::id::RANDOM_BYTES], hive_core::clock::NoEntropy> {
            if self.dry.load(Ordering::SeqCst) {
                return Err(hive_core::clock::NoEntropy);
            }
            hive_core::clock::Entropy::draw(&self.seeded)
        }
    }

    /// A pass whose decisions are not written gives them back to the writer: the daemon says so,
    /// and the pass that a later job asks for decides them (the module doc of `router.rs`, The
    /// writer of shadow mode).
    #[test]
    fn the_decisions_of_a_pass_that_are_not_written_are_decided_by_the_next() {
        let dry = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let drying = Arc::clone(&dry);
        let mut hubbed = super::testing::hub_with(7, move |mut parts, token| {
            parts.entropy = Arc::new(Drying {
                seeded: SeededEntropy::new(9),
                dry: drying,
            });
            Hub::with(
                parts,
                super::Given {
                    token: Some(token),
                    policies: Some(Arc::new(Dialled(true))),
                    ..super::Given::default()
                },
            )
        });
        let said = hubbed.hub.own_queue();
        let bearer = hubbed.token.clone();
        let send = |hub: &mut Hub<MemoryStore>, hook: &str| {
            let (status, body) = ask(hub, &bearer, "POST", "/hooks/claude-code", hook);
            assert_eq!((status, body.as_slice()), (200, &b""[..]), "{hook}");
        };
        send(
            &mut hubbed.hub,
            r#"{"hook_event_name":"SessionStart","session_id":"coordinator","cwd":"/work/shop","source":"startup"}"#,
        );
        dry.store(true, Ordering::SeqCst);
        assert!(pass(&mut hubbed.hub));
        dry.store(false, Ordering::SeqCst);
        let first = said.taken();
        assert!(
            first.contains("the shadow decisions of a pass were not written"),
            "{first}"
        );
        assert_eq!(
            shadow_decisions(&mut hubbed.hub, &bearer),
            Vec::<String>::new()
        );
        send(
            &mut hubbed.hub,
            r#"{"hook_event_name":"UserPromptSubmit","session_id":"coordinator","prompt":"x"}"#,
        );
        assert!(pass(&mut hubbed.hub));
        assert_eq!(
            shadow_decisions(&mut hubbed.hub, &bearer).len(),
            1,
            "the next pass decides what the one before gave back"
        );
    }

    /// A pass whose append fails gives its decisions back to the writer: the daemon says so, and
    /// the pass that a later job asks for decides them (the module doc of `router.rs`, The writer
    /// of shadow mode).
    #[test]
    fn the_decisions_of_a_pass_whose_append_fails_are_decided_by_the_next() {
        let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
        let clock = Arc::new(SimulatedClock::new(start));
        let store = failing(&clock, Vec::new(), 0);
        let appends_fail = Arc::clone(&store.appends_fail);
        let (mut hub, bearer, said) = failing_hub(&clock, store);
        hub.define_policies(Arc::new(Dialled(true)));
        let send = |hub: &mut Hub<ReadsFail>, hook: &str| {
            let (status, body) = ask(hub, &bearer, "POST", "/hooks/claude-code", hook);
            assert_eq!((status, body.as_slice()), (200, &b""[..]), "{hook}");
            clock.advance(seconds(1));
        };
        send(&mut hub, &session_start("coordinator"));
        appends_fail.store(1, Ordering::SeqCst);
        assert!(pass(&mut hub));
        let first = said.taken();
        assert!(
            first.contains("the shadow decisions of a pass were not written"),
            "{first}"
        );
        assert_eq!(shadow_decisions(&mut hub, &bearer), Vec::<String>::new());
        send(
            &mut hub,
            r#"{"hook_event_name":"UserPromptSubmit","session_id":"coordinator","prompt":"x"}"#,
        );
        assert!(pass(&mut hub));
        assert_eq!(
            shadow_decisions(&mut hub, &bearer).len(),
            1,
            "the next pass decides what the one before gave back"
        );
    }

    /// The pass that a hook asks for decides in shadow mode the session and the worker that it
    /// starts, and a later pass decides nothing again (the module doc of `router.rs`). A session
    /// that the router refuses reads as refused, and once the policies change, the next pass
    /// decides it.
    #[test]
    fn the_pass_after_a_hook_decides_what_it_starts_in_shadow_mode_once() {
        let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
        let clock = Arc::new(SimulatedClock::new(start));
        let (mut hub, bearer) = hub(&clock);
        hub.define_policies(Arc::new(Dialled(true)));
        let send = |hub: &mut Hub<MemoryStore>, hook: &str| {
            let (status, body) = ask(hub, &bearer, "POST", "/hooks/claude-code", hook);
            assert_eq!((status, body.as_slice()), (200, &b""[..]), "{hook}");
            pass(hub);
            clock.advance(seconds(1));
        };
        send(
            &mut hub,
            r#"{"hook_event_name":"SessionStart","session_id":"coordinator","cwd":"/work/shop","source":"startup"}"#,
        );
        send(
            &mut hub,
            r#"{"hook_event_name":"SubagentStart","session_id":"coordinator","agent_id":"a1","agent_type":"Explore"}"#,
        );
        assert_eq!(router_kinds(&mut hub, &bearer), ["decided", "shadow"]);
        let decided = shadow_decisions(&mut hub, &bearer);
        assert_eq!(
            decided.len(),
            2,
            "one decision for the session and one for its worker"
        );
        send(
            &mut hub,
            r#"{"hook_event_name":"UserPromptSubmit","session_id":"coordinator","prompt":"x"}"#,
        );
        assert_eq!(
            shadow_decisions(&mut hub, &bearer),
            decided,
            "a later hook decides nothing again"
        );

        let (mut hub, bearer) = super::tests::hub(&clock);
        hub.define_policies(Arc::new(Dialled(false)));
        let send = |hub: &mut Hub<MemoryStore>, hook: &str| {
            let (status, body) = ask(hub, &bearer, "POST", "/hooks/claude-code", hook);
            assert_eq!((status, body.as_slice()), (200, &b""[..]), "{hook}");
            pass(hub);
            clock.advance(seconds(1));
        };
        send(
            &mut hub,
            r#"{"hook_event_name":"SessionStart","session_id":"other","cwd":"/work/shop","source":"startup"}"#,
        );
        assert_eq!(router_kinds(&mut hub, &bearer), ["refused"]);
        assert_eq!(shadow_decisions(&mut hub, &bearer), Vec::<String>::new());
        hub.define_policies(Arc::new(Dialled(true)));
        send(
            &mut hub,
            r#"{"hook_event_name":"UserPromptSubmit","session_id":"other","prompt":"x"}"#,
        );
        assert_eq!(
            router_kinds(&mut hub, &bearer),
            ["decided"],
            "new policies decide a session that the router refused"
        );
    }

    /// Where the ledger comes to hold a session decided twice in shadow, which no writer writes,
    /// the next job says how many sessions and workers are so, once, and a later job says nothing
    /// again while the count stays (the module doc of `router.rs`).
    #[test]
    fn a_session_decided_twice_in_shadow_is_said_once() {
        const TWICE: &str = "more than one shadow decision";
        let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
        let clock = Arc::new(SimulatedClock::new(start));
        let (mut hub, bearer) = hub(&clock);
        let said = hub.own_queue();
        hub.define_policies(Arc::new(Dialled(true)));
        let send = |hub: &mut Hub<MemoryStore>, hook: &str| {
            let (status, body) = ask(hub, &bearer, "POST", "/hooks/claude-code", hook);
            assert_eq!((status, body.as_slice()), (200, &b""[..]), "{hook}");
            pass(hub);
            clock.advance(seconds(1));
        };
        let prompt =
            r#"{"hook_event_name":"UserPromptSubmit","session_id":"coordinator","prompt":"x"}"#;
        send(
            &mut hub,
            r#"{"hook_event_name":"SessionStart","session_id":"coordinator","cwd":"/work/shop","source":"startup"}"#,
        );
        let page: Page<serde_json::Value> = get!(
            &mut hub,
            &bearer,
            "/v1/events?kind=placement.decided&limit=1000"
        );
        let mut again = page
            .items
            .first()
            .expect("the shadow decision of the session")["event"]
            .clone();
        let at: Timestamp = serde_json::from_value(again["at"].clone()).expect("a time");
        again["id"] = serde_json::Value::String(
            hive_core::event::EventId::new(at, [0x77; hive_core::id::RANDOM_BYTES]).to_string(),
        );
        hub.grow(vec![again.to_string()])
            .expect("the log takes a second decision of the session");
        let first = said.taken();
        assert!(!first.contains(TWICE), "no job ran since: {first}");
        send(&mut hub, prompt);
        let next = said.taken();
        assert_eq!(
            next.lines().filter(|line| line.contains(TWICE)).count(),
            1,
            "{next}"
        );
        assert!(
            next.contains("hive daemon: 1 sessions or workers hold more than one shadow decision"),
            "{next}"
        );
        send(&mut hub, prompt);
        let later = said.taken();
        assert!(!later.contains(TWICE), "the count stays: {later}");
    }

    /// The views are made from the projections that the hub follows: the state of each session from
    /// its activity, a node seen at its last report, and what an agent used from time, as the
    /// golden views of a log of the kit hold them once the log is in the store of the hub.
    #[test]
    fn the_views_are_made_from_the_projections_that_the_hub_follows() {
        let log = GoldenLog::read(&hive_testkit::golden::logs().join("permission"))
            .unwrap_or_else(|why| panic!("{why}"));
        let end = log.views.checkpoints.last().expect("a last checkpoint");
        let clock = Arc::new(SimulatedClock::new(end.at));
        let world = World {
            online_after: seconds(3600),
            ..World::default()
        };
        let (mut hub, bearer) = hub_in(&clock, 7, world);
        hub.grow(log.texts.clone())
            .unwrap_or_else(|_| panic!("the store of the hub takes the log"));
        let golden = &end.views;
        let sessions: Page<SessionView> = get!(&mut hub, &bearer, "/v1/sessions");
        let states = |views: &[SessionView]| -> Vec<_> {
            views
                .iter()
                .map(|view| (view.session.id, view.state, view.since, view.idle_for))
                .collect()
        };
        assert_eq!(
            states(&sessions.items),
            states(&golden.sessions),
            "the activity of the sessions"
        );
        let nodes: Page<NodeView> = get!(&mut hub, &bearer, "/v1/nodes");
        let seen = |views: &[NodeView], node| -> Vec<_> {
            views
                .iter()
                .filter(|view| view.node == node)
                .map(|view| (view.state, view.seen_at))
                .collect()
        };
        let node = log.views.installation.node;
        assert_eq!(
            seen(&nodes.items, node),
            seen(&golden.nodes, node),
            "the last report of the node of the log"
        );
        assert!(!golden.uses.is_empty(), "an agent of the log used a tool");
        for used in &golden.uses {
            let agent = used.agent;
            let uses: One<Uses> = get!(&mut hub, &bearer, format!("/v1/agents/{agent}/uses"));
            assert_eq!(uses.item, used.uses, "what the agent {agent} used");
        }
    }

    /// A hub over `store`, whose readers fail as [`ReadsFail`] says, with the bearer of the token
    /// of `api.json` and the lines that it says.
    fn failing_hub(
        clock: &Arc<SimulatedClock>,
        store: ReadsFail,
    ) -> (Hub<ReadsFail>, String, crate::daemon::diagnostics::Queue) {
        failing_hub_by(clock, store, Hub::with)
    }

    /// [`failing_hub`], made of its parts by `made_by`.
    fn failing_hub_by(
        clock: &Arc<SimulatedClock>,
        store: ReadsFail,
        made_by: impl FnOnce(Parts<ReadsFail>, super::Given) -> Hub<ReadsFail>,
    ) -> (Hub<ReadsFail>, String, crate::daemon::diagnostics::Queue) {
        let entropy = Arc::new(SeededEntropy::new(7));
        let made = || draw(clock.as_ref(), entropy.as_ref()).expect("seeded entropy draws");
        let (node, person, unfiled) = (
            made().id(NodeId::new),
            made().id(PersonId::new),
            made().id(ProjectId::new),
        );
        let token = Token::from_bytes([7; 32]);
        let bearer = format!("Bearer {}", token.as_str());
        let (diagnostics, said) = Diagnostics::new();
        let hub = made_by(
            Parts {
                store,
                ingest: Ingest::new(Home {
                    node,
                    person,
                    unfiled,
                }),
                adapters: vec![Arc::new(ClaudeCode::observing())],
                door: Door::new(PORT, token.clone(), Actor::Person { person }, Vec::new()),
                installation: InstallationFacts {
                    node,
                    person,
                    zone: "UTC".to_owned(),
                },
                clock: Arc::clone(clock) as _,
                entropy,
                diagnostics,
            },
            super::Given {
                token: Some(token),
                ..super::Given::default()
            },
        );
        (hub, bearer, said)
    }

    /// The golden log `permission` of the kit, the clock at its last checkpoint, and the ids of the
    /// runs of its golden views at that checkpoint.
    fn permission() -> (GoldenLog, Arc<SimulatedClock>, Vec<RunId>) {
        let log = GoldenLog::read(&hive_testkit::golden::logs().join("permission"))
            .unwrap_or_else(|why| panic!("{why}"));
        let end = log.views.checkpoints.last().expect("a last checkpoint");
        let clock = Arc::new(SimulatedClock::new(end.at));
        let runs = end.views.runs.iter().map(|view| view.run.id).collect();
        (log, clock, runs)
    }

    /// A store in memory that holds `texts`, whose readers fail the next `fails` reads of the log.
    fn failing(clock: &SimulatedClock, texts: Vec<String>, fails: usize) -> ReadsFail {
        use hive_store::contract::Writer as _;
        let id = draw(clock, &SeededEntropy::new(3)).expect("seeded entropy draws");
        let mut store = MemoryStore::new(StoreId::new(id));
        store
            .append(texts)
            .expect("the store in memory takes the texts");
        ReadsFail {
            store,
            fails: Arc::new(AtomicUsize::new(fails)),
            appends_fail: Arc::default(),
            rows: MemoryFolds::default(),
        }
    }

    /// The catch up after a kept job takes what was read ahead of the lock of the hub, and its own
    /// reader, which would wait for the disk under that lock, is not asked: each of its reads fails
    /// here, and the projections follow the log all the same (`ahead.rs`).
    #[test]
    fn a_catch_up_after_a_kept_job_reads_the_log_ahead_of_the_lock() {
        let (log, clock, _) = permission();
        let store = failing(&clock, Vec::new(), 0);
        let (fails, reader) = (Arc::clone(&store.fails), store.store.reader());
        let (mut hub, bearer, _) = failing_hub(&clock, store);
        let mut texts = log.texts;
        let rest = texts.split_off(1);
        hub.grow(texts)
            .unwrap_or_else(|_| panic!("the store takes the first event"));
        hub.read_ahead_on(Box::new(reader));
        let crate::daemon::hub::Writes::Own(store) = &mut hub.writes else {
            panic!("the hub of the test writes its store itself");
        };
        hive_store::contract::Writer::append(store, rest).expect("the store takes the texts");
        fails.store(usize::MAX, Ordering::SeqCst);
        let through = hub.ahead.read();
        assert!(through.is_some(), "the log is read ahead");
        hub.catch_up_through(through);
        assert!(hub.unfolded().is_none(), "the hub asked its own reader");
        assert_eq!(
            hub.reached(),
            through,
            "the projections reached the end of the log"
        );
        fails.store(0, Ordering::SeqCst);
        assert!(!runs_listed(&mut hub, &bearer).is_empty());
    }

    /// Every way in which the hub takes what became of a job follows the log by what was read ahead of
    /// its lock, in a hub that folds, as that of the daemon does, and in one that does not. The hub's
    /// own reader fails at each read here: one that asked it would leave the projections reset.
    #[test]
    fn each_taker_of_a_kept_job_follows_what_was_read_ahead_of_the_lock() {
        type Take = fn(&mut Hub<ReadsFail>, super::Kept);
        let takers = || -> [(&str, super::Took, Take); 8] {
            [
                ("answer_kept", super::Took::Written, |hub, kept| {
                    let _ = hub.answer_kept(kept);
                }),
                ("written", super::Took::Written, |hub, kept| {
                    hub.written(kept).expect("the job is kept");
                }),
                ("shadow_decided", super::Took::Shadow, Hub::shadow_decided),
                ("closed", super::Took::Closed, Hub::closed),
                ("lost", super::Took::Lost, Hub::lost),
                ("lost_quiet", super::Took::Lost, Hub::lost_quiet),
                (
                    "fell_due",
                    super::Took::Fell(Vec::new(), Vec::new()),
                    Hub::fell_due,
                ),
                (
                    "timers_written",
                    super::Took::Timers(Vec::new()),
                    Hub::timers_written,
                ),
            ]
        };
        let each = [false, true]
            .into_iter()
            .flat_map(|folds| takers().map(|of| (folds, of)));
        for (folds, (taker, took, take)) in each {
            let taker = format!("{taker}, in a hub that folds: {folds},");
            let (log, clock, _) = permission();
            let store = failing(&clock, Vec::new(), 0);
            let (fails, reader) = (Arc::clone(&store.fails), store.store.reader());
            let (mut hub, ..) = failing_hub_by(&clock, store, |parts, given| match folds {
                true => {
                    let read = Box::new(MemoryFolds::default());
                    Hub::folding_by(parts, given, folded_of, read)
                }
                false => Hub::with(parts, given),
            });
            let mut texts = log.texts;
            let rest = texts.split_off(1);
            hub.grow(texts)
                .unwrap_or_else(|_| panic!("the store takes the first event"));
            hub.read_ahead_on(Box::new(reader));
            let Writes::Own(store) = &mut hub.writes else {
                panic!("the hub of the test writes its store itself");
            };
            hive_store::contract::Writer::append(store, rest).expect("the store takes the texts");
            fails.store(usize::MAX, Ordering::SeqCst);
            // The job is kept, and whoever waits for it reads the log before the hub takes it.
            let (answers, answered) = tokio::sync::oneshot::channel();
            assert!(answers.send(Ok(took)).is_ok(), "the job is waited for");
            let kept = super::Waiting {
                answered,
                by_key: None,
                turns_off: false,
                soon: None,
                ahead: Some(Arc::clone(&hub.ahead)),
            }
            .kept_now();
            take(&mut hub, kept);
            assert!(
                hub.unfolded().is_none(),
                "{taker} has the hub read the store under its lock"
            );
            assert_eq!(
                hub.reached(),
                hub.ahead.read(),
                "{taker} brings the projections to the end of the log"
            );
        }
    }

    /// The wait for a job reads the log ahead on a thread that may block, and not on the runtime of
    /// the socket: with one thread of the runtime, a task beside the wait runs while the read of
    /// the log waits for it.
    #[test]
    fn the_wait_for_a_job_reads_the_log_off_the_runtime() {
        let (log, clock, _) = permission();
        let store = failing(&clock, Vec::new(), 0);
        let reader = store.store.reader();
        let (mut hub, ..) = failing_hub(&clock, store);
        hub.grow(log.texts)
            .unwrap_or_else(|_| panic!("the store takes the events"));
        let (go, going) = std::sync::mpsc::channel();
        hub.read_ahead_on(Box::new(Gated {
            reader,
            going: Mutex::new(going),
        }));
        let (answers, answered) = tokio::sync::oneshot::channel();
        assert!(answers.send(Ok(super::Took::Written)).is_ok());
        let waiting = super::Waiting {
            answered,
            by_key: None,
            turns_off: false,
            soon: None,
            ahead: Some(Arc::clone(&hub.ahead)),
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("a runtime of the test");
        let kept = runtime.block_on(async {
            let (kept, ()) = tokio::join!(waiting.kept(), async {
                let _ = go.send(());
            });
            kept
        });
        let through = kept.1.and_then(|along| along.through);
        assert_eq!(
            through,
            hub.reached(),
            "the log was read once it was let go"
        );
    }

    /// A reader of a test whose reads of the log wait until the test lets each go, for 30 s at the
    /// most, and fail then.
    struct Gated<R> {
        reader: R,
        going: Mutex<std::sync::mpsc::Receiver<()>>,
    }

    impl<R: Reader> Reader for Gated<R> {
        fn store(&self) -> StoreId {
            self.reader.store()
        }

        fn read(
            &self,
            scope: &Scope,
            after: Option<&Position>,
            limit: NonZeroUsize,
        ) -> Result<hive_store::contract::Page, hive_store::contract::ReadError> {
            let going = self.going.lock().unwrap_or_else(PoisonError::into_inner);
            going
                .recv_timeout(core::time::Duration::from_secs(30))
                .map_err(|_| {
                    hive_store::contract::ReadError::Store(StoreError::new("nobody lets it go"))
                })?;
            self.reader.read(scope, after, limit)
        }

        fn get(&self, id: uuid::Uuid) -> Result<Option<hive_store::contract::Stored>, StoreError> {
            self.reader.get(id)
        }

        fn counts(&self) -> Result<hive_store::contract::Counts, StoreError> {
            self.reader.counts()
        }

        fn difference(
            &self,
            id: uuid::Uuid,
        ) -> Result<Option<hive_store::contract::Difference>, StoreError> {
            self.reader.difference(id)
        }

        fn run_named(
            &self,
            project: ProjectId,
            name: &hive_core::name::RunName,
        ) -> Result<Option<RunId>, StoreError> {
            self.reader.run_named(project, name)
        }
    }

    /// The ids of the runs that `GET /v1/runs` lists.
    fn runs_listed<S: Store>(hub: &mut Hub<S>, bearer: &str) -> Vec<RunId>
    where
        S::Reader: Reader + Send + Sync,
    {
        let runs: Page<RunView> = get!(hub, bearer, "/v1/runs");
        runs.items.iter().map(|view| view.run.id).collect()
    }

    /// A fold of the log that fails at the making of the hub, as where the first read of its store
    /// fails, leaves the projections reset, which list no run of a log that holds runs. The hub
    /// keeps the error and says it once (the review of B15, D41), and the rebuild apart that the
    /// tick of the ends asks for where the last fold failed ([`Hub::refold`]) follows the log
    /// again, and says so: the runs of the golden views are listed. Where the projections follow
    /// the log, no rebuild is asked for.
    #[test]
    fn a_fold_that_fails_is_said_and_the_refold_of_the_tick_follows_the_log_again() {
        let (log, clock, golden) = permission();
        let (mut hub, bearer, said) = failing_hub(&clock, failing(&clock, log.texts, 1));
        assert!(!golden.is_empty(), "the log holds runs");
        let failed = hub.unfolded().map(ToString::to_string);
        let empty = runs_listed(&mut hub, &bearer);
        let rebuild = hub.refold().expect("a rebuild where the last fold failed");
        hub.rebuilt(rebuild.run());
        let listed = runs_listed(&mut hub, &bearer);
        assert_eq!(
            failed.as_deref(),
            Some("the store failed: the test fails the read"),
            "the hub keeps the error of the fold"
        );
        assert!(empty.is_empty(), "the projections stand reset: {empty:?}");
        assert_eq!(listed, golden, "the refold follows the log again");
        assert!(hub.unfolded().is_none(), "the last fold passed");
        assert!(
            hub.refold().is_none(),
            "no rebuild is asked for where the projections follow the log"
        );
        assert_eq!(
            said.taken().lines().collect::<Vec<_>>(),
            [
                format!("{UNFOLDED}: the store failed: the test fails the read"),
                FOLLOWS_AGAIN.to_owned()
            ],
            "the failure is said, and the fold that passed after it"
        );
    }

    /// The catch up after a kept job whose read fails leaves the projections reset and is said, a
    /// fold that fails after it is not said again, and the next that passes rebuilds them under the
    /// lock and says so. A rebuild for a new price table that fails leaves the projections that
    /// stand, which follow the log, and is said in a line of its own, and the refold of the tick
    /// prices by the new table (the review of #420, F2).
    #[test]
    fn a_catch_up_or_a_rebuild_that_fails_is_said_and_folded_again() {
        let (mut log, clock, golden) = permission();
        let rest = log.texts.split_off(log.texts.len() / 2);
        let store = failing(&clock, log.texts, 0);
        let fails = Arc::clone(&store.fails);
        let (mut hub, bearer, said) = failing_hub(&clock, store);
        let before = runs_listed(&mut hub, &bearer);
        // The catch up after the next kept job fails, and so does the fold after it.
        fails.store(2, Ordering::SeqCst);
        hub.grow(rest)
            .unwrap_or_else(|_| panic!("the store of the hub takes the rest"));
        let reset = runs_listed(&mut hub, &bearer);
        hub.fold();
        let kept = hub.unfolded().is_some();
        hub.fold();
        let listed = runs_listed(&mut hub, &bearer);
        assert!(!before.is_empty(), "the first half of the log holds a run");
        assert!(
            reset.is_empty(),
            "the catch up that failed left the projections reset"
        );
        assert!(kept, "a fold that fails after a failure is kept");
        assert!(hub.unfolded().is_none(), "the third fold passed");
        assert_eq!(listed, golden, "the fold that passed follows the whole log");
        // A rebuild for a new price table whose read fails, and the refold of the tick after it.
        let prices = hive_testkit::runner::bench::prices(Timestamp::MIN);
        let rebuild = hub
            .defined(World::default(), Some(prices.clone()))
            .expect("a rebuild for a new price table");
        fails.store(1, Ordering::SeqCst);
        hub.rebuilt(rebuild.run());
        let stayed = runs_listed(&mut hub, &bearer);
        let followed = hub.unfolded().is_none();
        let refold = hub.refold().expect(
            "a rebuild where the projections price by another table than the registry gave",
        );
        hub.rebuilt(refold.run());
        let priced = priced_by(&hub);
        assert_eq!(stayed, golden, "the runs stay listed");
        assert!(followed, "the projections that stand follow the log");
        assert_eq!(priced, Some(prices), "the refold prices by the new table");
        assert_eq!(
            runs_listed(&mut hub, &bearer),
            golden,
            "the refold follows the log again"
        );
        assert!(
            hub.refold().is_none(),
            "no rebuild is asked for where the projections follow the log by the table of the registry"
        );
        let line = format!("{UNFOLDED}: the store failed: the test fails the read");
        let unrebuilt = format!("{UNREBUILT}: the store failed: the test fails the read");
        assert_eq!(
            said.taken().lines().collect::<Vec<_>>(),
            [line.as_str(), FOLLOWS_AGAIN, unrebuilt.as_str()],
            "the failure of the catch up is said once, the fold that passed after it, and the rebuild that failed in a line of its own"
        );
    }

    /// The price table by which the projections of `hub` price.
    fn priced_by<S: Store>(hub: &Hub<S>) -> Option<hive_core::cost::PriceTable>
    where
        S::Reader: Reader + Send + Sync,
    {
        hub.projections()
            .get::<super::Cost>()
            .map(|cost| cost.prices().clone())
    }

    /// A refold that comes late loses nothing (the review of #420, F2). One by the table before,
    /// made where the fold at the making of the hub failed and handed in after the rebuild by a new
    /// table, leaves the projections priced by the table before, and the next refold rebuilds them
    /// by the new one, which the hub keeps. A refold that a catch up which passed overtook, and
    /// whose read fails, leaves the projections that follow the log, and says a line of its own and
    /// not that they stand empty.
    #[test]
    fn a_refold_that_comes_late_keeps_the_new_table_and_the_projections_that_follow() {
        let (log, clock, golden) = permission();
        let store = failing(&clock, log.texts, 1);
        let fails = Arc::clone(&store.fails);
        let (mut hub, bearer, said) = failing_hub(&clock, store);
        let late = hub.refold().expect("a rebuild where the last fold failed");
        let prices = hive_testkit::runner::bench::prices(Timestamp::MIN);
        let rebuild = hub
            .defined(World::default(), Some(prices.clone()))
            .expect("a rebuild for a new price table");
        hub.rebuilt(rebuild.run());
        hub.rebuilt(late.run());
        let stale = priced_by(&hub);
        let again = hub
            .refold()
            .expect("a rebuild where the projections price by the table before");
        hub.rebuilt(again.run());
        let priced = priced_by(&hub);
        // A catch up that fails, a refold made then, and a catch up that passes before it.
        fails.store(1, Ordering::SeqCst);
        hub.fold();
        let overtaken = hub.refold().expect("a rebuild where the last fold failed");
        hub.fold();
        fails.store(1, Ordering::SeqCst);
        hub.rebuilt(overtaken.run());
        let listed = runs_listed(&mut hub, &bearer);
        assert_eq!(
            stale,
            Some(super::no_prices()),
            "the late refold prices by the table before"
        );
        assert_eq!(
            priced,
            Some(prices),
            "the next refold prices by the new table"
        );
        assert_eq!(listed, golden, "the runs stay listed");
        assert!(hub.unfolded().is_none(), "the projections follow the log");
        assert!(
            hub.refold().is_none(),
            "no rebuild is asked for where the projections follow the log by the table of the registry"
        );
        let line = format!("{UNFOLDED}: the store failed: the test fails the read");
        let unrebuilt = format!("{UNREBUILT}: the store failed: the test fails the read");
        assert_eq!(
            said.taken().lines().collect::<Vec<_>>(),
            [
                line.as_str(),
                FOLLOWS_AGAIN,
                line.as_str(),
                FOLLOWS_AGAIN,
                unrebuilt.as_str()
            ],
            "the folds that failed and passed are said, and the refold that failed in a line of its own"
        );
    }

    /// The price table and the context windows that the registry gives price the views: before
    /// them, every request of a log is unpriced and no context has a window; once the hub takes
    /// them ([`Hub::define`]), the cost and the context of each session are those of the golden
    /// views of the log, whose world prices by the same table and windows.
    #[test]
    fn the_prices_and_the_windows_of_the_registry_price_the_views() {
        let log = GoldenLog::read(&hive_testkit::golden::logs().join("cache"))
            .unwrap_or_else(|why| panic!("{why}"));
        let end = log.views.checkpoints.last().expect("a last checkpoint");
        let clock = Arc::new(SimulatedClock::new(end.at));
        let (mut hub, bearer) = hub_in(&clock, 7, super::first_world());
        hub.grow(log.texts.clone())
            .unwrap_or_else(|_| panic!("the store of the hub takes the log"));
        let priced = |views: &[SessionView]| -> Vec<_> {
            views
                .iter()
                .map(|view| (view.session.id, view.cost, view.context.clone()))
                .collect()
        };
        let before: Page<SessionView> = get!(&mut hub, &bearer, "/v1/sessions");
        assert!(
            !before.items.is_empty()
                && before.items.iter().all(|view| view.cost.money.micros() == 0
                    && view.cost.unpriced.get() > 0
                    && view
                        .context
                        .as_ref()
                        .is_none_or(|context| context.window.is_none())),
            "no request priced and no window before the registry: {:?}",
            priced(&before.items)
        );
        let windows = hive_testkit::runner::bench::MODELS
            .iter()
            .map(|model| {
                (
                    hive_core::placement::DialSetting::from_reported(model.name)
                        .expect("a model of the bench"),
                    hive_core::cost::Count::new(model.window).expect("a window is a count"),
                )
            })
            .collect();
        hub.define(
            World {
                windows,
                ..super::first_world()
            },
            Some(hive_testkit::runner::bench::prices(Timestamp::MIN)),
        );
        let after: Page<SessionView> = get!(&mut hub, &bearer, "/v1/sessions");
        assert_eq!(
            priced(&after.items),
            priced(&end.views.sessions),
            "the cost and the context of each session, priced"
        );
        let nodes: Page<NodeView> = get!(&mut hub, &bearer, "/v1/nodes");
        assert!(
            nodes.items.iter().any(|view| view.home),
            "the world of the registry, which names no node, keeps the node of the home"
        );
    }

    /// The text of a reading of the status of a session that hooks alone report, from its status
    /// line, that names the profile `profile` and reads the five-hour window at `used` parts per
    /// million, at `at`, with invented ids.
    fn status_of_a_profile(
        at: Timestamp,
        node: NodeId,
        profile: hive_core::id::ProfileKey,
        used: u32,
    ) -> String {
        use hive_core::account::{LimitReading, LimitWindow, Share};
        use hive_core::event::{Data, Event, EventFields, EventId, Source};
        let made = |of: u8| {
            let mut random = [0; hive_core::id::RANDOM_BYTES];
            random[0] = of;
            random
        };
        let resets = at
            .checked_add(hive_core::time::Duration::from_millis(3_600_000).expect("an hour"))
            .expect("a time");
        let read = hive_core::event::session::StatusRead {
            harness_version: None,
            model: None,
            effort: None,
            harness_cost: None,
            context: None,
            context_window: None,
            limits: vec![LimitReading {
                window: LimitWindow::FiveHour {},
                used: Share::per_million(used).expect("a share"),
                resets_at: Some(resets),
            }],
            cache: None,
            profile: Some(profile),
        };
        let event = Event::new(EventFields {
            id: EventId::new(at, made(0x71)),
            at,
            node,
            source: Source::StatusLine,
            run: Some(RunId::new(at, made(0x72))),
            agent: Some(hive_core::id::AgentId::new(at, made(0x73))),
            session: Some(hive_core::id::SessionId::new(at, made(0x74))),
            turn: None,
            actor: None,
            data: Data::SessionStatusRead(read),
        })
        .expect("the reading keeps the rules of its kind");
        serde_json::to_string(&event).expect("an event is written as JSON")
    }

    /// The accounts file of a home of the tests: the account `id`, named `name`, holds the profile
    /// in `folder`.
    fn accounts_file(id: &str, name: &str, folder: &std::path::Path) -> String {
        format!(
            "[[account]]\nid = \"{id}\"\nname = \"{name}\"\nprovider = \"anthropic\"\nkind = \"subscription\"\n\n  [[account.profile]]\n  harness = \"claude-code\"\n  config_dir = '{}'\n",
            folder.display()
        )
    }

    /// The windows that the account view of each listed account shows, by the id of the account:
    /// the share used of each.
    fn windows_of_accounts(hub: &mut Hub<MemoryStore>, bearer: &str) -> Vec<(String, Vec<u32>)> {
        let accounts: Page<AccountView> = get!(hub, bearer, "/v1/accounts");
        accounts
            .items
            .iter()
            .filter_map(|view| {
                let account = view.account.as_ref()?;
                Some((
                    account.id.to_string(),
                    view.limits
                        .iter()
                        .map(|limit| u32::from(limit.used_now))
                        .collect(),
                ))
            })
            .collect()
    }

    /// A reading of the status line of a session that hooks alone report names its profile by
    /// its key, and no report names its account. Taken before the accounts file names the
    /// profile, it shows on no account; once the registry of the daemon reads the file, the world
    /// of the views maps the key to its account, and the account view shows the window; when the
    /// file gives the profile to another account, the scan moves the window there (blocks B11, B10
    /// and B14). The key of the reading is the one that setup writes for the folder, and the
    /// daemon derives its own from the file through the resolver of the node: on Windows and macOS
    /// the file spells the folder in another case, which the resolver reads as the same folder.
    /// A second profile, of a second account, is written below the person's folder by `~`, which
    /// the daemon reads below the folder that it is given as the person's.
    #[test]
    fn a_reading_of_a_profile_reaches_the_account_that_the_accounts_file_gives_it() {
        use crate::daemon::defined::Watching;
        let made = hive_testkit::runner::home::Home::new("hub-accounts")
            .unwrap_or_else(|error| panic!("{error}"));
        let hive_home = made.folder().join("hive home");
        let profile = made.folder().join("claude profile");
        let below_person = made.folder().join("tilde profile");
        for folder in [&hive_home, &profile, &below_person] {
            std::fs::create_dir_all(folder).unwrap_or_else(|error| panic!("{error}"));
        }
        let written = if cfg!(any(windows, target_os = "macos")) {
            made.folder().join("CLAUDE PROFILE")
        } else {
            profile.clone()
        };
        let start = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        let clock = Arc::new(SimulatedClock::new(start));
        let (mut hub, bearer) = hub_in(&clock, 7, super::first_world());
        let node = hub.installation.node;
        let key = crate::setup::claude::profile_key(&crate::setup::claude::OsFiles, node, &profile)
            .expect("setup derives the key of the folder");
        let tilde_key =
            crate::setup::claude::profile_key(&crate::setup::claude::OsFiles, node, &below_person)
                .expect("setup derives the key of the folder below the person's");
        hub.grow(vec![status_of_a_profile(start, node, key, 250_000)])
            .unwrap_or_else(|_| panic!("the store of the hub takes the reading"));
        let second = hive_core::time::Duration::from_millis(1_000).expect("a second");
        clock.advance(second);
        let later = start.checked_add(second).expect("a time");
        hub.grow(vec![status_of_a_profile(later, node, tilde_key, 400_000)])
            .unwrap_or_else(|_| panic!("the store of the hub takes the second reading"));
        let accounts: Page<AccountView> = get!(&mut hub, &bearer, "/v1/accounts");
        assert!(
            accounts.items.iter().all(|view| view.limits.is_empty()),
            "before the file, the reading shows on no account"
        );

        let (one, other) = (
            "019af463-8f9b-7001-8203-040506070809",
            "019af463-8f9b-7002-8203-040506070809",
        );
        let file = hive_home.join("accounts.toml");
        let first = format!(
            "{}\n[[account]]\nid = \"{other}\"\nname = \"second-max\"\nprovider = \"anthropic\"\nkind = \"subscription\"\n\n  [[account.profile]]\n  harness = \"claude-code\"\n  config_dir = '~/tilde profile'\n",
            accounts_file(one, "personal-max", &written)
        );
        std::fs::write(&file, first).unwrap_or_else(|error| panic!("{error}"));
        let ids = Home {
            node,
            person: hub.installation.person,
            unfiled: ProjectId::new(start, [0x75; hive_core::id::RANDOM_BYTES]),
        };
        let mut watching = Watching::load(
            &hive_home,
            ids,
            Arc::clone(&clock) as _,
            Arc::new(hive_registry::file::Disk),
            Arc::new(hive_store::ingest::places::Disk),
            Some(made.folder().to_path_buf()),
        );
        let defined = watching.defined();
        assert_eq!(defined.world.profiles.len(), 2, "each profile has its key");
        hub.define(defined.world, defined.prices);
        assert_eq!(
            windows_of_accounts(&mut hub, &bearer),
            [
                (one.to_owned(), vec![250_000]),
                (other.to_owned(), vec![400_000])
            ],
            "the account of each profile shows the window of its reading"
        );

        let both = format!(
            "{}\n[[account]]\nid = \"{one}\"\nname = \"personal-max\"\nprovider = \"anthropic\"\nkind = \"subscription\"\n",
            accounts_file(other, "second-max", &written)
        );
        std::fs::write(&file, both).unwrap_or_else(|error| panic!("{error}"));
        clock.advance(
            hive_core::time::Duration::from_millis(hive_registry::version::SCAN_EVERY_MS)
                .expect("an interval"),
        );
        // A file written within the same tick of the file system is found by the full reading of
        // every VERIFY_EVERYth scan at the latest.
        let mut scanned = None;
        for _ in 0..hive_registry::version::VERIFY_EVERY {
            if let Some((defined, _)) = watching.scan() {
                scanned = Some(defined);
                break;
            }
        }
        let defined = scanned.expect("the scan finds the changed file");
        hub.define(defined.world, defined.prices);
        assert_eq!(
            windows_of_accounts(&mut hub, &bearer),
            [(other.to_owned(), vec![250_000]), (one.to_owned(), vec![])],
            "the window moves to the account that holds the profile now, in the person's order, and a profile that the file no longer names reaches no account"
        );
    }

    /// The list of the accounts says how the order uses each of them, by the rules of the accounts file, by
    /// the limits as they were read and by the person's skips, and follows each of the three (block B31).
    #[test]
    fn the_list_of_the_accounts_says_how_the_order_uses_each() {
        use hive_api::contract::views::AccountState;
        use hive_core::event::{Data, Event, EventFields, EventId, Source};
        use hive_core::id::{AccountId, ProfileKey};
        use hive_core::placement::AccountRef;
        use hive_registry::kinds::accounts::{BetweenSubscriptions, Using};
        let ids = [
            "019af463-8f9b-7001-8203-040506070809",
            "019af463-8f9b-7002-8203-040506070809",
        ]
        .map(|id| id.parse::<AccountId>().expect("an account"));
        let start = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        let clock = Arc::new(SimulatedClock::new(start));
        let key = ProfileKey::try_from("3f9a0c12b7e4d561".to_owned()).expect("a key");
        let listed = |id, name: &str| {
            hive_core::account::Account::new(hive_core::account::AccountFields {
                id,
                name: name.parse().expect("a name"),
                provider: "provider-a".parse().expect("a name"),
                kind: hive_core::account::AccountKind::Subscription,
                fingerprint: None,
                tags: Vec::new(),
            })
            .expect("an account")
        };
        let world = World {
            accounts: vec![listed(ids[0], "first"), listed(ids[1], "second")],
            profiles: vec![(key.clone(), AccountRef::Listed { account: ids[0] })],
            ..super::first_world()
        };
        let (mut hub, bearer) = hub_in(&clock, 7, world);
        let (node, person) = (hub.installation.node, hub.installation.person);
        let states = |hub: &mut Hub<MemoryStore>| -> Vec<Option<AccountState>> {
            let accounts: Page<AccountView> = get!(hub, &bearer, "/v1/accounts");
            accounts.items.into_iter().map(|view| view.state).collect()
        };
        let (takes, behind) = (AccountState::InUse {}, AccountState::Fallback {});
        assert_eq!(
            states(&mut hub),
            [Some(takes.clone()), Some(behind.clone())]
        );

        // Half of the window is used, which the rules of the file count as used up from then on.
        hub.grow(vec![status_of_a_profile(start, node, key, 500_000)])
            .unwrap_or_else(|_| panic!("the store of the hub takes the reading"));
        assert_eq!(
            states(&mut hub),
            [Some(takes.clone()), Some(behind.clone())]
        );
        hub.define_using(Using {
            new_sessions_until: hive_core::account::Share::at_most_whole(400_000),
            between: BetweenSubscriptions::Auto,
            ..Using::default()
        });
        let said = states(&mut hub);
        assert!(
            matches!(said[0], Some(AccountState::UsedUp { .. })),
            "{said:?}"
        );
        assert_eq!(said[1], Some(takes.clone()));

        hub.define_using(Using::default());
        let skip = Event::new(EventFields {
            id: EventId::new(start, [9; hive_core::id::RANDOM_BYTES]),
            at: start,
            node,
            source: Source::Hive,
            run: None,
            agent: None,
            session: None,
            turn: None,
            actor: Some(Actor::Person { person }),
            data: Data::AccountSkipSet(hive_core::event::account::SkipSet {
                account: ids[0],
                skipped: true,
                until: None,
            }),
        })
        .expect("an event");
        hub.grow(vec![serde_json::to_string(&skip).expect("its text")])
            .unwrap_or_else(|_| panic!("the store of the hub takes the skip"));
        assert_eq!(
            states(&mut hub),
            [Some(AccountState::Skipped { until: None }), Some(takes)]
        );
    }

    /// The world of a daemon before the registry (`first_world`) counts a node online for an hour
    /// after its last report: online within the hour, offline after it.
    #[test]
    fn a_node_of_the_first_world_is_online_for_an_hour_after_its_last_report() {
        let log = GoldenLog::read(&hive_testkit::golden::logs().join("permission"))
            .unwrap_or_else(|why| panic!("{why}"));
        let end = log.views.checkpoints.last().expect("a last checkpoint");
        let clock = Arc::new(SimulatedClock::new(end.at));
        let (mut hub, bearer) = hub_in(&clock, 7, super::first_world());
        hub.grow(log.texts.clone())
            .unwrap_or_else(|_| panic!("the store of the hub takes the log"));
        let node = log.views.installation.node;
        let state = |hub: &mut Hub<MemoryStore>| -> Vec<(NodeState, Option<Timestamp>)> {
            let nodes: Page<NodeView> = get!(hub, &bearer, "/v1/nodes");
            nodes
                .items
                .iter()
                .filter(|view| view.node == node)
                .map(|view| (view.state, view.seen_at))
                .collect()
        };
        let seen = match state(&mut hub).as_slice() {
            [(_, Some(seen))] => *seen,
            other => panic!("the node of the log reported once at least: {other:?}"),
        };
        let at = |millis: u64| {
            seen.checked_add(hive_core::time::Duration::from_millis(millis).expect("a duration"))
                .expect("a time")
        };
        clock.set(at(super::ONLINE_AFTER_REPORT_MS - 60_000));
        assert_eq!(
            state(&mut hub),
            [(NodeState::Online, Some(seen))],
            "a minute before the hour"
        );
        clock.set(at(super::ONLINE_AFTER_REPORT_MS + 60_000));
        assert_eq!(
            state(&mut hub),
            [(NodeState::Offline, Some(seen))],
            "a minute after the hour"
        );
    }

    /// A session that the person started is in the tree, and still no session that Hive launched:
    /// the daemon answers `None` for it, as the contract of an adapter asks, and the adapter
    /// derives its tree by hand, so a later hook of it lands in the run that its start opened.
    #[test]
    fn a_session_started_by_hand_is_no_session_that_hive_launched() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        post(
            &mut hub,
            &bearer,
            &clock,
            &[
                session_start("coordinator"),
                worker("SubagentStart", "coordinator", "a1", "Explore"),
            ],
        );
        let id = ExternalId::from_reported("coordinator").expect("an external id");
        let (run, _, session) = hub
            .tree()
            .session_of(&harness(), &id)
            .expect("the tree holds the session that the person started");
        let (tree, harness) = (hub.tree(), harness());
        let open = super::Outstanding::default();
        let known = KnownSessions {
            tree: &tree,
            open: &open,
            at: start(),
            hiding: None,
            beside: None,
            launched: Some(super::LaunchedOf::new(&harness, None)),
        };
        assert_eq!(known.session(&id), None, "no session that Hive launched");
        assert_eq!(known.ended(session), None, "no session that Hive ended");
        assert!(
            known.started(session),
            "a session whose start the log holds"
        );
        drop(tree);
        let tree = newest_tree(&mut hub, &bearer);
        assert_eq!(tree.run.run.id, run);
        assert_eq!(tree.agents.len(), 2, "the coordinator and its worker");
    }

    /// The daemon tells an adapter when a session ended from the end that stands: nothing before an end,
    /// its time after it, and nothing once a harness took the session up again, by a resume or by a start
    /// anew under its id. It is told of no session that it does not hold.
    #[test]
    fn the_end_of_a_session_is_told_until_the_session_goes_on() {
        use hive_core::clock::Clock as _;
        use hive_core::id::SessionId;

        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        post(&mut hub, &bearer, &clock, &[session_start("coordinator")]);
        let id = ExternalId::from_reported("coordinator").expect("an external id");
        let (_, _, session) = hub
            .tree()
            .session_of(&harness(), &id)
            .expect("the tree holds the session that the person started");
        let ended_at = |hub: &Hub<MemoryStore>, session| {
            let tree = hub.tree();
            let open = super::Outstanding::default();
            let known = KnownSessions {
                tree: &tree,
                open: &open,
                at: start(),
                hiding: None,
                beside: None,
                launched: None,
            };
            known.ended_at(session)
        };
        assert_eq!(ended_at(&hub, session), None, "it runs");
        let end = r#"{"hook_event_name":"SessionEnd","session_id":"coordinator","cwd":"/work/shop","reason":"other"}"#;
        for source in ["startup", "resume"] {
            let at = clock.now();
            post(&mut hub, &bearer, &clock, &[end.to_owned()]);
            assert_eq!(ended_at(&hub, session), Some(at), "before the {source}");
            let another = SessionId::new(at, [9; 10]);
            assert_eq!(ended_at(&hub, another), None, "a session of no log");
            let again = session_start("coordinator").replace("startup", source);
            post(&mut hub, &bearer, &clock, &[again]);
            assert_eq!(ended_at(&hub, session), None, "after the {source}");
        }
    }

    /// A session starts once. Claude Code reports the start of a session again when it compacts
    /// it, with the folder that the session moved to by a `cd`: the session keeps the folder of
    /// its first start, the log holds no second start, and the store counts no difference. An
    /// adapter that names the folder in which it saw the session, as that of block B12 does, has
    /// the ingest record the new folder as a place, which is no start: the test counts the starts,
    /// and not every event.
    #[test]
    fn a_compact_start_after_a_cd_keeps_the_folder_of_the_first_start() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        post(&mut hub, &bearer, &clock, &[session_start("coordinator")]);
        let id = ExternalId::from_reported("coordinator").expect("an external id");
        let (_, agent, _) = hub
            .tree()
            .session_of(&harness(), &id)
            .expect("the tree holds the session that the person started");
        let folder = |hub: &Hub<MemoryStore>| {
            let tree = hub.tree();
            let sessions = tree.sessions(agent);
            assert_eq!(sessions.len(), 1, "one session of the coordinator");
            sessions[0].placement.workspace()
        };
        let starts = |hub: &Hub<MemoryStore>| {
            let read = hub
                .reader
                .read(
                    &Scope::All,
                    None,
                    std::num::NonZeroUsize::new(4096).expect("a page"),
                )
                .expect("the store reads");
            read.entries
                .iter()
                .filter_map(|entry| match entry {
                    Entry::Event(stored) => stored.stated.kind.clone(),
                    Entry::Left { .. } => None,
                })
                .filter(|kind| kind.as_str() == "session.started")
                .count()
        };
        let first = (folder(&hub), starts(&hub));
        assert_eq!(first.1, 1, "one start");
        let compacted = r#"{"hook_event_name":"SessionStart","session_id":"coordinator","cwd":"/work/shop/app","source":"compact"}"#;
        post(&mut hub, &bearer, &clock, &[compacted.to_owned()]);
        let counts = hub.reader.counts().expect("the store counts");
        assert_eq!(
            counts.differing, 0,
            "a compaction of a session that started is no second start of it"
        );
        assert_eq!((folder(&hub), starts(&hub)), first);
    }

    /// A deep folder of Cyrillic names, 65 characters and 312 once percent-encoded, which no
    /// external id holds. Its session opens its run, and nothing of its hooks is skipped.
    #[test]
    fn a_session_in_a_deep_folder_of_any_script_opens_its_run() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        let said = hub.own_queue();
        let folder = "/home/user/Документи/Проекти/Клиентски портал/фронтенд/компоненти";
        let started = format!(
            r#"{{"hook_event_name":"SessionStart","session_id":"coordinator","cwd":"{folder}","source":"startup"}}"#
        );
        post(
            &mut hub,
            &bearer,
            &clock,
            &[
                started,
                worker("SubagentStart", "coordinator", "a1", "Explore"),
            ],
        );
        let tree = newest_tree(&mut hub, &bearer);
        assert_eq!(tree.agents.len(), 2, "the coordinator and its worker");
        assert_eq!(said.taken(), "", "nothing of the two hooks was skipped");
    }

    /// Each reading that an adapter skips is said with why, one line each: here a point that the
    /// adapter does not read yet, and a start that names no folder.
    #[test]
    fn each_reading_that_an_adapter_skips_is_said_with_why() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        let said = hub.own_queue();
        post(
            &mut hub,
            &bearer,
            &clock,
            &[
                r#"{"hook_event_name":"PostToolBatch","session_id":"coordinator"}"#.to_owned(),
                no_folder("coordinator"),
            ],
        );
        let text = said.taken();
        assert_eq!(
            text.lines().collect::<Vec<_>>(),
            [
                "hive daemon: a hook of claude-code was skipped: the adapter does not read the point PostToolBatch, and later hooks at it are skipped without a word",
                NO_FOLDER_LINE,
            ]
        );
        assert!(text.ends_with('\n'), "each line ends: {text:?}");
    }

    /// What the hub says of a start that names no folder.
    const NO_FOLDER_LINE: &str = "hive daemon: a hook of claude-code was skipped in part: a start of a session that names no folder is not read";

    /// A word that the harness is not known to have is repeated by no line: the hub says once that
    /// such a point came, whatever the words, and a value that stands in its place is in no line.
    #[test]
    fn a_point_that_is_not_known_is_said_once_and_never_named() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        let said = hub.own_queue();
        let canary = Canary::new(14, 2);
        let hooks: Vec<String> = canary
            .values()
            .iter()
            .map(|value| {
                let point = String::from_utf8(value.clone()).expect("a canary value is text");
                format!(r#"{{"hook_event_name":"{point}","session_id":"coordinator"}}"#)
            })
            .collect();
        post(&mut hub, &bearer, &clock, &hooks);
        let said = said.taken();
        assert_eq!(
            said.lines().collect::<Vec<_>>(),
            [
                "hive daemon: a hook of claude-code was skipped: the adapter does not read its point, which is none that Hive knows, and later hooks at such points are skipped without a word",
            ]
        );
        assert!(canary.search("the log", said.as_bytes()).is_empty());
    }

    /// The input of a start of the session `id` that names no folder.
    fn no_folder(id: &str) -> String {
        format!(r#"{{"hook_event_name":"SessionStart","session_id":"{id}","source":"startup"}}"#)
    }

    /// A point that the adapter does not read may come with every call of a tool: the hub says it
    /// once for each harness and point, for the life of the daemon, and any other skip each time.
    #[test]
    fn a_point_not_read_yet_is_said_once_and_any_other_skip_each_time() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        let said = hub.own_queue();
        let at = |point: &str| {
            format!(
                r#"{{"hook_event_name":"{point}","session_id":"coordinator","cwd":"/work/shop"}}"#
            )
        };
        post(
            &mut hub,
            &bearer,
            &clock,
            &[
                at("MessageDisplay"),
                at("MessageDisplay"),
                at("PostToolBatch"),
                no_folder("one"),
                at("MessageDisplay"),
                at("PostToolBatch"),
                no_folder("one"),
                at("Notification"),
            ],
        );
        let line = |point: &str| {
            format!(
                "hive daemon: a hook of claude-code was skipped: the adapter does not read the point {point}, and later hooks at it are skipped without a word"
            )
        };
        assert_eq!(
            said.taken().lines().collect::<Vec<_>>(),
            [
                line("MessageDisplay"),
                line("PostToolBatch"),
                NO_FOLDER_LINE.to_owned(),
                NO_FOLDER_LINE.to_owned(),
                line("Notification"),
            ],
            "each point that the adapter does not read is said at its first hook alone, and a start that names no folder at each"
        );
    }

    /// A request that the door refuses: what is wrong with it, its method, its headers, and the
    /// status and the code of its refusal.
    type Refusal<'a> = (&'a str, &'a str, Vec<(&'a str, &'a str)>, u16, ErrorCode);

    #[test]
    fn a_hook_passes_the_four_rules_of_the_door() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        let hook = session_start("coordinator");
        let host = host();
        let other_name = format!("page.test:{PORT}");
        let other_port = format!("127.0.0.1:{}", PORT + 1);
        let page = format!("http://127.0.0.1:{}", PORT + 1);
        let cases: [Refusal<'_>; 10] = [
            (
                "a Host of another name",
                "POST",
                vec![("Host", &other_name), ("Authorization", &bearer)],
                403,
                ErrorCode::HostRefused,
            ),
            (
                "a Host of another port",
                "POST",
                vec![("Host", &other_port), ("Authorization", &bearer)],
                403,
                ErrorCode::HostRefused,
            ),
            (
                "no Host",
                "POST",
                vec![("Authorization", &bearer)],
                403,
                ErrorCode::HostRefused,
            ),
            (
                "a page of another port",
                "POST",
                vec![
                    ("Host", &host),
                    ("Origin", &page),
                    ("Authorization", &bearer),
                ],
                403,
                ErrorCode::OriginRefused,
            ),
            (
                "a request of another site",
                "POST",
                vec![
                    ("Host", &host),
                    ("Sec-Fetch-Site", "cross-site"),
                    ("Authorization", &bearer),
                ],
                403,
                ErrorCode::OriginRefused,
            ),
            (
                "no credential",
                "POST",
                vec![("Host", &host)],
                401,
                ErrorCode::TokenMissing,
            ),
            (
                "a credential of another scheme",
                "POST",
                vec![("Host", &host), ("Authorization", "Basic aGl2ZQ==")],
                401,
                ErrorCode::TokenMissing,
            ),
            (
                "a token that the daemon does not know",
                "POST",
                vec![("Host", &host), ("Authorization", "Bearer wrong")],
                401,
                ErrorCode::TokenRefused,
            ),
            (
                "a method that the API does not take",
                "PUT",
                vec![("Host", &host), ("Authorization", &bearer)],
                405,
                ErrorCode::MethodNotAllowed,
            ),
            (
                "a method that the path of a hook does not take",
                "GET",
                vec![("Host", &host), ("Authorization", &bearer)],
                405,
                ErrorCode::MethodNotAllowed,
            ),
        ];
        let mut answers = Vec::new();
        for (case, method, headers, status, error) in &cases {
            let answer = ask_with(
                &mut hub,
                headers,
                method,
                "/hooks/claude-code",
                hook.as_bytes(),
            );
            assert_eq!(
                (answer.status, code(&answer)),
                (*status, Some(*error)),
                "a hook with {case} is refused at the door"
            );
            assert_eq!(held(&hub), 0, "a hook with {case} writes nothing");
            answers.push((*case, answer));
        }
        let header_of = |case: &str, name: &str| {
            answers
                .iter()
                .find(|(named, _)| *named == case)
                .and_then(|(_, answer)| header(answer, name))
                .map(str::to_owned)
        };
        assert_eq!(
            header_of("no credential", "WWW-Authenticate").as_deref(),
            Some("Bearer")
        );
        assert_eq!(
            header_of("a method that the API does not take", "Allow").as_deref(),
            Some("GET, POST")
        );
        assert_eq!(
            header_of("a method that the path of a hook does not take", "Allow").as_deref(),
            Some("POST"),
            "the path of a hook takes POST alone"
        );
        let answer = ask_with(
            &mut hub,
            &[
                ("host", &format!("LOCALHOST:{PORT}")),
                ("Origin", &format!("http://localhost:{PORT}")),
                ("Sec-Fetch-Site", "same-origin"),
                ("authorization", &bearer),
            ],
            "POST",
            "/hooks/claude-code",
            hook.as_bytes(),
        );
        assert_eq!(
            answer.status,
            200,
            "a hook that keeps the four rules is taken: {}",
            String::from_utf8_lossy(&answer.body)
        );
        assert!(held(&hub) > 0, "a hook that is taken writes its events");
    }

    #[test]
    fn a_hook_of_a_harness_without_an_adapter_is_not_found() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        let hook = session_start("coordinator");
        let host = host();
        for (method, path) in [
            ("POST", "/hooks/no-such-harness"),
            ("GET", "/hooks/no-such-harness"),
            ("POST", "/hooks/"),
            ("POST", "/hooks/claude-code/start"),
            ("POST", "/hooks/Claude-Code"),
            ("POST", "/hooks"),
        ] {
            let answer = ask_with(
                &mut hub,
                &[("Host", &host), ("Authorization", &bearer)],
                method,
                path,
                hook.as_bytes(),
            );
            assert_eq!(
                (answer.status, code(&answer)),
                (404, Some(ErrorCode::NotFound)),
                "{method} {path} names no adapter"
            );
        }
        assert_eq!(held(&hub), 0, "a hook that no adapter reads writes nothing");
        let answer = ask_with(
            &mut hub,
            &[("Host", &host), ("Authorization", &bearer)],
            "POST",
            "/hooks/claude-code?from=test",
            hook.as_bytes(),
        );
        assert_eq!(
            (answer.status, code(&answer)),
            (400, Some(ErrorCode::BadParameter)),
            "a hook takes no query"
        );
        assert_eq!(held(&hub), 0, "a hook with a query writes nothing");
    }

    #[test]
    fn a_hook_larger_than_the_bound_is_refused() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        let host = host();
        // JSON takes white space after its value, so a hook grows to any length and still reads.
        let padded = |length: usize| {
            let mut hook = session_start("coordinator").into_bytes();
            hook.resize(length, b' ');
            hook
        };
        let answer = ask_with(
            &mut hub,
            &[("Host", &host), ("Authorization", &bearer)],
            "POST",
            "/hooks/claude-code",
            &padded(HOOK_MOST + 1),
        );
        assert_eq!(
            (answer.status, code(&answer)),
            (413, Some(ErrorCode::BodyTooLarge)),
            "a hook one byte past HOOK_MOST is refused"
        );
        assert_eq!(held(&hub), 0, "a hook past the bound writes nothing");
        let answer = ask_with(
            &mut hub,
            &[("Host", &host), ("Authorization", &bearer)],
            "POST",
            "/hooks/claude-code",
            &padded(HOOK_MOST),
        );
        assert_eq!(answer.status, 200, "a hook of HOOK_MOST bytes is taken");
        assert_eq!(
            newest_tree(&mut hub, &bearer).sessions.len(),
            1,
            "the session of a hook of HOOK_MOST bytes is in the tree"
        );
    }

    /// A refusal of the ingest that the same input always gives is `400 bad_body`, which a drain of
    /// the spool takes as a file to move aside, and every other error of a job is the daemon's own:
    /// `500` for a store that failed, a source of randomness that gave nothing or a lost job, and
    /// `503 busy` for a keeper that took no job, which a drain keeps for its next pass.
    #[test]
    fn a_refusal_that_the_input_always_gets_is_400_and_a_fault_of_the_daemon_500() {
        use hive_store::contract::StoreError;
        use hive_store::ingest::NotTaken;

        use super::{Busy, NotWritten, not_taken, not_written};

        let run = RunId::new(start(), [0x51; hive_core::id::RANDOM_BYTES]);
        for (case, not, status, error) in [
            (
                "an event that breaks a rule of its kind",
                NotTaken::Event(hive_core::event::EventError::VersionZero),
                400,
                ErrorCode::BadBody,
            ),
            (
                "a run whose every name other runs hold",
                NotTaken::NoName(run),
                400,
                ErrorCode::BadBody,
            ),
            (
                "a store that failed",
                NotTaken::Store(StoreError::new("the disk is full")),
                500,
                ErrorCode::Internal,
            ),
            (
                "a source of randomness that gave nothing",
                NotTaken::NoEntropy(hive_core::clock::NoEntropy),
                500,
                ErrorCode::Internal,
            ),
        ] {
            let answer = not_written(&NotWritten::Store(not_taken(not)));
            assert_eq!(
                (answer.status, code(&answer)),
                (status, Some(error)),
                "{case}: {}",
                String::from_utf8_lossy(&answer.body)
            );
        }
        for (case, not, status) in [
            ("a job that was lost", NotWritten::Lost, 500),
            ("a full queue", NotWritten::Busy(Busy::Full), 503),
            (
                "a keeper that stopped",
                NotWritten::Busy(Busy::Stopped),
                503,
            ),
        ] {
            assert_eq!(not_written(&not).status, status, "{case}");
        }
    }

    /// The resources of the crates that the daemon names beside the server of phase 1
    /// (`parts::serves`) while the setting steer is off, which a block adds by its line there.
    fn wired() -> Vec<Resource> {
        crate::daemon::parts::serves()
            .iter()
            .filter(|serve| serve.stands(false))
            .flat_map(|serve| serve.resources().iter().copied())
            .collect()
    }

    /// A route of a resource that neither the server of phase 1 nor a crate that the daemon names
    /// serves answers `501 not_built`, and a route of one that either serves does not. A message is
    /// refused before that, as it needs the setting steer, which is off here.
    #[test]
    fn a_route_that_is_not_served_is_not_built() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        let host = host();
        let wired = wired();
        for route in ROUTES {
            let path = route.example_path();
            let method = route.method.name();
            let answer = ask_with(
                &mut hub,
                &[("Host", &host), ("Authorization", &bearer)],
                method,
                &path,
                b"",
            );
            if SERVES.contains(&route.resource) || wired.contains(&route.resource) {
                assert_ne!(
                    answer.status, 501,
                    "{method} {path} is a route of a resource that the daemon serves"
                );
            } else {
                let refused = if route.id == launch::MESSAGE {
                    (422, ErrorCode::CommandRefused)
                } else {
                    (501, ErrorCode::NotBuilt)
                };
                assert_eq!(
                    (answer.status, code(&answer)),
                    (refused.0, Some(refused.1)),
                    "{method} {path} is a route of a resource that the daemon does not serve"
                );
            }
        }
        // A route that is not served is answered before its query, which a route that is served
        // reads first.
        let answer = ask_with(
            &mut hub,
            &[("Host", &host), ("Authorization", &bearer)],
            "GET",
            "/v1/inbox?colour=red",
            b"",
        );
        assert_eq!(
            (answer.status, code(&answer)),
            (501, Some(ErrorCode::NotBuilt)),
            "a route that is not served"
        );
        let answer = ask_with(
            &mut hub,
            &[("Host", &host), ("Authorization", &bearer)],
            "GET",
            "/v1/runs?colour=red",
            b"",
        );
        assert_eq!(
            (answer.status, code(&answer)),
            (400, Some(ErrorCode::BadParameter)),
            "a route that is served reads its query"
        );
    }

    /// Every answer of the daemon to a route stands under the operation of that route in the
    /// document of the API: its status, and for a refusal its code under that status. A route of
    /// a resource that the daemon does not serve yet answers `501 not_built`, which the document
    /// lists for every route.
    #[test]
    fn every_answer_to_a_route_stands_under_its_operation_in_the_document() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        post(&mut hub, &bearer, &clock, &[session_start("coordinator")]);
        let document = document();
        let mut undocumented = Vec::new();
        for route in ROUTES {
            let method = route.method.name();
            let (status, body) = ask(&mut hub, &bearer, method, &route.example_path(), "");
            let answer = &document["paths"][route.path][method.to_lowercase()]["responses"]
                [status.to_string()];
            let listed = match serde_json::from_slice::<Problem>(&body) {
                Ok(problem) => {
                    let code = serde_json::to_value(problem.error).expect("a code writes");
                    answer["x-hive-codes"]
                        .as_array()
                        .is_some_and(|codes| codes.contains(&code))
                }
                Err(_) => answer.is_object(),
            };
            if !listed {
                undocumented.push(format!("{method} {} -> {status}", route.path));
            }
        }
        assert!(
            undocumented.is_empty(),
            "the document lists no such answer under the operation: {undocumented:?}"
        );
    }

    #[test]
    fn the_installation_names_what_is_served() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        let host = host();
        let installation: Installation = get!(&mut hub, &bearer, "/v1/installation");
        let mut answered = BTreeSet::new();
        for route in ROUTES {
            let answer = ask_with(
                &mut hub,
                &[("Host", &host), ("Authorization", &bearer)],
                route.method.name(),
                &route.example_path(),
                b"",
            );
            // A message is refused while the setting steer is off, whether or not anybody serves it.
            if answer.status != 501 && route.id != launch::MESSAGE {
                answered.insert(route.resource);
            }
        }
        assert_eq!(
            installation.serves.iter().copied().collect::<BTreeSet<_>>(),
            answered,
            "GET /v1/installation names the resources whose routes the daemon answers"
        );
        assert_eq!(
            installation.reserved,
            Resource::ALL
                .into_iter()
                .filter(|resource| resource.reserved())
                .collect::<Vec<_>>(),
            "GET /v1/installation names the resources that are reserved"
        );
        let facts = &hub.installation;
        assert_eq!(
            (
                installation.node,
                installation.person,
                installation.zone.as_str()
            ),
            (facts.node, facts.person, facts.zone.as_str()),
            "the node, the person and the zone are what the daemon says of its installation"
        );
        assert_eq!(
            (installation.api, installation.build.as_str()),
            (
                ApiVersion {
                    major: MAJOR,
                    revision: REVISION
                },
                env!("CARGO_PKG_VERSION")
            ),
            "the versions of the API and of the build are those of this build"
        );
    }

    /// A `Serve` plugged in beside the server of phase 1, as a block plugs its own into
    /// `parts::serves`, is named by `GET /v1/installation` with no other change: once, after the
    /// resources of the server, and its routes answer.
    #[test]
    fn the_installation_names_the_resource_of_a_serve_plugged_in() {
        use crate::daemon::parts::Serve;
        use crate::daemon::served::{Reply, Serving};
        use hive_api::server::Asking;

        /// A crate that serves `inbox`, and names `runs` of the server of phase 1 as well.
        struct Inbox;
        impl Serve for Inbox {
            fn resources(&self) -> &'static [Resource] {
                &[Resource::Inbox, Resource::Runs, Resource::Inbox]
            }

            fn answer(&self, _asking: Asking<'_>, _serving: &Serving<'_>) -> Reply {
                Reply::Whole(hive_api::server::json(200, &serde_json::json!({})))
            }
        }

        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        hub.serving_resource(Box::new(Inbox));
        let host = host();
        let installation: Installation = get!(&mut hub, &bearer, "/v1/installation");
        let mut answered = BTreeSet::new();
        for route in ROUTES {
            let answer = ask_with(
                &mut hub,
                &[("Host", &host), ("Authorization", &bearer)],
                route.method.name(),
                &route.example_path(),
                b"",
            );
            // A message is refused while the setting steer is off, whether or not anybody serves it.
            if answer.status != 501 && route.id != launch::MESSAGE {
                answered.insert(route.resource);
            }
        }
        assert!(
            answered.contains(&Resource::Inbox),
            "the routes of the resource of the Serve answer"
        );
        assert_eq!(
            installation.serves.iter().copied().collect::<BTreeSet<_>>(),
            answered,
            "GET /v1/installation names the resources whose routes the daemon answers"
        );
        // Beside the resources of the server, in the order of the contract: those of the crates
        // that the daemon names, and the resource of the Serve plugged in, each once.
        let wired = wired();
        let mut named = SERVES.to_vec();
        named.extend(Resource::ALL.into_iter().filter(|resource| {
            (*resource == Resource::Inbox || wired.contains(resource)) && !SERVES.contains(resource)
        }));
        assert_eq!(
            installation.serves, named,
            "the resource of the Serve is named once, after those of the server"
        );
    }

    #[test]
    fn the_first_answer_has_a_cursor() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut one, bearer) = hub_of(&clock, 7);
        let (mut other, _) = hub_of(&clock, 8);
        let first: Page<RunView> = get!(&mut one, &bearer, "/v1/runs");
        assert!(first.items.is_empty(), "the log of a new daemon is empty");
        let again: Page<RunView> = get!(&mut one, &bearer, "/v1/runs");
        assert_eq!(
            first.cursor, again.cursor,
            "the cursor of an empty log stands until an event comes"
        );
        let of_other: Page<RunView> = get!(&mut other, &bearer, "/v1/runs");
        assert_ne!(
            first.cursor, of_other.cursor,
            "the cursor of an empty log tells its store apart from another"
        );
        post(&mut one, &bearer, &clock, &[session_start("coordinator")]);
        let after: Page<RunView> = get!(&mut one, &bearer, "/v1/runs");
        assert_ne!(
            first.cursor, after.cursor,
            "the cursor moves with the first event"
        );
        let position = one.reached().expect("the tree reflects an event");
        assert_eq!(
            Some(after.cursor),
            Cursor::try_from(position.to_string()).ok(),
            "the cursor of a log with events is the position of the store"
        );
    }

    #[test]
    fn the_tree_of_an_unknown_run_is_not_found() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        post(&mut hub, &bearer, &clock, &[session_start("coordinator")]);
        let known = newest_tree(&mut hub, &bearer).run.run.id;
        let unknown: RunId = "019af463-8f9b-7001-8203-040506070809"
            .parse()
            .expect("a run id");
        assert_ne!(known, unknown);
        for target in [
            format!("/v1/runs/{unknown}/tree"),
            format!("/v1/runs/{unknown}"),
        ] {
            let (status, body) = ask(&mut hub, &bearer, "GET", &target, "");
            let problem: Problem = serde_json::from_slice(&body).expect("a problem");
            assert_eq!(
                (status, problem.error),
                (404, ErrorCode::NotFound),
                "GET {target} names a run that the log does not hold"
            );
        }
        let (status, body) = ask(&mut hub, &bearer, "GET", "/v1/runs/run-7/tree", "");
        let problem: Problem = serde_json::from_slice(&body).expect("a problem");
        assert_eq!(
            (status, problem.error),
            (400, ErrorCode::BadParameter),
            "an id that does not read is refused before the route looks for it"
        );
    }

    #[test]
    fn an_agent_in_its_parents_session_counts_from_its_start() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        post(
            &mut hub,
            &bearer,
            &clock,
            &[
                session_start("coordinator"),
                worker("SubagentStart", "coordinator", "a1", "Explore"),
                worker("SubagentStart", "coordinator", "a2", "reviewer"),
                worker("SubagentStop", "coordinator", "a1", "Explore"),
                worker("SubagentStop", "coordinator", "forked", ""),
            ],
        );
        let tree = newest_tree(&mut hub, &bearer);
        let at = |second: i64| {
            Timestamp::from_unix_millis(start().unix_millis() + second * 1000).expect("a time")
        };
        let starts: Vec<(&str, Option<Timestamp>, Duration)> = tree
            .agents
            .iter()
            .map(|view| (view.agent.name.as_str(), view.started_at, view.time.total))
            .collect();
        // The answer comes at second 5: the session of the coordinator started at 0, the explorer
        // started at 1 and ended at 3, and the reviewer started at 2 and goes on.
        assert_eq!(
            starts,
            [
                ("coordinator", Some(at(0)), seconds(5)),
                ("explore", Some(at(1)), seconds(2)),
                ("reviewer", Some(at(2)), seconds(3)),
            ],
            "an agent in its parent's session counts its start and its time from its agent.started"
        );
        assert_eq!(tree.run.agent_time, seconds(10));
        assert!(
            tree.agents
                .iter()
                .all(|view| view.time.waiting == view.time.total),
            "the skeleton counts no time in a model or a tool"
        );
    }

    /// A worker hosted in its parent's session whose SubagentStop never came ends with the session
    /// that hosts it: its time counts to the end of that session, and it shows as running no
    /// longer. A worker that stopped before the session ended keeps its own end.
    ///
    /// The times of the coordinator, which has no end before the close of its run, and of the run
    /// are read at the end of the session, where every reading of the time of an agent with no end
    /// agrees. An hour later the test holds the ends of the agents and the times of the workers,
    /// which their own ends fix.
    #[test]
    fn a_worker_without_a_stop_ends_with_the_session_that_hosts_it() {
        fn endings(tree: &RunTree) -> Vec<Ending<'_>> {
            tree.agents
                .iter()
                .map(|view| {
                    let end = view.agent.end.as_ref().map(|end| (end.at, end.outcome));
                    (view.agent.name.as_str(), end, view.time.total)
                })
                .collect()
        }
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        post(
            &mut hub,
            &bearer,
            &clock,
            &[
                session_start("coordinator"),
                worker("SubagentStart", "coordinator", "a1", "Explore"),
                worker("SubagentStart", "coordinator", "a2", "reviewer"),
                worker("SubagentStop", "coordinator", "a2", "reviewer"),
            ],
        );
        // The session ends at second 4, and the first answer comes at that second.
        let end = r#"{"hook_event_name":"SessionEnd","session_id":"coordinator","reason":"prompt_input_exit"}"#;
        let (status, body) = ask(&mut hub, &bearer, "POST", "/hooks/claude-code", end);
        assert_eq!((status, body.as_slice()), (200, &b""[..]), "{end}");
        let at = |second: i64| {
            Timestamp::from_unix_millis(start().unix_millis() + second * 1000).expect("a time")
        };
        let ended = newest_tree(&mut hub, &bearer);
        let expected = [
            ("coordinator", None, seconds(4)),
            ("explore", Some((at(4), AgentOutcome::Closed)), seconds(3)),
            ("reviewer", Some((at(3), AgentOutcome::Done)), seconds(1)),
        ];
        assert_eq!(
            (endings(&ended), ended.run.agent_time),
            (expected.to_vec(), seconds(8)),
            "the explorer ends with the session that hosts it, the reviewer by its own stop"
        );
        // An hour later the ends stand, and so do the times of the workers.
        clock.advance(seconds(3600));
        let tree = newest_tree(&mut hub, &bearer);
        let later = endings(&tree);
        assert_eq!(
            (
                later
                    .iter()
                    .map(|(name, end, _)| (*name, *end))
                    .collect::<Vec<_>>(),
                &later[1..],
            ),
            (
                expected
                    .iter()
                    .map(|(name, end, _)| (*name, *end))
                    .collect(),
                &expected[1..],
            ),
            "the ends stand an hour later, and the workers count to them"
        );
        assert_eq!(
            render(&tree),
            "session-coordina · unfiled · 3 agents · needs you: 0\n\
             \x20 coordinator  claude-code  g1  ended\n\
             \x20 |- explore   in-session       closed\n\
             \x20 `- reviewer  in-session       done\n"
        );
    }

    /// An agent of a tree as a test reads it: its name, the time and the outcome of its end, and
    /// its time.
    type Ending<'a> = (&'a str, Option<(Timestamp, AgentOutcome)>, Duration);

    /// Two sub-agents of one type keep the rule of the agents of a run: an address names one
    /// agent, so the second takes `<type>-2`, and the agents of the run pass `check_agents`. A
    /// start that comes again keeps the name that it took.
    #[test]
    fn two_workers_of_one_type_keep_the_rule_of_the_agents_of_a_run() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        let second = worker("SubagentStart", "coordinator", "a2", "Explore");
        post(
            &mut hub,
            &bearer,
            &clock,
            &[
                session_start("coordinator"),
                worker("SubagentStart", "coordinator", "a1", "Explore"),
                second.clone(),
                worker("SubagentStart", "coordinator", "a3", "Explore"),
            ],
        );
        let names = |tree: &RunTree| -> Vec<String> {
            tree.agents
                .iter()
                .map(|view| view.agent.name.as_str().to_owned())
                .collect()
        };
        let tree = newest_tree(&mut hub, &bearer);
        assert_eq!(
            names(&tree),
            ["coordinator", "explore", "explore-2", "explore-3"]
        );
        let agents: Vec<Agent> = tree.agents.iter().map(|view| view.agent.clone()).collect();
        assert_eq!(
            check_agents(tree.run.run.id, tree.run.run.shape.as_ref(), &agents),
            Ok(())
        );
        post(&mut hub, &bearer, &clock, &[second]);
        assert_eq!(
            names(&newest_tree(&mut hub, &bearer)),
            ["coordinator", "explore", "explore-2", "explore-3"],
            "the second start keeps its name when it comes again"
        );
    }

    /// Hooks that come again, later, with the stamps that the shim gave them, as its spool will
    /// send them (block B12), write nothing new: the hub knows their stamps, and takes nothing of
    /// them again (`taken.rs`). Where the hub lost the record of their takes, as a daemon that
    /// ended between the commit of their group and the record of their stamps, they still write
    /// nothing new: the start and the stop of a worker have the ids that the harness's own ids
    /// derive, and an id that the daemon makes, as of an end at no prompt, is drawn from the stamp
    /// and the seed of the hook (`stamp.rs`), so the store keeps out each second event and counts
    /// no difference. The agents and the session stand as they did the first time.
    #[test]
    fn a_replay_of_subagent_start_subagent_stop_and_session_end_writes_nothing_new() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        // Each hook with a stamp of its own: the time of the shim and a seed that no other bears.
        let replayed = [
            (
                worker("SubagentStart", "coordinator", "a1", "Explore"),
                "1893484801000.0123456789abcdef0123456789abcde1",
            ),
            (
                worker("SubagentStop", "coordinator", "a1", "Explore"),
                "1893484802000.0123456789abcdef0123456789abcde2",
            ),
            (
                r#"{"hook_event_name":"SessionEnd","session_id":"coordinator","cwd":"/work/shop","reason":"prompt_input_exit"}"#.to_owned(),
                "1893484803000.0123456789abcdef0123456789abcde3",
            ),
        ];
        let stamped = |hub: &mut Hub<MemoryStore>| {
            let host = host();
            for (hook, stamp) in &replayed {
                let headers = [
                    ("Host", host.as_str()),
                    ("Authorization", bearer.as_str()),
                    (super::super::stamp::STAMP, *stamp),
                ];
                let answer = ask_with(hub, &headers, "POST", "/hooks/claude-code", hook.as_bytes());
                assert_eq!(
                    (answer.status, answer.body.as_slice()),
                    (200, &b""[..]),
                    "{hook}"
                );
            }
        };
        post(&mut hub, &bearer, &clock, &[session_start("coordinator")]);
        stamped(&mut hub);
        // What the tree says of the agents and the session, without the times that run to now.
        let facts = |tree: &RunTree| {
            let agents: Vec<_> = tree
                .agents
                .iter()
                .map(|view| (view.agent.clone(), view.started_at))
                .collect();
            let sessions: Vec<_> = tree
                .sessions
                .iter()
                .map(|view| view.session.clone())
                .collect();
            (agents, sessions)
        };
        let before = hub.reader.counts().expect("the store counts");
        let first = facts(&newest_tree(&mut hub, &bearer));
        clock.advance(seconds(60));
        stamped(&mut hub);
        assert_eq!(
            hub.reader.counts().expect("the store counts"),
            before,
            "a replay of hooks that the hub took gives the store nothing"
        );
        hub.record_takes(super::super::taken::Taken::in_memory(start()));
        stamped(&mut hub);
        let after = hub.reader.counts().expect("the store counts");
        assert_eq!(
            (after.held, after.kept_out, after.replaced, after.differing),
            (before.held, before.kept_out + 3, before.replaced, 0),
            "a replay of SubagentStart, SubagentStop and SessionEnd writes nothing new. Derive the ids of agent.started and agent.finished from the ids that the harness gave, in crates/hive-claude/src/hooks/mod.rs, and draw every id that the daemon makes for a hook from its stamp, in crates/hive/src/daemon/hub.rs"
        );
        assert_eq!(
            facts(&newest_tree(&mut hub, &bearer)),
            first,
            "the agents and the session stand as they did the first time"
        );
    }

    /// The ingest as jobs of the keeper (the module doc): the tree as the writer sees it, what an
    /// observation hands on, and the close of runs on the tick.
    mod ingest {
        use std::sync::mpsc;

        use hive_adapter::{
            Adapter, Control, Cx, Declaration, EndedTurn, Input, ObserveError, Observed, OpenCall,
            OpenRequest, Seen, Standing, Tested,
        };
        use hive_core::event::{
            Data, Event, EventFields, EventId, EventKey, KindName, Source, permission, tool, turn,
        };
        use hive_core::id::{RANDOM_BYTES, SessionId, TurnId};
        use hive_core::place::Folder;
        use hive_core::spine::{TurnEnd, TurnEndCause};
        use hive_rules::contract::{Answer as RuleAnswer, Point};
        use hive_store::contract::{Entry, Scope, Store, StoreError, Writer as _};
        use hive_store::ingest::CLOSE_AFTER_MS;
        use hive_store::log::writer::{Log, Running};
        use hive_store::sqlite::SqliteStore;
        use hive_store::sqlite::local::Roots;
        use hive_testkit::runner::home::Home as TestHome;

        use super::*;
        use crate::daemon::hub::{Served, Waiting};
        use crate::daemon::keep::QUEUE_OF_JOBS;

        /// How long a test waits for the writer thread, a channel timeout: far past what a job
        /// takes.
        const WAIT: std::time::Duration = std::time::Duration::from_secs(30);

        /// The texts of the log of a hub, in its order.
        fn texts<S: Store>(hub: &Hub<S>) -> Vec<String> {
            let read = hub
                .reader
                .read(
                    &Scope::All,
                    None,
                    std::num::NonZeroUsize::new(4096).expect("a page"),
                )
                .expect("the store reads");
            read.entries
                .iter()
                .filter_map(|entry| match entry {
                    Entry::Event(stored) => Some(stored.text.get().to_owned()),
                    Entry::Left { .. } => None,
                })
                .collect()
        }

        /// How many texts of the log are events of `kind`.
        fn of_kind(texts: &[String], kind: &str) -> usize {
            texts
                .iter()
                .filter(|text| {
                    serde_json::from_str::<serde_json::Value>(text)
                        .is_ok_and(|event| event["kind"] == kind)
                })
                .count()
        }

        /// A hub over a store on SQLite in a home of the kit, which handed its store to the writer
        /// thread, with the bearer of its token and a log of that thread, through which a test
        /// holds the writer busy.
        struct OnSqlite {
            hub: Hub<SqliteStore>,
            bearer: String,
            log: Log,
            running: Running,
            home: TestHome,
        }

        impl OnSqlite {
            fn new(word: &str, clock: &Arc<SimulatedClock>) -> Self {
                Self::drawing(word, clock, Arc::new(SeededEntropy::new(7)))
            }

            /// [`OnSqlite::new`], whose ids `entropy` draws.
            fn drawing(
                word: &str,
                clock: &Arc<SimulatedClock>,
                entropy: Arc<dyn hive_core::clock::Entropy>,
            ) -> Self {
                let home = TestHome::new(word).expect("a home of the test");
                let made = || draw(clock.as_ref(), entropy.as_ref()).expect("seeded entropy draws");
                let (node, person, unfiled) = (
                    made().id(NodeId::new),
                    made().id(PersonId::new),
                    made().id(ProjectId::new),
                );
                let store = SqliteStore::open(
                    home.folder(),
                    made(),
                    &Roots::of_this_process(),
                    crate::cli::db::pause(),
                )
                .expect("the store of the test opens")
                .store;
                let token = Token::from_bytes([7; 32]);
                let bearer = format!("Bearer {}", token.as_str());
                let mut hub = Hub::new(Parts {
                    store,
                    ingest: Ingest::new(Home {
                        node,
                        person,
                        unfiled,
                    }),
                    adapters: vec![Arc::new(ClaudeCode::observing())],
                    door: Door::new(PORT, token, Actor::Person { person }, Vec::new()),
                    installation: InstallationFacts {
                        node,
                        person,
                        zone: "UTC".to_owned(),
                    },
                    clock: Arc::clone(clock) as _,
                    entropy,
                    diagnostics: Diagnostics::new().0,
                });
                let (running, log) = hub
                    .hand_over(|store| {
                        let (log, running) = Log::start(store, QUEUE_OF_JOBS)?;
                        Ok((log.clone(), (running, log)))
                    })
                    .expect("the writer of the store starts");
                Self {
                    hub,
                    bearer,
                    log,
                    running,
                    home,
                }
            }

            /// What the hub serves for a hook of Claude Code posted now.
            fn post(&mut self, hook: &str) -> Served {
                self.post_with(hook, &[])
            }

            /// What the hub serves for a hook of Claude Code posted now with the headers `more`.
            fn post_with(&mut self, hook: &str, more: &[(&str, &str)]) -> Served {
                let host = host();
                let mut headers = vec![
                    ("Host", host.as_str()),
                    ("Authorization", self.bearer.as_str()),
                ];
                headers.extend_from_slice(more);
                self.hub.serve(&Request {
                    method: "POST",
                    path: "/hooks/claude-code",
                    query: "",
                    headers: &headers,
                    body: hook.as_bytes(),
                })
            }

            /// Holds the writer thread busy with a job until the sender that it gives is dropped:
            /// the jobs handed over meanwhile wait in its queue together, and its next group takes
            /// them all.
            fn hold(&self) -> mpsc::Sender<()> {
                let (began, beginning) = mpsc::channel::<()>();
                let (release, released) = mpsc::channel::<()>();
                self.log
                    .try_run(
                        move |_| {
                            let _ = began.send(());
                            let _ = released.recv_timeout(WAIT);
                            Ok(())
                        },
                        |_: Result<(), StoreError>| {},
                    )
                    .expect("the writer takes the job that holds it");
                beginning
                    .recv_timeout(WAIT)
                    .expect("the writer runs the job that holds it");
                release
            }

            /// Stops the writer thread and closes the store, before the home goes.
            fn close(self) {
                let Self {
                    hub, running, home, ..
                } = self;
                running
                    .stop()
                    .and_then(SqliteStore::close)
                    .expect("the writer stops and the store closes");
                drop(hub);
                drop(home);
            }
        }

        /// Hooks of one new session that wait for the writer together share one group, and each
        /// reads the tree as the writer sees it, the jobs before it in the group included: the
        /// ingest opens the run of the session and its root agent once, and a start of the session
        /// again, as a compaction reports it with another folder, is no second start. Neither holds
        /// where a job reads what the commits alone hold, as the projections of the hub do.
        #[test]
        fn two_hooks_of_one_new_session_in_one_group_open_one_run_and_one_root_agent() {
            let clock = Arc::new(SimulatedClock::new(start()));
            let mut on = OnSqlite::new("one-group", &clock);
            let release = on.hold();
            let compacted = r#"{"hook_event_name":"SessionStart","session_id":"coordinator","cwd":"/work/shop/app","source":"compact"}"#;
            let waiting: Vec<Waiting> = [
                session_start("coordinator"),
                worker("SubagentStart", "coordinator", "a1", "Explore"),
                compacted.to_owned(),
            ]
            .iter()
            .map(|hook| match on.post(hook) {
                Served::Waits(waiting) => waiting,
                other => panic!("the hook goes to the writer of the store: {other:?}"),
            })
            .collect();
            drop(release);
            for waiting in waiting {
                let answer = on.hub.answer_kept(waiting.kept_now());
                assert_eq!(
                    answer.status,
                    200,
                    "{}",
                    String::from_utf8_lossy(&answer.body)
                );
            }
            let texts = texts(&on.hub);
            assert_eq!(
                (
                    of_kind(&texts, "run.started"),
                    of_kind(&texts, "agent.started"),
                    of_kind(&texts, "session.started"),
                ),
                (1, 2, 1),
                "one run, its root agent beside the worker, and one start of the session: {texts:#?}"
            );
            let counts = on.hub.reader.counts().expect("the store counts");
            assert_eq!(
                counts.differing, 0,
                "a compaction in the group of the start of its session is no second start of it"
            );
            on.close();
        }

        /// The folder that [`Seeing`] says each session works in.
        const FOLDER: &str = "/work/shop";

        /// A stand-in for the adapter of Claude Code that notes the person that the daemon tells
        /// it, and says the session of each input with [`FOLDER`], as an adapter that reads the
        /// folder of each input says it (`Observed::seen`).
        struct Seeing {
            adapter: ClaudeCode,
            told: Arc<std::sync::Mutex<Vec<Option<PersonId>>>>,
        }

        impl Adapter for Seeing {
            fn declaration(&self) -> &Declaration {
                self.adapter.declaration()
            }

            fn observe(&self, input: Input<'_>, cx: &Cx<'_>) -> Result<Observed, ObserveError> {
                self.told
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(cx.person);
                let observed = self.adapter.observe(input, cx)?;
                let folder = Folder::new(FOLDER).expect("a folder");
                let workspace = folder.workspace(cx.node);
                let seen = observed
                    .events
                    .iter()
                    .find_map(|event| event.session)
                    .map(|session| {
                        let id = ExternalId::from_reported("coordinator").expect("an id");
                        Seen::new(session, id, Some((folder, workspace)))
                    });
                Ok(observed.with_seen(seen.into_iter().collect()))
            }

            fn reply(&self, point: Point, answer: &RuleAnswer, tested: Option<&Tested>) -> Vec<u8> {
                self.adapter.reply(point, answer, tested)
            }

            fn control(&self) -> Option<&dyn Control> {
                self.adapter.control()
            }
        }

        /// The adapter is told the person of the home (#257), and the sessions that it says its
        /// inputs came from reach the ingest with their folders: the ingest records the workspace
        /// of the session once, before the first event of the session.
        #[test]
        fn an_observation_is_told_the_person_of_the_home_and_hands_on_the_sessions_it_saw() {
            let told = Arc::new(std::sync::Mutex::new(Vec::new()));
            let noted = Arc::clone(&told);
            let mut hubbed = super::super::testing::hub_with(7, move |mut parts, token| {
                parts.adapters = vec![Arc::new(Seeing {
                    adapter: ClaudeCode::observing(),
                    told: noted,
                })];
                Hub::with(
                    parts,
                    super::super::Given {
                        token: Some(token),
                        ..super::super::Given::default()
                    },
                )
            });
            let token = hubbed.token.clone();
            for hook in [
                session_start("coordinator"),
                worker("SubagentStart", "coordinator", "a1", "Explore"),
            ] {
                let answer = hubbed.ask("POST", "/hooks/claude-code", &token, &[], hook.as_bytes());
                assert_eq!(answer.status, 200);
            }
            let person = hubbed.hub.installation.person;
            assert_eq!(
                *told.lock().expect("the notes"),
                vec![Some(person), Some(person)],
                "each observation is told the person of the home"
            );
            let texts = hubbed.texts();
            assert_eq!(
                of_kind(&texts, "workspace.recorded"),
                1,
                "the workspace of the session is recorded once: {texts:#?}"
            );
            let recorded = texts
                .iter()
                .position(|text| text.contains("\"kind\":\"workspace.recorded\""));
            let started = texts
                .iter()
                .position(|text| text.contains("\"kind\":\"session.started\""));
            assert!(
                recorded < started,
                "the record comes before the first event of its session: {texts:#?}"
            );
        }

        /// What the daemon tells an adapter of a session: what stands open in it, and the ends of
        /// the turn of the tests.
        type Told = (Standing, Vec<EndedTurn>);

        /// A stand-in for the adapter of Claude Code that notes, at each input, what the daemon
        /// tells it of the session that the test named to it, once it named one.
        struct Asking {
            adapter: ClaudeCode,
            session: Arc<std::sync::Mutex<Option<SessionId>>>,
            told: Arc<std::sync::Mutex<Vec<Told>>>,
        }

        impl Adapter for Asking {
            fn declaration(&self) -> &Declaration {
                self.adapter.declaration()
            }

            fn observe(&self, input: Input<'_>, cx: &Cx<'_>) -> Result<Observed, ObserveError> {
                let session = *self
                    .session
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if let Some(session) = session {
                    self.told
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .push((
                            cx.known.standing(session),
                            cx.known.turn_ends(session, the_turn()),
                        ));
                }
                self.adapter.observe(input, cx)
            }

            fn reply(&self, point: Point, answer: &RuleAnswer, tested: Option<&Tested>) -> Vec<u8> {
                self.adapter.reply(point, answer, tested)
            }

            fn control(&self) -> Option<&dyn Control> {
                self.adapter.control()
            }
        }

        /// The ids of the tree of one session of a test, and the turn in which its events stand.
        #[derive(Clone, Copy)]
        struct Placed {
            node: NodeId,
            run: RunId,
            agent: AgentId,
            session: SessionId,
            turn: TurnId,
        }

        /// The turn in which the events of the tests stand.
        fn the_turn() -> TurnId {
            TurnId::new(start(), [5; RANDOM_BYTES])
        }

        /// The texts of the calls and the requests of a session: a call of `Bash` and its request,
        /// which stand open, a call of `Read` that ended, and an end of the turn before them, after
        /// which the turn went on, as where a hook of the person's keeps its agent going.
        fn calls_and_requests(placed: Placed) -> Vec<String> {
            let id = |text: &str| ExternalId::from_reported(text).expect("an external id");
            let event = |second: u64, made: u8, data: Data, key: Option<(&str, KindName)>| {
                let at = start().checked_add(seconds(second)).expect("a time");
                let id = key.map_or_else(
                    || EventId::new(at, [made; RANDOM_BYTES]),
                    |(harness_id, kind)| {
                        EventId::derived(&EventKey {
                            session: placed.session,
                            kind,
                            harness_id: id(harness_id),
                        })
                    },
                );
                let event = Event::new(EventFields {
                    id,
                    at,
                    node: placed.node,
                    source: Source::Hook,
                    run: Some(placed.run),
                    agent: Some(placed.agent),
                    session: Some(placed.session),
                    turn: Some(placed.turn),
                    actor: None,
                    data,
                })
                .expect("the event keeps the rules of its kind");
                serde_json::to_string(&event).expect("an event is written as JSON")
            };
            let called = |call: &str, tool: &str| -> Data {
                tool::Called {
                    harness_id: Some(id(call)),
                    tool: id(tool),
                    class: None,
                }
                .into()
            };
            let ended = tool::Finished {
                harness_id: Some(id("toolu_02")),
                tool: id("Read"),
                outcome: tool::ToolOutcome::Ok,
            };
            let requested = permission::Requested {
                harness_id: None,
                tool: id("Bash"),
                class: None,
            };
            let (call, end) = (
                KindName::of::<tool::Called>(),
                KindName::of::<tool::Finished>(),
            );
            vec![
                event(
                    1,
                    1,
                    called("toolu_01", "Bash"),
                    Some(("toolu_01", call.clone())),
                ),
                event(2, 2, called("toolu_02", "Read"), Some(("toolu_02", call))),
                event(3, 3, ended.into(), Some(("toolu_02", end))),
                event(0, 5, turn_end().into(), None),
                event(4, 4, requested.into(), None),
            ]
        }

        /// The end of the turn of the tests that [`calls_and_requests`] holds.
        fn turn_end() -> turn::Ended {
            turn::Ended::of(TurnEndCause::Finished {})
        }

        /// The ends of the turn of the tests that [`calls_and_requests`] holds.
        fn left_ended(placed: Placed) -> Vec<EndedTurn> {
            let end = TurnEnd {
                at: start(),
                cause: turn_end().cause,
            };
            vec![EndedTurn::new(placed.agent, end)]
        }

        /// What [`calls_and_requests`] leaves standing.
        fn left_standing(placed: Placed) -> Standing {
            let id = |text: &str| ExternalId::from_reported(text).expect("an external id");
            Standing::new(
                vec![OpenCall::new(
                    Some(id("toolu_01")),
                    id("Bash"),
                    placed.agent,
                    placed.turn,
                )],
                vec![OpenRequest::new(id("Bash"), placed.agent, placed.turn)],
            )
        }

        /// Each observation is told what stands open in its session as the writer sees the log
        /// (`Known::standing`): the calls that no end followed and the requests that no decision
        /// followed, those that the log took after the last hook among them, as of the time of its
        /// input, the time of its stamp; and the ends of a turn of the session
        /// (`Known::turn_ends`). The events of the calls are written into the log by hand, so
        /// that the test leans on no reading of a call by the adapter.
        #[test]
        fn an_observation_is_told_what_stands_open_in_its_session() {
            let told = Arc::new(std::sync::Mutex::new(Vec::new()));
            let asked = Arc::new(std::sync::Mutex::new(None));
            let (noted, named) = (Arc::clone(&told), Arc::clone(&asked));
            let mut hubbed = super::super::testing::hub_with(7, move |mut parts, token| {
                parts.adapters = vec![Arc::new(Asking {
                    adapter: ClaudeCode::observing(),
                    session: named,
                    told: noted,
                })];
                Hub::with(
                    parts,
                    super::super::Given {
                        token: Some(token),
                        ..super::super::Given::default()
                    },
                )
            });
            let token = hubbed.token.clone();
            let start_of = session_start("coordinator");
            let answer = hubbed.ask(
                "POST",
                "/hooks/claude-code",
                &token,
                &[],
                start_of.as_bytes(),
            );
            assert_eq!(answer.status, 200);
            let id = ExternalId::from_reported("coordinator").expect("an external id");
            let (run, agent, session) = hubbed
                .hub
                .tree()
                .session_of(&harness(), &id)
                .expect("the tree holds the session that the person started");
            let placed = Placed {
                node: hubbed.hub.installation.node,
                run,
                agent,
                session,
                turn: the_turn(),
            };
            *asked.lock().expect("the session to ask of") = Some(session);
            // Each worker's hook is stamped at `second`, as the daemon answers what stands as of
            // the time of the input: the second after the calls and the requests of the test.
            let post = |hubbed: &mut super::super::testing::Hubbed, second: u64, worker: &str| {
                let hook = super::worker("SubagentStart", "coordinator", worker, "Explore");
                let at = start().checked_add(seconds(second)).expect("a time");
                let stamp = format!("{}.{}", at.unix_millis(), format!("{second:02}").repeat(16));
                let stamped = [(super::super::super::stamp::STAMP, stamp.as_str())];
                let answer = hubbed.ask(
                    "POST",
                    "/hooks/claude-code",
                    &token,
                    &stamped,
                    hook.as_bytes(),
                );
                assert_eq!(answer.status, 200);
            };
            post(&mut hubbed, 0, "a1");
            hubbed
                .hub
                .grow(calls_and_requests(placed))
                .expect("the log grows");
            post(&mut hubbed, 5, "a2");
            post(&mut hubbed, 2, "a3");
            let id = |text: &str| ExternalId::from_reported(text).expect("an external id");
            let call = OpenCall::new(Some(id("toolu_01")), id("Bash"), placed.agent, placed.turn);
            assert_eq!(
                *told.lock().expect("the notes"),
                vec![
                    (Standing::default(), Vec::new()),
                    (left_standing(placed), left_ended(placed)),
                    (Standing::new(vec![call], Vec::new()), left_ended(placed)),
                ],
                "nothing stands at the start, and the call and the request of Bash stand after, \
                 beside the end of the turn; an input from before the request is told the call \
                 alone"
            );
        }

        /// The writer's view of what stands open starts from the projections of the hub, as its
        /// view of the tree does: the first hook after a start is told what the log held before
        /// the start, and the writer reads no log for it.
        #[test]
        fn the_writers_view_of_what_stands_open_starts_from_the_projections() {
            let at = start();
            let placed = Placed {
                node: NodeId::new(at, [1; RANDOM_BYTES]),
                run: RunId::new(at, [2; RANDOM_BYTES]),
                agent: AgentId::new(at, [3; RANDOM_BYTES]),
                session: SessionId::new(at, [4; RANDOM_BYTES]),
                turn: TurnId::new(at, [5; RANDOM_BYTES]),
            };
            let hubbed = super::super::testing::hub_with(7, move |mut parts, token| {
                parts
                    .store
                    .append(calls_and_requests(placed))
                    .expect("the store takes the events");
                Hub::with(
                    parts,
                    super::super::Given {
                        token: Some(token),
                        ..super::super::Given::default()
                    },
                )
            });
            let viewed = hubbed
                .hub
                .viewed
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            assert_eq!(viewed.open.standing(placed.session), left_standing(placed));
            assert!(viewed.at.is_some(), "the views stand at one position");
        }

        /// The end of a turn leaves nothing of it in what stands open but its ends, which the
        /// daemon tells an adapter alike in both views, and the end of its session nothing of the
        /// session but the time of the end, in the projection of the hub and in the writer's view
        /// alike, which takes the events of a job at the start of the next (`open.rs`, What it
        /// forgets).
        #[test]
        fn the_ends_of_a_turn_and_of_its_session_leave_nothing_of_them_in_either_view() {
            let mut hubbed = super::super::testing::hub_with(7, |mut parts, token| {
                parts.adapters = vec![Arc::new(super::super::closer::Closer::new())];
                Hub::with(
                    parts,
                    super::super::Given {
                        token: Some(token),
                        ..super::super::Given::default()
                    },
                )
            });
            let token = hubbed.token.clone();
            // Each hook after the calls of the test is stamped a second later than the one before.
            let post = |hubbed: &mut super::super::testing::Hubbed, second: u64, hook: &str| {
                let at = start().checked_add(seconds(second)).expect("a time");
                let stamp = format!("{}.{}", at.unix_millis(), "0".repeat(32));
                let stamped = [(super::super::super::stamp::STAMP, stamp.as_str())];
                let answer = hubbed.ask(
                    "POST",
                    "/hooks/claude-code",
                    &token,
                    &stamped,
                    hook.as_bytes(),
                );
                assert_eq!(answer.status, 200, "{hook}");
            };
            post(&mut hubbed, 0, &session_start("coordinator"));
            let id = ExternalId::from_reported("coordinator").expect("an external id");
            let (run, agent, session) = hubbed
                .hub
                .tree()
                .session_of(&harness(), &id)
                .expect("the tree holds the session that the person started");
            let prompt = ExternalId::from_reported("p1").expect("an external id");
            let placed = Placed {
                node: hubbed.hub.installation.node,
                run,
                agent,
                session,
                turn: TurnId::derived(session, &prompt),
            };
            hubbed
                .hub
                .grow(calls_and_requests(placed))
                .expect("the log grows");
            let writers = |hubbed: &super::super::testing::Hubbed| {
                hubbed
                    .hub
                    .viewed
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .open
                    .clone()
            };
            let projected = |hubbed: &super::super::testing::Hubbed| {
                super::super::one_of::<super::super::Outstanding>(&hubbed.hub.projections()).clone()
            };
            assert_eq!(projected(&hubbed).standing(session), left_standing(placed));
            post(
                &mut hubbed,
                10,
                r#"{"hook_event_name":"Stop","session_id":"coordinator","prompt_id":"p1"}"#,
            );
            let mut ends = left_ended(placed);
            let at = start().checked_add(seconds(10)).expect("a time");
            ends.extend(
                left_ended(placed)
                    .into_iter()
                    .map(|ended| EndedTurn::new(ended.agent, TurnEnd { at, ..ended.end })),
            );
            let turn_left = |view: &super::super::Outstanding| {
                assert!(
                    view.keeps_nothing_but_the_ends_of(session, placed.turn),
                    "the turn that ended is dropped: {view:#?}"
                );
                assert_eq!(
                    view.turn_ends(session, placed.turn),
                    ends,
                    "both ends of the turn are told"
                );
            };
            turn_left(&projected(&hubbed));
            post(
                &mut hubbed,
                11,
                r#"{"hook_event_name":"SessionEnd","session_id":"coordinator","prompt_id":"p1","reason":"prompt_input_exit"}"#,
            );
            turn_left(&writers(&hubbed));
            let session_left = |view: &super::super::Outstanding| {
                assert!(
                    view.keeps_nothing_but_the_end_of(session),
                    "the session that ended is dropped: {view:#?}"
                );
                assert!(
                    view.turn_ends(session, placed.turn).is_empty(),
                    "the ends of its turns go with the session"
                );
            };
            session_left(&projected(&hubbed));
            post(&mut hubbed, 12, &session_start("another"));
            session_left(&writers(&hubbed));
            assert_eq!(writers(&hubbed), projected(&hubbed), "the two views agree");
        }

        /// A turn that goes on after its end, as where a hook of the person's keeps its agent going
        /// at `Stop`, gets a second end, which closes the call that came between the two: what
        /// stands open keeps what came after the first end (`open.rs`, What it forgets), and the
        /// second `Stop` refuses the call that it finds standing.
        #[test]
        fn a_call_between_two_ends_of_a_turn_is_closed_by_the_second() {
            let mut hubbed = super::super::testing::hub_with(7, |mut parts, token| {
                parts.adapters = vec![Arc::new(super::super::closer::Closer::new())];
                Hub::with(
                    parts,
                    super::super::Given {
                        token: Some(token),
                        ..super::super::Given::default()
                    },
                )
            });
            let token = hubbed.token.clone();
            // Each hook is stamped a second later than the one before, in the order of the harness.
            let post = |hubbed: &mut super::super::testing::Hubbed, second: u64, hook: &str| {
                let at = start().checked_add(seconds(second)).expect("a time");
                let stamp = format!("{}.{}", at.unix_millis(), "0".repeat(32));
                let stamped = [(super::super::super::stamp::STAMP, stamp.as_str())];
                let answer = hubbed.ask(
                    "POST",
                    "/hooks/claude-code",
                    &token,
                    &stamped,
                    hook.as_bytes(),
                );
                assert_eq!(answer.status, 200, "{hook}");
            };
            let stop = r#"{"hook_event_name":"Stop","session_id":"coordinator","prompt_id":"p1"}"#;
            post(&mut hubbed, 0, &session_start("coordinator"));
            post(&mut hubbed, 1, stop);
            post(
                &mut hubbed,
                2,
                r#"{"hook_event_name":"PreToolUse","session_id":"coordinator","prompt_id":"p1","tool_name":"Bash","tool_use_id":"toolu_01"}"#,
            );
            let id = ExternalId::from_reported("coordinator").expect("an external id");
            let (_, _, session) = hubbed
                .hub
                .tree()
                .session_of(&harness(), &id)
                .expect("the tree holds the session that the person started");
            let prompt = ExternalId::from_reported("p1").expect("an external id");
            let turn = TurnId::derived(session, &prompt);
            let projected = |hubbed: &super::super::testing::Hubbed| {
                super::super::one_of::<super::super::Outstanding>(&hubbed.hub.projections()).clone()
            };
            let calls: Vec<_> = projected(&hubbed)
                .standing(session)
                .calls
                .iter()
                .map(|call| (call.turn, call.tool.as_str().to_owned()))
                .collect();
            assert_eq!(
                calls,
                [(turn, "Bash".to_owned())],
                "the call after the first end stands"
            );
            post(&mut hubbed, 3, stop);
            let closings: Vec<String> = hubbed
                .texts()
                .into_iter()
                .filter(|text| {
                    (text.contains("\"kind\":\"tool.finished\"") && text.contains("\"refused\""))
                        || (text.contains("\"kind\":\"permission.decided\"")
                            && text.contains("\"deny\""))
                })
                .collect();
            assert_eq!(
                closings.len(),
                2,
                "the second end refuses the call between the two ends: {closings:#?}"
            );
            assert!(projected(&hubbed).standing(session).is_empty());
        }

        /// A first end of a turn that reaches the daemon after a later call of its turn, as a
        /// `Stop` that waited in the spool while a hook of the person's kept the agent going,
        /// closes nothing of that call: the daemon tells the adapter what stands as of the time of
        /// the input (`open.rs`). The later call ends `ok` with its `allow`, as in the order of
        /// the harness, and neither end refuses anything.
        #[test]
        fn a_late_end_of_a_turn_closes_nothing_of_a_later_call_of_its_turn() {
            let mut hubbed = super::super::testing::hub_with(7, |mut parts, token| {
                parts.adapters = vec![Arc::new(super::super::closer::Closer::new())];
                Hub::with(
                    parts,
                    super::super::Given {
                        token: Some(token),
                        ..super::super::Given::default()
                    },
                )
            });
            let token = hubbed.token.clone();
            // Each hook is stamped at the second at which the harness ran it, with a seed of its
            // own.
            let post = |hubbed: &mut super::super::testing::Hubbed, second: u64, hook: &str| {
                let at = start().checked_add(seconds(second)).expect("a time");
                let stamp = format!("{}.{}", at.unix_millis(), format!("{second:02}").repeat(16));
                let stamped = [(super::super::super::stamp::STAMP, stamp.as_str())];
                let answer = hubbed.ask(
                    "POST",
                    "/hooks/claude-code",
                    &token,
                    &stamped,
                    hook.as_bytes(),
                );
                assert_eq!(answer.status, 200, "{hook}");
            };
            let call = |point: &str, call: &str| {
                format!(
                    r#"{{"hook_event_name":"{point}","session_id":"coordinator","prompt_id":"p1","tool_name":"Bash","tool_use_id":"{call}","tool_input":{{}},"tool_response":{{}}}}"#
                )
            };
            let stop = r#"{"hook_event_name":"Stop","session_id":"coordinator","prompt_id":"p1"}"#;
            post(&mut hubbed, 0, &session_start("coordinator"));
            post(&mut hubbed, 1, &call("PreToolUse", "toolu_01"));
            post(&mut hubbed, 2, &call("PostToolUse", "toolu_01"));
            // The harness ran the first Stop at 3; it reaches the daemon after the next call.
            post(&mut hubbed, 4, &call("PreToolUse", "toolu_02"));
            post(&mut hubbed, 3, stop);
            post(&mut hubbed, 5, &call("PostToolUse", "toolu_02"));
            post(&mut hubbed, 6, stop);
            let mut of_the_call: Vec<(String, String)> = hubbed
                .texts()
                .iter()
                .filter_map(|text| {
                    let event: serde_json::Value =
                        serde_json::from_str(text).expect("an event of the log reads");
                    let data = &event["data"];
                    (data["harness_id"] == "toolu_02").then(|| {
                        let word = data["outcome"]
                            .as_str()
                            .or_else(|| data["verdict"].as_str());
                        (
                            event["kind"].as_str().unwrap_or_default().to_owned(),
                            word.unwrap_or_default().to_owned(),
                        )
                    })
                })
                .collect();
            of_the_call.sort();
            let pair = |kind: &str, word: &str| (kind.to_owned(), word.to_owned());
            assert_eq!(
                of_the_call,
                [
                    pair("permission.decided", "allow"),
                    pair("tool.called", ""),
                    pair("tool.finished", "ok"),
                ],
                "the call after the first end ran, and the late first end refused it not"
            );
            let refusals = hubbed
                .texts()
                .iter()
                .filter(|text| text.contains("\"refused\"") || text.contains("\"deny\""))
                .count();
            assert_eq!(refusals, 0, "neither end refuses a call that ran");
        }

        /// A stand-in for the adapter of the tests that closes (`closer.rs`), which at the point
        /// `Drawn` asks the ends of the turn of its input in the session `s1`, draws one id for
        /// each end that it is told and one more, and writes the start of the session `s2` with a
        /// request of a permission in it under the last id that it drew: an adapter whose made ids
        /// depend on the ends that it is told.
        struct Drawing(super::super::closer::Closer);

        impl Adapter for Drawing {
            fn declaration(&self) -> &Declaration {
                self.0.declaration()
            }

            fn observe(&self, input: Input<'_>, cx: &Cx<'_>) -> Result<Observed, ObserveError> {
                let point: serde_json::Value =
                    serde_json::from_slice(input.bytes).unwrap_or_default();
                if point["hook_event_name"] != "Drawn" {
                    return self.0.observe(input, cx);
                }
                let id = |text: &str| ExternalId::from_reported(text).expect("an external id");
                let declaration = self.declaration();
                let tree = |session: &str| {
                    hive_adapter::Tree::by_hand(
                        &declaration.harness,
                        declaration.session_ids,
                        cx.node,
                        &id(session),
                    )
                };
                let first = tree("s1");
                let told = cx
                    .known
                    .turn_ends(first.session, TurnId::derived(first.session, &id("p1")));
                let mut made = None;
                for _ in 0..=told.len() {
                    made = draw(cx.clock, cx.entropy)
                        .ok()
                        .map(|drawn| drawn.id(EventId::new));
                }
                let start = r#"{"hook_event_name":"SessionStart","session_id":"s2","cwd":"/work/shop","source":"startup"}"#;
                let mut observed = self
                    .0
                    .observe(Input::new(input.source, start.as_bytes()), cx)?;
                let other = tree("s2");
                let requested = permission::Requested {
                    harness_id: None,
                    tool: id("Bash"),
                    class: None,
                };
                let event = Event::new(EventFields {
                    id: made.expect("the source of the input draws"),
                    at: cx.clock.now(),
                    node: cx.node,
                    source: Source::Hook,
                    run: Some(other.run),
                    agent: Some(other.agent),
                    session: Some(other.session),
                    turn: Some(TurnId::derived(other.session, &id("p1"))),
                    actor: None,
                    data: requested.into(),
                })
                .expect("the request keeps the rules of its kind");
                observed.events.push(event);
                Ok(observed)
            }

            fn reply(&self, point: Point, answer: &RuleAnswer, tested: Option<&Tested>) -> Vec<u8> {
                self.0.reply(point, answer, tested)
            }

            fn control(&self) -> Option<&dyn Control> {
                self.0.control()
            }
        }

        /// An input that comes after an end of its turn that it was not told, and that opens
        /// nothing before that end, is observed again with every end told, and the ingest draws on
        /// from the sources of that observation: the ids that the adapter made, which depend on
        /// the ends that it was told, and those that the ingest made for the run that the input
        /// opens, are the draws of its stamp in their order, one source for both.
        #[test]
        fn an_input_observed_again_draws_its_ids_and_those_of_the_ingest_from_one_source() {
            let mut hubbed = super::super::testing::hub_with(7, |mut parts, token| {
                parts.adapters = vec![Arc::new(Drawing(super::super::closer::Closer::new()))];
                Hub::with(
                    parts,
                    super::super::Given {
                        token: Some(token),
                        ..super::super::Given::default()
                    },
                )
            });
            let token = hubbed.token.clone();
            // Each hook is stamped at the second at which the harness ran it, with a seed of its
            // own.
            let stamp_of = |second: u64| {
                let at = start().checked_add(seconds(second)).expect("a time");
                format!("{}.{}", at.unix_millis(), format!("{second:02}").repeat(16))
            };
            let mut post = |second: u64, hook: &str| {
                let stamp = stamp_of(second);
                let stamped = [(super::super::super::stamp::STAMP, stamp.as_str())];
                let answer = hubbed.ask(
                    "POST",
                    "/hooks/claude-code",
                    &token,
                    &stamped,
                    hook.as_bytes(),
                );
                assert_eq!(answer.status, 200, "{hook}");
            };
            post(0, &session_start("s1"));
            post(
                30,
                r#"{"hook_event_name":"Interrupt","session_id":"s1","prompt_id":"p1","reason":"stop"}"#,
            );
            post(
                20,
                r#"{"hook_event_name":"Drawn","session_id":"s1","prompt_id":"p1"}"#,
            );
            let stamp = super::super::super::stamp::Stamp::parse(&stamp_of(20))
                .expect("the stamp of the test reads");
            let (clock, entropy) = (SimulatedClock::new(start()), SeededEntropy::new(0));
            let sources = super::super::super::stamp::Sources::of(Some(stamp), &clock, &entropy);
            let drawn: Vec<String> = (0..3)
                .map(|_| {
                    draw(sources.clock(), sources.entropy())
                        .expect("a stamp draws")
                        .id(EventId::new)
                        .to_string()
                })
                .collect();
            let id_of = |kind: &str| {
                hubbed
                    .texts()
                    .iter()
                    .filter_map(|text| serde_json::from_str::<serde_json::Value>(text).ok())
                    .filter(|event| event["kind"] == kind)
                    .map(|event| event["id"].as_str().unwrap_or_default().to_owned())
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                id_of("permission.requested"),
                [drawn[1].clone()],
                "the adapter, told the end, drew two ids from the stamp"
            );
            assert_eq!(
                id_of("run.started")
                    .into_iter()
                    .filter(|id| *id == drawn[2])
                    .count(),
                1,
                "the ingest drew the start of the run of s2 next, from the same source: {:?}",
                id_of("run.started")
            );
        }

        /// Declarations that declare every folder of every node for one project: the files of a
        /// test, without a file system.
        struct Every(ProjectId);

        impl hive_store::ingest::attribute::Declarations for Every {
            fn declared(
                &self,
                _node: NodeId,
                _folder: &hive_core::place::Spelling,
            ) -> Option<ProjectId> {
                Some(self.0)
            }
        }

        /// A project of a test, named `name`, under `parent` or at the top.
        fn project(
            id: ProjectId,
            name: &str,
            parent: Option<ProjectId>,
        ) -> hive_core::spine::Project {
            hive_core::spine::Project::new(hive_core::spine::ProjectFields {
                id,
                name: name.parse().expect("a name of a project"),
                parent,
                sealed: false,
            })
            .expect("a project")
        }

        /// The id of a project of a test, by its byte.
        fn project_id(byte: u8) -> ProjectId {
            ProjectId::new(start(), [byte; hive_core::id::RANDOM_BYTES])
        }

        /// A hub on `clock` with the world `world`, whose adapter says the session of each input
        /// with [`FOLDER`] ([`Seeing`]), so that the ingest files the run of each session by the
        /// declarations of the hub.
        fn seeing(clock: &Arc<SimulatedClock>, world: World) -> (Hub<MemoryStore>, String) {
            let hubbed = super::super::testing::hub_with(7, |mut parts, token| {
                parts.adapters = vec![Arc::new(Seeing {
                    adapter: ClaudeCode::observing(),
                    told: Arc::default(),
                })];
                parts.clock = Arc::clone(clock) as _;
                Hub::with(
                    parts,
                    super::super::Given {
                        token: Some(token),
                        world,
                        ..super::super::Given::default()
                    },
                )
            });
            (hubbed.hub, hubbed.token)
        }

        /// A world whose project tree is `projects` from the start of the log.
        fn world_of(projects: Vec<hive_core::spine::Project>) -> World {
            World {
                projects: vec![(None, projects)],
                ..super::super::first_world()
            }
        }

        /// A run keeps the project that the files declared when it started: the hub hands each job
        /// the declarations that stand when the job is handed off (`Hub::declare`), and the ingest
        /// files a run once, as it opens it. A hook of the run after the files changed leaves it
        /// where it was, and a session that starts after the change is filed by the new files
        /// (B11's checklist, line 3).
        #[test]
        fn a_run_keeps_the_project_that_the_files_declared_when_it_started() {
            let clock = Arc::new(SimulatedClock::new(start()));
            let (shop, lab) = (project_id(0x31), project_id(0x32));
            let world = world_of(vec![project(shop, "shop", None), project(lab, "lab", None)]);
            let (mut hub, bearer) = seeing(&clock, world);
            hub.declare(Arc::new(Every(shop)));
            post(&mut hub, &bearer, &clock, &[session_start("first")]);
            hub.declare(Arc::new(Every(lab)));
            post(
                &mut hub,
                &bearer,
                &clock,
                &[
                    worker("SubagentStart", "first", "a1", "Explore"),
                    session_start("second"),
                ],
            );
            let runs: Page<RunView> = get!(&mut hub, &bearer, "/v1/runs");
            let filed: Vec<_> = runs
                .items
                .iter()
                .map(|view| (view.run.project, view.project_path.clone()))
                .collect();
            assert_eq!(
                filed,
                [(lab, "lab".to_owned()), (shop, "shop".to_owned())],
                "the newest run first: the second session under the new files, the first where it started"
            );
        }

        /// Checkouts of a test: each folder is below a checkout whose files declare it for one
        /// project, and each question is noted.
        struct Below {
            project: ProjectId,
            asked: std::sync::Mutex<Vec<String>>,
        }

        impl super::super::Checkouts for Below {
            fn below(
                &self,
                folder: &Folder,
            ) -> Option<Arc<dyn hive_store::ingest::attribute::Declarations>> {
                self.asked
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(folder.as_str().to_owned());
                Some(Arc::new(Every(self.project)))
            }

            fn policies(&self) -> Arc<dyn crate::daemon::router::Policies> {
                Arc::new(crate::daemon::router::NoPolicies)
            }
        }

        /// A session that starts below a checkout has its run filed by what the checkout declares,
        /// which the registry adds before the run is filed, where the files of the home declared
        /// nothing of it; a hook of a session that started asks no more.
        #[test]
        fn a_session_that_starts_below_a_checkout_is_filed_by_what_the_checkout_declares() {
            let clock = Arc::new(SimulatedClock::new(start()));
            let shop = project_id(0x51);
            let world = world_of(vec![project(shop, "shop", None)]);
            let (mut hub, bearer) = seeing(&clock, world);
            let below = Arc::new(Below {
                project: shop,
                asked: std::sync::Mutex::new(Vec::new()),
            });
            hub.watch_checkouts(Arc::clone(&below) as _);
            post(&mut hub, &bearer, &clock, &[session_start("first")]);
            post(
                &mut hub,
                &bearer,
                &clock,
                &[worker("SubagentStart", "first", "a1", "Explore")],
            );
            let runs: Page<RunView> = get!(&mut hub, &bearer, "/v1/runs");
            let filed: Vec<_> = runs.items.iter().map(|view| view.run.project).collect();
            assert_eq!(
                filed,
                [shop],
                "the run is filed under the project that the checkout declares"
            );
            assert_eq!(
                *below.asked.lock().expect("the questions"),
                [FOLDER.to_owned()],
                "the folder of the session is asked once, as the session starts"
            );
        }

        /// Files in memory whose next listing, or the next listing of a folder at or below a
        /// folder, once the test holds it, waits until the test lets it go, as a listing of a share
        /// that does not answer: it says that it is held, and goes on once the test sends on its
        /// channel or drops it. Every other listing goes on at once, and what stands at a path is
        /// asked of the memory and never held.
        #[derive(Default)]
        struct Slow {
            memory: hive_registry::file::Memory,
            hold: std::sync::Mutex<Option<Hold>>,
        }

        /// A listing that is held: the folder at or below which it is, where it is not the next
        /// one, the channel on which it says so, and the one that lets it go.
        struct Hold {
            below: Option<std::path::PathBuf>,
            held: mpsc::Sender<()>,
            go: mpsc::Receiver<()>,
        }

        impl Slow {
            /// Holds the next listing, and gives the channel on which it says that it is held and
            /// the one that lets it go.
            fn hold_next(&self) -> (mpsc::Receiver<()>, mpsc::Sender<()>) {
                self.hold(None)
            }

            /// Holds the next listing of a folder at or below `folder`, as [`Slow::hold_next`]
            /// does.
            fn hold_below(&self, folder: &str) -> (mpsc::Receiver<()>, mpsc::Sender<()>) {
                self.hold(Some(std::path::PathBuf::from(folder)))
            }

            fn hold(
                &self,
                below: Option<std::path::PathBuf>,
            ) -> (mpsc::Receiver<()>, mpsc::Sender<()>) {
                let (held, is_held) = mpsc::channel();
                let (go, goes) = mpsc::channel();
                *self
                    .hold
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Hold {
                    below,
                    held,
                    go: goes,
                });
                (is_held, go)
            }
        }

        impl hive_registry::file::Files for Slow {
            fn items(
                &self,
                folder: &std::path::Path,
            ) -> std::io::Result<Vec<hive_registry::file::Item>> {
                let hold = {
                    let mut hold = self
                        .hold
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    let holds = hold.as_ref().is_some_and(|hold| {
                        hold.below
                            .as_ref()
                            .is_none_or(|below| folder.starts_with(below))
                    });
                    if holds { hold.take() } else { None }
                };
                if let Some(hold) = hold {
                    let _ = hold.held.send(());
                    let _ = hold.go.recv();
                }
                self.memory.items(folder)
            }

            fn stamp(
                &self,
                file: &std::path::Path,
            ) -> std::io::Result<Option<hive_registry::file::Stamp>> {
                self.memory.stamp(file)
            }

            fn read(&self, file: &std::path::Path) -> std::io::Result<Vec<u8>> {
                self.memory.read(file)
            }

            fn canonical(&self, path: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
                self.memory.canonical(path)
            }

            fn standing(
                &self,
                path: &std::path::Path,
            ) -> std::io::Result<hive_registry::file::Standing> {
                self.memory.standing(path)
            }
        }

        /// The home of the registry of [`beside_a_checkout`].
        const HOME_OF_THE_REGISTRY: &str = "/hive-home";

        /// A hub whose sessions start in a checkout that no root names yet, and the registry that
        /// it asks of the checkouts (`defined.rs`, A checkout that a session starts in).
        struct Beside {
            hub: Hub<MemoryStore>,
            bearer: String,
            /// The files of the registry, in memory: the checkout [`FOLDER`], whose
            /// `.hive/project.toml` declares the project `clone`, and nothing in the home.
            files: Arc<Slow>,
            /// The registry over the home [`HOME_OF_THE_REGISTRY`], loaded.
            watching: crate::daemon::defined::Watching,
            /// The project that the checkout declares, which the world of the hub holds.
            clone: ProjectId,
        }

        /// A hub on `clock` that files the run of each session by what the files declare, as
        /// [`seeing`] does, with its registry, as [`Beside`] says.
        fn beside_a_checkout(clock: &Arc<SimulatedClock>) -> Beside {
            let clone = project_id(0x61);
            let (mut hub, bearer) = seeing(clock, world_of(vec![project(clone, "clone", None)]));
            let files = Arc::new(Slow::default());
            files.memory.write(
                &std::path::Path::new(FOLDER)
                    .join(".hive")
                    .join("project.toml"),
                format!("id = \"{clone}\"\nname = \"clone\"\n").as_bytes(),
            );
            let ids = Home {
                node: hub.installation.node,
                person: hub.installation.person,
                unfiled: project_id(0x62),
            };
            let watching = crate::daemon::defined::Watching::load(
                std::path::Path::new(HOME_OF_THE_REGISTRY),
                ids,
                Arc::clone(clock) as _,
                Arc::clone(&files) as _,
                Arc::new(hive_store::ingest::places::Unresolved),
                None,
            );
            hub.watch_checkouts(watching.checkouts(None));
            Beside {
                hub,
                bearer,
                files,
                watching,
                clone,
            }
        }

        /// The project of each run that the hub holds.
        fn projects_of_runs(hub: &mut Hub<MemoryStore>, bearer: &str) -> Vec<ProjectId> {
            let runs: Page<RunView> = get!(hub, bearer, "/v1/runs");
            runs.items.iter().map(|view| view.run.project).collect()
        }

        /// Whether the world that the hub takes from a scan holds the project `id`.
        fn holds(defined: &crate::daemon::defined::Defined, id: ProjectId) -> bool {
            defined
                .world
                .projects
                .iter()
                .flat_map(|(_, tree)| tree)
                .any(|project| project.id == id)
        }

        /// A hub on `clock` over `world` whose adapter says the folder that each input names.
        fn reporting(clock: &Arc<SimulatedClock>, world: World) -> (Hub<MemoryStore>, String) {
            let hubbed = super::super::testing::hub_with(7, |mut parts, token| {
                parts.adapters = vec![Arc::new(ClaudeCode::observing())];
                parts.clock = Arc::clone(clock) as _;
                let given = super::super::Given {
                    token: Some(token),
                    world,
                    ..super::super::Given::default()
                };
                Hub::with(parts, given)
            });
            (hubbed.hub, hubbed.token)
        }

        /// The folder that a hook reports is asked for as it is, on a share or a machine of the network
        /// too: a program works there already.
        #[test]
        fn the_folder_of_a_hook_is_asked_for_as_it_is_on_a_share_too() {
            use super::super::testing::Noted;
            use hive_core::place::System;
            for (system, cwd) in [
                (System::Windows, r"\\cedar\work\shop"),
                (System::Linux, "/net/cedar/shop"),
            ] {
                let clock = Arc::new(SimulatedClock::new(start()));
                let (mut hub, bearer) = reporting(&clock, world_of(Vec::new()));
                let places = Arc::new(Noted::new(system, &[]));
                hub.resolve_on(Arc::clone(&places) as _);
                let cwd_as_json = serde_json::to_string(cwd).expect("a text");
                let hook = format!(
                    r#"{{"hook_event_name":"SessionStart","session_id":"new","cwd":{cwd_as_json},"source":"startup"}}"#
                );
                post(&mut hub, &bearer, &clock, &[hook]);
                assert_eq!(places.asked(), [cwd], "asked for once, and as it is");
                let resolved = format!(r#""resolved":{cwd_as_json}"#);
                let texts = texts(&hub);
                let mut recorded = texts
                    .iter()
                    .filter(|text| text.contains("workspace.recorded"));
                assert!(
                    recorded.any(|text| text.contains(&resolved)),
                    "{cwd} is recorded as it resolved: {texts:?}"
                );
            }
        }

        /// The shadow decision after a restart of a session that a hook started in a checkout whose
        /// workspace a transcript named first, while the folder was there or (`late`) while it was not:
        /// it is made by the files of the checkout either way. The run of the transcript was filed
        /// before the folder came back, so there it stays with the unfiled work.
        #[test]
        fn a_session_in_a_folder_that_came_back_is_decided_by_its_files_after_a_restart() {
            for late in [false, true] {
                let home = TestHome::new("shadow-late").expect("a home of the test");
                let clone = home.folder().join("clone");
                let id = project_id(0x61);
                let make = || {
                    let hive = clone.join(".hive");
                    std::fs::create_dir_all(&hive).expect("a checkout");
                    let text = format!("id = \"{id}\"\nname = \"clone\"\n");
                    std::fs::write(hive.join("project.toml"), text).expect("a file");
                    std::fs::write(hive.join("router.toml"), "[default]\ntier = \"fast\"\n")
                        .expect("a file");
                };
                if !late {
                    make();
                }
                let cwd = serde_json::to_string(&clone.display().to_string()).expect("a text");
                let clock = Arc::new(SimulatedClock::new(start()));
                let begun = || {
                    let world = world_of(vec![project(id, "clone", None)]);
                    let (mut hub, bearer) = reporting(&clock, world);
                    let ids = Home {
                        node: hub.installation.node,
                        person: hub.installation.person,
                        unfiled: hub.ingest.home().unfiled,
                    };
                    let watching = crate::daemon::defined::Watching::load(
                        &home.folder().join("hive-home"),
                        ids,
                        Arc::clone(&clock) as _,
                        Arc::new(hive_registry::file::Disk),
                        Arc::new(hive_store::ingest::places::Disk),
                        None,
                    );
                    hub.watch_checkouts(watching.checkouts(None));
                    (hub, bearer)
                };
                let (mut hub, bearer) = begun();
                let line = format!(
                    r#"{{"type":"user","uuid":"019af463-8f9b-7001-8203-040506070801","parentUuid":null,"isSidechain":false,"sessionId":"019af463-8f9b-7001-8203-040506070802","timestamp":"2029-12-31T00:00:00.000Z","cwd":{cwd},"version":"2.1.0","message":{{"role":"user","content":"go"}}}}"#
                );
                let beside = Folder::new(home.folder().display().to_string()).expect("a folder");
                let handing = crate::daemon::served::Handing {
                    harness: "claude-code".to_owned(),
                    source: hive_core::event::Source::TranscriptImport,
                    bytes: format!("{line}\n").into_bytes(),
                    file: Some(beside),
                    resume: None,
                    adding: Box::new(|_| Ok(Vec::new())),
                };
                let reading = hub.doors().read(&handing.bytes);
                let (waiting, _) = hub.hand(handing, reading).expect("the part is taken");
                hub.written(waiting.kept_now()).expect("the part is kept");
                make();
                let hook = format!(
                    r#"{{"hook_event_name":"SessionStart","session_id":"new","cwd":{cwd},"source":"startup"}}"#
                );
                post(&mut hub, &bearer, &clock, &[hook]);
                let before = texts(&hub);
                let events = |texts: &[String], kind: &str| -> Vec<serde_json::Value> {
                    let read = |text: &String| {
                        serde_json::from_str(text).expect("an event of the log reads")
                    };
                    let events = texts.iter().map(read);
                    events
                        .filter(|event: &serde_json::Value| event["kind"] == kind)
                        .collect()
                };
                assert!(
                    events(&before, "placement.decided").is_empty(),
                    "late: {late}"
                );
                let runs = events(&before, "run.started");
                let filed = |event: &serde_json::Value| {
                    let run = runs.iter().find(|run| run["run"] == event["run"]);
                    run.expect("its run")["data"]["project"] == id.to_string()
                };

                let (mut hub, _bearer) = begun();
                hub.grow(before).unwrap_or_else(|_| panic!("the log grows"));
                let waiting = hub.decide_shadow().expect("a pass");
                let _ = hub.written(waiting.kept_now());
                let mut made: Vec<(bool, String)> = events(&texts(&hub), "placement.decided")
                    .iter()
                    .map(|event| {
                        let tier = &event["data"]["placement"]["tier"];
                        (filed(event), tier.as_str().unwrap_or_default().to_owned())
                    })
                    .collect();
                made.sort();
                let of_the_transcript = if late {
                    (false, "standard".to_owned())
                } else {
                    (true, "fast".to_owned())
                };
                assert_eq!(
                    made,
                    [of_the_transcript, (true, "fast".to_owned())],
                    "late: {late}: whether its run is filed under the project, and its tier: look at Asks::ask in router.rs"
                );
            }
        }

        /// The log shows the folder of the checkout without a value of the vault. After a restart its
        /// session is decided by no other files than its own, once a hook named the folder.
        #[test]
        fn a_session_in_a_folder_that_holds_a_value_is_decided_by_its_files_after_a_restart() {
            for by_link in [false, true] {
                for overtakes in [false, true] {
                    decided_after_a_restart(by_link, overtakes);
                }
            }
        }

        /// The session of the test above names its folder as it is, or by a link above it. Where the pass `overtakes`,
        /// it is handed over while the hook that names the folder still waits for the writer, so that nobody asked the
        /// disk before it where the folder leads. No file changes meanwhile.
        fn decided_after_a_restart(by_link: bool, overtakes: bool) {
            use hive_store::ingest::places::{Disk, Resolve as _};

            use crate::daemon::keep::testing::Holding;
            use crate::daemon::placing::world::links;
            use crate::sanitizer::tests::{HANDLE, guarding};
            let home = TestHome::new("shadow-came").expect("a home of the test");
            let above = home.folder().join("above");
            std::fs::create_dir_all(&above).expect("a folder");
            let named = if by_link {
                let link = home.folder().join("link");
                links(&above, &link);
                link
            } else {
                above
            };
            let clone = named.join("planted-value-02").join("clone");
            let hive = clone.join(".hive");
            std::fs::create_dir_all(&hive).expect("a checkout");
            let id = project_id(0x61);
            let text = format!("id = \"{id}\"\nname = \"clone\"\n");
            std::fs::write(hive.join("project.toml"), text).expect("a file");
            let tier = "[default]\ntier = \"fast\"\n";
            std::fs::write(hive.join("router.toml"), tier).expect("a file");
            let clock = Arc::new(SimulatedClock::new(start()));
            let world = || world_of(vec![project(id, "clone", None)]);
            let begun = || {
                let (mut hub, bearer) = reporting(&clock, world());
                let (sanitizer, told, _) = guarding();
                told.guards(&[(HANDLE, "planted-value-02")]);
                sanitizer.ready();
                hub.guard = Some(sanitizer);
                let ids = Home {
                    node: hub.installation.node,
                    person: hub.installation.person,
                    unfiled: project_id(0x62),
                };
                let watching = crate::daemon::defined::Watching::load(
                    &home.folder().join("hive-home"),
                    ids,
                    Arc::clone(&clock) as _,
                    Arc::new(hive_registry::file::Disk),
                    Arc::new(hive_store::ingest::places::Disk),
                    None,
                );
                hub.watch_checkouts(watching.checkouts(None));
                (hub, bearer)
            };
            let hook = |event: &str| {
                serde_json::json!({
                    "hook_event_name": event,
                    "session_id": "one",
                    "cwd": clone,
                    "source": "startup",
                    "prompt": "go",
                })
                .to_string()
            };
            let (mut hub, bearer) = begun();
            post(&mut hub, &bearer, &clock, &[hook("SessionStart")]);
            let before = texts(&hub);
            assert!(before.iter().all(|text| !text.contains("planted")));

            let (mut hub, bearer) = begun();
            hub.grow(before).unwrap_or_else(|_| panic!("the log grows"));
            let decided = |hub: &Hub<MemoryStore>| {
                let texts = texts(hub);
                let decided = texts
                    .iter()
                    .filter(|text| text.contains("placement.decided"));
                let fast = decided
                    .clone()
                    .filter(|text| text.contains(r#""tier":"fast""#));
                (decided.count(), fast.count())
            };
            let passes = |hub: &mut Hub<MemoryStore>| {
                if let Some(door) = hub.leads_ahead() {
                    door.leads();
                }
                let waiting = hub.decide_shadow().expect("a pass");
                let _ = hub.written(waiting.kept_now());
                decided(hub)
            };
            let case = format!(
                "by a link: {by_link}, overtakes: {overtakes}: look at `decisions` in router.rs"
            );
            assert_eq!(passes(&mut hub), (0, 0), "nobody named the folder, {case}");
            let _running =
                overtakes.then(|| hub.hand_over(Holding::start).expect("the writer starts"));
            if overtakes {
                let (release, released) = mpsc::channel::<()>();
                let before = hub.write(Box::new(move |_| {
                    let _ = released.recv();
                    Ok(())
                }));
                let before = before.expect("the writer takes the job");
                let (body, host) = (hook("UserPromptSubmit"), host());
                let served = hub.serve(&Request {
                    method: "POST",
                    path: "/hooks/claude-code",
                    query: "",
                    headers: &[("Host", &host), ("Authorization", &bearer)],
                    body: body.as_bytes(),
                });
                let Served::Waits(named) = served else {
                    panic!("the hook is no job, {case}");
                };
                assert!(hub.leads_ahead().is_none(), "the hook ran, {case}");
                let pass = hub.decide_shadow().expect("a pass");
                drop(release);
                let _ = hub.written(before.kept_now());
                assert_eq!(hub.answer_kept(named.kept_now()).status, 200, "{case}");
                let _ = hub.written(pass.kept_now());
                // The folder of the test may lie behind a link itself, by the temp folder of the machine. Where no link
                // is on its way, the text of the hook alone tells it.
                let at = Folder::new(clone.display().to_string()).expect("a folder");
                let is_itself = Disk.resolve(&at).resolved.as_ref() == Some(&at);
                if by_link || is_itself {
                    let of_the_pass = if by_link { (0, 0) } else { (1, 1) };
                    assert_eq!(decided(&hub), of_the_pass, "{case}");
                }
            } else {
                post(&mut hub, &bearer, &clock, &[hook("UserPromptSubmit")]);
            }
            assert_eq!(passes(&mut hub), (1, 1), "{case}");
        }

        /// A scan of the definition files whose listing is held, as on a share that does not
        /// answer, holds no answer to a hook (`defined.rs`, The scan): a session that starts in a
        /// checkout while the scan waits has the checkout added, its run filed by what the
        /// checkout declares, and its hook answered, before the listing goes on. The scan, which
        /// read against the snapshot before the checkout, then gives the hub the world with it.
        #[test]
        fn a_scan_held_in_its_listing_does_not_hold_the_answer_to_a_hook() {
            let clock = Arc::new(SimulatedClock::new(start()));
            let Beside {
                mut hub,
                bearer,
                files,
                mut watching,
                clone,
            } = beside_a_checkout(&clock);
            let (held, go) = files.hold_next();
            let (hub_of_the_hook, bearer_of_the_hook) = (&mut hub, &bearer);
            let scanned = std::thread::scope(|scope| {
                let scanning = scope.spawn(|| watching.scan());
                let listed = held.recv_timeout(WAIT);
                let (said, answered) = mpsc::channel();
                if listed.is_ok() {
                    scope.spawn(move || {
                        let answer = ask(
                            hub_of_the_hook,
                            bearer_of_the_hook,
                            "POST",
                            "/hooks/claude-code",
                            &session_start("first"),
                        );
                        let _ = said.send(answer);
                    });
                }
                let answer = answered.recv_timeout(WAIT);
                drop(go);
                listed.unwrap_or_else(|_| panic!("the scan lists the home within {WAIT:?}"));
                let (status, body) = answer.unwrap_or_else(|_| {
                    panic!("the answer to a hook waited for a scan whose listing was held")
                });
                assert_eq!((status, body.as_slice()), (200, &b""[..]));
                scanning
                    .join()
                    .unwrap_or_else(|_| panic!("the scan ends once its listing goes on"))
            });
            assert_eq!(
                projects_of_runs(&mut hub, &bearer),
                [clone],
                "the run is filed under the project that the checkout declares"
            );
            let (defined, said) =
                scanned.expect("the scan gives the hub the world with the checkout");
            assert!(said.contains("1 checkouts"), "{said}");
            assert!(
                holds(&defined, clone),
                "the world that the hub takes holds the project of the checkout"
            );
        }

        /// A session that starts in a checkout that is not yet a root has its hook answered with
        /// no listing of the home (`defined.rs`, A checkout that a session starts in): while the
        /// next listing of a folder of the home is held, as on a share that does not answer, the
        /// hook is answered and its run filed under the project that the checkout declares, a
        /// reader of the registry is answered, and the home is never listed.
        #[test]
        fn a_listing_of_the_home_held_holds_no_hook_that_adds_its_checkout() {
            let clock = Arc::new(SimulatedClock::new(start()));
            let Beside {
                mut hub,
                bearer,
                files,
                watching,
                clone,
            } = beside_a_checkout(&clock);
            let (held, go) = files.hold_below(HOME_OF_THE_REGISTRY);
            let (hub_of_the_hook, bearer_of_the_hook, reader) = (&mut hub, &bearer, &watching);
            std::thread::scope(|scope| {
                let (said, answered) = mpsc::channel();
                scope.spawn(move || {
                    let answer = ask(
                        hub_of_the_hook,
                        bearer_of_the_hook,
                        "POST",
                        "/hooks/claude-code",
                        &session_start("first"),
                    );
                    let _ = said.send(answer);
                });
                let answer = answered.recv_timeout(WAIT);
                let (said, read) = mpsc::channel();
                scope.spawn(move || {
                    let _ = said.send((reader.due_in(), reader.said()));
                });
                let read = read.recv_timeout(WAIT);
                drop(go);
                let (status, body) = answer.unwrap_or_else(|_| {
                    panic!("the answer to a hook waited for a listing of the home that was held")
                });
                assert_eq!((status, body.as_slice()), (200, &b""[..]));
                read.unwrap_or_else(|_| {
                    panic!(
                        "a reader of the registry waited for a listing of the home that was held"
                    )
                });
            });
            assert!(
                held.try_recv().is_err(),
                "the job of the hook listed no folder of the home"
            );
            assert_eq!(
                projects_of_runs(&mut hub, &bearer),
                [clone],
                "the run is filed under the project that the checkout declares"
            );
        }

        /// A checkout whose own listing is held, as on a share that does not answer, holds no
        /// reader of the registry and no scan (`defined.rs`, A checkout that a session starts
        /// in): while the job of the hook of a session that starts in it waits in that listing,
        /// a reader of the registry is answered, and a scan runs to its end and finds nothing to
        /// give the hub. Once the listing goes on, the hook is answered, its run is filed under
        /// the project that the checkout declares, and the next scan gives the hub the world with
        /// that project.
        #[test]
        fn a_checkout_held_in_its_listing_holds_no_reader_of_the_registry_and_no_scan() {
            let clock = Arc::new(SimulatedClock::new(start()));
            let Beside {
                mut hub,
                bearer,
                files,
                mut watching,
                clone,
            } = beside_a_checkout(&clock);
            let (held, go) = files.hold_below(FOLDER);
            let (hub_of_the_hook, bearer_of_the_hook, reader) = (&mut hub, &bearer, &mut watching);
            let (status, body) = std::thread::scope(|scope| {
                let hook = scope.spawn(move || {
                    ask(
                        hub_of_the_hook,
                        bearer_of_the_hook,
                        "POST",
                        "/hooks/claude-code",
                        &session_start("first"),
                    )
                });
                let listed = held.recv_timeout(WAIT);
                let (said, read) = mpsc::channel();
                if listed.is_ok() {
                    scope.spawn(move || {
                        let due = reader.due_in();
                        let scanned = reader.scan().map(|(_, said)| said);
                        let _ = said.send((due, scanned));
                    });
                }
                let read = read.recv_timeout(WAIT);
                drop(go);
                listed.unwrap_or_else(|_| {
                    panic!("the job of the hook lists the checkout within {WAIT:?}")
                });
                let (_, scanned) = read.unwrap_or_else(|_| {
                    panic!(
                        "a reader of the registry, or a scan, waited for a checkout whose listing was held"
                    )
                });
                assert_eq!(
                    scanned, None,
                    "the scan beside the checkout finds nothing to give the hub"
                );
                hook.join()
                    .unwrap_or_else(|_| panic!("the hook is answered once the listing goes on"))
            });
            assert_eq!((status, body.as_slice()), (200, &b""[..]));
            assert_eq!(
                projects_of_runs(&mut hub, &bearer),
                [clone],
                "the run is filed under the project that the checkout declares"
            );
            let (defined, said) = watching
                .scan()
                .expect("the next scan gives the hub the world with the checkout");
            assert!(said.contains("1 checkouts"), "{said}");
            assert!(
                holds(&defined, clone),
                "the world that the hub takes holds the project of the checkout"
            );
        }

        /// The project tree at past positions stays in memory: where a scan moves a project, a read
        /// narrowed to a project judges each event by the tree that stood at its position. An event
        /// before the move, the last one included, is not under the new parent, and an event after
        /// it is.
        #[test]
        fn a_moved_project_judges_the_events_before_the_move_by_the_tree_that_stood() {
            let clock = Arc::new(SimulatedClock::new(start()));
            let (clients, shop) = (project_id(0x41), project_id(0x42));
            let before = world_of(vec![
                project(clients, "clients", None),
                project(shop, "shop", None),
            ]);
            let (mut hub, bearer) = seeing(&clock, before);
            hub.declare(Arc::new(Every(shop)));
            post(&mut hub, &bearer, &clock, &[session_start("first")]);
            let ids = |page: &serde_json::Value| -> Vec<String> {
                page["items"]
                    .as_array()
                    .expect("the items of a page")
                    .iter()
                    .filter(|item| !item["event"]["run"].is_null())
                    .map(|item| item["event"]["id"].as_str().expect("an id").to_owned())
                    .collect()
            };
            let first: serde_json::Value = get!(&mut hub, &bearer, "/v1/events?limit=1000");
            let (moved_from, scanned) = (ids(&first), hub.reached());
            assert!(!moved_from.is_empty(), "the first session opened a run");
            hub.define(
                world_of(vec![
                    project(clients, "clients", None),
                    project(shop, "shop", Some(clients)),
                ]),
                None,
            );
            hub.define(
                world_of(vec![
                    project(clients, "clients", None),
                    project(shop, "shop", Some(clients)),
                ]),
                None,
            );
            assert_eq!(
                hub.world.projects.len(),
                2,
                "a define that changes nothing adds no tree"
            );
            assert_eq!(
                hub.world.projects[1].0, scanned,
                "the move holds after the newest position reached"
            );
            post(
                &mut hub,
                &bearer,
                &clock,
                &[worker("SubagentStart", "first", "a1", "Explore")],
            );
            let every: serde_json::Value = get!(&mut hub, &bearer, "/v1/events?limit=1000");
            let after: Vec<String> = ids(&every)
                .into_iter()
                .filter(|id| !moved_from.contains(id))
                .collect();
            assert!(
                !after.is_empty(),
                "the worker's start is an event of the run"
            );
            let under: serde_json::Value = get!(
                &mut hub,
                &bearer,
                format!("/v1/events?limit=1000&installation=false&project={clients}")
            );
            assert_eq!(
                ids(&under),
                after,
                "only the events after the move are under the clients"
            );
            let shop_alone: serde_json::Value = get!(
                &mut hub,
                &bearer,
                format!("/v1/events?limit=1000&installation=false&project={shop}")
            );
            assert_eq!(
                ids(&shop_alone),
                ids(&every),
                "every event of the run is the shop's"
            );
        }

        /// The live stream that the hub of `on` serves for `query`.
        fn stream_of(on: &mut OnSqlite, query: &str) -> hive_api::server::stream::Stream {
            let host = host();
            match on.hub.serve(&Request {
                method: "GET",
                path: "/v1/events/live",
                query,
                headers: &[("Host", &host), ("Authorization", &on.bearer)],
                body: b"",
            }) {
                Served::Stream(stream) => stream,
                other => panic!("the hub serves a stream: {other:?}"),
            }
        }

        /// The cursors of the items that a live stream of `hub` gives on `reader` up to `newest`
        /// before it waits, its `left`s aside, and the cursor of its `caught_up` where it gave one.
        fn streamed(
            hub: &Hub<SqliteStore>,
            stream: &mut hive_api::server::stream::Stream,
            reader: &dyn Reader,
            newest: Option<hive_store::contract::Position>,
        ) -> (Vec<String>, Option<String>) {
            use hive_api::contract::live::{EventItem, Frame};
            use hive_api::server::stream::Next;
            let (mut items, mut caught) = (Vec::new(), None);
            loop {
                match hub
                    .next_of(stream, reader, newest.as_ref())
                    .expect("the log reads")
                {
                    Next::Frame(Frame::Event(item)) => {
                        if !matches!(item, EventItem::Left { .. }) {
                            items.push(item.cursor().as_str().to_owned());
                        }
                    }
                    Next::Frame(Frame::CaughtUp(up)) => {
                        caught = Some(up.cursor.as_str().to_owned());
                    }
                    Next::Frame(_) => {}
                    Next::Wait => return (items, caught),
                }
            }
        }

        /// The cursors of the items of the page of the events of `on` that `query` asks for, its
        /// `left`s aside, and the cursor of the page.
        fn page_of(on: &mut OnSqlite, query: &str) -> (Vec<String>, String) {
            let host = host();
            let answer = on.hub.handle(&Request {
                method: "GET",
                path: "/v1/events",
                query,
                headers: &[("Host", &host), ("Authorization", &on.bearer)],
                body: b"",
            });
            assert_eq!(
                answer.status,
                200,
                "{}",
                String::from_utf8_lossy(&answer.body)
            );
            let page: serde_json::Value = serde_json::from_slice(&answer.body).expect("a page");
            let items = page["items"]
                .as_array()
                .expect("the items of a page")
                .iter()
                .filter(|item| item["state"] != "left")
                .map(|item| item["cursor"].as_str().expect("a cursor").to_owned())
                .collect();
            let cursor = page["cursor"].as_str().expect("a cursor").to_owned();
            (items, cursor)
        }

        /// A live stream reads the log no further than the views of the hub reflect. A stream
        /// narrowed to the project for unfiled work alone, opened between the commit of the hook of
        /// a new session and the catch up of the views, gives none of the new run's events and
        /// names where the views stand in its `caught_up`; once the views took the run, it gives
        /// every event of it, as a page after its cursor does. A stream that read past the views
        /// judged those events as events of no project, passed them by, and stood past them.
        #[test]
        fn a_narrowed_stream_reads_no_further_than_the_views_and_loses_no_event_of_a_new_run() {
            let clock = Arc::new(SimulatedClock::new(start()));
            let mut on = OnSqlite::new("past-the-views", &clock);
            let Served::Waits(first) = on.post(&session_start("first")) else {
                panic!("the hook goes to the writer");
            };
            assert_eq!(on.hub.answer_kept(first.kept_now()).status, 200);
            clock.advance(seconds(1));
            let unfiled = on.hub.projects[0].id;
            let before = on.hub.cursor_at(on.hub.reached().as_ref());
            let Served::Waits(second) = on.post(&session_start("second")) else {
                panic!("the hook goes to the writer");
            };
            // The writer committed the batch of the second hook, and the views have not taken it.
            let kept = second.kept_now();
            let query = format!(
                "project={unfiled}&installation=false&after={}",
                before.as_str()
            );
            let mut stream = stream_of(&mut on, &query);
            let reader = on.hub.stream_reader().expect("a reader of its own");
            assert_eq!(
                streamed(&on.hub, &mut stream, &reader, on.hub.reached()),
                (Vec::new(), Some(before.as_str().to_owned())),
                "nothing past the views, and the caught_up names where they stand"
            );
            assert_eq!(on.hub.answer_kept(kept).status, 200);
            let (late, _) = streamed(&on.hub, &mut stream, &reader, on.hub.reached());
            let (listed, _) = page_of(&mut on, &format!("{query}&limit=1000"));
            assert!(!listed.is_empty(), "the new run is the unfiled project's");
            assert_eq!(
                late, listed,
                "the stream gives what a page after its cursor gives once the views took the run"
            );
            // The reader of the stream is closed before the home, which a file still open holds on
            // Windows.
            drop(reader);
            on.close();
        }

        /// A live stream and a page of the events narrowed to one project are given no event of
        /// another project's new run while the views have not taken it: read past the views, those
        /// events were judged as events of no project, which a narrowing that keeps the
        /// installation's events admits, and no `left` took them back.
        #[test]
        fn a_stream_and_a_page_narrowed_to_a_project_are_given_no_event_of_another_project_s_run() {
            let clock = Arc::new(SimulatedClock::new(start()));
            let mut on = OnSqlite::new("another-project", &clock);
            on.hub.adapters = vec![Arc::new(Seeing {
                adapter: ClaudeCode::observing(),
                told: Arc::default(),
            })];
            let (shop, lab) = (project_id(0x31), project_id(0x32));
            on.hub.define(
                world_of(vec![project(shop, "shop", None), project(lab, "lab", None)]),
                None,
            );
            on.hub.declare(Arc::new(Every(shop)));
            let Served::Waits(first) = on.post(&session_start("first")) else {
                panic!("the hook goes to the writer");
            };
            assert_eq!(on.hub.answer_kept(first.kept_now()).status, 200);
            clock.advance(seconds(1));
            let before = on.hub.cursor_at(on.hub.reached().as_ref());
            on.hub.declare(Arc::new(Every(lab)));
            let Served::Waits(second) = on.post(&session_start("second")) else {
                panic!("the hook goes to the writer");
            };
            let kept = second.kept_now();
            let query = format!("project={shop}&after={}", before.as_str());
            let mut stream = stream_of(&mut on, &query);
            let reader = on.hub.stream_reader().expect("a reader of its own");
            let (early, _) = streamed(&on.hub, &mut stream, &reader, on.hub.reached());
            let early_page = page_of(&mut on, &format!("{query}&limit=1000"));
            assert_eq!(
                (early, early_page),
                (Vec::new(), (Vec::new(), before.as_str().to_owned())),
                "no event of the lab's new run while the views have not taken it"
            );
            assert_eq!(on.hub.answer_kept(kept).status, 200);
            let (late, _) = streamed(&on.hub, &mut stream, &reader, on.hub.reached());
            let (listed, _) = page_of(&mut on, &format!("{query}&limit=1000"));
            assert_eq!(
                (late, listed),
                (Vec::new(), Vec::new()),
                "nor once they took it"
            );
            let (every, _) = page_of(&mut on, &format!("after={}&limit=1000", before.as_str()));
            assert!(!every.is_empty(), "the lab's new run is in the log");
            drop(reader);
            on.close();
        }

        /// The input of the end of the session `id` at no prompt, as Claude Code reports it.
        fn end(id: &str) -> String {
            format!(
                r#"{{"hook_event_name":"SessionEnd","session_id":"{id}","cwd":"/work/shop","reason":"prompt_input_exit"}}"#
            )
        }

        /// A run that the ingest opened closes on the tick once its last session ended
        /// [`CLOSE_AFTER_MS`] ago, at the time that the rule names and not at the time of the
        /// tick, and it closes once.
        #[test]
        fn the_tick_closes_a_run_whose_sessions_ended_long_enough_ago_once() {
            let clock = Arc::new(SimulatedClock::new(start()));
            let (mut hub, bearer) = hub(&clock);
            post(
                &mut hub,
                &bearer,
                &clock,
                &[session_start("coordinator"), end("coordinator")],
            );
            assert!(
                hub.close_runs().is_none(),
                "no run closes before its sessions ended long enough ago"
            );
            let after = Duration::from_millis(CLOSE_AFTER_MS).expect("a duration");
            clock.advance(after);
            clock.advance(seconds(30));
            let waiting = hub
                .close_runs()
                .expect("the run closes on the first tick after its time");
            hub.closed(waiting.kept_now());
            let texts = texts(&hub);
            assert_eq!(of_kind(&texts, "run.ended"), 1, "{texts:#?}");
            let ended = texts
                .iter()
                .find(|text| text.contains("\"kind\":\"run.ended\""))
                .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
                .expect("the close of the run reads");
            // The end of the session came a second after the start.
            let closes = start()
                .checked_add(seconds(1))
                .and_then(|at| at.checked_add(after))
                .expect("a time");
            assert_eq!(
                (ended["at"].as_str(), ended["data"]["outcome"].as_str()),
                (Some(closes.to_string().as_str()), Some("closed")),
                "the run closes at the time of the rule, with the outcome closed"
            );
            assert!(hub.close_runs().is_none(), "a run closes once");
        }

        /// The tick closes a run that a launch opened by itself as it closes one that the ingest
        /// opened, once and at the time of the rule, and a daemon that starts again over the log
        /// closes it no second time.
        #[test]
        fn the_tick_closes_a_run_that_a_launch_opened_once() {
            use hive_core::event::{agent, run, session};
            use hive_core::spine::{EndCause, Hosting, RunOutcome, Shape, Trigger};

            let clock = Arc::new(SimulatedClock::new(start()));
            let person = PersonId::new(start(), [1; RANDOM_BYTES]);
            let of = (
                RunId::new(start(), [2; RANDOM_BYTES]),
                AgentId::new(start(), [3; RANDOM_BYTES]),
                SessionId::new(start(), [4; RANDOM_BYTES]),
            );
            let mut made = 0_u8;
            let mut event = |second: u64, agent: bool, session: bool, by: bool, data: Data| {
                made += 1;
                let at = start().checked_add(seconds(second)).expect("a time");
                let event = Event::new(EventFields {
                    id: EventId::new(at, [made; RANDOM_BYTES]),
                    at,
                    node: NodeId::new(start(), [5; RANDOM_BYTES]),
                    source: Source::Hive,
                    run: Some(of.0),
                    agent: agent.then_some(of.1),
                    session: session.then_some(of.2),
                    turn: None,
                    actor: by.then_some(Actor::Person { person }),
                    data,
                });
                let event = event.expect("the event keeps the rules of its kind");
                serde_json::to_string(&event).expect("an event is written")
            };
            let opened = run::Started {
                project: project_id(0x31),
                name: "trees".parse().expect("a name"),
                trigger: Trigger::Person,
                parent: None,
                step: None,
                r#loop: None,
                shape: Some(Shape::OneAgent {}),
                ticket: None,
                owner: person,
            };
            let root = agent::Started {
                parent: None,
                step: None,
                template: None,
                name: "coordinator".parse().expect("a name"),
                role: None,
                hosting: Hosting::OwnSession,
                brief: None,
                worker: None,
            };
            let launched = session::Launched {
                rotation: None,
                carry: None,
                continues: None,
            };
            let began = session::Started {
                harness: "claude-code".parse().expect("a name"),
                workspace: hive_core::id::WorkspaceId::new(start(), [6; RANDOM_BYTES]),
                harness_id: None,
            };
            let ended = session::Ended {
                cause: EndCause::Closed {},
                harness_id: None,
            };
            let log = vec![
                event(0, false, false, true, opened.into()),
                event(0, true, false, false, root.into()),
                event(0, true, true, true, launched.into()),
                event(1, true, true, false, began.into()),
                event(2, true, true, false, ended.into()),
            ];
            let (mut on, _) = hub(&clock);
            on.grow(log).expect("the log grows");
            clock.advance(seconds(1));
            assert!(on.close_runs().is_none(), "the hour is not over");
            let after = Duration::from_millis(CLOSE_AFTER_MS).expect("a duration");
            clock.advance(after);
            clock.advance(seconds(30));
            let waiting = on.close_runs().expect("the run closes on the first tick");
            on.closed(waiting.kept_now());
            let log = texts(&on);
            let closes: Vec<serde_json::Value> = log
                .iter()
                .filter(|text| text.contains("\"kind\":\"run.ended\""))
                .map(|text| serde_json::from_str(text).expect("the close of the run reads"))
                .collect();
            let at = start().checked_add(seconds(2)).expect("a time");
            let at = at.checked_add(after).expect("a time").to_string();
            assert_eq!(closes.len(), 1, "{log:#?}");
            assert_eq!(closes[0]["at"], at.as_str());
            assert_eq!(closes[0]["data"]["outcome"], "closed");
            assert!(on.close_runs().is_none(), "a run closes once");
            let (mut again, _) = hub(&clock);
            again.grow(log).expect("the log grows");
            assert!(again.close_runs().is_none(), "nor after a start again");
            let run = again.tree().run(of.0).cloned();
            let end = run.and_then(|run| run.end.clone()).map(|end| end.outcome);
            assert_eq!(end, Some(RunOutcome::Closed));
        }

        /// The view of a run that the ingest opened says when the run went quiet and when it
        /// closes: neither while its session runs, then the end of the session and the time
        /// [`CLOSE_AFTER_MS`] after it, and both still once the tick closed the run at that time on
        /// the moved clock.
        #[test]
        fn the_view_of_an_opened_run_says_when_it_went_quiet_and_when_it_closes() {
            let clock = Arc::new(SimulatedClock::new(start()));
            let (mut hub, bearer) = hub(&clock);
            post(&mut hub, &bearer, &clock, &[session_start("coordinator")]);
            let view = |hub: &mut Hub<MemoryStore>| {
                let runs: Page<RunView> = get!(hub, &bearer, "/v1/runs");
                assert_eq!(runs.items.len(), 1, "one run");
                let view = &runs.items[0];
                (view.quiet_since, view.closes_at, view.run.end.clone())
            };
            assert_eq!(
                view(&mut hub),
                (None, None, None),
                "neither time while the session runs"
            );
            post(&mut hub, &bearer, &clock, &[end("coordinator")]);
            let after = Duration::from_millis(CLOSE_AFTER_MS).expect("a duration");
            // The end of the session came a second after the start.
            let ended = start().checked_add(seconds(1)).expect("a time");
            let closes = ended.checked_add(after).expect("a time");
            assert_eq!(
                view(&mut hub),
                (Some(ended), Some(closes), None),
                "quiet since the end of its session, closing an hour later"
            );
            clock.advance(after);
            clock.advance(seconds(30));
            let waiting = hub
                .close_runs()
                .expect("the run closes on the first tick after its time");
            hub.closed(waiting.kept_now());
            assert_eq!(
                view(&mut hub),
                (
                    Some(ended),
                    Some(closes),
                    Some(hive_core::spine::RunEnd {
                        at: closes,
                        outcome: hive_core::spine::RunOutcome::Closed,
                    })
                ),
                "both times stand once the run closed at the time of the rule"
            );
        }

        /// The view of a run that the ingest opened and that holds an end of another outcome than
        /// the close, as a stop by the person after its session ended, says neither when it went
        /// quiet nor when it closes, by the rule of the tree: no close of the hour comes to it, and
        /// the tick closes nothing.
        #[test]
        fn the_view_of_an_opened_run_that_ended_otherwise_says_no_quiet_and_no_close() {
            let clock = Arc::new(SimulatedClock::new(start()));
            let (mut hub, bearer) = hub(&clock);
            post(&mut hub, &bearer, &clock, &[session_start("coordinator")]);
            post(&mut hub, &bearer, &clock, &[end("coordinator")]);
            let runs: Page<RunView> = get!(&mut hub, &bearer, "/v1/runs");
            let run = runs.items[0].run.clone();
            assert!(
                runs.items[0].quiet_since.is_some(),
                "quiet once its session ended"
            );
            let first: serde_json::Value =
                serde_json::from_str(&texts(&hub)[0]).expect("an event reads");
            let node: NodeId =
                serde_json::from_value(first["node"].clone()).expect("the node of the event");
            let stopped = start().checked_add(seconds(5)).expect("a time");
            let stop = Event::new(EventFields {
                id: EventId::new(stopped, [7; RANDOM_BYTES]),
                at: stopped,
                node,
                source: Source::Hive,
                run: Some(run.id),
                agent: None,
                session: None,
                turn: None,
                actor: Some(Actor::Person { person: run.owner }),
                data: hive_core::event::run::Ended {
                    outcome: hive_core::spine::RunOutcome::Stopped,
                }
                .into(),
            })
            .expect("the stop keeps the rules of its kind");
            hub.grow(vec![
                serde_json::to_string(&stop).expect("an event is written"),
            ])
            .expect("the log grows");
            let runs: Page<RunView> = get!(&mut hub, &bearer, "/v1/runs");
            let view = &runs.items[0];
            assert_eq!(
                (
                    view.quiet_since,
                    view.closes_at,
                    view.run.end.as_ref().map(|end| (end.at, end.outcome))
                ),
                (
                    None,
                    None,
                    Some((stopped, hive_core::spine::RunOutcome::Stopped))
                ),
                "a stopped run says no time of a close: Tree::quiet in crates/hive-store/src/projections/tree/mod.rs, which run_view reads"
            );
            clock.advance(Duration::from_millis(CLOSE_AFTER_MS).expect("a duration"));
            clock.advance(seconds(30));
            assert!(hub.close_runs().is_none(), "and the tick closes nothing");
        }

        /// A source of randomness of a test that gives as many draws as `left` says, and nothing
        /// after them, as the system's may fail at any draw.
        struct Rationed {
            seeded: SeededEntropy,
            left: Arc<AtomicUsize>,
        }

        impl hive_core::clock::Entropy for Rationed {
            fn draw(&self) -> Result<[u8; RANDOM_BYTES], hive_core::clock::NoEntropy> {
                self.left
                    .try_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
                        left.checked_sub(1)
                    })
                    .map_err(|_| hive_core::clock::NoEntropy)?;
                hive_core::clock::Entropy::draw(&self.seeded)
            }
        }

        /// The processes of the harnesses of a test: each runs until `gone` is set, and then none
        /// does.
        struct Harnesses(Arc<std::sync::atomic::AtomicBool>);

        impl crate::daemon::watch::Processes for Harnesses {
            fn process(&self, id: u32) -> crate::daemon::sources::Seen {
                use crate::daemon::sources::{Process, Seen as Said};
                if self.0.load(Ordering::SeqCst) {
                    Said::Gone
                } else {
                    Said::Runs(Process { id, made: 1 })
                }
            }

            fn role(&self, _: crate::daemon::sources::Process) -> crate::daemon::harness::Role {
                crate::daemon::harness::Role::Harness
            }

            fn shown(&self, _: crate::daemon::sources::Process) -> crate::daemon::sources::Shown {
                crate::daemon::sources::Shown::Open
            }
        }

        /// A tick of the ends that finds two sessions whose harness is gone, and whose job ends the
        /// first and then fails at the draw of the id of the end of the second, writes nothing: the
        /// store on SQLite rolls the job back. The watch holds both sessions as the job found them,
        /// and the next tick ends each `lost`, once (`watch.rs`, The tick).
        #[test]
        fn a_tick_whose_job_failed_after_an_end_leaves_both_sessions_to_the_next_tick() {
            let clock = Arc::new(SimulatedClock::new(start()));
            let left = Arc::new(AtomicUsize::new(usize::MAX));
            let entropy = Rationed {
                seeded: SeededEntropy::new(7),
                left: Arc::clone(&left),
            };
            let mut on = OnSqlite::drawing("lost-rolled-back", &clock, Arc::new(entropy));
            let gone = Arc::new(std::sync::atomic::AtomicBool::new(false));
            on.hub.watch_with(Arc::new(Harnesses(Arc::clone(&gone))));
            for (session, process) in [("one", "41"), ("two", "42")] {
                let named = [(crate::daemon::watch::HARNESS_PROCESS, process)];
                let Served::Waits(waiting) = on.post_with(&session_start(session), &named) else {
                    panic!("the hook goes to the writer");
                };
                assert_eq!(on.hub.answer_kept(waiting.kept_now()).status, 200);
            }
            assert_eq!(on.hub.watched().len(), 2, "each under its process");
            let tick = |on: &mut OnSqlite| {
                if let Some(waiting) = on.hub.lose_gone() {
                    let kept = waiting.kept_now();
                    on.hub.lost(kept);
                }
            };
            let lost = |on: &OnSqlite| -> Vec<String> {
                texts(&on.hub)
                    .iter()
                    .filter_map(|text| serde_json::from_str::<serde_json::Value>(text).ok())
                    .filter(|event| event["kind"] == "session.ended")
                    .map(|event| event["session"].to_string())
                    .collect()
            };
            gone.store(true, Ordering::SeqCst);
            tick(&mut on);
            assert_eq!(
                lost(&on),
                Vec::<String>::new(),
                "the first tick ends nothing"
            );
            // The job draws the id of the end of the first, and the draw for the second fails.
            left.store(1, Ordering::SeqCst);
            tick(&mut on);
            assert_eq!(
                lost(&on),
                Vec::<String>::new(),
                "the store rolled the end of the first back"
            );
            assert_eq!(
                on.hub.watched().len(),
                2,
                "and the watch holds both as the job found them"
            );
            left.store(usize::MAX, Ordering::SeqCst);
            tick(&mut on);
            let ended = lost(&on);
            assert_eq!(ended.len(), 2, "the next tick ends both: {ended:?}");
            assert_ne!(ended[0], ended[1], "each once");
            tick(&mut on);
            assert_eq!(lost(&on), ended, "and no more");
            assert!(on.hub.watched().is_empty(), "nor watches them");
            on.close();
        }
    }

    /// Two sub-agents of one type stand by their starts, the second as `<type>-2`. A skill that
    /// runs forked ends with a stop of an empty type and never starts, and is not shown.
    #[test]
    fn workers_of_one_type_and_a_forked_skill_print_by_their_starts() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        post(&mut hub, &bearer, &clock, &[session_start("coordinator")]);
        let session = newest_tree(&mut hub, &bearer).sessions[0].session.id;
        let id = |agent: &str| {
            AgentId::worker(session, &ExternalId::from_reported(agent).expect("an id"))
        };
        // The worker that starts first has the larger id, so an order by id alone would put it
        // second.
        let (first, second) = if id("a1") > id("a2") {
            ("a1", "a2")
        } else {
            ("a2", "a1")
        };
        post(
            &mut hub,
            &bearer,
            &clock,
            &[
                worker("SubagentStart", "coordinator", first, "Explore"),
                worker("SubagentStart", "coordinator", second, "Explore"),
                worker("SubagentStop", "coordinator", "forked", ""),
                worker("SubagentStop", "coordinator", second, "Explore"),
            ],
        );
        let tree = newest_tree(&mut hub, &bearer);
        let ids: Vec<AgentId> = tree.agents.iter().map(|view| view.agent.id).collect();
        assert_eq!(ids[1..], [id(first), id(second)]);
        assert_eq!(
            render(&tree),
            "session-coordina · unfiled · 3 agents · needs you: 0\n\
             \x20 coordinator   claude-code  g1  starting\n\
             \x20 |- explore    in-session       running\n\
             \x20 `- explore-2  in-session       done\n"
        );
    }

    #[test]
    fn the_list_of_runs_reads_its_query_and_comes_by_pages() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        post(
            &mut hub,
            &bearer,
            &clock,
            &[
                session_start("alpha"),
                session_start("bravo"),
                session_start("charlie"),
            ],
        );
        let names = |page: &Page<RunView>| -> Vec<String> {
            page.items
                .iter()
                .map(|view| view.run.name.as_str().to_owned())
                .collect()
        };
        let all: Page<RunView> = get!(&mut hub, &bearer, "/v1/runs");
        assert_eq!(
            names(&all),
            ["session-charlie", "session-bravo", "session-alpha"],
            "runs come newest first"
        );
        assert_eq!((all.narrowed.as_ref(), all.next.as_ref()), (None, None));
        let first: Page<RunView> = get!(&mut hub, &bearer, "/v1/runs?limit=2");
        assert_eq!(names(&first), ["session-charlie", "session-bravo"]);
        let next = first.next.expect("a page that more follow names the next");
        let rest: Page<RunView> = get!(
            &mut hub,
            &bearer,
            format!("/v1/runs?limit=2&next={}", next.as_str()),
        );
        assert_eq!(names(&rest), ["session-alpha"]);
        assert_eq!(rest.next, None, "the last page names no next");
        let ended: Page<RunView> = get!(&mut hub, &bearer, "/v1/runs?ended=true");
        assert!(ended.items.is_empty(), "no run has ended");
        let named: Page<RunView> = get!(&mut hub, &bearer, "/v1/runs?name=session-bravo");
        assert_eq!(names(&named), ["session-bravo"]);
        let unfiled = hub.ingest.home().unfiled;
        let narrowed: Page<RunView> =
            get!(&mut hub, &bearer, format!("/v1/runs?project={unfiled}"));
        assert_eq!(
            (narrowed.items.len(), narrowed.narrowed),
            (3, Some(vec![unfiled])),
            "a narrowing names the projects that it covers"
        );
        let other = "019af463-8f9b-7001-8203-040506070809";
        for target in [
            format!("/v1/runs?project={other}"),
            "/v1/runs?next=p.1.x".to_owned(),
            "/v1/runs?limit=0".to_owned(),
            "/v1/runs?colour=red".to_owned(),
        ] {
            let (status, body) = ask(&mut hub, &bearer, "GET", &target, "");
            let problem: Problem = serde_json::from_slice(&body).expect("a problem");
            assert_eq!(
                (status, problem.error),
                (400, ErrorCode::BadParameter),
                "GET {target} is refused"
            );
        }
        let host = host();
        let answer = ask_with(
            &mut hub,
            &[("Host", &host), ("Authorization", &bearer)],
            "GET",
            "/v1/runs",
            b"{}",
        );
        assert_eq!(
            (answer.status, code(&answer)),
            (400, Some(ErrorCode::BadBody)),
            "a list takes no body"
        );
    }
    /// The daemon's hub of a test, given the token of `api.json`, with the ids of the seed 7.
    fn daemons_hub() -> super::testing::Hubbed {
        super::testing::hub_with(7, |parts, token| {
            Hub::with(
                parts,
                super::Given {
                    token: Some(token),
                    ..super::Given::default()
                },
            )
        })
    }

    /// A hook with its stamp gives the same events whenever it comes: posted to a daemon at once,
    /// and to a daemon of the same home whose own sources moved on before it came, as a hook that
    /// the shim spooled comes after a restart. Without its stamp it opens another run. The hook
    /// that moves the sources on is of a session in another folder: the ingest records a folder
    /// once, so a folder that the daemon recorded before the hook came gets no second record.
    #[test]
    fn a_hook_with_its_stamp_writes_the_same_events_whenever_it_comes() {
        let hook = session_start("coordinator");
        let stamp = "1893484800000.0123456789abcdef0123456789abcdef";
        let written = |stamped: bool| {
            let more: &[(&str, &str)] = if stamped {
                &[(super::super::stamp::STAMP, stamp)]
            } else {
                &[]
            };
            let mut first = daemons_hub();
            let token = first.token.clone();
            let answer = first.ask("POST", "/hooks/claude-code", &token, more, hook.as_bytes());
            assert_eq!(answer.status, 200);
            let mut later = daemons_hub();
            let other = r#"{"hook_event_name":"SessionStart","session_id":"another","cwd":"/work/other","source":"startup"}"#;
            let answer = later.ask("POST", "/hooks/claude-code", &token, &[], other.as_bytes());
            assert_eq!(
                answer.status, 200,
                "an earlier hook moves the daemon's sources on"
            );
            let answer = later.ask("POST", "/hooks/claude-code", &token, more, hook.as_bytes());
            assert_eq!(answer.status, 200);
            let later = later.texts();
            first.texts().iter().all(|text| later.contains(text))
        };
        assert!(
            written(true),
            "a hook with its stamp writes what it wrote the first time"
        );
        assert!(
            !written(false),
            "a hook without a stamp draws its run anew, so the test holds the stamp"
        );
    }

    #[test]
    fn a_stamp_that_does_not_read_or_comes_twice_is_a_bad_parameter() {
        let mut hubbed = daemons_hub();
        let token = hubbed.token.clone();
        let hook = session_start("coordinator");
        let good = "1893484800000.0123456789abcdef0123456789abcdef";
        for (case, stamps) in [
            ("a stamp that does not read", vec!["1893484800000"]),
            ("a stamp given twice", vec![good, good]),
        ] {
            let more: Vec<(&str, &str)> = stamps
                .iter()
                .map(|stamp| (super::super::stamp::STAMP, *stamp))
                .collect();
            let answer = hubbed.ask("POST", "/hooks/claude-code", &token, &more, hook.as_bytes());
            assert_eq!(
                (answer.status, code(&answer)),
                (400, Some(ErrorCode::BadParameter)),
                "{case}"
            );
        }
        assert!(
            hubbed.texts().is_empty(),
            "a hook with a bad stamp writes nothing"
        );
    }
    /// An input that [`Noting`] was handed: its source and its bytes.
    type Noted = (hive_core::event::Source, Vec<u8>);

    /// A stand-in for the adapter of Claude Code, which notes the source and the bytes of each
    /// input that it is handed, and observes it as the adapter does.
    struct Noting {
        adapter: ClaudeCode,
        given: Arc<std::sync::Mutex<Vec<Noted>>>,
    }

    impl hive_adapter::Adapter for Noting {
        fn declaration(&self) -> &hive_adapter::Declaration {
            self.adapter.declaration()
        }

        fn observe(
            &self,
            input: hive_adapter::Input<'_>,
            cx: &hive_adapter::Cx<'_>,
        ) -> Result<hive_adapter::Observed, hive_adapter::ObserveError> {
            self.given
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push((input.source.clone(), input.bytes.to_vec()));
            self.adapter.observe(input, cx)
        }

        fn reply(
            &self,
            point: hive_rules::contract::Point,
            answer: &hive_rules::contract::Answer,
            tested: Option<&hive_adapter::Tested>,
        ) -> Vec<u8> {
            self.adapter.reply(point, answer, tested)
        }

        fn control(&self) -> Option<&dyn hive_adapter::Control> {
            self.adapter.control()
        }
    }

    /// A status line posted to its path reaches the adapter of its harness as it came, with the
    /// source of a status line, and a hook with the source of a hook. Without the token both are
    /// refused at the door alike, and the adapter is handed nothing.
    #[test]
    fn a_status_line_reaches_the_adapter_with_its_source_and_is_refused_where_a_hook_is() {
        use hive_core::event::Source;

        let given = Arc::new(std::sync::Mutex::new(Vec::new()));
        let noted = Arc::clone(&given);
        let mut hubbed = super::testing::hub_with(7, move |mut parts, token| {
            parts.adapters = vec![Arc::new(Noting {
                adapter: ClaudeCode::observing(),
                given: noted,
            })];
            Hub::with(
                parts,
                super::Given {
                    token: Some(token),
                    ..super::Given::default()
                },
            )
        });
        let (token, page) = (hubbed.token.clone(), hubbed.page.clone());
        let line = br#"{"session_id":"one","model":{"display_name":"a model"},"cost":{"total_cost_usd":0.5}}"#;
        let hook = session_start("coordinator");
        for (case, bearer, code) in [
            ("no credential", "", ErrorCode::TokenMissing),
            (
                "the credential of a page",
                page.as_str(),
                ErrorCode::TokenNeeded,
            ),
        ] {
            for path in ["/statusline/claude-code", "/hooks/claude-code"] {
                let answer = hubbed.ask("POST", path, bearer, &[], line);
                assert_eq!(
                    super::testing::code(&answer),
                    Some(code),
                    "{path} with {case} is refused at the door"
                );
            }
        }
        assert!(
            given.lock().expect("the notes").is_empty(),
            "the adapter is handed nothing that the door refused"
        );
        let mut answers = Vec::new();
        for (path, body) in [
            ("/statusline/claude-code", &line[..]),
            ("/hooks/claude-code", hook.as_bytes()),
        ] {
            answers.push(hubbed.ask("POST", path, &token, &[], body).status);
        }
        assert_eq!(
            *given.lock().expect("the notes"),
            vec![
                (Source::StatusLine, line.to_vec()),
                (Source::Hook, hook.as_bytes().to_vec()),
            ],
            "each input reaches the adapter as it came, with the source of its path"
        );
        assert_eq!(answers[1], 200, "the hook is taken");
        let unknown = hubbed.ask("POST", "/statusline/no-such-harness", &token, &[], line);
        let unknown_hook = hubbed.ask("POST", "/hooks/no-such-harness", &token, &[], line);
        assert_eq!(
            (unknown.status, super::testing::code(&unknown)),
            (unknown_hook.status, super::testing::code(&unknown_hook)),
            "a status line of a harness without an adapter is answered as its hook is"
        );
    }
}
