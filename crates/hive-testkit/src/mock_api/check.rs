//! The check that both servers of the API run over the wire: the mock server against itself, and
//! the daemon (B14) against its own server. One call, [`run`], checks a server that answers from
//! the seed log, and gives what failed.
//!
//! # What it checks
//!
//! - **The door.** Every case of the door's table ([`door::table`]) on every route, on a path of no
//!   route and on every reserved resource and a path below it, under every method of
//!   [`door::METHODS`], with the token of `api.json` and with the credential of a page that the
//!   check opens with a code. A case that the door refuses is answered with its status, its problem
//!   and the headers of every answer, and an answer to `HEAD` with no body. A case that passes is
//!   answered by anything but a refusal of the door. The cases are read from the table, so a route
//!   added later is checked with no change here. The door comes before the body: the first case of
//!   each rule of the door is asked again with a body in chunks whose size is none, and is refused
//!   by the door all the same.
//! - **The paths.** Paths near the path of every route that no route has: with a slash at the end,
//!   with two more segments, in capitals, with an empty segment, and under `/v2`. Each is `404`,
//!   since a server takes its route from what passed the door and from nothing else.
//! - **The refusals.** Every code that a client can provoke, each refusal asked on every route of
//!   the class that it holds for, built from [`ROUTES`] and the descriptors of the queries
//!   (`check/refusals.rs`): `501` on every reserved resource, `404` for an id that names nothing on
//!   every route with an id, `405` on the path of every route under each method that it does not
//!   take, each method of the contract in lower and in mixed case as a method that is none; on
//!   every route a name that it does not take, its first name twice, and on every parameter a value
//!   that does not read, each as the reader of the route's query refuses it; each bound of each
//!   parameter that has bounds, past it and at it; `ended_since` beside `ended=false`, refused,
//!   and beside `ended=true`, answered; a page token that no page made and a project
//!   that names nothing wherever a route takes one; a body on every route that takes none, a body
//!   past `BODY_MOST` on every route, a body that is no JSON on every route that takes one, and the
//!   codes of a route that takes a code, `401 code_refused` for a code that the server did not make
//!   and for one used twice; a cursor ahead of the log on every route that takes a cursor, `410` on
//!   a list and a `reset` on a stream, by `Last-Event-ID` as well; and `503 busy` for one stream
//!   past [`STREAMS_MOST`]. The codes that no request provokes stand in [`refusals::UNPROVOKABLE`]
//!   with their reasons.
//! - **The narrowing.** Every list narrowed by every parameter of its route, the project to a
//!   parent, a leaf and a project with no run, and each other parameter alone and beside a project,
//!   each held to the seed log with its `narrowed`; the end of a run, `ended_since`, at a time
//!   before, inside and after the runs of the seed; a narrowed stream with its `caught_up`. The
//!   parameters that the seed log cannot show stand in [`narrowing::SEED_CANNOT_SHOW`].
//! - **The follower.** Every narrowing case of the log, and the read that is not narrowed,
//!   followed from each cut of the log to its end, by pages of each of `follow::LIMITS` and by
//!   the backlog of the stream: a client that takes each item in place of what it keeps of its id
//!   and drops the id of each `left` ends with what a new reader of the narrowing gets, and each
//!   read keeps to the bounds of a `left` (`check/follow.rs`).
//! - **The pages.** Every list that pages is walked one item at a time, whole and in every case of
//!   the narrowing, with the narrowing given again with each page (`check/narrowing.rs`), each
//!   page of one item at most, and the log a few events at a time, and each walk gives the whole
//!   list, once, in its order. The seed log ends three runs, and neither the order of their ends,
//!   newest first or oldest first, is the order of their starts, so a server that orders a list
//!   narrowed by `ended_since` by the end fails. A server that narrows only the first page of a
//!   list fails for the narrowings whose later pages the seed holds, and passes for the others,
//!   which the module doc of `check/narrowing.rs` names.
//! - **The order of a read.** The positions of the items of every read of events that the check
//!   makes rise strictly: within a page, across the pages of a walk, and on a stream from its
//!   cursor on. The check places each item by its cursor in the whole log, whose items it holds to
//!   the seed log (`Check::rising`), so a `left` stands at the position of its id's last change
//!   among the events.
//! - **The items of the router.** The list of the router at the last checkpoint, each item held to
//!   what the seed log says of its session, its decision the first that the log holds, and every
//!   item to the rules of its prediction and its drift (`check/router.rs`).
//! - **The examples.** Every example of [`examples`], asked as it says, and its answer held to it.
//! - **The stream and the log.** The backlog and then `caught_up` with the id of its cursor; a
//!   reconnect with the last id that repeats nothing and misses nothing; an unknown cursor and a
//!   malformed one, on the stream and on the list; every stored text as it is stored, byte for
//!   byte, the unread one among them; and an id that comes again, with its flag. After `caught_up`
//!   the check listens [`LISTEN_MS`] for a frame, or for [`LISTEN_COMMENTS`] comments, and takes
//!   any event as a failure, since the log is still.
//! - **The framing.** Every answer is read by its framing, `Content-Length` or
//!   `Transfer-Encoding: chunked`, and a stream through the same decoding.
//! - **Every `405`.** Whatever case asked it, every `405` is held to its `Allow` in one place
//!   (`Check::allow_held`): `GET, POST` where the door refused the method, one that no route
//!   takes as it came, and else the methods that [`ROUTES`] gives for the path.
//! - **The proof.** Every request that the check asks carries a nonce of its own, unless its case
//!   names one, and every answer and every stream, whatever case asked it, carries the proof of
//!   that nonce under the proof key of `api.json` (`hive_api::contract::proof`), held in one place
//!   (`Check::proof_held`). The first answer that fails it is a failure, and the check
//!   holds no later one to it, so that a server that does not prove its answers fails once and not
//!   at each of thousands of requests. A nonce in upper case is proven as well, and a nonce of
//!   another form, or two, gets no proof and no refusal (`Check::nonces`).
//!
//! # A resource that the server does not serve yet
//!
//! The check asks `GET /v1/installation` first. A route of a resource that the answer does not
//! name under `serves` is held to `501 not_built`, as it is asked and with a query that its reader
//! would refuse, since a server answers such a route as soon as it has found it (the module doc of
//! `routes.rs`, step 1). The cases of the door, of the paths and of the methods hold on it as on
//! any route. Its lists and its pages are not asked, and its example, asked as it says, is held
//! to `501 not_built` as well. The example of `installation.get` names every resource that the
//! mock serves, and holds a server to those of them that it names, in their order.
//!
//! So a server is checked from the day it serves the resources that the check reads it by,
//! `installation`, `events`, `codes` and `open`, and each other resource joins the check when the
//! server names it. The mock serves every resource of phase 1, and leaves out those of
//! `Options::without`, by which a test of this module shows the check a server that is not built
//! that far. Of the resources of a later phase whose routes are built behind the switch of their
//! phase, it serves the inbox (`LATER` of `serve.rs`) and not `secrets`, as a server with that
//! switch on that is built as far as the inbox, so the check asks the inbox as any resource that a
//! server names and holds the routes of `secrets` to `501 not_built` on it. The same holds for
//! `transcripts` and `budgets`, unless the mock was started with them (`Options::transcripts`,
//! `Options::budgets`): the seed log holds no conversation, and a command that sets a budget would
//! write. Nor does the mock take the two commands of `account-order` unless it was started with them
//! (`Options::account_order`), since they would write as well. The mock leaves `project-moves`,
//! `templates`, `kept-tasks`, `messages`, `unknown-events` and `proposals` out: its log holds no project that
//! moved, no task and no proposal, it reads no file that declares a template, its log lies in memory and
//! loses nothing, and the commands on a task and of a message would write. So the check asks their door,
//! their paths and their refusals on a server that names them, and the tests of each server hold their
//! answers. It asks those of
//! `account-order` and of the decision on a proposal with the credential of a page that it opens: a server may
//! refuse them to a terminal while it does not know the process of a live session, whatever else is wrong with
//! the request.
//!
//! A server that keeps the order of the accounts says in `accounts.list` how the order uses each and which
//! decision chose it last. The example says neither, as the mock does not from the start. The check takes
//! the first from the server, whose rules of the order no golden log holds, and holds the second to the
//! placements of the seed log ([`ordered`]).
//!
//! A server built further than the mock names a resource of a later phase that the mock leaves
//! out, as `secrets` once the daemon serves the vault, and `budgets` once it sets one. The example
//! of `installation.get` lets it name such a resource beside those of the example, each in the order
//! of the contract ([`Resource::ALL`]), and no resource of phase 1, reserved or unknown that the
//! example has not.
//! The example of each of its routes holds only that the mock does not serve it, `501 not_built`,
//! so it holds nothing of that server and is not asked: a command of it would write to the log,
//! which the check reads as still. The door, the paths and the refusals ask its routes as those of
//! any resource that a server names, and the tests of the server hold its answers.
//!
//! No server of this build turns the setting steer on, so the check holds the four commands of a
//! session, and the one that sends a message to an agent, to `422 command_refused`, which the door gives before their path, their query and their
//! body ([`hive_api::contract::launch`]).
//!
//! A server that leaves a resource out passes the check, so the check alone does not hold that a
//! server serves what it is built to serve. It says what it left out: [`Asked::unserved`] names
//! each resource that the server did not name, and the test that runs the check against a server
//! holds that list to the resources that the server is not built for yet. The test of the mock
//! holds it empty.
//!
//! # What it cannot hold on a still log
//!
//! A server under check has the whole log released and never adds to it, so the check sees no live
//! phase: an event released after `caught_up` that comes on an open stream, narrowed as the backlog
//! is. It sees a comment `: alive` only where the server's silence is shorter than its listening,
//! and never the cut-off of a client that does not take its frames, which takes
//! [`CUT_OFF_MS`](hive_api::contract::live::CUT_OFF_MS). The check of the daemon (B06) holds those
//! on a log that grows: the mock's [`MockApi::release`](super::MockApi::release) shows each, and
//! its tests in `serve.rs` hold them.
//!
//! Nor does it see an event leave a narrowed read because the project tree moved: the seed log
//! has one tree at every checkpoint, since no event moves a project, and its runs of the second
//! project start after its middle checkpoint, so no earlier text of a moved project could be
//! replaced after a move. Its ids leave by what a later text states (`leaving` in `seed.rs`). A
//! golden log of B06 that moves a project needs a checkpoint at the move, and a narrowing case
//! that names the parent of before the move; the follower then judges each text by the tree as it
//! stood there, as the server does.
//!
//! # Every wait is bounded
//!
//! A server of the real API runs this check as well, so the check ends whatever the server does.
//! Each connection, and each request anew on a connection that the check keeps, is held to the wait
//! of the check, `CLIENT_WAIT` of `client.rs`, by the timeout of each read and the watch of the
//! client: a server that never answers, that holds the
//! connection after its answer, or whose stream never reaches `caught_up` fails at the end of that
//! wait with what did not come, and one that sends a byte now and then within two ticks of the
//! watch and the wait of one read after it (the module doc of `client.rs`, Every wait is bounded).
//! A request to which the server gives no head at all, its connection
//! closed or reset before a whole head came, counts as such a wait: its failure names the request
//! and says that the server gave no answer. The first wait that runs out stops the check, since
//! every later case asks the server again: its failure says what the check waited for and where,
//! and one line more says that the check stopped there. A run asks nothing after [`RUN_MOST`], ten
//! minutes, and the request under way then ends within its own bounds; a server that answers every
//! request slowly, each within its wait, stops the check there with what it found and a failure
//! that says so. A caller that must end
//! sooner, as a test whose runner stops it after a time of its own, gives both bounds to
//! [`run_bounded`]. A walk through pages ends where a `next` names a place that the walk read
//! before, and after as many pages as the list has items.
//!
//! # Whose the followers are
//!
//! The followers and the narrowed reads of the log ask with the credential of the page that the check opens for
//! the door, as the web UI follows the log, and every other case asks with the token. A server may ask its
//! system who sent a request with the token, which takes some milliseconds, and these are most of the requests
//! of a run.
//!
//! # The connections of a run
//!
//! A run asks 11,067 requests and streams of the mock, which names no conversations, and 11,082 of
//! a server that names them. It asks its requests over a connection that it keeps while the server
//! keeps it (the module doc of `client.rs`, The connection that a check keeps), and opens a
//! connection of its own for each stream, for each request whose case frames its body itself, for
//! its first request, and for the request after each answer that ended its connection. Its first
//! request, `GET /v1/installation`, says `Connection: close`, as each stream and each request whose
//! case frames its body itself says it, so that a run holds a server to the close that a request
//! asks for on a plain request as well: a server that keeps such a connection open stops the check
//! there. It ends the connection that it keeps, and every stream, with a reset, which leaves no
//! place waiting on either side, and waits for the server's close after an answer that ends a
//! connection, so that the place that a closed connection keeps for minutes (`TIME_WAIT`) lies on
//! the server's port. Either way a place in `TIME_WAIT` holds a port of the machine of both sides
//! of the loopback, and a run that opened one connection for each request left thousands of them:
//! several runs on one machine at once took every free port that it had.
//!
//! Against a server of the seed log that keeps the contract, a run opens at most
//! [`RUN_CONNECTIONS_MOST`], and one more for each time that it asks for a stream again (below):
//! one connection for each request and stream at the most, which a server that keeps no connection
//! takes. The test of the mock holds what a run sends to it ([`Asked::sent`]) to this bound, as it
//! holds what a run opens to the next. Against a server that keeps a connection wherever a request
//! lets it, as the mock does, it opens at most [`KEPT_RUN_CONNECTIONS_MOST`], and one more for each
//! stream that it asks again. Against the mock it opens 2,234, and 2,237 against a server that names
//! the conversations.
//!
//! Each bound stands a route above the count of the server that asks the most, the first of one that names
//! the conversations and takes the command that sets a budget, the second of one that names the
//! conversations. The first, 12,557, stands 126 above 12,431: a list that pages and narrows asks about as
//! many as the route of the router, which asks 126 by a count of the requests of a run on its path and on the paths
//! near it, 21 of them pages of the walks of its narrowed lists. The second, 2,363, stands the same
//! 126 above 2,237: a route opens at most one connection for each request that it asks, where each
//! of its answers ends its connection, though the route of the router opens 1 against the mock. The
//! route of the findings asks 111 and opens 1, and the route of the tasks asks 149 and opens 1, by
//! what each adds to the counts of a run, on a seed log that holds no finding and no task, so that
//! their walks are of one page. So the check can gain one such route before the test of the mock
//! meets a bound, and the change that gives the check a route raises each bound by what that route
//! asks and opens, so that it keeps its margin. A change that makes the seed log longer raises them
//! in the same way, by what the follower and the walks of the check ask and open more on the longer
//! log. The inbox, with the five events of its items in the seed log and the cases of its commands,
//! raised the two counts by 917 and 205. The two routes of the conversations raised the two bounds
//! by 163 and 2, what a run asks and opens of a server that names them. Of one that does not, as
//! the mock without them, it asks 150. The decision of a launch at the level advise, with the budget
//! and the lists that held it, raised the two counts by 123 and 40. The command that sets a budget,
//! of which the mock serves nothing, raised the first by 75. The route of the titles raised the two
//! bounds by 81 and 1, to a route above what a run then asked and opened. The two routes of the
//! projects that moved, of which the mock serves nothing, raised the first by 148, the two of the
//! templates, of which it serves nothing either, by 150, the two of the order of the accounts, of
//! which it serves nothing either, by 148 again, and the six of the tasks that Hive keeps and of the
//! messages, of which it serves nothing either, by 451. The two events of the question of a session
//! raised the two bounds by 245 and 80. The two of the lost events, of which the mock serves nothing either,
//! raise the count by 150, and the first bound by 57 more, by which the margin had shrunk. The two commands of
//! a rotation and the read beside them, of which it serves nothing, raised the first by 227, and the caps, of which
//! it serves nothing either, by 75.
//!
//! # The place of an ended stream
//!
//! A server serves at most [`STREAMS_MOST`] streams at once, and gives the place of a stream back
//! when it notices that its client is gone. After a reset the check cannot see that moment, and a
//! server may take a moment to notice, so a stream that the check opens right after others it
//! ended may find every place still taken. So where a server answers `503 busy` to a stream while
//! the check holds fewer than [`STREAMS_MOST`] streams of its own, the check asks again, after a
//! pause that starts at 5 ms and doubles up to half a second, for at most the wait of the check.
//! The case of one stream past the most holds [`STREAMS_MOST`] streams when it asks for one more,
//! so it is never asked again and sees the refusal. A server that never gives a place back fails
//! there with a failure that says so, and the check stops, as at any wait that ran out. So a run
//! gives the same failures whether a server notices a reset at once or a moment later, and it
//! counts the streams that it asked again in [`Asked::again`].
//!
//! # The server under check
//!
//! It answers from the seed log ([`super::seed`]), the whole log released, at the time of the
//! last checkpoint of its views, and was started with the origin of development [`DEV_ORIGIN`].
//! The daemon ingests the file `events.jsonl` of the seed log and sets its clock there.
//!
//! The check takes the address, the token and the proof key as text, and no type of the mock or of
//! the contract.
//! The tests of `hive-api` depend on this crate, which depends on `hive-api`: a cycle of
//! development dependencies, which cargo builds as two copies of `hive-api`. A type of `hive-api`
//! that this crate sees is not the type that the unit tests of `hive-api` see, so a function that
//! took one could not be called from them. So the check takes std types only, and the daemon calls
//! it from a test under its `tests/`, which sees one `hive-api`.
//!
//! The token appears in no failure: every text that the check gives has the token and the proof
//! key, and every text of 43 characters of base64url that could be a code or a credential, written
//! as `<secret>`.
//!
//! # A case that waits
//!
//! An event stored in an older version of its kind than the lowest that holds it comes up to that
//! version, with the version that it was stored in beside it. No event of the seed log is stored
//! so, so the check has no case for it yet. The case
//! `older_stored_version_comes_up_with_stored_version` joins the check with such an event in the
//! seed log, of a kind that has a second version and no longer writes its first.

use std::collections::BTreeSet;
use std::fmt;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration as Wait;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use hive_api::contract::budgets::BudgetAccepted;
use hive_api::contract::caps::CapPage;
use hive_api::contract::command::{Accepted, COMMAND};
use hive_api::contract::cost::CostTable;
use hive_api::contract::door::{self, CodeView, Credential, Token};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::findings::{FindingPage, FindingView};
use hive_api::contract::inbox::{
    DeclaredRules, InboxItemView, InboxPage, ItemWords, RulePage, RulesRefused, SpelledRules,
};
use hive_api::contract::kept_tasks::{TaskAccepted, TaskWords};
use hive_api::contract::live::{
    self as live, CONTENT_TYPE, CaughtUp, EventItem, EventPage, Frame, LAST_EVENT_ID, Reset,
    ResetReason, STREAMS_MOST,
};
use hive_api::contract::project_moves::{MoveAccepted, MovePage};
use hive_api::contract::proof::{NONCE, Nonce, PROOF, ProofKey};
use hive_api::contract::proposals::{ProposalPage, ProposalWhole, UnusedSets};
use hive_api::contract::resource::Resource;
use hive_api::contract::rotation::RotationView;
use hive_api::contract::router::{RouterSessionPage, RouterSessionView};
use hive_api::contract::routes::{Method, ROUTES, Route};
use hive_api::contract::secrets::{SecretOne, SecretPage};
use hive_api::contract::tasks::{TaskPage, TaskView};
use hive_api::contract::templates::DeclaredTemplates;
use hive_api::contract::transcripts::{TitlePage, TranscriptFrame, TranscriptPage};
use hive_api::contract::unknown_events::UnknownEvents;
use hive_api::contract::views::{
    AccountPage, AccountState, ActorView, AgentView, Installation, NodePage, One, PlacementPage,
    ProjectPage, RunTree, RunView, SessionView, SiftedAgents, SiftedRuns, SiftedSessions, Uses,
};
use hive_core::event::Stated;

use super::client::{self, Answer};
use super::golden::GoldenLog;
use super::seed;

/// The origin of development that a server under check was started with. The door admits it.
pub const DEV_ORIGIN: &str = "http://localhost:5173";

/// A cursor of no store that a server has, well formed, for the cases of an unknown cursor.
const UNKNOWN_CURSOR: &str = "check-unknown.0";

/// The most connections that one run of the check opens against a server of the seed log that
/// keeps the contract, besides those that ask for a stream again (the module doc, "The
/// connections of a run"): one for each request and stream, which a server that keeps no
/// connection takes. It stands a route above what a run asks of the mock, and each route that the
/// check gains raises it by what that route asks.
pub const RUN_CONNECTIONS_MOST: u64 = 13_025;

/// The most connections that one run of the check opens against a server of the seed log that
/// keeps the contract and keeps a connection wherever a request lets it, as the mock does,
/// besides those that ask for a stream again (the module doc, "The connections of a run"). It
/// stands a route above what a run opens against the mock, and each route that the check gains
/// raises it by what that route opens.
pub const KEPT_RUN_CONNECTIONS_MOST: u64 = 2_363;

/// How long one run of [`run`] or [`run_asking`] asks: ten minutes, where a run against the mock
/// takes seconds. When it runs out, the check asks nothing more and stops with what it found and a
/// failure that says so, and the run ends within the bounds that [`run_bounded`] gives, with a
/// wait of one minute (the module doc, "Every wait is bounded"). [`run_bounded`] takes a bound
/// of its caller in its place.
pub const RUN_MOST: Wait = Wait::from_secs(600);

/// The first pause before the check asks for a stream again after a `503 busy`. Each pause after
/// it is twice the one before, up to [`AGAIN_MOST`].
const AGAIN_FIRST: Wait = Wait::from_millis(5);

/// The longest pause before the check asks for a stream again.
const AGAIN_MOST: Wait = Wait::from_millis(500);

/// How long the check listens on a stream after `caught_up` for a frame that a still log never
/// gives, in milliseconds.
pub const LISTEN_MS: u64 = 300;

/// The most comments that the check takes while it listens, so that a server whose silence is
/// shorter than [`LISTEN_MS`] ends the listening too.
pub const LISTEN_COMMENTS: usize = 5;

mod follow;
mod narrowing;
mod refusals;
mod router;

pub use narrowing::SEED_CANNOT_SHOW;
pub use refusals::UNPROVOKABLE;

/// One thing that failed: where, and what, with the next step.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Failure {
    /// The route, the case or the example.
    pub place: String,
    /// What the server answered, what the contract asks, and where to look.
    pub what: String,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.place, self.what)
    }
}

/// An example's file as a message names it: by its name among the examples of the kit, never by a
/// path of the machine that runs the check.
fn shown(file: &Path) -> String {
    let name = file
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    format!("mock_api/examples/{name}")
}

/// The folder of the examples: one for each route, `<route-id>.json`, each made from the seed log.
pub fn examples() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("mock_api")
        .join("examples")
}

/// One example: a request to one route of a server that answers from a golden log, and its
/// answer.
///
/// Its values are those of the log, but for what a server makes: a text of the form
/// `$cursor:newest` is the newest cursor of the log, `$cursor:<k>` the cursor of the `k`th item of
/// the whole log (`GET /v1/events?limit=1000`), `$next` a page token, `$drawn` a code or a
/// credential that the server drew, and `$build` the version of its build. Each is compared by its
/// role, and the rest as it is. The answer of the stream is the list of its frames up to
/// `caught_up`, each as `{"retry":2000}`, `{"id":...,"event":...,"data":...}` or
/// `{"comment":"alive"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Example {
    /// The id of the route.
    pub route: String,
    /// The golden log that the server answers from.
    pub log: String,
    /// The request.
    pub request: ExampleRequest,
    /// The answer.
    pub answer: ExampleAnswer,
}

/// The request of an example. It passes the door: the check adds the `Host` and the credential.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExampleRequest {
    /// The method.
    pub method: String,
    /// The path and the query.
    pub target: String,
    /// The body, or `null` for none.
    pub body: Option<Value>,
}

/// The answer of an example.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExampleAnswer {
    /// The status.
    pub status: u16,
    /// The body, or the frames of the stream.
    pub body: Value,
}

/// Runs the whole check against the server at `address` (`127.0.0.1:<port>`) whose `api.json`
/// holds `token` and the proof key `proof`, and gives every failure, the token and the key written
/// as `<secret>`.
pub fn run(address: &str, token: &str, proof: &str) -> Vec<Failure> {
    run_asking(address, token, proof).0
}

/// What a run of the check asked: the codes that its cases provoked, the parameters that it
/// narrowed by, each by its route, the parameters of `events.list` by which a read gave a `left`,
/// how often it asked for a stream again, and the resources that it left out.
#[derive(Debug, Default)]
pub struct Asked {
    /// The names of the codes.
    pub codes: BTreeSet<&'static str>,
    /// The route and the name of each parameter.
    pub params: BTreeSet<(&'static str, &'static str)>,
    /// The names of the parameters of `events.list` by which a read after a cut gave a `left`.
    pub lefts: BTreeSet<&'static str>,
    /// How many times it asked for a stream again after a `503 busy` while it held fewer than
    /// [`STREAMS_MOST`] streams itself (the module doc, "The place of an ended stream"). Each is a
    /// connection beyond [`RUN_CONNECTIONS_MOST`], and beyond [`KEPT_RUN_CONNECTIONS_MOST`].
    pub again: u64,
    /// How many requests and streams it sent, each stream that it asked again among them: one
    /// connection for each at the most, which a server that keeps no connection takes, and so
    /// at most [`RUN_CONNECTIONS_MOST`] and [`Asked::again`] against a server of the seed log
    /// that keeps the contract (the module doc, "The connections of a run").
    pub sent: u64,
    /// The resources that the server does not name under `serves` of `GET /v1/installation`, by
    /// their names, as `"router"`: the check held each of their routes to `501 not_built` and asked
    /// none of their lists (the module doc, "A resource that the server does not serve yet"). A
    /// server passes the check without a resource, so the caller holds this list to the resources
    /// that its server is not built for yet, and a server that leaves out more fails there.
    pub unserved: BTreeSet<&'static str>,
}

/// Runs the whole check as [`run`] does, and gives what it asked beside its failures.
pub fn run_asking(address: &str, token: &str, proof: &str) -> (Vec<Failure>, Asked) {
    run_within(address, token, proof, client::CLIENT_WAIT, RUN_MOST)
}

/// Runs the whole check as [`run`] does, under two bounds of its caller: each connection is held
/// to `wait`, where [`run`] holds it to one minute, and the whole run to `most`, where [`run`]
/// holds it to [`RUN_MOST`].
///
/// Once `most` has passed, the check asks nothing more and says so: it looks at the bound before
/// every request, a stream that it asks for again after a pause included. The request under way
/// at that moment ends within its own bounds (the module doc of `client.rs`, "Every wait is
/// bounded"): its connect within `wait`, its sending within `wait` where the server reads what it
/// is sent, its connection within `wait` from then and two ticks of the watch of the client, a
/// fifth of a second in all, and the read under way at that end within its own timeout, `wait` or
/// the 300 ms of the listening after `caught_up`. A pause before a stream is asked again is half a
/// second at the most. So a run ends within `most`, four of `wait` and half a second, and a busy
/// machine adds what it adds to every timeout. A test whose runner stops it after a time of its
/// own, as nextest stops a test after three minutes, gives bounds that end the run well before
/// that, so that the test ends with the failures of the run and not by its runner. A `wait` shorter
/// than the slowest answer of a server fails that server, and a `wait` of zero counts as a
/// millisecond, since a socket takes no timeout of zero.
pub fn run_bounded(
    address: &str,
    token: &str,
    proof: &str,
    wait: Wait,
    most: Wait,
) -> Vec<Failure> {
    run_bounded_asking(address, token, proof, wait, most).0
}

/// Runs the whole check under two bounds of its caller as [`run_bounded`] does, and gives what it
/// asked beside its failures, as [`run_asking`] does: among it the resources that it left out
/// ([`Asked::unserved`]).
pub fn run_bounded_asking(
    address: &str,
    token: &str,
    proof: &str,
    wait: Wait,
    most: Wait,
) -> (Vec<Failure>, Asked) {
    run_within(address, token, proof, wait.max(Wait::from_millis(1)), most)
}

/// Runs the whole check as [`run_asking`] does, each connection held to `wait` and the whole run
/// to `run_most`.
fn run_within(
    address: &str,
    token: &str,
    proof: &str,
    wait: Wait,
    run_most: Wait,
) -> (Vec<Failure>, Asked) {
    let mut check = Check::new(address, token);
    check.wait = wait;
    let running = bound_run(check.stall.clone(), run_most);
    match ProofKey::try_from(proof.to_owned()) {
        Ok(key) => {
            check.proof = Some(key);
            check.all();
        }
        Err(why) => check.fail(
            "the proof key",
            format!(
                "the proof key given is not {why}: pass the proof of the api.json of the server under check"
            ),
        ),
    }
    drop(running);
    // A wait that ran out at the end of the last stream, or a run that ran out after its last
    // case, has no later case to tell it.
    if let Some(why) = check.stall.why() {
        check.fail("the end of the check", why);
    }
    let secret = |text: &str| {
        let text = scrub(text, token);
        if proof.is_empty() {
            text
        } else {
            text.replace(proof, "<secret>")
        }
    };
    let failures = check
        .failures
        .into_iter()
        .map(|failure| Failure {
            place: secret(&failure.place),
            what: secret(&failure.what),
        })
        .collect();
    let asked = Asked {
        codes: check.asked,
        params: check.narrowed_by,
        lefts: check.lefts,
        again: check.again,
        sent: check.sent,
        unserved: check.left_out,
    };
    (failures, asked)
}

/// Stops the check through `stall` once `most` has passed, unless the run ended before: the run
/// drops what this gives when it ends. A thread waits on a channel with a timeout for it, and reads
/// no clock.
fn bound_run(stall: Stall, most: Wait) -> std::sync::mpsc::Sender<()> {
    let (running, ended) = std::sync::mpsc::channel::<()>();
    let _ = std::thread::Builder::new()
        .name("check-run-bound".to_owned())
        .spawn(move || {
            if let Err(std::sync::mpsc::RecvTimeoutError::Timeout) = ended.recv_timeout(most) {
                stall.set(&format!(
                    "the run of the check did not end within its bound, {most:?}: the server answers too slowly for one run (the module doc of check.rs, Every wait is bounded)"
                ));
            }
        });
    running
}

/// The text with the token, and every run of 43 characters of base64url, written as `<secret>`.
pub fn scrub(text: &str, token: &str) -> String {
    let text = if token.is_empty() {
        text.to_owned()
    } else {
        text.replace(token, "<secret>")
    };
    let alphabet = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    let mut out = String::with_capacity(text.len());
    let mut run = String::new();
    for c in text.chars().chain(core::iter::once('\0')) {
        if alphabet(c) {
            run.push(c);
            continue;
        }
        if run.len() == 43 {
            out.push_str("<secret>");
        } else {
            out.push_str(&run);
        }
        run.clear();
        if c != '\0' {
            out.push(c);
        }
    }
    out
}

/// A check under way.
struct Check {
    address: String,
    /// The client of its requests, which keeps its connection where the server keeps it (the
    /// module doc, The connections of a run).
    client: client::Keeping,
    token: String,
    failures: Vec<Failure>,
    /// The names of the codes that its cases asked.
    asked: BTreeSet<&'static str>,
    /// The parameters that it narrowed by or walked, by route.
    narrowed_by: BTreeSet<(&'static str, &'static str)>,
    /// The parameters of `events.list` by which a read of its follower gave a `left`.
    lefts: BTreeSet<&'static str>,
    /// How long it waits for each connection: [`client::CLIENT_WAIT`], unless a test shortens it.
    wait: Wait,
    /// Set by the first wait that ran out: the check asks nothing more.
    stall: Stall,
    /// Whether the failure of that wait is recorded, after which the check records no more.
    stopped: bool,
    /// The streams that it holds.
    holding: Holding,
    /// How many times it asked for a stream again after a `503 busy`.
    again: u64,
    /// How many requests and streams it sent ([`Asked::sent`]).
    sent: u64,
    /// Whether its next request says `Connection: close`, on a connection of its own (the module
    /// doc, "The connections of a run").
    closing: bool,
    /// The proof key of the `api.json` of the server, which every answer is held to, or `None` where
    /// a test of one case asks without it.
    proof: Option<ProofKey>,
    /// The nonces that it sent, the next one made from their count.
    nonces: u128,
    /// Whether an answer failed its proof, after which it holds no answer to it.
    proof_failed: bool,
    /// The routes of the resources that the server does not name under `serves`, by their ids:
    /// each is held to `501 not_built` (the module doc, "A resource that the server does not serve
    /// yet").
    unserved: BTreeSet<&'static str>,
    /// Those resources, by their names ([`Asked::unserved`]).
    left_out: BTreeSet<&'static str>,
    /// The credential of a page, with which it asks what the commands on the order of the accounts are
    /// refused with, where the server serves them.
    page: Option<Token>,
    /// The credential of the page that it opened for the door, or `None` before that.
    opened: Option<Token>,
    /// Whether it asks with `opened` and not with the token (the module doc, "Whose the followers are").
    by_page: bool,
}

impl Check {
    fn new(address: &str, token: &str) -> Self {
        Self {
            address: address.to_owned(),
            client: client::Keeping::new(address),
            token: token.to_owned(),
            failures: Vec::new(),
            asked: BTreeSet::new(),
            narrowed_by: BTreeSet::new(),
            lefts: BTreeSet::new(),
            wait: client::CLIENT_WAIT,
            stall: Stall::default(),
            stopped: false,
            holding: Holding::default(),
            again: 0,
            sent: 0,
            closing: false,
            proof: None,
            nonces: 0,
            proof_failed: false,
            unserved: BTreeSet::new(),
            left_out: BTreeSet::new(),
            page: None,
            opened: None,
            by_page: false,
        }
    }

    /// Whether the server serves the resource of a route, by the id of the route. A name that is
    /// no id of a route, as the name of a reserved resource in a case of the refusals, counts as
    /// served.
    fn serves(&self, route: &str) -> bool {
        !self.unserved.contains(route)
    }

    /// A nonce that no request of the check carried before.
    fn nonce(&mut self) -> Nonce {
        self.nonces += 1;
        Nonce::from_bytes(self.nonces.to_be_bytes())
    }

    /// The headers of a request with a nonce of the check's own, unless they name one: the
    /// headers that it sends, and the nonce whose proof the answer is held to.
    fn with_nonce<'a>(
        &mut self,
        headers: &[(&'a str, String)],
    ) -> (Vec<(&'a str, String)>, Option<Nonce>) {
        let mut sent = headers.to_vec();
        if headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case(NONCE))
        {
            return (sent, None);
        }
        let nonce = self.nonce();
        sent.push((NONCE, nonce.text()));
        (sent, Some(nonce))
    }

    /// The one place where the check holds an answer to its proof, whatever case asked it: every
    /// answer and every stream to a request with a nonce of the check's own passes here (the
    /// module doc, The proof).
    fn proof_held(
        &mut self,
        method: &str,
        target: &str,
        nonce: &Nonce,
        headers: &[(String, String)],
    ) {
        if self.proof_failed {
            return;
        }
        let Some(key) = &self.proof else {
            return;
        };
        let proofs: Vec<&str> = headers
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case(PROOF))
            .map(|(_, value)| value.as_str())
            .collect();
        let what = match proofs[..] {
            [proof] if key.proves(nonce, proof) => return,
            [] => format!(
                "the answer has no {PROOF}, where every answer to a request with one well-formed {NONCE} carries the proof of the nonce under the proof key of api.json"
            ),
            [proof] => format!(
                "its {PROOF} {proof:?} is not the proof of the nonce {} under the proof key of api.json: the HMAC-SHA256 of the 16 bytes of the nonce under the key, in hexadecimal digits in lower case",
                nonce.text()
            ),
            _ => format!(
                "the answer has {} headers {PROOF}, where it has one",
                proofs.len()
            ),
        };
        self.proof_failed = true;
        self.fail(
            format!("the proof of {method} {target}"),
            format!(
                "{what} (the module doc of hive_api::contract::proof). The check holds no later answer to its proof"
            ),
        );
    }

    /// Whether a wait ran out, so that the check asks nothing more.
    fn stalled(&self) -> bool {
        self.stall.why().is_some()
    }
}

/// What the first wait that ran out waited for, shared by the check and its open streams.
#[derive(Clone, Default)]
struct Stall(Arc<Mutex<Option<String>>>);

impl Stall {
    /// Notes a wait that ran out, unless one did before.
    fn set(&self, why: &str) {
        let mut first = self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        first.get_or_insert_with(|| why.to_owned());
    }

    /// What the first wait that ran out waited for, if one did.
    fn why(&self) -> Option<String> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

/// The whole log as the server gives it, with what the check knows of the seed log beside it.
struct Whole {
    /// The newest cursor.
    newest: String,
    /// The items, in their order.
    items: Vec<EventItem>,
    /// The text of each item as it came, in the order of the items.
    texts: Vec<String>,
    /// The position in the seed log of each item: the last place of its id among the lines that a
    /// store takes.
    positions: Vec<usize>,
    /// The seed log.
    seed: GoldenLog,
}

impl Whole {
    /// The cursor of the `k`th item, from 1.
    fn cursor(&self, k: usize) -> Option<String> {
        self.items
            .get(k.checked_sub(1)?)
            .map(|item| item.cursor().as_str().to_owned())
    }

    /// The position in the seed log of the item of the whole log that has `cursor`.
    fn position_of(&self, cursor: &str) -> Option<usize> {
        self.items
            .iter()
            .zip(&self.positions)
            .find(|(item, _)| item.cursor().as_str() == cursor)
            .map(|(_, position)| *position)
    }

    /// The text of a placeholder of a cursor, or `None` where the text is none.
    fn resolve(&self, placeholder: &str) -> Option<String> {
        let role = placeholder.strip_prefix("$cursor:")?;
        if role == "newest" {
            return Some(self.newest.clone());
        }
        self.cursor(role.parse().ok()?)
    }

    /// The target of an example with each cursor in its place.
    fn target(&self, target: &str) -> String {
        let mut out = String::new();
        let mut rest = target;
        while let Some(at) = rest.find("$cursor:") {
            out.push_str(&rest[..at]);
            let tail = &rest[at..];
            let end = tail.find(['&', '/']).unwrap_or(tail.len());
            out.push_str(
                &self
                    .resolve(&tail[..end])
                    .unwrap_or_else(|| tail[..end].to_owned()),
            );
            rest = &tail[end..];
        }
        out.push_str(rest);
        out
    }
}

/// The cursors of the items of a read, in their order.
fn cursors_of(items: &[EventItem]) -> impl Iterator<Item = &str> {
    items.iter().map(|item| item.cursor().as_str())
}

/// The cursors of the events of a backlog, in their order.
fn backlog_cursors(frames: &[(Frame, String)]) -> impl Iterator<Item = &str> {
    frames.iter().filter_map(|(frame, _)| match frame {
        Frame::Event(item) => Some(item.cursor().as_str()),
        _ => None,
    })
}

/// The cursor that a target of a read starts after, if it names one.
fn after_in(target: &str) -> Option<&str> {
    target
        .split(['?', '&'])
        .find_map(|pair| pair.strip_prefix("after="))
}

/// The `Allow` of a `405` to `method` on `target`: the one of [`door::refused`], `GET, POST`, where
/// the door refused the method, one that no route takes as it came; else the methods that
/// [`ROUTES`] gives for the path, in the order of [`Method::ALL`]. Of the routes whose path fits,
/// the one with a static segment where another has a parameter comes first, at the first segment
/// where they differ, as the module doc of `routes.rs` says. `None` where no route has the path, or
/// where it lies under a reserved resource, which is `501` under any method.
fn allow_of(method: &str, target: &str) -> Option<String> {
    if Method::from_name(method).is_none() {
        return door::refused(ErrorCode::MethodNotAllowed)
            .into_iter()
            .find(|(name, _)| *name == "Allow")
            .map(|(_, value)| value);
    }
    let path = target.split('?').next().unwrap_or(target);
    let segments: Vec<&str> = path.strip_prefix("/v1/")?.split('/').collect();
    if hive_api::contract::resource::Resource::named(segments[0]).is_some_and(|r| r.reserved()) {
        return None;
    }
    let fits = |route: &Route| -> Option<Vec<bool>> {
        let template: Vec<&str> = route.path.strip_prefix("/v1/")?.split('/').collect();
        (template.len() == segments.len()).then_some(())?;
        template
            .iter()
            .zip(&segments)
            .map(|(part, segment)| {
                let param = part.starts_with('{');
                (param && !segment.is_empty() || *part == *segment).then_some(param)
            })
            .collect()
    };
    let (_, template) = ROUTES
        .iter()
        .filter_map(|route| fits(route).map(|rank| (rank, route.path)))
        .min_by(|(a, _), (b, _)| a.cmp(b))?;
    let methods: Vec<&str> = Method::ALL
        .into_iter()
        .filter(|method| {
            ROUTES
                .iter()
                .any(|route| route.path == template && route.method == *method)
        })
        .map(Method::name)
        .collect();
    Some(methods.join(", "))
}

/// What is wrong with `items` as those that a server gives in its list of the inbox, or `None`: an
/// item that neither waits for the person nor has an answer under way to its session is closed
/// ([`InboxItemView::listed`]).
fn closed_in_the_list(items: &[InboxItemView]) -> Option<String> {
    let closed = items.iter().find(|item| !item.listed())?;
    Some(format!(
        "the list gives the item {}, which is {:?} with the answer {:?}, where it gives the items that wait, and an answered one only while its answer is on its way, did not arrive, needs words, met another call, came of a rule that is over or is unknown",
        closed.item, closed.state, closed.answer
    ))
}

/// Every needs-you item of the seed log at its last checkpoint, waiting or closed, as the mock
/// reads them (`serve/inbox.rs`), since the views hold no item.
pub(super) fn seed_items(seed: &GoldenLog) -> Vec<InboxItemView> {
    let Some(last) = seed.views.checkpoints.last() else {
        return Vec::new();
    };
    let taken = super::golden::taken(&seed.texts);
    super::serve::inbox::items(&seed.texts, &taken, last.after, &last.views, last.at)
}

/// The id of the command that the check names in the example of the command `route`, so that
/// the answer of the example names it as well: each command its own, by the place of its route in
/// [`ROUTES`], since a server answers an id that it took for another body `409 command_conflict`.
/// A route put before a command route in [`ROUTES`] moves the id of that command, and the
/// example of that route is then written again, as every example is when its answer changes.
pub fn example_command(route: &str) -> String {
    let place = ROUTES
        .iter()
        .position(|known| known.id == route)
        .unwrap_or(ROUTES.len());
    format!("019af463-8f9b-7c00-8abc-{place:012x}")
}

/// The seed log, as the check reads it from the files of the test kit.
fn seed_log() -> Result<GoldenLog, String> {
    GoldenLog::read(&seed::folder()).map_err(|why| why.to_string())
}

/// What a line of the log states.
fn stated(text: &str) -> Option<Stated> {
    let raw = serde_json::value::RawValue::from_string(text.to_owned()).ok()?;
    Stated::of(&raw).ok()
}

/// What each line of a log states, where a store takes the line, and `None` where a store keeps it
/// out: the check reads the seed log as the format says, by the rule of the store
/// ([`taken`](super::golden::taken)).
fn stated_taken(texts: &[String]) -> Vec<Option<Stated>> {
    texts
        .iter()
        .zip(super::golden::taken(texts))
        .map(|(text, taken)| if taken { stated(text) } else { None })
        .collect()
}

/// The id of each line of a log that a store takes, and `None` for a line that it keeps out.
fn ids_taken(texts: &[String]) -> Vec<Option<String>> {
    stated_taken(texts)
        .iter()
        .map(|stated| stated.as_ref().map(|stated| stated.id.to_string()))
        .collect()
}

/// The positions of the seed log, from 1, that the whole log gives: the last place of each id,
/// among the lines that a store takes.
fn last_places(texts: &[String]) -> Vec<usize> {
    let ids = ids_taken(texts);
    (1..=ids.len())
        .filter(|&position| {
            ids[position - 1].is_some()
                && ids[position..]
                    .iter()
                    .all(|later| *later != ids[position - 1])
        })
        .collect()
}

/// The text of each item of a page as it came, read from the text of the answer.
fn item_texts(body: &[u8]) -> Result<Vec<String>, String> {
    #[derive(Deserialize)]
    struct Texts<'a> {
        #[serde(borrow)]
        items: Vec<&'a serde_json::value::RawValue>,
    }
    let read: Texts<'_> = serde_json::from_slice(body).map_err(|why| why.to_string())?;
    Ok(read.items.iter().map(|raw| raw.get().to_owned()).collect())
}

/// The stored text that an item carries: the event of a read item, the text of an unread one.
fn carried(item_text: &str) -> Option<String> {
    #[derive(Deserialize)]
    struct Carried<'a> {
        #[serde(borrow)]
        event: Option<&'a serde_json::value::RawValue>,
        unread: Option<UnreadText>,
    }
    #[derive(Deserialize)]
    struct UnreadText {
        text: String,
    }
    let read: Carried<'_> = serde_json::from_str(item_text).ok()?;
    read.event
        .map(|raw| raw.get().to_owned())
        .or(read.unread.map(|unread| unread.text))
}

/// A stream as the check reads it: its body through the decoding of its framing.
struct Stream {
    status: u16,
    headers: Vec<(String, String)>,
    reader: Box<dyn BufRead>,
    /// The connection, whose wait of a read the listening shortens. Dropped, it ends a stream with
    /// a reset.
    connection: client::Connection,
    /// The wait of the check.
    wait: Wait,
    /// The stop of the check, which a backlog or an end that does not come sets.
    stall: Stall,
    /// The streams that the check holds, which this one is counted among while it is a stream.
    holding: Holding,
}

/// How many streams of `200` the check holds at once, shared by the check and its open streams.
#[derive(Clone, Default)]
struct Holding(Arc<AtomicUsize>);

impl Holding {
    fn now(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}

/// The most comments that a backlog may carry before its `caught_up`: a server comments after a
/// silence of `ALIVE_AFTER_MS`, and the backlog of a still log comes at once.
const BACKLOG_COMMENTS: usize = 100;

impl Stream {
    /// The frames up to `caught_up`, with the text of each event frame, or what went wrong. A
    /// comment is passed over. A backlog that does not reach `caught_up` within the wait of the
    /// check, or within [`BACKLOG_COMMENTS`], stops the check.
    ///
    /// Only a stream answered 200 has frames. Any other answer is what went wrong, whatever its
    /// body: no frame of it is read, so that a case that asks for a stream and does not look at the
    /// status first fails with the status, and the listening after it is never reached.
    fn backlog(&mut self, most: usize) -> Result<Vec<(Frame, String)>, String> {
        if self.status != 200 {
            return Err(format!(
                "the stream is answered {}, where it is 200 and its body is frames",
                self.status
            ));
        }
        let mut frames = Vec::new();
        let mut comments = 0;
        while frames.len() <= most + 3 {
            if comments >= BACKLOG_COMMENTS {
                self.stall.set(&format!(
                    "caught_up, after {BACKLOG_COMMENTS} comments of a backlog"
                ));
                break;
            }
            // What a read gave stands: the reader of the connection alone looks at the mark of
            // the watch, before a read, and says a marked connection as a wait that ran out.
            let text = match client::next_frame(&mut self.reader) {
                Ok(Some(text)) => text,
                Ok(None) => {
                    return Err("the server closed the stream before caught_up".to_owned());
                }
                Err(error) => {
                    let why = client::waited(error, self.wait, "caught_up");
                    if why.kind() == io::ErrorKind::TimedOut {
                        self.stall.set(&why.to_string());
                    }
                    return Err(format!(
                        "the stream gives {} frames and {comments} comments, and then {why}",
                        frames.len()
                    ));
                }
            };
            let frame = Frame::read(&text)
                .map_err(|why| format!("{text:?} is no frame: {why}"))?
                .ok_or_else(|| format!("{text:?} is a frame of no name of this build"))?;
            if frame == Frame::Alive {
                comments += 1;
                continue;
            }
            let caught_up = matches!(frame, Frame::CaughtUp(_));
            frames.push((frame, text));
            if caught_up {
                return Ok(frames);
            }
        }
        Err(format!(
            "the stream gives {} frames and {comments} comments and no caught_up, where the backlog has at most {most} items and caught_up comes after them",
            frames.len()
        ))
    }
}

impl Drop for Stream {
    /// Ends the stream as the module doc of `client.rs` says: a stream with a reset, at once, as
    /// its connection drops right after this, and any other answer by the close of the server,
    /// which the check waits for within its wait. A close that does not come stops the check, and
    /// that connection ends with a reset as well. After a stop, or where a read saw the close
    /// already, it waits for nothing.
    fn drop(&mut self) {
        if self.status == 200 {
            self.holding.0.fetch_sub(1, Ordering::SeqCst);
            return;
        }
        if self.stall.why().is_some() || self.connection.closed() {
            return;
        }
        if let Err(why) = self.connection.await_close(self.wait)
            && why.kind() == io::ErrorKind::TimedOut
        {
            self.stall.set(&why.to_string());
        }
    }
}

/// The reader of an answer to a request of the stream that is no stream: its body. A read of it
/// whose wait ran out sets the stall to what did not come, the body of the answer, so that the
/// check stops there and says so, whichever path read the body. The connection is read no more
/// after such a read (the module doc of `client.rs`), and the drop of its stream then waits for no
/// close.
struct BodyOf {
    reader: Box<dyn BufRead>,
    stall: Stall,
    wait: Wait,
}

impl BodyOf {
    /// Sets the stall where `error` says that the wait of a read ran out.
    fn note(stall: &Stall, wait: Wait, error: &io::Error) {
        if client::ran_out(error) {
            let ran_out = io::Error::from(io::ErrorKind::TimedOut);
            stall.set(&client::waited(ran_out, wait, "the body of the answer").to_string());
        }
    }
}

impl io::Read for BodyOf {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let Self {
            reader,
            stall,
            wait,
        } = self;
        io::Read::read(reader, buf).inspect_err(|error| Self::note(stall, *wait, error))
    }
}

impl BufRead for BodyOf {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        let Self {
            reader,
            stall,
            wait,
        } = self;
        reader
            .fill_buf()
            .inspect_err(|error| Self::note(stall, *wait, error))
    }

    fn consume(&mut self, amount: usize) {
        self.reader.consume(amount);
    }
}

impl Check {
    /// Records a failure. After a wait ran out, or the run did, the first failure is the one that
    /// says what the check waited for and where; the check records it and one line that says that
    /// it stops, and nothing after them, since every later case went unasked. Where the first
    /// failure after the stop is of a case that the stop did not end, as a run that ran out while a
    /// case failed or a stream that its drop waited for, a line of the stop's own says what the
    /// check waited for before the line that it stops.
    fn fail(&mut self, place: impl Into<String>, what: impl Into<String>) {
        if self.stopped {
            return;
        }
        let what = what.into();
        // The stall is read once: the bound of the run sets it from a thread of its own at any
        // moment, and whether the check stops here and what its stop says rest on one reading.
        let stall = self.stall.why();
        let said = stall
            .as_ref()
            .filter(|why| !what.contains(why.as_str()))
            .cloned();
        self.failures.push(Failure {
            place: place.into(),
            what,
        });
        if stall.is_some() {
            self.stopped = true;
            if let Some(why) = said {
                self.failures.push(Failure {
                    place: "the stop of the check".to_owned(),
                    what: why,
                });
            }
            self.failures.push(Failure {
                place: "the check".to_owned(),
                what: format!(
                    "it stops at the failure above and asks nothing more, the wait of each request being {:?}: every later case asks the server again, and a server that gave no answer, or one too slow for a run, would hold each as long (the module doc of check.rs, Every wait is bounded)",
                    self.wait
                ),
            });
        }
    }

    /// The headers of a request that passes the door.
    fn passing(&self) -> Vec<(&'static str, String)> {
        let bearer = match &self.opened {
            Some(page) if self.by_page => page.as_str(),
            _ => &self.token,
        };
        vec![
            ("Host", self.address.clone()),
            ("Authorization", format!("Bearer {bearer}")),
        ]
    }

    /// Asks the server within the wait of the check, or says why it could not. A wait that ran
    /// out stops the check; once it stopped, nothing is asked.
    fn exchange(
        &mut self,
        method: &str,
        target: &str,
        headers: &[(&str, String)],
        body: &[u8],
    ) -> Result<Answer, String> {
        if let Some(why) = self.stall.why() {
            return Err(format!(
                "not asked: the check stopped at a wait that ran out, where {why}"
            ));
        }
        let (headers, nonce) = self.with_nonce(headers);
        self.sent += 1;
        let asked = if std::mem::take(&mut self.closing) {
            self.client
                .ask_closing(method, target, &headers, body, self.wait)
        } else {
            self.client.ask(method, target, &headers, body, self.wait)
        };
        let answer = asked.map_err(|why| {
            if why.kind() == io::ErrorKind::TimedOut || client::gave_no_answer(&why) {
                let said = format!("{method} {target}: {why}");
                self.stall.set(&said);
                said
            } else {
                format!(
                    "{method} {target} got no answer: {why}. Is the server running on {}?",
                    self.address
                )
            }
        })?;
        self.allow_held(method, target, answer.status, &answer.headers);
        if let Some(nonce) = &nonce {
            self.proof_held(method, target, nonce, &answer.headers);
        }
        Ok(answer)
    }

    /// The one place where the check holds a `405` to its `Allow`, whatever case asked it: every
    /// answer and every stream passes here.
    fn allow_held(
        &mut self,
        method: &str,
        target: &str,
        status: u16,
        headers: &[(String, String)],
    ) {
        if status != ErrorCode::MethodNotAllowed.status() {
            return;
        }
        let allow: Vec<&str> = headers
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case("Allow"))
            .map(|(_, value)| value.as_str())
            .collect();
        let allow = allow.join(", ");
        let place = format!("the 405 of {method} {target}");
        match allow_of(method, target) {
            Some(want) if allow == want => {}
            Some(want) => self.fail(
                place,
                format!(
                    "it has Allow {allow:?}, where it has {want:?}: a 405 names in Allow GET, POST where the door refused the method, and else the methods that ROUTES gives for its path (the module doc of routes.rs, door::refused and door::headers)"
                ),
            ),
            None => self.fail(
                place,
                "no route has the path, where only the path of a route is answered 405 under GET or POST, and a path of no route is 404 (the module doc of routes.rs)",
            ),
        }
    }

    /// Asks the server, or records why it could not.
    fn ask(
        &mut self,
        place: &str,
        method: &str,
        target: &str,
        headers: &[(&str, String)],
        body: &[u8],
    ) -> Option<Answer> {
        match self.exchange(method, target, headers, body) {
            Ok(answer) => Some(answer),
            Err(why) => {
                self.fail(place, why);
                None
            }
        }
    }

    /// Asks with a request that passes the door and reads a body of `T`, or records why not.
    fn get<T: DeserializeOwned>(&mut self, place: &str, target: &str) -> Option<(T, Answer)> {
        let passing = self.passing();
        let answer = self.ask(place, "GET", target, &passing, b"")?;
        if answer.status != 200 {
            self.fail(
                place,
                format!(
                    "GET {target} is {} with {}, where it is 200",
                    answer.status,
                    String::from_utf8_lossy(&answer.body)
                ),
            );
            return None;
        }
        match serde_json::from_slice(&answer.body) {
            Ok(read) => Some((read, answer)),
            Err(why) => {
                self.fail(
                    place,
                    format!("the body of GET {target} does not read as its type: {why}"),
                );
                None
            }
        }
    }

    /// Opens the stream with the headers of a request that passes the door and `more`.
    ///
    /// It looks at the stall before every request, the first and each one after a pause, so that
    /// it asks nothing once a wait ran out or the bound of the run did, which a thread of its own
    /// sets at any moment, a pause included.
    fn open(&mut self, place: &str, target: &str, more: &[(&str, String)]) -> Option<Stream> {
        let mut headers = self.passing();
        headers.extend(more.iter().cloned());
        let mut pause = AGAIN_FIRST;
        let mut paused = Wait::ZERO;
        loop {
            if let Some(why) = self.stall.why() {
                self.fail(
                    place,
                    format!("not asked: the check stopped at a wait that ran out, where {why}"),
                );
                return None;
            }
            let (sent, nonce) = self.with_nonce(&headers);
            self.sent += 1;
            let opened = match client::open(&self.address, target, &sent, self.wait) {
                Ok(opened) => opened,
                Err(why) => {
                    let said = format!("GET {target} got no answer: {why}");
                    if why.kind() == io::ErrorKind::TimedOut || client::gave_no_answer(&why) {
                        self.stall.set(&said);
                    }
                    self.fail(place, said);
                    return None;
                }
            };
            self.allow_held("GET", target, opened.status, &opened.headers);
            if let Some(nonce) = &nonce {
                self.proof_held("GET", target, nonce, &opened.headers);
            }
            if opened.status == 200 {
                self.holding.0.fetch_add(1, Ordering::SeqCst);
            }
            let reader: Box<dyn BufRead> = if opened.status == 200 {
                opened.reader
            } else {
                Box::new(BodyOf {
                    reader: opened.reader,
                    stall: self.stall.clone(),
                    wait: self.wait,
                })
            };
            let mut stream = Stream {
                status: opened.status,
                headers: opened.headers,
                reader,
                connection: opened.connection,
                wait: self.wait,
                stall: self.stall.clone(),
                holding: self.holding.clone(),
            };
            let held = self.holding.now();
            if stream.status != 503 || held >= STREAMS_MOST {
                return Some(stream);
            }
            // A 503 busy while the check holds fewer than the most: the server still counts a
            // stream that the check reset a moment ago, and is asked again.
            let mut body = Vec::new();
            let read = io::Read::read_to_end(&mut stream.reader, &mut body);
            let busy = serde_json::from_slice::<Problem>(&body)
                .is_ok_and(|problem| problem.error == ErrorCode::Busy);
            stream.reader = Box::new(io::Cursor::new(body));
            if read.is_err() || !busy {
                return Some(stream);
            }
            drop(stream);
            if self.stalled() {
                // The drop of the refusal stopped the check: no pause, and the look before the
                // next request says so.
                continue;
            }
            if paused >= self.wait {
                let why = format!(
                    "GET {target} is 503 busy for {paused:?} while the check holds {held} streams of the server, fewer than STREAMS_MOST, {STREAMS_MOST}: the server does not give the place of a stream back once its client reset it (the module doc of door.rs, The connection, and of check.rs, The place of an ended stream)"
                );
                self.stall.set(&why);
                self.fail(place, why);
                return None;
            }
            client::pause(pause);
            paused += pause;
            self.again += 1;
            pause = (pause * 2).min(AGAIN_MOST);
        }
    }

    fn all(&mut self) {
        if Token::try_from(self.token.clone()).is_err() {
            self.fail(
                "the token",
                "the token given is not 43 characters of base64url: pass the token of the api.json of the server under check",
            );
            return;
        }
        if !self.resources() {
            return;
        }
        self.door();
        self.nonces();
        self.paths();
        self.pages();
        let Some(whole) = self.whole() else {
            return;
        };
        self.examples(&whole);
        self.router(&whole);
        self.stored_texts(&whole);
        self.again(&whole);
        self.cursors(&whole);
        self.refusals(&whole);
        self.by_page = true;
        self.narrowing(&whole);
        self.follow(&whole);
        self.by_page = false;
        self.stream(&whole);
    }

    /// Reads what the server serves, `GET /v1/installation`, and keeps the routes of the resources
    /// that it does not name under `serves` (the module doc, "A resource that the server does not
    /// serve yet"). Gives whether the check can go on: it cannot where the installation does not
    /// read, or where the server does not serve a resource that the check reads it by.
    fn resources(&mut self) -> bool {
        let place = "what the server serves, GET /v1/installation";
        // The one plain request of a run that says `Connection: close` (the module doc, "The
        // connections of a run").
        self.closing = true;
        let Some((installation, _)) = self.get::<Installation>(place, "/v1/installation") else {
            return false;
        };
        let unserved: Vec<&Route> = ROUTES
            .iter()
            .filter(|route| !installation.serves.contains(&route.resource))
            .collect();
        self.unserved = unserved.iter().map(|route| route.id).collect();
        self.left_out = unserved.iter().map(|route| route.resource.name()).collect();
        let missing: Vec<&str> = [
            Resource::Installation,
            Resource::Events,
            Resource::Codes,
            Resource::Open,
        ]
        .into_iter()
        .filter(|resource| !installation.serves.contains(resource))
        .map(Resource::name)
        .collect();
        if missing.is_empty() {
            return true;
        }
        self.fail(
            place,
            format!(
                "the server does not name {missing:?} under serves, and the check reads a server by installation, events, codes and open: it checks a server from the day that it serves them (the module doc of check.rs, A resource that the server does not serve yet)"
            ),
        );
        false
    }

    /// Listens on a stream after its `caught_up` for [`LISTEN_MS`] with no frame, or for
    /// [`LISTEN_COMMENTS`] comments, and fails for any other frame: the log is still. A wait that
    /// ran out is the silence that it listens for, the listening's own or the end of the wait of
    /// the stream. A close of the server fails, and so does any other error of the stream: a reset
    /// of the server, or a frame that is no UTF-8 or is too long.
    fn listen(&mut self, place: &str, stream: &mut Stream) {
        stream.connection.read_within(Wait::from_millis(LISTEN_MS));
        for _ in 0..LISTEN_COMMENTS {
            match client::next_frame(&mut stream.reader) {
                Ok(Some(text)) => match Frame::read(&text) {
                    Ok(Some(Frame::Alive)) => {}
                    _ => {
                        self.fail(
                            place,
                            format!(
                                "the stream gives {text:?} after caught_up, where a still log gives nothing but comments: the backlog ends at caught_up"
                            ),
                        );
                        return;
                    }
                },
                Ok(None) => {
                    self.fail(place, "the server closed the stream after caught_up");
                    return;
                }
                Err(error) if client::ran_out(&error) => return,
                Err(error) => {
                    self.fail(
                        place,
                        format!(
                            "the stream ends in an error after caught_up, {error}, where a still log gives nothing but comments"
                        ),
                    );
                    return;
                }
            }
        }
    }

    /// Holds that the positions of the items of a read rise strictly from `from`: the position of
    /// the cursor that the read starts after, 0 for a read from the beginning, or the position of
    /// the last item of the page before in a walk. Each item is placed by the index of the golden
    /// log: the position in the seed log of the item of the whole log that has its cursor. Gives
    /// the position of the last item, from which the next page of a walk rises, or `from` where the
    /// read gives none. One failure at most for a read.
    fn rising<'a>(
        &mut self,
        place: &str,
        whole: &Whole,
        from: usize,
        cursors: impl IntoIterator<Item = &'a str>,
    ) -> usize {
        let mut last = from;
        for cursor in cursors {
            let Some(position) = whole.position_of(cursor) else {
                self.fail(
                    place,
                    format!(
                        "the read gives an item at {cursor}, which no item of the whole log has: on a still log each item of a read stands at the last change of its id, which the whole log gives"
                    ),
                );
                return last;
            };
            if position <= last {
                self.fail(
                    place,
                    format!(
                        "the read gives the item at line {position} of the seed log ({cursor}) after the one at line {last}, where the positions of a read rise strictly: within a page, across the pages of a walk, and on a stream from its cursor on. Each item comes in the order of the log, a left at the position of its id's last change among the events (the module doc of live.rs, The promise)"
                    ),
                );
                return last;
            }
            last = position;
        }
        last
    }

    /// The headers that every answer carries, and none that no answer carries.
    fn answer_headers(&mut self, place: &str, answer: &Answer) {
        let wants = [
            ("Cache-Control", "no-store"),
            ("X-Content-Type-Options", "nosniff"),
        ];
        for (name, value) in wants {
            if answer.header(name) != [value] {
                self.fail(
                    place,
                    format!(
                        "the answer has {name}: {:?}, where every answer has {value}: the headers come from door::headers",
                        answer.header(name)
                    ),
                );
            }
        }
        let challenge = answer.header("WWW-Authenticate");
        if (answer.status == 401) != (challenge == ["Bearer"]) {
            self.fail(
                place,
                format!(
                    "a {} has WWW-Authenticate {challenge:?}, where a 401 and only a 401 has Bearer",
                    answer.status
                ),
            );
        }
        let banned = answer.headers.iter().find(|(name, _)| {
            let name = name.to_ascii_lowercase();
            name.starts_with("access-control-") || name == "set-cookie"
        });
        if let Some((name, _)) = banned {
            self.fail(
                place,
                format!("the answer has the header {name}, where no answer has a header of CORS or a Set-Cookie"),
            );
        }
    }

    /// The credential of a page that the check opens on the server: a code from `POST /v1/codes`
    /// with the token, handed to `POST /v1/open`.
    fn open_page(&mut self) -> Option<Token> {
        let place = "a page that the check opens";
        let code = match self.draw_code() {
            Ok(code) => code,
            Err(why) => {
                self.fail(place, why);
                return None;
            }
        };
        let host = [("Host", self.address.clone())];
        let body = serde_json::json!({ "code": code }).to_string();
        let answer = self.ask(place, "POST", "/v1/open", &host, body.as_bytes())?;
        match serde_json::from_slice::<Credential>(&answer.body) {
            Ok(credential) if answer.status == 200 => Some(credential.token),
            _ => {
                self.fail(
                    place,
                    format!(
                        "POST /v1/open with a code just drawn is {} {}, where it is 200 with a credential",
                        answer.status,
                        String::from_utf8_lossy(&answer.body)
                    ),
                );
                None
            }
        }
    }

    /// Every case of the door's table.
    fn door(&mut self) {
        let Some(port) = self
            .address
            .rsplit_once(':')
            .and_then(|(_, port)| port.parse::<u16>().ok())
        else {
            self.fail(
                "the address",
                format!("{:?} is not 127.0.0.1:<port>", self.address),
            );
            return;
        };
        let Ok(token) = Token::try_from(self.token.clone()) else {
            return;
        };
        let Some(page) = self.open_page() else {
            return;
        };
        self.opened = Some(page.clone());
        let door_codes = [
            ErrorCode::HostRefused,
            ErrorCode::OriginRefused,
            ErrorCode::TokenMissing,
            ErrorCode::TokenRefused,
            ErrorCode::TokenNeeded,
            ErrorCode::MethodNotAllowed,
        ];
        let under = door::Under {
            port,
            token: &token,
            page: &page,
            dev: DEV_ORIGIN,
        };
        let table = door::table(&under);
        self.door_before_body(&table, &door_codes);
        for case in table {
            if let Err(code) = case.expect {
                self.asked.insert(code.name());
            }
            let place = format!(
                "the door, {} {}, case {:?}",
                case.method,
                case.target.split('?').next().unwrap_or(""),
                case.name
            );
            let Some(answer) = self.ask(&place, case.method, &case.target, &case.headers, b"")
            else {
                continue;
            };
            self.answer_headers(&place, &answer);
            let problem: Option<Problem> = serde_json::from_slice(&answer.body).ok();
            // The door refuses with 405 only a method that no route takes as it came, so a 405 to
            // GET or POST is the route's. The Allow of a 405 is held where every answer passes, by
            // allow_held.
            let refused = problem
                .as_ref()
                .map(|problem| problem.error)
                .filter(|code| door_codes.contains(code))
                .filter(|code| {
                    *code != ErrorCode::MethodNotAllowed || Method::from_name(case.method).is_none()
                });
            // An answer to HEAD has no body, so its status alone says the refusal.
            let head = case.method == "HEAD";
            match case.expect {
                Ok(()) => {
                    if let Some(code) = refused {
                        self.fail(
                            &place,
                            format!(
                                "the request is refused with {code}, where it passes the door: the server decides by door::admit"
                            ),
                        );
                    }
                }
                Err(code) => {
                    let said = if head {
                        answer.body.is_empty()
                    } else {
                        refused == Some(code)
                    };
                    if answer.status != code.status() || !said {
                        self.fail(
                            &place,
                            format!(
                                "the request is answered {} {}, where the door refuses it with {} {code}{}: the server decides by door::admit before any route and answers with door::refusal and door::refused",
                                answer.status,
                                String::from_utf8_lossy(&answer.body),
                                code.status(),
                                if head { " and no body, as an answer to HEAD has none" } else { "" }
                            ),
                        );
                    }
                }
            }
        }
    }

    /// The door comes before the body (the module doc of `door.rs`, "The request as a whole"): for
    /// each rule of the door, its first case of the table that is no `HEAD` is asked again with a
    /// body in chunks whose framing does not read, a chunk size that is none, and is answered with
    /// the refusal of the door all the same.
    fn door_before_body(&mut self, table: &[door::Case], codes: &[ErrorCode]) {
        for code in codes {
            let Some(case) = table
                .iter()
                .find(|case| case.expect == Err(*code) && case.method != "HEAD")
            else {
                self.fail(
                    "the door before the body",
                    format!("the table of the door has no case of {code} but on HEAD: door::table"),
                );
                continue;
            };
            let place = format!(
                "the door before the body, {} {}, case {:?} with a chunk size that is none",
                case.method,
                case.target.split('?').next().unwrap_or(""),
                case.name
            );
            let mut headers = case.headers.clone();
            headers.push(("Transfer-Encoding", "chunked".to_owned()));
            let Some(answer) = self.ask(&place, case.method, &case.target, &headers, b"zz\r\n")
            else {
                continue;
            };
            let problem: Option<Problem> = serde_json::from_slice(&answer.body).ok();
            if answer.status != code.status() || problem.map(|problem| problem.error) != Some(*code)
            {
                self.fail(
                    &place,
                    format!(
                        "the request is answered {} {}, where the door refuses it with {} {code} whatever its body is: a server judges the door on the head, before it reads a body (the module doc of door.rs, The request as a whole)",
                        answer.status,
                        String::from_utf8_lossy(&answer.body),
                        code.status()
                    ),
                );
            }
        }
    }

    /// The nonces that are proven and those that are not (the module doc, The proof): a nonce in
    /// upper case is proven, on a request that passes and on one that the door refuses; a nonce of
    /// another form, and two, get no proof and no refusal, the answer being that of the request
    /// without them.
    fn nonces(&mut self) {
        let Some(key) = self.proof.clone() else {
            return;
        };
        let target = "/v1/installation";
        let passing = self.passing();
        let host = passing[..1].to_vec();
        let upper = self.nonce();
        for (case, headers, status) in [
            ("a request that passes", passing.clone(), 200),
            ("a request that the door refuses", host.clone(), 401),
        ] {
            let place = format!("a nonce in upper case, {case}");
            let mut headers = headers;
            headers.push((NONCE, upper.text().to_uppercase()));
            let Some(answer) = self.ask(&place, "GET", target, &headers, b"") else {
                continue;
            };
            let proof = key.prove(&upper);
            if answer.status != status || answer.header(PROOF) != [proof.as_str()] {
                self.fail(
                    place,
                    format!(
                        "GET {target} is answered {} with {PROOF} {:?}, where it is {status} with the proof of the nonce {proof:?}: a nonce is 32 hexadecimal digits in either case (the module doc of hive_api::contract::proof)",
                        answer.status,
                        answer.header(PROOF)
                    ),
                );
            }
        }
        let well_formed = self.nonce().text();
        let wrong: [(&str, Vec<String>); 5] = [
            ("of 31 digits", vec![well_formed[..31].to_owned()]),
            ("of 33 digits", vec![format!("{well_formed}0")]),
            (
                "that is no number",
                vec![format!("{}zz", &well_formed[..30])],
            ),
            ("that is empty", vec![String::new()]),
            ("given twice", vec![well_formed.clone(), well_formed]),
        ];
        for (case, nonces) in wrong {
            for (refused, headers, status) in [
                ("", passing.clone(), 200),
                (", on a request that the door refuses", host.clone(), 401),
            ] {
                let place = format!("a nonce {case}{refused}");
                let mut headers = headers;
                headers.extend(nonces.iter().map(|nonce| (NONCE, nonce.clone())));
                let Some(answer) = self.ask(&place, "GET", target, &headers, b"") else {
                    continue;
                };
                if answer.status != status || !answer.header(PROOF).is_empty() {
                    self.fail(
                        place,
                        format!(
                            "GET {target} is answered {} with {PROOF} {:?}, where it is {status}, as without the nonce, and has no proof: a nonce of another form, or two, gets no proof and no refusal (the module doc of hive_api::contract::proof)",
                            answer.status,
                            answer.header(PROOF)
                        ),
                    );
                }
            }
        }
    }

    /// Paths near the path of every route, which no route has.
    fn paths(&mut self) {
        let passing = self.passing();
        for route in ROUTES {
            let path = route.example_path();
            let variants = [
                format!("{path}/"),
                format!("{path}/more/deeper"),
                path.to_uppercase(),
                path.replacen("/v1/", "/v1//", 1),
                path.replacen("/v1/", "/v2/", 1),
            ];
            let (method, want) = (route.method.name(), ErrorCode::NotFound);
            self.asked.insert(want.name());
            for variant in variants {
                let place = format!("the path {method} {variant}, near {}", route.id);
                let Some(answer) = self.ask(&place, method, &variant, &passing, b"") else {
                    continue;
                };
                let problem: Option<Problem> = serde_json::from_slice(&answer.body).ok();
                if answer.status != want.status()
                    || problem.map(|problem| problem.error) != Some(want)
                {
                    self.fail(
                        &place,
                        format!(
                            "the path is answered {}, where no route has it and it is {} {want}: the server takes the route from what passed door::admit, never from a path that it parsed itself",
                            answer.status,
                            want.status()
                        ),
                    );
                }
            }
        }
    }

    /// [`Check::walked`], of a list whose items nothing more is asked of.
    fn walk<T: DeserializeOwned + PartialEq + fmt::Debug>(&mut self, path: &str) {
        self.walked::<T>(path);
    }

    /// Walks a list one item at a time, and holds each page to its limit, one item, and the walk to
    /// the whole list, and gives the items that it met. The walk ends at a page that holds more than
    /// its limit.
    fn walked<T: DeserializeOwned + PartialEq + fmt::Debug>(&mut self, path: &str) -> Vec<T> {
        let place = format!("the pages of {path}");
        let Some((whole, _)) =
            self.get::<hive_api::contract::views::Page<T>>(&place, &format!("{path}?limit=1000"))
        else {
            return Vec::new();
        };
        let mut walked = Vec::new();
        let mut next: Option<String> = None;
        let mut asked = BTreeSet::new();
        for _ in 0..=whole.items.len() + 1 {
            let target = match &next {
                None => format!("{path}?limit=1"),
                Some(token) => format!("{path}?limit=1&next={token}"),
            };
            let Some((page, _)) = self.get::<hive_api::contract::views::Page<T>>(&place, &target)
            else {
                return Vec::new();
            };
            if page.items.len() > 1 {
                self.fail(
                    &place,
                    format!(
                        "a page asked with limit=1 holds {} items, where a page holds at most as many items as its limit",
                        page.items.len()
                    ),
                );
                return Vec::new();
            }
            walked.extend(page.items);
            match page.next {
                Some(token) if !asked.insert(token.as_str().to_owned()) => {
                    self.fail(
                        &place,
                        format!(
                            "the pages come back to the token {}, which the walk asked already: a page token names where the next page starts, after the page that gave it",
                            token.as_str()
                        ),
                    );
                    return Vec::new();
                }
                Some(token) => next = Some(token.as_str().to_owned()),
                None => break,
            }
        }
        if walked != whole.items {
            self.fail(
                &place,
                format!(
                    "a walk of one item a page gives {} items, where the whole list has {}, each once and in its order: a page token names where the next page starts",
                    walked.len(),
                    whole.items.len()
                ),
            );
        }
        walked
    }

    /// Walks every list that pages, each of a resource that the server serves.
    fn pages(&mut self) {
        for route in [
            "runs.list",
            "agents.list",
            "sessions.list",
            "placements.list",
            "router.sessions",
            "findings.list",
            "tasks.list",
            "inbox.list",
        ] {
            if !self.serves(route) {
                continue;
            }
            self.narrowed_by.insert((route, "limit"));
            self.narrowed_by.insert((route, "next"));
            match route {
                "runs.list" => self.walk::<RunView>("/v1/runs"),
                "agents.list" => self.walk::<AgentView>("/v1/agents"),
                "sessions.list" => self.walk::<SessionView>("/v1/sessions"),
                "placements.list" => {
                    self.walk::<hive_api::contract::views::PlacementView>("/v1/placements");
                }
                "router.sessions" => self.walk::<RouterSessionView>("/v1/router/sessions"),
                "findings.list" => self.walk::<FindingView>("/v1/findings"),
                "tasks.list" => self.walk::<TaskView>("/v1/tasks"),
                _ => {
                    let items = self.walked::<InboxItemView>("/v1/inbox");
                    if let Some(why) = closed_in_the_list(&items) {
                        self.fail("the pages of /v1/inbox", why);
                    }
                }
            }
        }
    }

    /// The whole log, and its items held to the seed log by their order.
    fn whole(&mut self) -> Option<Whole> {
        let place = "the whole log, GET /v1/events?limit=1000";
        let seed = match seed_log() {
            Ok(seed) => seed,
            Err(why) => {
                self.fail(place, why);
                return None;
            }
        };
        let (page, answer) = self.get::<EventPage>(place, "/v1/events?limit=1000")?;
        let texts = match item_texts(&answer.body) {
            Ok(texts) => texts,
            Err(why) => {
                self.fail(place, why);
                return None;
            }
        };
        let positions = last_places(&seed.texts);
        if page.items.len() != positions.len() || page.next.is_some() {
            self.fail(
                place,
                format!(
                    "the server gives {} items, where the seed log holds {} ids: does the server answer from the whole seed log?",
                    page.items.len(),
                    positions.len()
                ),
            );
            return None;
        }
        Some(Whole {
            newest: page.cursor.as_str().to_owned(),
            items: page.items,
            texts,
            positions,
            seed,
        })
    }

    /// Every example of the folder.
    fn examples(&mut self, whole: &Whole) {
        let read = match read_examples(&examples()) {
            Ok(read) => read,
            Err(why) => {
                self.fail("the examples", why);
                return;
            }
        };
        for (file, example) in read {
            let place = format!("the example {}", shown(&file));
            if example.log != seed::NAME {
                continue;
            }
            // A command of a session is refused at the door while the setting steer is off,
            // before a server answers a route of a resource that it does not serve.
            if !self.serves(&example.route) && !refusals::off_by_steer(&example.route) {
                self.example_unserved(whole, &place, &example);
                continue;
            }
            // The example of a resource that the mock leaves out holds nothing of a server that
            // serves it (the module doc, "A resource that the server does not serve yet").
            if mock_leaves_out(&example.answer) {
                continue;
            }
            match self.answer_of(whole, &example.request, &example.route) {
                Err(why) => self.fail(&place, why),
                Ok((status, body)) => {
                    if status != example.answer.status {
                        self.fail(
                            &place,
                            format!(
                                "the answer is {status}, where the example has {}",
                                example.answer.status
                            ),
                        );
                    }
                    // The example names every resource that the mock serves. A server names those
                    // that it serves, in the order of the example. A prediction and a drift are
                    // what a server makes of the requests, which no golden log holds.
                    let want = match example.route.as_str() {
                        "installation.get" => serving(&example.answer.body, &body),
                        "router.sessions" => router::made(&example.answer.body, &body),
                        "accounts.list" => ordered(&example.answer.body, &body, whole),
                        "inbox.rules.declared" => hashed(&example.answer.body, &body),
                        _ => example.answer.body.clone(),
                    };
                    if let Err(why) = same(&want, &body, whole, "") {
                        self.fail(
                            &place,
                            format!("{why}. The example holds the answer of the mock: if the contract changed, make the examples again as the module doc of mock_api says"),
                        );
                    }
                }
            }
        }
    }

    /// The example of a route of a resource that the server does not serve: asked as it says, it
    /// is `501 not_built`.
    fn example_unserved(&mut self, whole: &Whole, place: &str, example: &Example) {
        let target = whole.target(&example.request.target);
        let passing = self.passing();
        let Some(answer) = self.ask(place, &example.request.method, &target, &passing, b"") else {
            return;
        };
        let problem: Option<Problem> = serde_json::from_slice(&answer.body).ok();
        let code = ErrorCode::NotBuilt;
        if answer.status != code.status() || problem.map(|problem| problem.error) != Some(code) {
            self.fail(
                place,
                format!(
                    "the answer is {} {}, where it is {} {code}: the server does not name the resource of {} under serves, and a route of a resource that a server does not serve is answered so as soon as it is found (the module doc of routes.rs)",
                    answer.status,
                    String::from_utf8_lossy(&answer.body),
                    code.status(),
                    example.route
                ),
            );
        }
    }

    /// The answer to the request of an example: its status and its body, or its frames up to
    /// `caught_up`.
    fn answer_of(
        &mut self,
        whole: &Whole,
        request: &ExampleRequest,
        route: &str,
    ) -> Result<(u16, Value), String> {
        let target = whole.target(&request.target);
        if route == "events.live" {
            let mut stream = self
                .open("the example of events.live", &target, &[])
                .ok_or("the stream does not open")?;
            let status = stream.status;
            let frames = stream.backlog(whole.items.len())?;
            let from = after_in(&target)
                .and_then(|after| whole.position_of(after))
                .unwrap_or(0);
            self.rising(
                "the example of events.live",
                whole,
                from,
                backlog_cursors(&frames),
            );
            let frames = frames.iter().map(|(_, text)| frame_value(text)).collect();
            return Ok((status, Value::Array(frames)));
        }
        let mut body = request.body.clone();
        if let Some(body) = &mut body {
            let code = self.draw_code()?;
            replace_drawn(body, &code);
        }
        let bytes = body
            .map(|body| serde_json::to_vec(&body))
            .transpose()
            .map_err(|why| why.to_string())?
            .unwrap_or_default();
        let mut passing = self.passing();
        if ROUTES
            .iter()
            .any(|known| known.id == route && known.answer.is_command())
        {
            passing.push((COMMAND, example_command(route)));
        }
        let answer = self.exchange(&request.method, &target, &passing, &bytes)?;
        if route == "events.list" && answer.status == 200 {
            let from = after_in(&target)
                .and_then(|after| whole.position_of(after))
                .unwrap_or(0);
            if let Ok(page) = serde_json::from_slice::<EventPage>(&answer.body) {
                self.rising(
                    "the example of events.list",
                    whole,
                    from,
                    cursors_of(&page.items),
                );
            }
        }
        let body = serde_json::from_slice(&answer.body)
            .map_err(|why| format!("the body is no JSON: {why}"))?;
        Ok((answer.status, body))
    }

    /// A one-time code of the server, for the example of `POST /v1/open`.
    fn draw_code(&mut self) -> Result<String, String> {
        let passing = self.passing();
        let answer = self.exchange("POST", "/v1/codes", &passing, b"")?;
        let code: CodeView = serde_json::from_slice(&answer.body)
            .map_err(|why| format!("POST /v1/codes gives no code: {why}"))?;
        Ok(code.code.as_str().to_owned())
    }

    /// Every item carries its stored text as it is stored, byte for byte: the unread one as the
    /// text that came, and every read one as this build writes it, which the seed log is written
    /// in.
    fn stored_texts(&mut self, whole: &Whole) {
        for (at, (text, position)) in whole.texts.iter().zip(&whole.positions).enumerate() {
            let stored = &whole.seed.texts[position - 1];
            let place = format!(
                "the item {} of the whole log, line {position} of the seed log",
                at + 1
            );
            match carried(text) {
                Some(carried) if carried == *stored => {}
                Some(carried) => {
                    let differs = carried
                        .bytes()
                        .zip(stored.bytes())
                        .position(|(a, b)| a != b)
                        .unwrap_or(carried.len().min(stored.len()));
                    self.fail(
                        &place,
                        format!(
                            "the text of the event differs from the stored line from byte {differs} on: an item carries its text by EventItem::of, the unread one byte for byte"
                        ),
                    );
                }
                None => self.fail(&place, "the item carries no event and no unread text"),
            }
        }
        if !whole
            .items
            .iter()
            .any(|item| matches!(item, EventItem::Unread { .. }))
        {
            self.fail(
                "the whole log",
                "no item is unread, where the seed log holds an event of a kind that no build knows",
            );
        }
        if let Some(EventItem::Unread { unread, .. }) = whole
            .items
            .iter()
            .find(|item| matches!(item, EventItem::Unread { .. }))
        {
            let target = format!("/v1/events/{}", unread.id.0);
            let place = format!("GET {target}");
            if let Some((one, answer)) = self.get::<One<EventItem>>(&place, &target) {
                let unread_text = item_text_of_one(&answer.body).and_then(|text| carried(&text));
                let stored = whole
                    .items
                    .iter()
                    .zip(&whole.texts)
                    .find(|(item, _)| **item == one.item)
                    .and_then(|(_, text)| carried(text));
                if unread_text.is_none() || unread_text != stored {
                    self.fail(
                        &place,
                        "the unread event by its id is not the text that the whole log gives",
                    );
                }
            }
        }
    }

    /// An id at two places of the log that a store takes comes once, at its last place, and says
    /// `again` after a cursor that lies after its first place.
    fn again(&mut self, whole: &Whole) {
        let ids = ids_taken(&whole.seed.texts);
        let twice = (1..=ids.len())
            .find(|&first| ids[first - 1].is_some() && ids[first..].contains(&ids[first - 1]));
        let Some(first) = twice else {
            self.fail(
                "again",
                "the seed log holds no id at two places that a store takes",
            );
            return;
        };
        let place = "again, an id that comes at a second place".to_owned();
        if whole.items.iter().any(EventItem::again) {
            self.fail(
                &place,
                "an item of the whole log from its start says again, where none held an earlier place at or before the start",
            );
        }
        let Some(k) = whole.positions.iter().position(|&p| p > first) else {
            return;
        };
        let Some(after) = whole.cursor(k + 1) else {
            return;
        };
        let target = format!("/v1/events?limit=1000&after={after}");
        let Some((page, _)) = self.get::<EventPage>(&place, &target) else {
            return;
        };
        let again: Vec<bool> = page.items.iter().map(EventItem::again).collect();
        let cut = whole.positions[k];
        self.rising(&place, whole, cut, cursors_of(&page.items));
        let want: Vec<bool> = whole.positions[k + 1..]
            .iter()
            .map(|&p| ids[..cut].contains(&ids[p - 1]))
            .collect();
        if again != want {
            self.fail(
                &place,
                format!(
                    "after the cursor of the item at line {cut} the flags are {again:?}, where they are {want:?}: an id says again where it held a place at or before the cursor that the read started after, as the id of line {first} does"
                ),
            );
        }
        if let Some(mut stream) = self.open(&place, &format!("/v1/events/live?after={after}"), &[])
        {
            match stream.backlog(whole.items.len()) {
                Ok(frames) => {
                    self.rising(
                        &format!("{place}, on the stream"),
                        whole,
                        cut,
                        backlog_cursors(&frames),
                    );
                    let again: Vec<bool> = frames
                        .iter()
                        .filter_map(|(frame, _)| match frame {
                            Frame::Event(item) => Some(item.again()),
                            _ => None,
                        })
                        .collect();
                    if again != want {
                        self.fail(
                            format!("{place}, on the stream"),
                            format!(
                                "the flags of the backlog are {again:?}, where they are {want:?}, as on the list: the backlog is read as the list is, after the cursor that the stream starts after"
                            ),
                        );
                    }
                }
                Err(why) => self.fail(&place, why),
            }
        }
    }

    /// An unknown cursor and a malformed one, on the list, and the list walked a few events at a
    /// time.
    fn cursors(&mut self, whole: &Whole) {
        self.asked.insert(ErrorCode::CursorUnknown.name());
        self.asked.insert(ErrorCode::CursorMalformed.name());
        for walked in [
            ("events.list", "after"),
            ("events.list", "limit"),
            ("events.live", "after"),
        ] {
            self.narrowed_by.insert(walked);
        }
        let passing = self.passing();
        let place = "an unknown cursor on GET /v1/events";
        let target = format!("/v1/events?after={UNKNOWN_CURSOR}");
        if let Some(answer) = self.ask(place, "GET", &target, &passing, b"") {
            let problem: Option<Problem> = serde_json::from_slice(&answer.body).ok();
            let cursor = problem
                .as_ref()
                .and_then(|problem| problem.cursor.as_ref())
                .map(|cursor| cursor.as_str().to_owned());
            if answer.status != 410
                || problem.map(|problem| problem.error) != Some(ErrorCode::CursorUnknown)
                || cursor.as_deref() != Some(whole.newest.as_str())
            {
                self.fail(
                    place,
                    format!(
                        "the answer is {}, where it is 410 cursor_unknown with the newest cursor, from which a client starts again",
                        answer.status
                    ),
                );
            }
        }
        for (place, target, headers, parameter) in [
            (
                "a malformed cursor on GET /v1/events",
                "/v1/events?after=%20".to_owned(),
                passing.clone(),
                "after",
            ),
            (
                "a malformed cursor on GET /v1/events/live",
                "/v1/events/live?after=%20".to_owned(),
                passing.clone(),
                "after",
            ),
            (
                "a malformed Last-Event-ID on GET /v1/events/live",
                "/v1/events/live".to_owned(),
                [
                    passing.clone(),
                    vec![(LAST_EVENT_ID, "no cursor".to_owned())],
                ]
                .concat(),
                LAST_EVENT_ID,
            ),
        ] {
            let Some(answer) = self.ask(place, "GET", &target, &headers, b"") else {
                continue;
            };
            let problem: Option<Problem> = serde_json::from_slice(&answer.body).ok();
            let named = problem
                .as_ref()
                .and_then(|problem| problem.parameter.clone());
            if answer.status != 400
                || problem.map(|problem| problem.error) != Some(ErrorCode::CursorMalformed)
                || named.as_deref() != Some(parameter)
            {
                self.fail(
                    place,
                    format!(
                        "the answer is {}, where it is 400 cursor_malformed naming {parameter}",
                        answer.status
                    ),
                );
            }
        }
        let place = "GET /v1/events, a few at a time";
        let mut walked = Vec::new();
        let mut after: Option<String> = None;
        let mut asked = BTreeSet::new();
        let mut last = 0;
        for _ in 0..=whole.items.len() {
            let target = match &after {
                None => "/v1/events?limit=3".to_owned(),
                Some(after) => format!("/v1/events?limit=3&after={after}"),
            };
            let Some((page, _)) = self.get::<EventPage>(place, &target) else {
                return;
            };
            last = self.rising(place, whole, last, cursors_of(&page.items));
            walked.extend(page.items);
            match page.next {
                Some(next) if !asked.insert(next.as_str().to_owned()) => {
                    self.fail(
                        place,
                        format!(
                            "the pages come back to {}, after which the walk read already: next is the cursor of the last event that a page read, so each page starts after the one before it",
                            next.as_str()
                        ),
                    );
                    return;
                }
                Some(next) => after = Some(next.as_str().to_owned()),
                None => break,
            }
        }
        let cursors = |items: &[EventItem]| -> Vec<String> {
            items
                .iter()
                .map(|item| item.cursor().as_str().to_owned())
                .collect()
        };
        if cursors(&walked) != cursors(&whole.items) {
            self.fail(
                place,
                format!(
                    "a walk of three events a page gives {} items, where the whole log has {}: next is the cursor of the last event that a page read",
                    walked.len(),
                    whole.items.len()
                ),
            );
        }
    }

    /// The rules of the stream.
    fn stream(&mut self, whole: &Whole) {
        let most = whole.items.len();
        let newest = whole.newest.clone();
        let place = "GET /v1/events/live, with no cursor";
        if let Some(mut stream) = self.open(place, "/v1/events/live", &[]) {
            let head = Answer {
                status: stream.status,
                headers: stream.headers.clone(),
                body: Vec::new(),
            };
            self.answer_headers(place, &head);
            if stream.status != 200 || !client::is_media(&head.headers, CONTENT_TYPE) {
                self.fail(
                    place,
                    format!(
                        "the stream is answered {} {:?}, where it is 200 {CONTENT_TYPE}: a stream that passed the door is answered with door::headers and live::CONTENT_TYPE",
                        stream.status,
                        head.header("Content-Type")
                    ),
                );
            }
            match stream.backlog(most) {
                Ok(frames) => {
                    let frames: Vec<Frame> = frames.into_iter().map(|(frame, _)| frame).collect();
                    let want = [
                        Frame::Retry,
                        Frame::CaughtUp(CaughtUp {
                            cursor: cursor_of(&newest),
                            narrowed: None,
                        }),
                    ];
                    if frames != want {
                        self.fail(
                            place,
                            format!(
                                "the stream gives {} frames before caught_up, where it gives retry and caught_up with the newest cursor: a stream without a cursor starts after the newest event",
                                frames.len()
                            ),
                        );
                    }
                }
                Err(why) => self.fail(place, why),
            }
        }
        let Some(first) = whole.cursor(1) else {
            return;
        };
        let target = format!("/v1/events/live?after={first}");
        let place = format!("GET {target}");
        let backlog: Vec<EventItem> = whole.items[1..].to_vec();
        let mut taken = Vec::new();
        if let Some(mut stream) = self.open(&place, &target, &[]) {
            match stream.backlog(most) {
                Ok(frames) => {
                    self.rising(&place, whole, whole.positions[0], backlog_cursors(&frames));
                    let frames: Vec<Frame> = frames.into_iter().map(|(frame, _)| frame).collect();
                    let mut want = vec![Frame::Retry];
                    want.extend(backlog.iter().cloned().map(Frame::Event));
                    want.push(Frame::CaughtUp(CaughtUp {
                        cursor: cursor_of(&newest),
                        narrowed: None,
                    }));
                    if frames != want {
                        self.fail(
                            &place,
                            format!(
                                "the stream gives {} frames up to caught_up, where it gives retry, the {} items of the whole log after the cursor, and caught_up: the backlog is every released event after the cursor, each id once at its last place as on the list, and caught_up names the newest cursor",
                                frames.len(),
                                backlog.len()
                            ),
                        );
                    }
                }
                Err(why) => self.fail(&place, why),
            }
        }
        let place = format!("a reconnect to {target}");
        if let Some(mut stream) = self.open(&place, &target, &[]) {
            for _ in 0..6 {
                match client::next_frame(&mut stream.reader) {
                    Ok(Some(text)) => {
                        if let Ok(Some(Frame::Event(item))) = Frame::read(&text) {
                            taken.push(item);
                        }
                    }
                    _ => break,
                }
            }
        }
        self.rising(&place, whole, whole.positions[0], cursors_of(&taken));
        let Some(last) = taken.last() else {
            self.fail(&place, "the first connection gave no event");
            return;
        };
        let header = [(LAST_EVENT_ID, last.cursor().as_str().to_owned())];
        let from = whole.position_of(last.cursor().as_str()).unwrap_or(0);
        if let Some(mut stream) = self.open(&place, &target, &header) {
            match stream.backlog(most) {
                Ok(frames) => {
                    self.rising(&place, whole, from, backlog_cursors(&frames));
                    let mut all: Vec<EventItem> = taken.clone();
                    all.extend(frames.into_iter().filter_map(|(frame, _)| match frame {
                        Frame::Event(item) => Some(item),
                        _ => None,
                    }));
                    let cursors = |items: &[EventItem]| -> Vec<String> {
                        items
                            .iter()
                            .map(|item| item.cursor().as_str().to_owned())
                            .collect()
                    };
                    let (got, want) = (cursors(&all), cursors(&backlog));
                    if got != want {
                        let twice: Vec<&String> = got
                            .iter()
                            .enumerate()
                            .filter(|(at, cursor)| got[..*at].contains(cursor))
                            .map(|(_, cursor)| cursor)
                            .collect();
                        let missed: Vec<&String> =
                            want.iter().filter(|cursor| !got.contains(cursor)).collect();
                        self.fail(
                            &place,
                            format!(
                                "the {} items before the reconnect and the backlog after it with {LAST_EVENT_ID} make {} items, where they make the {} of the backlog; twice: {twice:?}, missed: {missed:?}. The stream starts after live::start_after(headers, after), the header before after, and gives every released event after it once, up to the newest",
                                taken.len(),
                                all.len(),
                                backlog.len()
                            ),
                        );
                    }
                }
                Err(why) => self.fail(&place, why),
            }
        }
        let target = format!("/v1/events/live?after={UNKNOWN_CURSOR}");
        let place = format!("GET {target}");
        if let Some(mut stream) = self.open(&place, &target, &[]) {
            match stream.backlog(most) {
                Ok(frames) => {
                    let frames: Vec<Frame> = frames.into_iter().map(|(frame, _)| frame).collect();
                    let want = [
                        Frame::Retry,
                        Frame::Reset(Reset {
                            reason: ResetReason::CursorUnknown,
                            cursor: cursor_of(&newest),
                        }),
                        Frame::CaughtUp(CaughtUp {
                            cursor: cursor_of(&newest),
                            narrowed: None,
                        }),
                    ];
                    if frames != want {
                        self.fail(
                            &place,
                            "the stream does not give retry, reset with the newest cursor, and caught_up: an unknown cursor gets a reset and never a silent gap",
                        );
                    }
                }
                Err(why) => self.fail(&place, why),
            }
        }
    }
}

/// A cursor of a text that a server gave.
fn cursor_of(text: &str) -> hive_api::contract::cursor::Cursor {
    text.parse()
        .unwrap_or_else(|_| "malformed".parse().expect("a cursor"))
}

/// The text of the item of `{"item":...}`, as it came.
fn item_text_of_one(body: &[u8]) -> Option<String> {
    #[derive(Deserialize)]
    struct Item<'a> {
        #[serde(borrow)]
        item: &'a serde_json::value::RawValue,
    }
    let read: Item<'_> = serde_json::from_slice(body).ok()?;
    Some(read.item.get().to_owned())
}

/// A frame as an example holds it.
fn frame_value(text: &str) -> Value {
    let mut frame = serde_json::Map::new();
    for line in live::lines(text)
        .into_iter()
        .filter(|line| !line.is_empty())
    {
        if let Some(comment) = line.strip_prefix(':') {
            frame.insert("comment".to_owned(), Value::from(comment.trim()));
            continue;
        }
        let (name, value) = line.split_once(':').unwrap_or((line, ""));
        let value = value.strip_prefix(' ').unwrap_or(value);
        let value = match name {
            "data" => serde_json::from_str(value).unwrap_or(Value::from(value)),
            "retry" => value
                .parse::<u64>()
                .map(Value::from)
                .unwrap_or(Value::from(value)),
            _ => Value::from(value),
        };
        frame.insert(name.to_owned(), value);
    }
    Value::Object(frame)
}

/// The text of a frame that an example holds, as the server writes it.
fn frame_text(frame: &Value) -> String {
    let mut text = String::new();
    if let Some(comment) = frame.get("comment").and_then(Value::as_str) {
        text.push_str(&format!(": {comment}\n"));
    }
    for name in ["retry", "id", "event"] {
        match frame.get(name) {
            Some(Value::String(value)) => text.push_str(&format!("{name}: {value}\n")),
            Some(value @ Value::Number(_)) => text.push_str(&format!("{name}: {value}\n")),
            _ => {}
        }
    }
    if let Some(data) = frame.get("data") {
        text.push_str(&format!("data: {data}\n"));
    }
    text.push('\n');
    text
}

/// Puts the code drawn for an example in place of `$drawn` in a body.
fn replace_drawn(body: &mut Value, code: &str) {
    match body {
        Value::String(text) if text == "$drawn" => *text = code.to_owned(),
        Value::Array(values) => values
            .iter_mut()
            .for_each(|value| replace_drawn(value, code)),
        Value::Object(map) => map
            .values_mut()
            .for_each(|value| replace_drawn(value, code)),
        _ => {}
    }
}

/// Whether a text is 43 characters of base64url, as a code or a credential is.
fn drawn(text: &str) -> bool {
    text.len() == 43
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Whether an answer is what an example holds, each placeholder compared by its role, or the
/// first place where it is not.
fn same(want: &Value, got: &Value, whole: &Whole, at: &str) -> Result<(), String> {
    let differ = |what: &str| Err(format!("at {at:?} the answer {what}"));
    match (want, got) {
        (Value::String(placeholder), _) if placeholder.starts_with('$') => {
            let Some(got) = got.as_str() else {
                return differ("has no text where the example has a placeholder");
            };
            let fits = match placeholder.as_str() {
                "$next" => !got.is_empty(),
                "$drawn" => drawn(got),
                "$build" => !got.is_empty(),
                cursor => whole.resolve(cursor).is_some_and(|want| want == got),
            };
            if fits {
                Ok(())
            } else {
                differ(&format!("does not fill the role {placeholder}"))
            }
        }
        (Value::Object(want), Value::Object(got)) => {
            let names: BTreeSet<&String> = want.keys().chain(got.keys()).collect();
            for name in names {
                match (want.get(name), got.get(name)) {
                    (Some(want), Some(got)) => same(want, got, whole, &format!("{at}/{name}"))?,
                    (Some(_), None) => return differ(&format!("has no field {name}")),
                    (None, Some(_)) => {
                        return differ(&format!("has the field {name}, which the example has not"));
                    }
                    (None, None) => {}
                }
            }
            Ok(())
        }
        (Value::Array(want), Value::Array(got)) => {
            if want.len() != got.len() {
                return differ(&format!(
                    "has {} values, where the example has {}",
                    got.len(),
                    want.len()
                ));
            }
            for (n, (want, got)) in want.iter().zip(got).enumerate() {
                same(want, got, whole, &format!("{at}/{n}"))?;
            }
            Ok(())
        }
        _ if want == got => Ok(()),
        _ => differ(&format!("is {got}, where the example has {want}")),
    }
}

/// The answer of the example of `installation.get` as a server gives it that serves what `got`
/// names: the example's, its `serves` without the resources that the server does not name. The
/// example holds every resource that the mock serves, and a server that is not built that far
/// names fewer (the module doc, "A resource that the server does not serve yet"). A server built
/// further names beside them a resource of a later phase that is built behind the switch of its
/// phase and that the mock leaves out ([`Resource::built`]). What it names is still held to the
/// example: each in the order of the contract, which is the order of the example, and none of
/// phase 1, reserved or unknown that the example has not.
fn serving(example: &Value, got: &Value) -> Value {
    let names =
        |value: &Value| -> Vec<Value> { value["serves"].as_array().cloned().unwrap_or_default() };
    let (mocked, named) = (names(example), names(got));
    let mut want = example.clone();
    if let Some(serves) = want.get_mut("serves").and_then(Value::as_array_mut) {
        *serves = Resource::ALL
            .into_iter()
            .filter(|resource| {
                let name = Value::from(resource.name());
                let later = resource.phase().is_some_and(|phase| phase > 1) && resource.built();
                named.contains(&name) && (mocked.contains(&name) || later)
            })
            .map(|resource| Value::from(resource.name()))
            .collect();
    }
    want
}

/// The answer of the example of `accounts.list` as a server gives it that keeps the order of the
/// accounts: the example's, with the state of each account that `got` says in the same place, where this
/// build knows it, and with the newest decision of the seed log on the account where `got` says one. One
/// account at the most takes the new sessions, so a second that says so is held to say none.
fn ordered(example: &Value, got: &Value, whole: &Whole) -> Value {
    let mut want = example.clone();
    let views = whole.seed.views.checkpoints.last().map(|last| &last.views);
    let said = got["items"].as_array();
    let (Some(items), Some(said), Some(views)) = (
        want.get_mut("items").and_then(Value::as_array_mut),
        said,
        views,
    ) else {
        return want;
    };
    let mut taken = false;
    for (item, said) in items.iter_mut().zip(said) {
        let state = said.get("state").cloned();
        let read = state.clone().map(serde_json::from_value::<AccountState>);
        if let (Some(state), Some(Ok(read))) = (state, read) {
            let takes = read == (AccountState::InUse {});
            if read != AccountState::Other && !(takes && taken) {
                item["state"] = state;
            }
            taken |= takes;
        }
        let account = item["account"]["id"].as_str().map(str::parse);
        let Some(Ok(account)) = account else {
            continue;
        };
        let last = super::serve::account_order::last(views, account);
        if let (Some(last), true) = (last, said.get("last").is_some())
            && let Ok(last) = serde_json::to_value(last)
        {
            item["last"] = last;
        }
    }
    want
}

/// The answer of the example of `inbox.rules.declared` as a server gives it that declares the rules
/// of its own files: the rules that `got` gives, named by the hash of what it gives. A person
/// confirms by that hash, so a server that names other rules by it than those that it gives has them
/// confirm what they were not shown. Where the rules are too long, or the sanitizer does not pass them,
/// it gives neither them nor the projects. A rule and a project that hold a sign which a screen does not
/// show say so. Where nobody confirmed any, each rule and each project is new, a rule that answers is
/// not in force, and no folder is missed or falls to another project.
///
/// The answer does not show whether the server leaves out a project with a folder in or below a folder
/// of one that it gives, so the check cannot hold it to that ([`SpelledRules::projects`]).
fn hashed(example: &Value, got: &Value) -> Value {
    let mut want = example.clone();
    if let Ok(read) = serde_json::from_value::<DeclaredRules>(got["item"].clone()) {
        let rules = read.spelled();
        // A list that no client reads whole, as one whose projects are out of order, has no hash.
        let hash = SpelledRules::read(&rules.text()).map(|rules| rules.reference());
        let hash = hash.map_or_else(
            || "no canonical form".to_owned(),
            |hash| hash.as_str().to_owned(),
        );
        let declared = read.refused.is_none().then_some(hash);
        want["item"] = got["item"].clone();
        want["item"]["declared"] = serde_json::json!(declared);
        want["item"]["version"] = serde_json::json!(rules.version);
        for list in ["projects", "rules"] {
            for one in want["item"][list].as_array_mut().into_iter().flatten() {
                if hides(&one["says"]) {
                    one["hidden_signs"] = serde_json::json!(true);
                }
            }
        }
        if read.confirmed.is_none() {
            unconfirmed(&mut want["item"], &read);
        }
        if let Some(RulesRefused::TooLong { .. } | RulesRefused::NotPassed {}) = read.refused {
            want["item"]["projects"] = serde_json::json!([]);
            want["item"]["rules"] = serde_json::json!([]);
            want["item"]["falls"] = serde_json::json!([]);
        }
    }
    want
}

/// Whether a text of `value` holds a sign that a screen does not show, of those that the contract
/// names: a control character, a mark of direction or a character without width. A server may know
/// more of them than stand here.
fn hides(value: &Value) -> bool {
    let sign = |one: char| {
        let without_width = matches!(one, '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}');
        let of_direction = matches!(
            one,
            '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
        );
        one.is_control() || without_width || of_direction
    };
    match value {
        Value::String(text) => text.chars().any(sign),
        Value::Array(values) => values.iter().any(hides),
        Value::Object(members) => members.values().any(hides),
        _ => false,
    }
}

/// What the answer `read` says of its rules and projects where nobody confirmed any, in `want`.
fn unconfirmed(want: &mut Value, read: &DeclaredRules) {
    want["gone"] = serde_json::json!([]);
    want["gone_projects"] = serde_json::json!([]);
    want["falls"] = serde_json::json!([]);
    for at in 0..read.projects.len() {
        want["projects"][at]["was"] = Value::Null;
        want["projects"][at]["new"] = serde_json::json!(true);
        want["projects"][at]["not_loaded"] = Value::Null;
    }
    for (at, rule) in read.rules.iter().enumerate() {
        let want = &mut want["rules"][at];
        want["was"] = Value::Null;
        want["lapsed"] = Value::Null;
        want["new"] = serde_json::json!(true);
        want["moved"] = serde_json::json!(false);
        want["in_force"] = serde_json::json!(!rule.says.does.answers());
    }
}

/// Whether the answer of an example is that of a resource that the mock leaves out:
/// `501 not_built`.
fn mock_leaves_out(answer: &ExampleAnswer) -> bool {
    let code = ErrorCode::NotBuilt;
    answer.status == code.status()
        && answer.body.get("error").and_then(Value::as_str) == Some(code.name())
}

/// Reads every example of a folder, by its file, in the order of the files.
pub fn read_examples(folder: &Path) -> Result<Vec<(PathBuf, Example)>, String> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .map_err(|why| format!("the folder of examples does not read: {why}"))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .collect();
    files.sort();
    let mut examples = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file)
            .map_err(|why| format!("{} does not read: {why}", shown(&file)))?;
        let example: Example = serde_json::from_str(&text)
            .map_err(|why| format!("{} is no example: {why}", shown(&file)))?;
        examples.push((file, example));
    }
    Ok(examples)
}

/// A value read as `T` and written back, through text, as a client in Rust reads it.
fn through<T: Serialize + DeserializeOwned>(value: &Value) -> Result<Value, String> {
    let read: T = serde_json::from_str(&value.to_string()).map_err(|why| why.to_string())?;
    let text = serde_json::to_string(&read).map_err(|why| why.to_string())?;
    serde_json::from_str(&text).map_err(|why| why.to_string())
}

/// The body of an example with a value of its role in place of each placeholder.
fn filled(value: &Value) -> Value {
    match value {
        Value::String(text) if text.starts_with("$cursor:") => Value::from("m1-0000000000000000.1"),
        Value::String(text) if text == "$next" => Value::from("p.next"),
        Value::String(text) if text == "$drawn" => Value::from("A".repeat(43)),
        Value::String(text) if text == "$build" => Value::from("0.0.0"),
        Value::Array(values) => Value::Array(values.iter().map(filled).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(name, value)| (name.clone(), filled(value)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// Holds the answer of an example to the type of its route: the body, its placeholders filled,
/// read as that type and written back, is the same value. The frames of the stream are each read
/// as a frame and written back. The example of a route of a resource that the server does not
/// serve, `501 not_built`, and of a command of a session while the setting steer is off,
/// `422 command_refused`, is held to the body of a problem.
pub fn held_to_route(example: &Example) -> Result<(), String> {
    let body = filled(&example.answer.body);
    if matches!(example.answer.status, 422 | 501) {
        let again = through::<Problem>(&body)?;
        return if again == body {
            Ok(())
        } else {
            Err(format!(
                "the answer {} of the example of {} is not what a problem writes back: {again}",
                example.answer.status, example.route
            ))
        };
    }
    let again = match example.route.as_str() {
        "installation.get" => through::<Installation>(&body),
        "actor.get" => through::<ActorView>(&body),
        "projects.list" => through::<ProjectPage>(&body),
        "runs.list" => through::<SiftedRuns>(&body),
        "runs.get" => through::<One<RunView>>(&body),
        "runs.tree" => through::<One<RunTree>>(&body),
        "agents.list" => through::<SiftedAgents>(&body),
        "agents.get" => through::<One<AgentView>>(&body),
        "agents.uses" => through::<One<Uses>>(&body),
        "sessions.list" => through::<SiftedSessions>(&body),
        "sessions.get" => through::<One<SessionView>>(&body),
        "events.list" => through::<EventPage>(&body),
        "events.get" => through::<One<EventItem>>(&body),
        "placements.list" => through::<PlacementPage>(&body),
        "router.sessions" => through::<RouterSessionPage>(&body),
        "tasks.list" => through::<TaskPage>(&body),
        "findings.list" => through::<FindingPage>(&body),
        "accounts.list" => through::<AccountPage>(&body),
        "nodes.list" => through::<NodePage>(&body),
        "cost.get" => through::<CostTable>(&body),
        "secrets.list" => through::<SecretPage>(&body),
        "secrets.get" => through::<SecretOne>(&body),
        "budgets.set" => through::<BudgetAccepted>(&body),
        "secrets.store"
        | "secrets.rotated"
        | "secrets.scope"
        | "secrets.remove"
        | "secrets.use"
        | "inbox.answer"
        | "inbox.defer"
        | "inbox.rules.confirm"
        | "templates.confirm"
        | "account-order.set"
        | "account-order.skip"
        | "kept-tasks.change"
        | "kept-tasks.tick"
        | "kept-tasks.untick"
        | "messages.send"
        | "unknown-events.accept"
        | "proposals.decide" => through::<Accepted>(&body),
        "unknown-events.list" => through::<One<UnknownEvents>>(&body),
        "inbox.list" => through::<InboxPage>(&body),
        "inbox.get" => through::<One<InboxItemView>>(&body),
        "inbox.words" => through::<One<ItemWords>>(&body),
        "inbox.rules" => through::<RulePage>(&body),
        "inbox.rules.declared" => through::<One<DeclaredRules>>(&body),
        "transcripts.get" => through::<TranscriptPage>(&body),
        "titles.list" => through::<TitlePage>(&body),
        "kept-tasks.create" => through::<TaskAccepted>(&body),
        "kept-tasks.words" => through::<One<TaskWords>>(&body),
        "project-moves.list" => through::<MovePage>(&body),
        "project-moves.confirm" => through::<MoveAccepted>(&body),
        "templates.list" => through::<One<DeclaredTemplates>>(&body),
        "proposals.list" => through::<ProposalPage>(&body),
        "proposals.sets" => through::<UnusedSets>(&body),
        "proposals.get" => through::<One<ProposalWhole>>(&body),
        "rotations.get" => through::<One<RotationView>>(&body),
        "caps.list" => through::<CapPage>(&body),
        "transcripts.live" => {
            let frames = body
                .as_array()
                .ok_or("the frames of the stream are a list")?;
            frames
                .iter()
                .map(|frame| {
                    let read = TranscriptFrame::read(&frame_text(frame))
                        .map_err(|why| why.to_string())?
                        .ok_or("a frame of no name of this build")?;
                    Ok(frame_value(&read.text()))
                })
                .collect::<Result<Vec<Value>, String>>()
                .map(Value::Array)
        }
        "codes.make" => through::<CodeView>(&body),
        "open.redeem" => through::<Credential>(&body),
        "events.live" => {
            let frames = body
                .as_array()
                .ok_or("the frames of the stream are a list")?;
            frames
                .iter()
                .map(|frame| {
                    let text = frame_text(frame);
                    let read = Frame::read(&text)
                        .map_err(|why| why.to_string())?
                        .ok_or("a frame of no name of this build")?;
                    Ok(frame_value(&read.text()))
                })
                .collect::<Result<Vec<Value>, String>>()
                .map(Value::Array)
        }
        other => Err(format!(
            "the route {other} has no type in held_to_route of mock_api/check.rs: add it"
        )),
    }?;
    if again == body {
        Ok(())
    } else {
        Err(format!(
            "the answer of the example of {} is not what its type writes back: {again}",
            example.route
        ))
    }
}

/// Writes each example of `made` into `folder` where no file of its route is there, and never
/// writes a file that is there. Gives the files that it wrote.
pub fn add_examples(folder: &Path, made: &[Example]) -> std::io::Result<Vec<PathBuf>> {
    std::fs::create_dir_all(folder)?;
    let mut written = Vec::new();
    for example in made {
        let file = folder.join(format!("{}.json", example.route));
        if file.exists() {
            continue;
        }
        let mut text = serde_json::to_string_pretty(example)?;
        text.push('\n');
        std::fs::write(&file, text)?;
        written.push(file);
    }
    Ok(written)
}

/// The requests that the examples are made from, one for each route, against the seed log.
#[cfg(test)]
fn requests() -> Vec<(&'static str, ExampleRequest)> {
    let views = seed::views();
    let last_day = views.checkpoints[views.checkpoints.len() - 1]
        .today
        .as_str()
        .to_owned();
    let last = &views.checkpoints[views.checkpoints.len() - 1].views;
    let run = |name: &str| {
        last.runs
            .iter()
            .find(|view| view.run.name.as_str() == name)
            .map(|view| view.run.id.to_string())
            .unwrap_or_default()
    };
    let agent = |name: &str| {
        last.agents
            .iter()
            .find(|view| view.agent.name.as_str() == name)
            .map(|view| view.agent.id.to_string())
            .unwrap_or_default()
    };
    let project = |name: &str| {
        last.projects
            .iter()
            .find(|view| view.project.name.as_str() == name)
            .map(|view| view.project.id.to_string())
            .unwrap_or_default()
    };
    let session = last
        .sessions
        .last()
        .map(|view| view.session.id.to_string())
        .unwrap_or_default();
    // An event that a build reads, of an id that two lines of the log state: the answer is the one
    // of its texts that a store holds.
    let again = seed_log()
        .ok()
        .and_then(|log| {
            let ids: Vec<Option<String>> = log
                .texts
                .iter()
                .map(|text| stated(text).map(|stated| stated.id.to_string()))
                .collect();
            let taken = ids_taken(&log.texts);
            let reads = |text: &str| {
                serde_json::value::RawValue::from_string(text.to_owned())
                    .ok()
                    .and_then(|raw| hive_core::event::ReadEvent::from_text(raw).ok())
                    .is_some_and(|read| matches!(read, hive_core::event::ReadEvent::Read(_)))
            };
            ids.iter().enumerate().find_map(|(at, id)| {
                let id = id.as_ref()?;
                let held = taken.iter().rposition(|taken| taken.as_ref() == Some(id))?;
                let twice = ids[at + 1..].iter().any(|other| other.as_ref() == Some(id));
                (twice && reads(&log.texts[held])).then(|| id.clone())
            })
        })
        .unwrap_or_default();
    // A handle of the vault, percent-encoded as one segment, and a scope that lets every one use it.
    let handle = "vault%3Aclient%2Freports-db";
    let every_scope = serde_json::json!({
        "projects": { "kind": "every" },
        "roles": { "kind": "every" },
        "nodes": { "kind": "every" },
    });
    let get = |target: String| ExampleRequest {
        method: "GET".to_owned(),
        target,
        body: None,
    };
    // The first item that waits in the seed log: the permission that editor-1 asks for.
    let waiting = seed_log()
        .ok()
        .and_then(|log| {
            seed_items(&log)
                .into_iter()
                .find(super::serve::inbox::waits)
        })
        .map(|view| view.item.to_string())
        .unwrap_or_default();
    // The item whose question the list cuts, which the words of the item give whole.
    let long = seed_log()
        .ok()
        .and_then(|log| {
            seed_items(&log).into_iter().find(|view| {
                let question = view.said.as_ref().and_then(|said| said.question.as_ref());
                question.is_some_and(|words| words.cut)
            })
        })
        .map(|view| view.item.to_string())
        .unwrap_or_default();
    // The hash of the rules that the mock declares, which a confirmation of them names.
    let declared = seed_log().ok().and_then(|log| {
        let last = log.views.checkpoints.last()?;
        super::serve::inbox::declared(&last.views.projects).declared
    });
    // The accounts of the person's list, in the order of the seed log.
    let listed: Vec<_> = seed_log()
        .ok()
        .and_then(|log| {
            let last = log.views.checkpoints.last()?;
            let accounts = last.views.accounts.iter();
            Some(
                accounts
                    .filter_map(|view| Some(view.account.as_ref()?.id))
                    .collect(),
            )
        })
        .unwrap_or_default();
    let turned: Vec<_> = listed.iter().rev().copied().collect();
    // A task and a line of it, which no log of the mock holds.
    let task = "019af463-8f9b-7008-8203-040506070809";
    let line = "019af463-8f9b-7009-8203-040506070809";
    let post = |target: &str, body: Option<Value>| ExampleRequest {
        method: "POST".to_owned(),
        target: target.to_owned(),
        body,
    };
    vec![
        ("installation.get", get("/v1/installation".to_owned())),
        ("actor.get", get("/v1/actor".to_owned())),
        ("projects.list", get("/v1/projects".to_owned())),
        // The runs that ended since the start of the seed's day, in its zone UTC, a page of one:
        // its answer shows a page of one item, promo-3, and its `$next`. The run that started last
        // has ended, so the page is that of the whole list as well: what `ended_since` leaves is
        // held by the cases of the narrowing, and not by this example.
        (
            "runs.list",
            get(format!(
                "/v1/runs?ended_since={last_day}T00:00:00.000Z&limit=1"
            )),
        ),
        ("runs.get", get(format!("/v1/runs/{}", run("ep-7")))),
        ("runs.tree", get(format!("/v1/runs/{}/tree", run("ep-7")))),
        (
            "agents.list",
            get(format!("/v1/agents?project={}", project("clips"))),
        ),
        (
            "agents.get",
            get(format!("/v1/agents/{}", agent("editor-1"))),
        ),
        (
            "agents.uses",
            get(format!("/v1/agents/{}/uses", agent("coordinator"))),
        ),
        (
            "sessions.list",
            get("/v1/sessions?needs_you=true".to_owned()),
        ),
        ("sessions.get", get(format!("/v1/sessions/{session}"))),
        // A `left` and an event that comes again, after a cursor where no server may give a
        // `left` more: every id that comes again in the read and is not admitted now was
        // admitted at or before the cursor, so every server answers alike. Another `left` of the
        // run follows the page, so that its `next` is one that a store gives as well.
        (
            "events.list",
            get(format!(
                "/v1/events?after=$cursor:30&run={}&limit=2",
                run("trailer-2")
            )),
        ),
        (
            "events.live",
            get("/v1/events/live?after=$cursor:28".to_owned()),
        ),
        ("events.get", get(format!("/v1/events/{again}"))),
        ("placements.list", get("/v1/placements".to_owned())),
        (
            "accounts.list",
            get(format!("/v1/accounts?project={}", project("media"))),
        ),
        (
            "nodes.list",
            get(format!("/v1/nodes?project={}", project("clips"))),
        ),
        ("cost.get", get("/v1/cost?by=project,model".to_owned())),
        // The run whose sessions the router decided for and did not: the facts of both. What a
        // server makes of their requests, the prediction and the drift, the check takes from
        // the server (router::made in check/router.rs).
        (
            "router.sessions",
            get(format!("/v1/router/sessions?run={}", run("ep-7"))),
        ),
        // The findings about the run ep-7, as a page of the execution graph asks them. The seed
        // log holds no finding, so the page is empty.
        (
            "findings.list",
            get(format!("/v1/findings?run={}", run("ep-7"))),
        ),
        // The tasks of the run ep-7, as the details of a card ask them. The seed log holds no
        // task, so the page is empty.
        ("tasks.list", get(format!("/v1/tasks?run={}", run("ep-7")))),
        // The inbox, which the mock serves as a server built as far as the inbox: the items that
        // wait, the rules (the mock holds none), the item of the permission that editor-1 waits
        // for, the whole words of the item whose question is long, and an answer to the first and a
        // putting aside of it, each taken.
        ("inbox.list", get("/v1/inbox".to_owned())),
        ("inbox.rules", get("/v1/inbox/rules".to_owned())),
        ("inbox.get", get(format!("/v1/inbox/{waiting}"))),
        ("inbox.words", get(format!("/v1/inbox/{long}/words"))),
        (
            "inbox.answer",
            post(
                &format!("/v1/inbox/{waiting}/answer"),
                Some(serde_json::json!({ "choice": 0, "text": null, "seen": null })),
            ),
        ),
        (
            "inbox.defer",
            post(
                &format!("/v1/inbox/{waiting}/defer"),
                Some(serde_json::json!({ "until": "2026-12-06T11:00:00.000Z" })),
            ),
        ),
        // A launch, a prompt, an interrupt and a stop of a session, which the mock refuses, as a
        // server with the setting steer off: each example is 422 command_refused.
        (
            "sessions.launch",
            post(
                "/v1/sessions",
                Some(serde_json::json!({
                    "project": project("clips"),
                    "run": null,
                    "role": "developer",
                    "brief": "Write the tests of the parser.",
                })),
            ),
        ),
        (
            "sessions.prompt",
            post(
                &format!("/v1/sessions/{session}/prompt"),
                Some(serde_json::json!({ "text": "Go on with the next file." })),
            ),
        ),
        (
            "sessions.interrupt",
            post(&format!("/v1/sessions/{session}/interrupt"), None),
        ),
        (
            "sessions.stop",
            post(&format!("/v1/sessions/{session}/stop"), None),
        ),
        // The rotation of an agent and the return to a session that ended, refused in the same way.
        (
            "agents.rotate",
            post(
                &format!("/v1/agents/{}/rotate", agent("editor-1")),
                Some(serde_json::json!({
                    "session": last
                        .agents
                        .iter()
                        .find(|view| view.agent.name.as_str() == "editor-1")
                        .and_then(|view| view.current),
                    "way": "handoff",
                    "account": null,
                    "tier": null,
                    "text": "Then go on with the next file.",
                })),
            ),
        ),
        (
            "sessions.continue",
            post(
                &format!("/v1/sessions/{session}/continue"),
                Some(serde_json::json!({ "text": "Go on with the next file." })),
            ),
        ),
        // The conversations, which the mock does not serve unless it is started with them: each
        // example is 501 not_built.
        (
            "transcripts.get",
            get(format!("/v1/transcripts/{session}?limit=20")),
        ),
        (
            "transcripts.live",
            get(format!("/v1/transcripts/{session}/live")),
        ),
        ("titles.list", get(format!("/v1/titles?session={session}"))),
        // What a rotation would do, which the mock does not serve: the example is 501 not_built.
        (
            "rotations.get",
            get(format!("/v1/rotations/{}", agent("editor-1"))),
        ),
        // The caps, which the mock does not serve either.
        ("caps.list", get("/v1/caps".to_owned())),
        // The vault, which the mock does not serve, as a server with the switch of phase 2 off: each
        // example is 501 not_built.
        ("secrets.list", get("/v1/secrets".to_owned())),
        ("secrets.get", get(format!("/v1/secrets/{handle}"))),
        (
            "secrets.store",
            post(
                "/v1/secrets",
                Some(serde_json::json!({
                    "handle": "vault:client/reports-db",
                    "backend": "file",
                    "delivery": "helper",
                    "scope": every_scope.clone(),
                    "guard": "guarded",
                })),
            ),
        ),
        (
            "secrets.rotated",
            post(
                &format!("/v1/secrets/{handle}/rotated"),
                Some(serde_json::json!({ "guard": "guarded" })),
            ),
        ),
        (
            "secrets.scope",
            post(
                &format!("/v1/secrets/{handle}/scope"),
                Some(serde_json::json!({ "scope": every_scope })),
            ),
        ),
        (
            "secrets.remove",
            post(&format!("/v1/secrets/{handle}/remove"), None),
        ),
        (
            "secrets.use",
            post(
                &format!("/v1/secrets/{handle}/use"),
                Some(serde_json::json!({ "grant": "invented-grant" })),
            ),
        ),
        // The budgets, which the mock does not serve either.
        (
            "budgets.set",
            post(
                "/v1/budgets",
                Some(serde_json::json!({
                    "place": { "kind": "run", "run": run("ep-7") },
                    "cap": 250_000_000,
                    "unit": "money",
                })),
            ),
        ),
        // The projects that moved, which the mock does not serve: its log holds none.
        ("project-moves.list", get("/v1/project-moves".to_owned())),
        (
            "project-moves.confirm",
            post(
                "/v1/project-moves",
                Some(serde_json::json!({
                    "project": run("ep-7"),
                    "shown": format!("sha256:{}", "0".repeat(64)),
                    "said": "moved",
                })),
            ),
        ),
        // The templates, which the mock does not serve either.
        ("templates.list", get("/v1/templates".to_owned())),
        (
            "templates.confirm",
            post(
                "/v1/templates/confirm",
                Some(serde_json::json!({
                    "templates": format!("sha256:{}", "0".repeat(64)),
                    "seen": null,
                })),
            ),
        ),
        // The person's word on the order of the accounts, which the mock does not serve: the accounts of
        // the seed log in the other order, and the first of them left out until an hour later.
        (
            "account-order.set",
            post(
                "/v1/account-order",
                Some(serde_json::json!({ "order": turned, "seen": listed })),
            ),
        ),
        (
            "account-order.skip",
            post(
                "/v1/account-order/skips",
                Some(serde_json::json!({
                    "account": listed.first(),
                    "skipped": true,
                    "until": "2026-12-06T11:00:00.000Z",
                })),
            ),
        ),
        // The commands of a task, its words, and a message, none of which the mock serves: its log
        // holds no task, and it writes nothing.
        (
            "kept-tasks.create",
            post(
                "/v1/kept-tasks",
                Some(serde_json::json!({
                    "run": run("ep-7"),
                    "title": "Write the export",
                    "description": null,
                    "owner": null,
                    "checklist": [
                        { "text": "The tests pass.", "by": { "kind": "script", "command": "cargo test" } },
                        { "text": "It opens in a spreadsheet.", "by": { "kind": "person" } },
                    ],
                    "ticket": null,
                })),
            ),
        ),
        (
            "kept-tasks.change",
            post(
                &format!("/v1/kept-tasks/{task}/change"),
                Some(serde_json::json!({
                    "seen": task,
                    "status": "in_review",
                    "checklist": [
                        { "line": line },
                        { "text": "The changelog says it.", "by": { "kind": "agent" } },
                    ],
                })),
            ),
        ),
        (
            "kept-tasks.tick",
            post(
                &format!("/v1/kept-tasks/{task}/lines/{line}/tick"),
                Some(serde_json::json!({
                    "seen": task,
                    "evidence": { "kind": "verifier", "review": "Nothing severe." },
                })),
            ),
        ),
        (
            "kept-tasks.untick",
            post(
                &format!("/v1/kept-tasks/{task}/lines/{line}/untick"),
                Some(serde_json::json!({ "tick": task })),
            ),
        ),
        (
            "kept-tasks.words",
            get(format!("/v1/kept-tasks/{task}/words")),
        ),
        (
            "messages.send",
            post(
                "/v1/messages",
                Some(serde_json::json!({
                    "to": agent("editor-1"),
                    "message": "nudge",
                    "text": "Go on with the next file.",
                })),
            ),
        ),
        // The events that a disk lost, of which the log of the mock holds none.
        ("unknown-events.list", get("/v1/unknown-events".to_owned())),
        (
            "unknown-events.accept",
            post(
                "/v1/unknown-events/accept",
                Some(serde_json::json!({ "shown": format!("sha256:{}", "0".repeat(64)) })),
            ),
        ),
        // The proposals, which the mock does not serve: its log holds none.
        ("proposals.list", get("/v1/proposals".to_owned())),
        ("proposals.sets", get("/v1/proposals/sets".to_owned())),
        (
            "proposals.get",
            get(format!("/v1/proposals/{}", run("ep-7"))),
        ),
        (
            "proposals.decide",
            post(
                &format!("/v1/proposals/{}/decide", run("ep-7")),
                Some(serde_json::json!({
                    "verdict": "accepted",
                    "diff": format!("sha256:{}", "0".repeat(64)),
                })),
            ),
        ),
        ("codes.make", post("/v1/codes", None)),
        (
            "open.redeem",
            post("/v1/open", Some(serde_json::json!({ "code": "$drawn" }))),
        ),
        // The standing rules that the files of the mock declare, and a confirmation of them, which
        // it takes.
        (
            "inbox.rules.declared",
            get("/v1/inbox/rules/declared".to_owned()),
        ),
        (
            "inbox.rules.confirm",
            post(
                "/v1/inbox/rules/confirm",
                Some(serde_json::json!({ "rules": declared, "seen": null })),
            ),
        ),
    ]
}

/// The body of an answer with the values that a server makes written as their placeholders: the
/// cursors by their role, page tokens, drawn codes and credentials, and the build.
#[cfg(test)]
fn placeholders(value: &Value, whole: &Whole, name: &str, top: bool) -> Value {
    match value {
        Value::String(text) => {
            let item = whole
                .items
                .iter()
                .position(|item| item.cursor().as_str() == text)
                .map(|k| format!("$cursor:{}", k + 1));
            let newest = (text == &whole.newest).then(|| "$cursor:newest".to_owned());
            let role = match name {
                "cursor" if top => newest.or(item),
                "cursor" | "id" | "next" => item.or(newest),
                "code" | "token" if drawn(text) => Some("$drawn".to_owned()),
                "build" => Some("$build".to_owned()),
                _ => None,
            };
            let role = match (name, role) {
                ("next", None) => Some("$next".to_owned()),
                (_, role) => role,
            };
            Value::from(role.unwrap_or_else(|| text.clone()))
        }
        Value::Array(values) => Value::Array(
            values
                .iter()
                .map(|value| placeholders(value, whole, name, false))
                .collect(),
        ),
        Value::Object(map) => {
            let frame = map.contains_key("event") && map.contains_key("data");
            Value::Object(
                map.iter()
                    .map(|(field, value)| {
                        let nested = match field.as_str() {
                            "data" if frame => {
                                let reset_or_caught_up = map
                                    .get("event")
                                    .and_then(Value::as_str)
                                    .is_some_and(|event| event != "event");
                                placeholders(value, whole, "", reset_or_caught_up)
                            }
                            "id" if frame => {
                                let reset =
                                    map.get("event").and_then(Value::as_str) == Some("reset");
                                placeholders(value, whole, if reset { "" } else { "id" }, false)
                                    .as_str()
                                    .map(Value::from)
                                    .map(|value| {
                                        if reset {
                                            Value::from("$cursor:newest")
                                        } else {
                                            value
                                        }
                                    })
                                    .unwrap_or_default()
                            }
                            "event" | "unread" if !frame => value.clone(),
                            _ => placeholders(value, whole, field, top && !frame),
                        };
                        (field.clone(), nested)
                    })
                    .collect(),
            )
        }
        other => other.clone(),
    }
}

/// Makes the example of each route from a server on the seed log, as [`requests`] asks it.
#[cfg(test)]
fn make_examples(address: &str, token: &str) -> Result<Vec<Example>, String> {
    let mut check = Check::new(address, token);
    let whole = check
        .whole()
        .ok_or_else(|| format!("{:?}", check.failures))?;
    let mut made = Vec::new();
    for (route, request) in requests() {
        let (status, body) = check.answer_of(&whole, &request, route)?;
        let top = route != "events.live";
        made.push(Example {
            route: route.to_owned(),
            log: seed::NAME.to_owned(),
            request,
            answer: ExampleAnswer {
                status,
                body: placeholders(&body, &whole, "", top),
            },
        });
    }
    Ok(made)
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};

    use super::super::serve::Notice;
    use super::super::serve::tests::{closed, start, start_still};
    use super::super::{MockApi, Options, draw};
    use super::*;
    use hive_api::contract::inbox::Went;

    /// The command that adds the examples that are missing.
    const ADD: &str = "HIVE_GOLDEN=add cargo test -p hive-testkit --lib mock_api::check";

    /// Whether the test adds the examples that are missing, by the value of `HIVE_GOLDEN` and of
    /// `NEXTEST`, or why it must not run.
    fn may_add(golden: Option<OsString>, nextest: Option<OsString>) -> Result<bool, String> {
        let adding = golden.is_some_and(|value| value == "add");
        if adding && nextest.is_some() {
            return Err(format!(
                "HIVE_GOLDEN=add runs under cargo test and not under nextest, which runs every test in a process of its own. Nothing was written. Run {ADD}"
            ));
        }
        Ok(adding)
    }

    /// A server on the seed log, started as the check asks: with the origin of development.
    fn checked() -> super::super::serve::tests::Running {
        start(false)
    }

    #[test]
    fn no_case_of_the_check_holds_a_bound_of_the_mock_alone() {
        let folder = super::super::logs()
            .parent()
            .expect("the folder of the mock")
            .to_owned();
        let sources = [
            folder.join("check.rs"),
            folder.join("client.rs"),
            folder.join("check").join("follow.rs"),
            folder.join("check").join("narrowing.rs"),
            folder.join("check").join("refusals.rs"),
            folder.join("check").join("router.rs"),
        ];
        for source in sources {
            let text = std::fs::read_to_string(&source)
                .unwrap_or_else(|why| panic!("{} reads: {why}", source.display()));
            // The names are written in two parts, so that this test does not name them itself.
            for name in [
                ["CONNECTIONS", "_MOST"].concat(),
                ["REQUEST", "_MOST_MS"].concat(),
            ] {
                let named = text
                    .match_indices(name.as_str())
                    .any(|(at, _)| !text[..at].ends_with("RUN_"));
                assert!(
                    !named,
                    "mock_api/{} names {name}, a bound of the mock's own: the contract leaves how long a server reads a request and how many connections it holds to each server, so no case of the check that both servers run holds either (the module doc of door.rs, The request as a whole, and of serve.rs)",
                    source.strip_prefix(&folder).unwrap_or(&source).display()
                );
            }
        }
    }

    #[test]
    fn adding_runs_under_cargo_test_and_never_under_nextest() {
        let set = |value: &str| Some(OsString::from(value));
        assert_eq!(may_add(None, None), Ok(false));
        assert_eq!(may_add(set("add"), None), Ok(true));
        assert_eq!(may_add(None, set("1")), Ok(false));
        let refusal = may_add(set("add"), set("1")).expect_err("writing under nextest is refused");
        assert!(refusal.contains(ADD), "{refusal}");
    }

    #[test]
    fn the_mock_passes_its_own_check_and_the_check_asks_every_code_and_every_parameter() {
        let api = checked();
        let (failures, asked) = run_asking(
            &api.address().to_string(),
            api.token().as_str(),
            &api.proof().text(),
        );
        assert!(
            asked.sent <= RUN_CONNECTIONS_MOST + asked.again,
            "one run of the check sends {} requests and streams, more than RUN_CONNECTIONS_MOST, {RUN_CONNECTIONS_MOST}, and the {} streams that it asked again, where a server that keeps no connection takes a connection for each: the check asks more for its cases (exchange and open in check.rs count each, Asked::sent), or the module doc of check.rs says why a run needs more",
            asked.sent,
            asked.again
        );
        let opened = api.accepted();
        assert!(
            opened <= KEPT_RUN_CONNECTIONS_MOST + asked.again,
            "one run of the check opens {opened} connections to the mock, more than KEPT_RUN_CONNECTIONS_MOST, {KEPT_RUN_CONNECTIONS_MOST}, and the {} streams that it asked again: the check asks its requests over the connection that it keeps while the mock keeps it (Keeping in mock_api/client.rs), and the mock keeps a connection wherever a request lets it (serve_one in mock_api/serve.rs). Else the check asks more for its cases, or the module doc of check.rs says why a run needs more",
            asked.again
        );
        let drained = api.drain();
        // The count is of the least (`MockApi::closed_streams`): a count above zero is a close
        // for certain, and zero does not say that there was none. The tests of client.rs hold
        // the reset on the side of a server that writes nothing after it.
        let closed = api.closed_streams();
        assert!(
            drained && closed == 0,
            "one run of the check ends {closed} streams of the mock by a close in the usual way, where it ends every stream with a reset, so that no port of its machine is left waiting{}: a path of client.rs or check.rs ends a stream without Drop of Connection, which sets the linger of the socket to zero (the module doc of client.rs)",
            if drained {
                ""
            } else {
                ", and the mock still serves streams after the run"
            }
        );
        const SHOWN: usize = 20;
        let more = match failures.len().saturating_sub(SHOWN) {
            0 => String::new(),
            more => format!("\nand {more} cases more"),
        };
        assert!(
            failures.is_empty(),
            "the mock fails {} cases of its own check. Each line names the case, what the mock gave and what the contract wants; the mock makes its answers in mock_api/serve.rs from the parts of hive_api::contract that the module doc of mock_api/check.rs names for each case:\n{}{more}",
            failures.len(),
            failures
                .iter()
                .take(SHOWN)
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        );
        let switched_off: BTreeSet<&str> = Resource::ALL
            .into_iter()
            .filter(|resource| {
                resource.built()
                    && resource.phase() != Some(1)
                    && !crate::mock_api::LATER.contains(resource)
            })
            .map(Resource::name)
            .collect();
        assert_eq!(
            asked.unserved, switched_off,
            "the check left out resources that the mock does not name under serves: the mock serves every resource of phase 1 and those of LATER, and leaves one out only where a test starts it with Options::without, and the other resources of a later phase that are built behind its switch (mock_api/serve.rs)"
        );
        every_code_that_a_client_can_provoke_is_asked_by_a_case(&asked);
        every_parameter_of_every_route_is_asked_by_a_case(&asked);
        an_id_leaves_a_read_narrowed_by_every_parameter_of_the_log(&asked);
    }

    /// Holds that the follower of the check saw a `left` under every parameter that narrows the
    /// log, so that the seed shows the rule of a `left` by each.
    fn an_id_leaves_a_read_narrowed_by_every_parameter_of_the_log(asked: &Asked) {
        let Some(route) = ROUTES.iter().find(|route| route.id == "events.list") else {
            panic!("the table of routes has events.list");
        };
        for param in route.query.params {
            if ["limit", "after"].contains(&param.name) {
                continue;
            }
            assert!(
                asked.lefts.contains(param.name),
                "no read of events narrowed by {} gives a left in the check, which saw one by {:?}: add to leaving() in mock_api/seed.rs an id whose later text that parameter does not admit",
                param.name,
                asked.lefts
            );
        }
    }

    /// The failures of a run, one a line, for a message.
    fn listed(failures: &[Failure]) -> String {
        failures
            .iter()
            .take(20)
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Holds that every code that a client can provoke is asked by a case of a run.
    fn every_code_that_a_client_can_provoke_is_asked_by_a_case(asked: &Asked) {
        for code in ErrorCode::ALL {
            let unprovokable = UNPROVOKABLE.iter().find(|(named, _)| *named == code);
            let asks = asked.codes.contains(code.name());
            assert!(
                asks != unprovokable.is_some(),
                "the code {code} is {} of the check and {} in UNPROVOKABLE: a code that a client can provoke has a case in check/refusals.rs, and one that no request provokes stands in UNPROVOKABLE with its reason, and never both",
                if asks {
                    "asked by a case"
                } else {
                    "asked by no case"
                },
                if unprovokable.is_some() {
                    "named"
                } else {
                    "not named"
                },
            );
            if let Some((_, reason)) = unprovokable {
                assert!(
                    !reason.is_empty(),
                    "{code} stands in UNPROVOKABLE with no reason"
                );
            }
        }
    }

    /// Holds that every parameter of every route is asked by a case of a run.
    fn every_parameter_of_every_route_is_asked_by_a_case(asked: &Asked) {
        for route in ROUTES {
            for param in route.query.params {
                let cannot = SEED_CANNOT_SHOW
                    .iter()
                    .find(|(id, name, _)| *id == route.id && *name == param.name);
                let asks = asked.params.contains(&(route.id, param.name));
                assert!(
                    asks != cannot.is_some(),
                    "the parameter {} of {} is {} of the check and {} in SEED_CANNOT_SHOW: every parameter is narrowed by a case of check/narrowing.rs or walked, or stands in SEED_CANNOT_SHOW with the reason that the seed log cannot show it, and never both. Add to the seed what a case needs",
                    param.name,
                    route.id,
                    if asks {
                        "asked by a case"
                    } else {
                        "asked by no case"
                    },
                    if cannot.is_some() {
                        "named"
                    } else {
                        "not named"
                    },
                );
            }
        }
    }

    #[test]
    fn the_check_passes_a_server_that_does_not_serve_a_resource_yet_and_asks_none_of_its_lists() {
        let api = super::super::serve::tests::start_with(|options| {
            options.without = vec![Resource::Router]
        });
        let (failures, asked) = run_asking(
            &api.address().to_string(),
            api.token().as_str(),
            &api.proof().text(),
        );
        assert!(
            failures.is_empty(),
            "the check fails a server that leaves the resource router out of serves and answers its route 501 not_built, which the contract lets a server do until it is built that far (the module doc of check.rs, A resource that the server does not serve yet):\n{}",
            listed(&failures)
        );
        let asked_of: Vec<_> = asked
            .params
            .iter()
            .filter(|(route, _)| *route == "router.sessions")
            .collect();
        assert!(
            asked_of.is_empty(),
            "the check narrows or walks the list of a resource that the server does not serve, by {asked_of:?}"
        );
        assert_eq!(
            asked.unserved,
            BTreeSet::from([
                "router",
                "secrets",
                "transcripts",
                "budgets",
                "titles",
                "project-moves",
                "templates",
                "account-order",
                "kept-tasks",
                "messages",
                "unknown-events",
                "proposals",
                "rotations",
                "caps"
            ]),
            "the check says which resources it left out, by their names, so that the test of a server holds them to those that it is not built for yet (Asked::unserved)"
        );
    }

    #[test]
    fn the_check_passes_a_server_that_serves_the_conversations_and_asks_their_refusals() {
        let api = super::super::serve::tests::start_with(|options| options.transcripts = Some(130));
        let (failures, asked) = run_asking(
            &api.address().to_string(),
            api.token().as_str(),
            &api.proof().text(),
        );
        assert!(
            failures.is_empty(),
            "the check fails the mock that serves the conversations:\n{}",
            listed(&failures)
        );
        assert_eq!(
            asked.unserved,
            BTreeSet::from([
                "secrets",
                "budgets",
                "project-moves",
                "templates",
                "account-order",
                "kept-tasks",
                "messages",
                "unknown-events",
                "proposals",
                "rotations",
                "caps"
            ])
        );
        for (route, param) in [
            ("transcripts.get", "agent"),
            ("transcripts.get", "before"),
            ("transcripts.get", "limit"),
            ("transcripts.live", "agent"),
            ("transcripts.live", "after"),
            ("titles.list", "session"),
        ] {
            assert!(
                refusals::cases(ROUTES, None)
                    .iter()
                    .any(|case| case.on == route
                        && case.class == refusals::Class::Unreadable
                        && case.name.contains(param)),
                "the check asks {route} no value of {param} that does not read"
            );
        }
    }

    /// A server that takes the command that sets a budget, beside the conversations, asks the most of a
    /// run: the bounds hold it as well.
    #[test]
    fn the_check_passes_a_server_that_sets_budgets_and_asks_what_it_refuses() {
        let api = super::super::serve::tests::start_with(|options| {
            options.transcripts = Some(130);
            options.budgets = true;
        });
        let (failures, asked) = run_asking(
            &api.address().to_string(),
            api.token().as_str(),
            &api.proof().text(),
        );
        assert!(
            failures.is_empty(),
            "the check fails the mock that sets budgets:\n{}",
            listed(&failures)
        );
        assert_eq!(
            asked.unserved,
            BTreeSet::from([
                "account-order",
                "caps",
                "kept-tasks",
                "messages",
                "project-moves",
                "proposals",
                "rotations",
                "secrets",
                "templates",
                "unknown-events"
            ])
        );
        let opened = api.accepted();
        assert!(
            asked.sent <= RUN_CONNECTIONS_MOST + asked.again
                && opened <= KEPT_RUN_CONNECTIONS_MOST + asked.again,
            "a run sends {} and opens {opened} against a server that names the conversations and the budgets",
            asked.sent
        );
        // The mock takes the command of the example and writes nothing. It answers the same id alike,
        // and takes no other body under it.
        let mut body = requests()
            .into_iter()
            .find(|(route, _)| *route == "budgets.set")
            .and_then(|(_, request)| request.body)
            .expect("the example of the command has a body");
        let mut check = Check::new(&api.address().to_string(), api.token().as_str());
        let mut headers = check.passing();
        headers.push((COMMAND, example_command("budgets.set")));
        let mut set = |body: &Value| {
            let body = body.to_string();
            let place = "a budget that the mock takes";
            let answer = check.ask(place, "POST", "/v1/budgets", &headers, body.as_bytes());
            let answer = answer.expect("the mock answers the command");
            let text = String::from_utf8(answer.body).expect("the answer is text");
            (answer.status, text)
        };
        let (status, first) = set(&body);
        assert_eq!(status, 202, "{first}");
        let read: BudgetAccepted =
            serde_json::from_str(&first).expect("the answer reads as its type");
        assert_eq!((read.binds, read.unweighed), (Vec::new(), Vec::new()));
        assert_eq!(set(&body), (202, first));
        body["cap"] = Value::Null;
        assert_eq!(set(&body).0, 409);
    }

    /// A server that takes the commands on the order of the accounts, and says of each account how the order
    /// uses it. The mock takes both and writes nothing, and answers the same id alike.
    #[test]
    fn the_check_passes_a_server_that_keeps_the_order_of_the_accounts() {
        let api = super::super::serve::tests::start_with(|options| options.account_order = true);
        let (failures, asked) = run_asking(
            &api.address().to_string(),
            api.token().as_str(),
            &api.proof().text(),
        );
        assert!(
            failures.is_empty(),
            "the check fails the mock that keeps the order:\n{}",
            listed(&failures)
        );
        assert!(
            !asked.unserved.contains("account-order"),
            "the mock that keeps the order serves its commands"
        );
        assert!(
            asked.sent <= RUN_CONNECTIONS_MOST + asked.again,
            "a run sends {} requests against a server that keeps the order",
            asked.sent
        );

        let mut check = Check::new(&api.address().to_string(), api.token().as_str());
        let passing = check.passing();
        let answer = check.ask("the list", "GET", "/v1/accounts", &passing, b"");
        let answer = answer.expect("the mock answers its list");
        let page: AccountPage = serde_json::from_slice(&answer.body).expect("a list of accounts");
        let views = seed::views().checkpoints.pop().expect("a checkpoint").views;
        let said: Vec<_> = page
            .items
            .iter()
            .map(|view| {
                let chose = view
                    .last
                    .as_ref()
                    .and_then(|last| last.decided.placement.account.clone());
                (view.state.clone(), chose)
            })
            .collect();
        let accounts = super::super::serve::account_order::listed(&views);
        let of = |at: usize| {
            Some(hive_core::placement::AccountRef::Listed {
                account: accounts[at],
            })
        };
        assert_eq!(
            said,
            [
                (Some(AccountState::InUse {}), of(0)),
                (Some(AccountState::Fallback {}), of(1))
            ],
            "the seed log holds a decision on each of its accounts"
        );

        let [first, second] = accounts[..] else {
            panic!("the seed log lists two accounts");
        };
        let mut id = 0;
        let mut send = |path: &str, body: Value, again: bool| {
            id += u32::from(!again);
            let mut headers = passing.clone();
            headers.push((COMMAND, format!("019af463-8f9b-7c20-8abc-{id:012}")));
            let body = body.to_string();
            let answer = check.ask("a command", "POST", path, &headers, body.as_bytes());
            let answer = answer.expect("the mock answers the command");
            let problem = serde_json::from_slice::<Problem>(&answer.body);
            let text = String::from_utf8(answer.body).expect("the answer is text");
            (answer.status, problem.ok().map(|why| why.error), text)
        };
        let (order, skips) = ("/v1/account-order", "/v1/account-order/skips");
        let conflict = (409, Some(ErrorCode::CommandConflict));
        let refused = (422, Some(ErrorCode::CommandRefused));
        let missing = (404, Some(ErrorCode::NotFound));
        let unlisted = "019af463-8f9b-7abc-8abc-0123456789ab";
        let set = |order: Value, seen: Value| serde_json::json!({ "order": order, "seen": seen });
        let skip = |account: Value, skipped: bool, until: Value| serde_json::json!({ "account": account, "skipped": skipped, "until": until });
        let (old, now) = (
            serde_json::json!([second, first]),
            serde_json::json!([first, second]),
        );
        for (path, body, want) in [
            (order, set(old.clone(), now.clone()), (202, None)),
            // The order that was seen is judged first, whatever the new one holds.
            (order, set(now.clone(), old.clone()), conflict),
            (order, set(old.clone(), old.clone()), conflict),
            (
                order,
                set(serde_json::json!([]), serde_json::json!([first])),
                conflict,
            ),
            (order, set(now.clone(), now.clone()), refused),
            (order, set(serde_json::json!([first]), now.clone()), refused),
            (
                order,
                set(serde_json::json!([first, first]), now.clone()),
                refused,
            ),
            (
                order,
                set(serde_json::json!([first, unlisted]), now.clone()),
                refused,
            ),
            (
                skips,
                skip(first.to_string().into(), true, Value::Null),
                (202, None),
            ),
            (
                skips,
                skip(
                    first.to_string().into(),
                    true,
                    "2100-01-01T00:00:00.000Z".into(),
                ),
                (202, None),
            ),
            (
                skips,
                skip(first.to_string().into(), false, Value::Null),
                (202, None),
            ),
            (skips, skip(unlisted.into(), true, Value::Null), missing),
            (
                skips,
                skip(
                    first.to_string().into(),
                    true,
                    "2020-01-01T00:00:00.000Z".into(),
                ),
                refused,
            ),
            (
                skips,
                skip(
                    first.to_string().into(),
                    false,
                    "2100-01-01T00:00:00.000Z".into(),
                ),
                refused,
            ),
        ] {
            let (status, why, text) = send(path, body.clone(), false);
            assert_eq!((status, why), want, "{path} {body}: {text}");
            assert_eq!(send(path, body, true), (status, why, text));
        }
    }

    /// The states and the last decisions of a server are held where a golden log can hold them.
    #[test]
    fn the_check_holds_what_a_list_says_of_the_order() {
        let api = super::super::serve::tests::start_with(|_| {});
        let mut check = Check::new(&api.address().to_string(), api.token().as_str());
        let whole = check
            .whole()
            .unwrap_or_else(|| panic!("the mock gives its whole log: {:?}", check.failures));
        let views = seed::views().checkpoints.pop().expect("a checkpoint").views;
        let example = serde_json::json!({ "items": views.accounts });
        let last = |at: usize| {
            let account = super::super::serve::account_order::listed(&views)[at];
            let last = super::super::serve::account_order::last(&views, account);
            serde_json::to_value(last.expect("a decision")).expect("a decision writes as JSON")
        };
        let says = |states: [&str; 2], lasts: [Value; 2]| {
            let mut got = example.clone();
            for (at, (state, last)) in states.into_iter().zip(lasts).enumerate() {
                got["items"][at]["state"] = serde_json::json!({ "kind": state });
                got["items"][at]["last"] = last;
            }
            ordered(&example, &got, &whole) == got
        };
        assert_eq!(ordered(&example, &example, &whole), example);
        assert!(
            says(["in_use", "held"], [last(0), last(1)]),
            "a state of the contract and the newest decision on each account pass"
        );
        assert!(
            !says(["in_use", "in_use"], [last(0), last(1)]),
            "one account at the most takes the new sessions"
        );
        assert!(
            !says(["in_use", "resting"], [last(0), last(1)]),
            "a state that the contract does not know does not pass"
        );
        assert!(
            !says(["in_use", "held"], [last(0), last(0)]),
            "the decision on another account does not pass"
        );
    }

    /// Each refusal of a command on the order that a request alone provokes, whatever the accounts of the
    /// server are.
    #[test]
    fn the_check_asks_each_refusal_of_the_order_of_the_accounts() {
        let api = super::super::serve::tests::start_with(|_| {});
        let mut check = Check::new(&api.address().to_string(), api.token().as_str());
        let whole = check
            .whole()
            .unwrap_or_else(|| panic!("the mock gives its whole log: {:?}", check.failures));
        assert!(check.failures.is_empty(), "{}", listed(&check.failures));
        check.order_commands(&whole);
        let mut asked: Vec<&str> = check
            .failures
            .iter()
            .filter_map(|failure| failure.place.split_once(", on account-order."))
            .map(|(name, _)| name)
            .collect();
        asked.dedup();
        assert_eq!(
            asked,
            [
                "a new order that does not say what was seen",
                "a new order over one that does not stand",
                "the order that was seen, where another one stands",
                "a new order of a list with an account that is gone",
                "a new order of a list that an account joined",
                "a skip that does not say its end",
                "a skip of an account that is not listed",
                "a skip that has ended",
                "a skip that is taken back and has an end",
            ],
            "{}",
            listed(&check.failures)
        );
    }

    /// A server that passes says nothing of a refusal that the check does not ask. One that does not
    /// serve the budgets answers each of them otherwise, so the check names every one that it asks.
    #[test]
    fn the_check_asks_each_refusal_of_a_budget() {
        let api = super::super::serve::tests::start_with(|_| {});
        let mut check = Check::new(&api.address().to_string(), api.token().as_str());
        let whole = check
            .whole()
            .unwrap_or_else(|| panic!("the mock gives its whole log: {:?}", check.failures));
        assert!(check.failures.is_empty(), "{}", listed(&check.failures));
        check.budget_commands(&whole);
        let mut asked: Vec<&str> = check
            .failures
            .iter()
            .filter_map(|failure| failure.place.split_once(", on budgets.set"))
            .map(|(name, _)| name)
            .collect();
        asked.dedup();
        assert_eq!(
            asked,
            [
                "a budget as the list of its values",
                "a budget that does not say its cap",
                "a budget that counts what no budget does",
                "a budget that does not say what it counts",
                "a budget of a place that names nothing, run",
                "a budget of a place that names nothing, project",
                "a budget of a place that names nothing, account",
            ],
            "{}",
            listed(&check.failures)
        );
    }

    #[test]
    fn the_check_names_every_resource_that_a_server_leaves_out_where_it_passes_it() {
        let read_by = [
            Resource::Installation,
            Resource::Events,
            Resource::Codes,
            Resource::Open,
        ];
        let without: Vec<Resource> = Resource::ALL
            .into_iter()
            .filter(|resource| !resource.reserved() && !read_by.contains(resource))
            .collect();
        let api =
            super::super::serve::tests::start_with(|options| options.without = without.clone());
        let (failures, asked) = run_asking(
            &api.address().to_string(),
            api.token().as_str(),
            &api.proof().text(),
        );
        assert!(
            failures.is_empty(),
            "the check fails a server that serves only the resources that it reads a server by:\n{}",
            listed(&failures)
        );
        assert_eq!(
            asked.unserved,
            without.iter().map(|resource| resource.name()).collect(),
            "a server that serves only installation, events, codes and open passes the check, and the check names every resource that it left out, so that the test of the server fails it there (Asked::unserved)"
        );
    }

    #[test]
    fn the_check_fails_a_server_that_answers_a_route_of_a_resource_that_it_does_not_name() {
        let api = checked();
        let mut check = Check::new(&api.address().to_string(), api.token().as_str());
        let whole = check
            .whole()
            .unwrap_or_else(|| panic!("the mock gives its whole log: {:?}", check.failures));
        // The mock serves the resource. The check is told that the server did not name it, as
        // the installation of such a server would have told it.
        check.unserved.insert("router.sessions");
        check.examples(&whole);
        let said: Vec<&Failure> = check
            .failures
            .iter()
            .filter(|failure| failure.place.contains("router.sessions.json"))
            .collect();
        assert!(
            said.len() == 1 && said[0].what.contains("501 not_built"),
            "a server that answers the route of a resource that it does not name under serves fails the example of that route, once, with what the contract asks:\n{}",
            listed(&check.failures)
        );
        assert_eq!(
            check.failures.len(),
            said.len(),
            "and no example of a resource that it serves fails:\n{}",
            listed(&check.failures)
        );
    }

    #[test]
    fn the_check_fails_a_list_of_the_router_that_is_not_what_the_seed_log_says() {
        let api = checked();
        let mut check = Check::new(&api.address().to_string(), api.token().as_str());
        let mut whole = check
            .whole()
            .unwrap_or_else(|| panic!("the mock gives its whole log: {:?}", check.failures));
        // The mock answers from the seed log. The check is told that the log decided for the
        // session three times, the first of them another than the one that the mock names.
        let (views, _, _) = super::super::serve::tests::decided_thrice();
        whole
            .seed
            .views
            .checkpoints
            .last_mut()
            .expect("the seed log has a checkpoint")
            .views = views;
        check.router(&whole);
        assert!(
            check.failures.len() == 1 && check.failures[0].what.contains("the decision is"),
            "a server whose list of the router names another decision than the first that the log holds fails the check there, once (check/router.rs):\n{}",
            listed(&check.failures)
        );
    }

    #[test]
    fn the_example_of_the_installation_holds_what_a_server_names_and_lets_it_name_fewer() {
        let example =
            serde_json::json!({ "zone": "UTC", "serves": ["installation", "runs", "router"] });
        let fewer = serde_json::json!({ "zone": "UTC", "serves": ["installation", "runs"] });
        assert_eq!(
            serving(&example, &fewer),
            fewer,
            "a server that names fewer resources than the mock is held to the example without them"
        );
        for (wrong, why) in [
            (
                serde_json::json!({ "zone": "UTC", "serves": ["runs", "installation"] }),
                "in another order",
            ),
            (
                serde_json::json!({ "zone": "UTC", "serves": ["installation", "timelines"] }),
                "with a resource that the example has not",
            ),
        ] {
            assert_ne!(
                serving(&example, &wrong),
                wrong,
                "a server that names its resources {why} is not what the example holds"
            );
        }
    }

    /// The list of the inbox gives what waits for the person and an answered item whose answer is
    /// under way, and no item that is closed.
    #[test]
    fn a_closed_item_in_the_list_of_the_inbox_is_a_failure() {
        let items = seed_items(&seed_log().expect("the seed log reads"));
        let mut list = super::super::serve::inbox::listed(items.clone());
        assert_eq!(closed_in_the_list(&list), None, "the list of the seed log");
        let closed = (items.iter())
            .find(|item| !item.listed())
            .expect("the seed log holds an item that the person answered");
        for (went, keeps) in [
            (None, false),
            (Some(Went::Reached), false),
            (Some(Went::Gone), false),
            (Some(Went::NotReached), true),
            (Some(Went::RuleOver), true),
            (Some(Went::Unknown), true),
        ] {
            let mut item = closed.clone();
            let answer = item.answer.as_mut().expect("its answer");
            answer.went = went.clone();
            list.push(item);
            let why = closed_in_the_list(&list);
            assert_eq!(why.is_none(), keeps, "{went:?}: {why:?}");
            list.pop();
        }
    }

    #[test]
    fn the_declared_rules_of_a_server_are_named_by_the_hash_of_those_that_it_gives() {
        let read = read_examples(&examples()).expect("the examples read");
        let of_route = |(_, example): &&(PathBuf, Example)| example.route == "inbox.rules.declared";
        let example = &read
            .iter()
            .find(of_route)
            .expect("an example")
            .1
            .answer
            .body;
        assert_eq!(&hashed(example, example), example, "the mock's own");
        let mut elsewhere = example.clone();
        elsewhere["item"]["projects"][0]["says"]["folders"][0]["folder"] =
            serde_json::json!("/srv/elsewhere");
        assert_ne!(
            hashed(example, &elsewhere),
            elsewhere,
            "another folder under the same hash"
        );
        let mut swapped = example.clone();
        let projects = swapped["item"]["projects"].as_array_mut();
        projects.expect("the projects").reverse();
        let read: DeclaredRules =
            serde_json::from_value(swapped["item"].clone()).expect("the answer reads");
        swapped["item"]["declared"] = serde_json::json!(read.spelled().reference());
        assert_ne!(
            hashed(example, &swapped),
            swapped,
            "projects that are not in the order of their paths, by the hash of that"
        );
        // A server that makes the form in a version that this build does not know says nothing of what
        // it declares to a client of this one.
        let mut later = example.clone();
        later["item"]["version"] = serde_json::json!(SpelledRules::VERSION + 1);
        assert_ne!(
            hashed(example, &later),
            later,
            "a later version of the form"
        );
        // Nobody confirmed any rule of the mock.
        assert_eq!(example["item"]["confirmed"], Value::Null);
        let rule = example["item"]["rules"][0]["says"].clone();
        let project = example["item"]["projects"][0]["says"].clone();
        let lapsed = serde_json::json!({ "kind": "changed" });
        for (list, member, said) in [
            ("rules", "in_force", serde_json::json!(true)),
            ("rules", "lapsed", lapsed),
            ("rules", "new", serde_json::json!(false)),
            ("rules", "moved", serde_json::json!(true)),
            ("rules", "was", rule),
            ("projects", "new", serde_json::json!(false)),
            ("projects", "was", project),
            ("projects", "not_loaded", serde_json::json!("/srv/work")),
        ] {
            let mut says = example.clone();
            says["item"][list][0][member] = said;
            assert_ne!(
                hashed(example, &says),
                says,
                "{member} of the {list} speaks of a confirmation that nobody gave"
            );
        }
        // Each text of a rule and of a project counts, and a server that says of one that it holds such
        // a sign may know more signs than the check.
        let hidden = |list: &str, member: &str, sign: &str, said: bool| {
            let mut says = example.clone();
            let one = &mut says["item"][list][0];
            one["says"][member] = match member {
                "names" => serde_json::json!([format!("shop{sign}")]),
                "folders" => serde_json::json!([{
                    "node": null,
                    "folder": "/srv/shop",
                    "stands": true,
                    "repository": { "common": format!("/srv/sh{sign}op.git"), "checkout": "/srv/shop" },
                }]),
                "others" => serde_json::json!([{
                    "folder": "/srv/shop-next",
                    "repository": null,
                    "project": "019af463-8f9b-7fff-8203-040506070809",
                    "path": format!("sh{sign}op"),
                }]),
                _ => serde_json::json!(format!("/srv/sh{sign}op")),
            };
            one["hidden_signs"] = serde_json::json!(said);
            let read: DeclaredRules =
                serde_json::from_value(says["item"].clone()).expect("the answer reads");
            says["item"]["declared"] = serde_json::json!(read.spelled().reference());
            hashed(example, &says) == says
        };
        for (list, member) in [
            ("rules", "file"),
            ("rules", "names"),
            ("projects", "folders"),
            ("projects", "others"),
        ] {
            for sign in ["\u{202e}", "\u{200b}", "\u{1b}", "\u{feff}", "\u{2067}"] {
                assert!(hidden(list, member, sign, true), "{member} {sign:?}, said");
                assert!(
                    !hidden(list, member, sign, false),
                    "{member} {sign:?}, unsaid"
                );
            }
            assert!(
                hidden(list, member, "", false),
                "{member} with no such sign"
            );
            assert!(
                hidden(list, member, "", true),
                "{member} with a sign of the server's"
            );
        }
        let books = &example["item"]["projects"][0]["says"];
        let from = serde_json::json!({ "project": books["project"], "path": books["path"] });
        let falls = serde_json::json!({ "folder": "/srv/work/old", "from": from, "to": null });
        let falling = serde_json::json!([falls]);
        for (list, was) in [
            ("falls", falls),
            ("gone", example["item"]["rules"][0]["says"].clone()),
            (
                "gone_projects",
                serde_json::json!({
                    "was": example["item"]["projects"][0]["says"],
                    "claimed_by": null,
                    "not_loaded": null,
                }),
            ),
        ] {
            let mut says = example.clone();
            says["item"][list] = serde_json::json!([was]);
            assert_ne!(
                hashed(example, &says),
                says,
                "{list} speaks of a confirmation that nobody gave"
            );
        }
        // A rule that asks is in force as soon as it is declared.
        let mut asks = example.clone();
        asks["item"]["rules"][0]["says"]["does"] = serde_json::json!({
            "kind": "ask", "classes": [], "patterns": [], "consequences": ["merges"],
        });
        asks["item"]["rules"][0]["in_force"] = serde_json::json!(true);
        let read: DeclaredRules =
            serde_json::from_value(asks["item"].clone()).expect("the answer reads");
        asks["item"]["declared"] = serde_json::json!(read.spelled().reference());
        assert_eq!(hashed(example, &asks), asks, "a rule that asks is in force");
        asks["item"]["rules"][0]["in_force"] = serde_json::json!(false);
        assert_ne!(hashed(example, &asks), asks, "a rule that asks is not");
        // What the server says that it does not give stands in no answer.
        let file = "/srv/hive/inbox.toml";
        for (refused, given) in [
            (
                serde_json::json!({ "kind": "too_long", "bytes": 70_000, "file": file }),
                false,
            ),
            (serde_json::json!({ "kind": "not_passed" }), false),
            (
                serde_json::json!({ "kind": "unread", "files": [file] }),
                true,
            ),
        ] {
            for list in ["rules", "projects"] {
                let mut says = example.clone();
                says["item"]["refused"] = refused.clone();
                says["item"]["declared"] = Value::Null;
                says["item"][list] = serde_json::json!([]);
                assert_eq!(
                    hashed(example, &says) == says,
                    given,
                    "{refused}, no {list}"
                );
            }
            // Rules that were confirmed before stay so, and no folder falls by rules that are not given.
            for (falls, holds) in [(serde_json::json!([]), true), (falling.clone(), given)] {
                let mut says = example.clone();
                says["item"]["refused"] = refused.clone();
                says["item"]["declared"] = Value::Null;
                says["item"]["confirmed"] = serde_json::json!({
                    "event": "019af463-8f9b-7abc-8203-040506070809",
                    "at": "2026-03-01T10:00:00.000Z",
                    "rules": example["item"]["declared"],
                });
                if !given {
                    says["item"]["rules"] = serde_json::json!([]);
                    says["item"]["projects"] = serde_json::json!([]);
                }
                says["item"]["falls"] = falls;
                assert_eq!(hashed(example, &says) == says, holds, "{refused}, falls");
            }
        }
        let mut none = example.clone();
        none["item"]["rules"] = serde_json::json!([]);
        assert_ne!(
            hashed(example, &none),
            none,
            "other rules under the same hash"
        );
        none["item"]["projects"] = serde_json::json!([]);
        let nothing = SpelledRules::new(Vec::new(), Vec::new());
        none["item"]["declared"] = serde_json::json!(nothing.reference());
        assert_eq!(hashed(example, &none), none, "no rule, by the hash of none");
        none["item"]["refused"] = serde_json::json!({ "kind": "not_passed" });
        assert_ne!(
            hashed(example, &none),
            none,
            "a hash where nobody can confirm"
        );
        none["item"]["declared"] = Value::Null;
        assert_eq!(
            hashed(example, &none),
            none,
            "no hash where nobody can confirm"
        );
    }

    #[test]
    fn the_example_of_the_installation_lets_a_server_name_a_built_resource_of_a_later_phase() {
        let example =
            serde_json::json!({ "zone": "UTC", "serves": ["installation", "runs", "inbox"] });
        let beside =
            serde_json::json!({ "zone": "UTC", "serves": ["installation", "runs", "secrets"] });
        assert_eq!(
            serving(&example, &beside),
            beside,
            "a server that names beside those of the example a resource of a later phase that is built behind its switch and that the mock leaves out is held to the example with it"
        );
        for (wrong, why) in [
            (
                serde_json::json!({ "zone": "UTC", "serves": ["installation", "secrets", "runs"] }),
                "out of the order of the contract",
            ),
            (
                serde_json::json!({ "zone": "UTC", "serves": ["installation", "runs", "schedules"] }),
                "with a reserved resource",
            ),
            (
                serde_json::json!({ "zone": "UTC", "serves": ["installation", "runs", "nodes"] }),
                "with a resource of phase 1 that the example has not",
            ),
        ] {
            assert_ne!(
                serving(&example, &wrong),
                wrong,
                "a server that names its resources {why} is not what the example holds"
            );
        }
    }

    #[test]
    fn an_example_of_a_resource_that_the_mock_leaves_out_is_its_501() {
        let read = read_examples(&examples()).expect("the examples read");
        let left: BTreeSet<&str> = read
            .iter()
            .filter(|(_, example)| mock_leaves_out(&example.answer))
            .map(|(_, example)| example.route.as_str())
            .collect();
        let left_out: BTreeSet<&str> = ROUTES
            .iter()
            .filter(|route| {
                let of = route.resource;
                matches!(
                    of,
                    Resource::Secrets
                        | Resource::Transcripts
                        | Resource::Budgets
                        | Resource::Titles
                        | Resource::ProjectMoves
                        | Resource::Templates
                        | Resource::AccountOrder
                        | Resource::KeptTasks
                        | Resource::UnknownEvents
                        | Resource::Proposals
                        | Resource::Rotations
                        | Resource::Caps
                )
            })
            .map(|route| route.id)
            .collect();
        assert_eq!(
            left, left_out,
            "the examples that the mock answers 501 not_built are those of secrets, transcripts, budgets, titles, project-moves, templates, account-order, kept-tasks, unknown-events, proposals, rotations and caps, which it leaves out: the commands that need steer are refused before that, as steer is off"
        );
    }

    #[test]
    fn the_check_stops_at_a_server_that_does_not_serve_what_the_check_reads_it_by() {
        let api = super::super::serve::tests::start_with(|options| {
            options.without = vec![Resource::Events]
        });
        let failures = run(
            &api.address().to_string(),
            api.token().as_str(),
            &api.proof().text(),
        );
        assert!(
            failures.len() == 1 && failures[0].what.contains("[\"events\"]"),
            "a server that does not serve events yet fails the check once, with the resources that the check needs:\n{}",
            listed(&failures)
        );
    }

    #[test]
    fn the_check_reads_a_server_that_sends_its_answers_and_its_streams_in_chunks() {
        let api = super::super::serve::tests::start_with(|options| options.chunked = true);
        let failures = run(
            &api.address().to_string(),
            api.token().as_str(),
            &api.proof().text(),
        );
        assert!(
            failures.is_empty(),
            "the check fails a mock that sends in chunks, where an answer is read by its framing in client.rs:\n{}",
            listed(&failures)
        );
    }

    #[test]
    fn the_check_reads_every_right_server_whatever_its_line_ends_its_chunks_and_its_media_parameters()
     {
        for line_end in ["\n", "\r\n", "\r"] {
            let wire = super::super::Wire {
                line_end,
                charset: true,
                chunk_most: 1,
            };
            let api = super::super::serve::tests::start_with(|options| {
                options.chunked = true;
                options.wire = wire;
            });
            let mut check = Check::new(&api.address().to_string(), api.token().as_str());
            if let Some(whole) = check.whole() {
                check.again(&whole);
                check.cursors(&whole);
                check.stream(&whole);
            }
            check.streams_most();
            assert!(
                check.failures.is_empty(),
                "the cases of the stream fail a right server whose lines end in {line_end:?}, whose chunks are of one byte and whose every Content-Type carries ; charset=utf-8: a client reads a media type by its type and subtype (is_media in client.rs) and splits lines at LF, CRLF and CR alone (LineEnds in live.rs, through next_frame in client.rs):\n{}",
                listed(&check.failures)
            );
        }
    }

    #[test]
    fn the_listening_after_caught_up_takes_an_event_as_a_failure() {
        let len = u32::try_from(seed::events().len()).expect("a short seed log");
        // The listening ends at LISTEN_COMMENTS comments as well as at a frame. So the mock of the
        // case that releases an event sends no comment: on one that comments every 20 ms, a test
        // that a busy machine held for 100 ms before its release would hear nothing but comments
        // and end before the event. The mock of the other case comments, and its listening passes
        // over that.
        for (api, release, fails) in [(start(true), false, false), (start_still(true), true, true)]
        {
            api.release(len - 1);
            let mut check = Check::new(&api.address().to_string(), api.token().as_str());
            let place = "a stream that listens";
            let mut stream = check
                .open(place, "/v1/events/live", &[])
                .unwrap_or_else(|| panic!("the stream opens: {:?}", check.failures));
            if let Err(why) = stream.backlog(0) {
                panic!("the stream gives its backlog: {why}");
            }
            if release {
                api.release(len);
                // The mock has written the event to the stream when this returns, so the
                // listening does not race the thread of the stream for its LISTEN_MS.
                api.settle();
            }
            check.listen(place, &mut stream);
            assert_eq!(
                !check.failures.is_empty(),
                fails,
                "the listening after caught_up {} an event released after it: listen() in check.rs fails for any frame but a comment. Failures: {:?}",
                if release {
                    "takes no failure for"
                } else {
                    "fails with no"
                },
                check.failures
            );
        }
    }

    #[test]
    fn the_listening_goes_on_past_a_comment_and_ends_at_the_most_comments() {
        let api = start_still(true);
        let mut check = Check::new(&api.address().to_string(), api.token().as_str());
        let place = "a stream that listens";
        let mut stream = check
            .open(place, "/v1/events/live", &[])
            .unwrap_or_else(|| panic!("the stream opens: {:?}", check.failures));
        let frames = stream
            .backlog(0)
            .unwrap_or_else(|why| panic!("the stream gives its backlog: {why}"));
        let (_, frame) = frames.last().expect("a backlog ends with its caught_up");
        // What the stream gives next is put in its place, so that no time decides what comes
        // first: some comments, and then a frame that is no comment.
        for (comments, fails) in [
            (1, true),
            (LISTEN_COMMENTS - 1, true),
            (LISTEN_COMMENTS, false),
        ] {
            let next = format!("{}{frame}", Frame::Alive.text().repeat(comments));
            stream.reader = Box::new(io::Cursor::new(next));
            let before = check.failures.len();
            check.listen(place, &mut stream);
            assert_eq!(
                check.failures.len() > before,
                fails,
                "the listening over {comments} comments and then {frame:?} {}: listen() in check.rs passes over a comment, takes any other frame as a failure, and ends after LISTEN_COMMENTS comments, {LISTEN_COMMENTS}. Failures: {:?}",
                if fails {
                    "takes no failure for the frame after the comments"
                } else {
                    "reads past the most comments"
                },
                check.failures
            );
        }
    }

    #[test]
    fn the_listening_fails_at_an_error_of_the_stream_and_takes_a_wait_that_ran_out_as_silence() {
        /// A stream whose every read fails with an error of one kind.
        struct Fails(io::ErrorKind);
        impl io::Read for Fails {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::from(self.0))
            }
        }
        let api = start_still(true);
        let mut check = Check::new(&api.address().to_string(), api.token().as_str());
        let place = "a stream that listens";
        let mut stream = check
            .open(place, "/v1/events/live", &[])
            .unwrap_or_else(|| panic!("the stream opens: {:?}", check.failures));
        stream
            .backlog(0)
            .unwrap_or_else(|why| panic!("the stream gives its backlog: {why}"));
        // What the stream gives next is put in its place, so that no time decides it.
        let next: [(&str, Box<dyn BufRead>, bool); 5] = [
            (
                "a wait that ran out",
                Box::new(io::BufReader::new(Fails(io::ErrorKind::TimedOut))),
                false,
            ),
            (
                "a timeout as Linux says it",
                Box::new(io::BufReader::new(Fails(io::ErrorKind::WouldBlock))),
                false,
            ),
            (
                "a close of the server",
                Box::new(io::Cursor::new(Vec::new())),
                true,
            ),
            (
                "a reset of the server",
                Box::new(io::BufReader::new(Fails(io::ErrorKind::ConnectionReset))),
                true,
            ),
            (
                "a frame that is no UTF-8",
                Box::new(io::Cursor::new(b"data: \xff\n\n".to_vec())),
                true,
            ),
        ];
        for (what, reader, fails) in next {
            stream.reader = reader;
            let before = check.failures.len();
            check.listen(place, &mut stream);
            assert_eq!(
                check.failures.len() > before,
                fails,
                "the listening after caught_up meets {what} and {}: listen() in check.rs takes a wait that ran out as the silence that it listens for, and fails at a close and at any other error of the stream. Failures: {:?}",
                if fails {
                    "takes no failure for it"
                } else {
                    "takes it as a failure"
                },
                check.failures
            );
        }
    }

    #[test]
    fn a_stream_answered_other_than_200_gives_no_backlog_whatever_its_body() {
        let api = start_still(true);
        let mut check = Check::new(&api.address().to_string(), api.token().as_str());
        let place = "a stream answered otherwise";
        let mut stream = check
            .open(place, "/v1/events/live", &[])
            .unwrap_or_else(|| panic!("the stream opens: {:?}", check.failures));
        // The answer of a wrong server is put in the place of the mock's: a status other than 200
        // with a right backlog for its body, so that no time decides it.
        stream.status = 201;
        stream.reader = Box::new(io::Cursor::new(
            b"id: m1.7\nevent: caught_up\ndata: {\"cursor\":\"m1.7\",\"narrowed\":null}\n\n"
                .to_vec(),
        ));
        let backlog = stream.backlog(0);
        // The stream of the mock was answered 200, and its drop gives its place back as such.
        stream.status = 200;
        match backlog {
            Err(why) => assert!(
                why.contains("the stream is answered 201, where it is 200"),
                "the backlog of a stream answered 201 fails with its status: {why}"
            ),
            Ok(frames) => panic!(
                "a stream answered 201 gives its body as a backlog, {frames:?}: Stream::backlog in check.rs reads frames only of a stream answered 200, so that a case that does not look at the status first, as narrow_live in check/narrowing.rs, fails with it and does not listen"
            ),
        }
    }

    #[test]
    fn an_answer_of_the_stream_route_whose_body_does_not_come_stops_the_check_at_its_body() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a listener of the test");
        let address = listener
            .local_addr()
            .expect("the address of the listener")
            .to_string();
        let (ends, ended) = std::sync::mpsc::channel::<()>();
        std::thread::spawn(move || {
            let Ok((mut socket, _)) = listener.accept() else {
                return;
            };
            let mut head = [0; 4096];
            let _ = io::Read::read(&mut socket, &mut head);
            // A refusal whose head says a body of 100 bytes and that gives one, and then nothing
            // while the test runs.
            let _ = io::Write::write_all(
                &mut socket,
                b"HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/problem+json\r\nContent-Length: 100\r\n\r\n{",
            );
            let _ = ended.recv_timeout(WRONG_ENDS);
        });
        let mut check = Check::new(&address, "token");
        check.wait = WRONG_WAIT;
        drop(check.open("a stream whose answer is no stream", "/v1/events/live", &[]));
        let _ = ends.send(());
        assert_eq!(
            check.stall.why(),
            Some(format!(
                "the body of the answer did not come within {WRONG_WAIT:?}"
            )),
            "a refusal of the stream route whose body does not come stops the check, and the stop names the body, whichever path read it: BodyOf in check.rs, and Drop of Stream, which waits for no close after a stop. Failures: {:?}",
            check.failures
        );
    }

    #[test]
    fn every_route_has_an_example() {
        let adding = may_add(std::env::var_os("HIVE_GOLDEN"), std::env::var_os("NEXTEST"))
            .unwrap_or_else(|refusal| panic!("{refusal}"));
        if adding {
            let api = checked();
            let made = make_examples(&api.address().to_string(), api.token().as_str())
                .unwrap_or_else(|why| panic!("the examples are made: {why}"));
            add_examples(&examples(), &made).expect("the examples are written");
        }
        let read = read_examples(&examples()).unwrap_or_else(|why| panic!("{why}"));
        let routes: BTreeSet<&str> = read
            .iter()
            .map(|(_, example)| example.route.as_str())
            .collect();
        for route in ROUTES {
            assert!(
                routes.contains(route.id),
                "the route {} has no example in mock_api/examples: run {ADD}, which adds the example of each route that has none, and read it",
                route.id
            );
        }
        for (file, example) in &read {
            let name = file.file_stem().and_then(|stem| stem.to_str());
            assert_eq!(
                name,
                Some(example.route.as_str()),
                "{} holds the example of {}: an example lies in the file named by the id of its route",
                shown(file),
                example.route
            );
        }
    }

    /// The example of the route `route`, held to ask what [`requests`] asks for it, or none while
    /// the examples are written: [`every_route_has_an_example`] may not have written it yet, and the
    /// plain run that follows holds it.
    fn asked_as_requests(route: &str) -> Option<(PathBuf, Example)> {
        let adding = may_add(std::env::var_os("HIVE_GOLDEN"), std::env::var_os("NEXTEST"))
            .unwrap_or_else(|refusal| panic!("{refusal}"));
        if adding {
            return None;
        }
        let (file, example) = read_examples(&examples())
            .unwrap_or_else(|why| panic!("{why}"))
            .into_iter()
            .find(|(_, example)| example.route == route)
            .unwrap_or_else(|| panic!("the route {route} has no example: run {ADD}"));
        let asked = requests()
            .into_iter()
            .find_map(|(id, request)| (id == route).then_some(request));
        assert_eq!(
            Some(&example.request),
            asked.as_ref(),
            "{} asks otherwise than requests() in mock_api/check.rs: remove the file and run {ADD}",
            shown(&file)
        );
        Some((file, example))
    }

    #[test]
    fn the_example_of_a_list_of_events_shows_a_left_an_event_again_and_a_next() {
        let Some((file, example)) = asked_as_requests("events.list") else {
            return;
        };
        let body = &example.answer.body;
        let items = body["items"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let left = items.iter().any(|item| item["state"] == "left");
        let again = items
            .iter()
            .any(|item| item["state"] != "left" && item["again"] == true);
        let next = body["next"].is_string();
        assert!(
            left && again && next,
            "{} shows a left: {left}, an event that comes again: {again}, and a next: {next}, where it shows all three: requests() in mock_api/check.rs asks for a page of a run with more of the run after it, so that an example shows GET /v1/events giving a next where a store holds more",
            shown(&file)
        );
    }

    #[test]
    fn the_example_of_an_event_by_id_asks_for_an_event_that_a_build_reads() {
        let Some((file, example)) = asked_as_requests("events.get") else {
            return;
        };
        assert_eq!(
            example.answer.body.pointer("/item/state"),
            Some(&Value::from("read")),
            "{} answers no event that a build reads: requests() in mock_api/check.rs asks for an event of an id that two lines of the seed log state and whose text that a store holds a build reads, so that an example shows GET /v1/events/{{event}} answering one",
            shown(&file)
        );
    }

    #[test]
    fn every_example_is_held_to_its_route() {
        for (file, example) in read_examples(&examples()).unwrap_or_else(|why| panic!("{why}")) {
            held_to_route(&example).unwrap_or_else(|why| panic!("{}: {why}", shown(&file)));
            let route = hive_api::contract::routes::route(&example.route)
                .unwrap_or_else(|| panic!("{} names the route {}, which the table of routes does not have: remove the example of a route that is gone", shown(&file), example.route));
            assert_eq!(
                example.request.method,
                route.method.name(),
                "{}: an example asks by the method of its route",
                shown(&file)
            );
            // The mock serves no resource of a later phase but those of LATER, so the example of
            // another such route is the 501 of a server that does not serve it. A command of a
            // session, and that of a message, is refused by every server of this build, which holds the
            // setting steer off, so its example is that 422.
            let shown_status = if hive_api::contract::launch::needs_setting(route) {
                422
            } else if route.resource.phase() != Some(1)
                && !crate::mock_api::LATER.contains(&route.resource)
            {
                501
            } else {
                route.answer.status()
            };
            assert_eq!(
                example.answer.status,
                shown_status,
                "{}: an example shows the success of its route, or 501 for a route of a later phase, or 422 for a command of a session",
                shown(&file)
            );
        }
    }

    #[test]
    fn adding_examples_never_writes_one_that_is_there() {
        let folder = std::env::temp_dir().join(format!(
            "hive-mock-api-examples-{}",
            draw()[..6]
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        ));
        std::fs::create_dir_all(&folder).expect("a folder");
        let held = folder.join("runs.list.json");
        std::fs::write(&held, "held as it is\n").expect("a file");
        let example = |route: &str| Example {
            route: route.to_owned(),
            log: seed::NAME.to_owned(),
            request: ExampleRequest {
                method: "GET".to_owned(),
                target: "/v1/runs".to_owned(),
                body: None,
            },
            answer: ExampleAnswer {
                status: 200,
                body: Value::Null,
            },
        };
        let written = add_examples(&folder, &[example("runs.list"), example("runs.get")])
            .expect("the examples are added");
        let kept = std::fs::read_to_string(&held).expect("the file is there");
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(
            kept, "held as it is\n",
            "add_examples in mock_api/check.rs wrote an example that was there: it skips a route whose file exists, and a test never writes an example again; one made anew is removed by hand first, as the module doc of mock_api says"
        );
        assert_eq!(written, [folder.join("runs.get.json")]);
    }

    #[test]
    fn the_token_is_in_no_failure() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a socket");
        let address = listener.local_addr().expect("an address").to_string();
        let echo = std::thread::spawn(move || {
            for connection in listener.incoming() {
                let Ok(mut connection) = connection else {
                    continue;
                };
                let mut head = Vec::new();
                let mut byte = [0; 1];
                while !head.ends_with(b"\r\n\r\n") {
                    match connection.read(&mut byte) {
                        Ok(1) => head.push(byte[0]),
                        _ => break,
                    }
                }
                if head.starts_with(b"STOP") {
                    return;
                }
                let body = format!(
                    "{{\"error\":\"internal\",\"message\":{:?},\"parameter\":null,\"cursor\":null}}",
                    String::from_utf8_lossy(&head)
                );
                let _ = write!(
                    connection,
                    "HTTP/1.1 418 Echo\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        let token = Token::from_bytes(draw());
        let proof = ProofKey::from_bytes(draw()).text();
        let failures = run(&address, token.as_str(), &proof);
        if let Ok(mut stop) = TcpStream::connect(&address) {
            let _ = stop.write_all(b"STOP\r\n\r\n");
        }
        let _ = echo.join();
        assert!(!failures.is_empty(), "a server that echoes fails the check");
        for failure in &failures {
            let text = format!("{failure} {failure:?}");
            assert!(
                !text.contains(token.as_str()),
                "a failure of the check holds the token: {}. Every text of run goes through scrub in mock_api/check.rs",
                scrub(&text, token.as_str())
            );
        }
    }

    #[test]
    fn a_secret_is_scrubbed_and_nothing_else() {
        let token = "A".repeat(43);
        assert_eq!(
            scrub(
                &format!("Bearer {token}, cursor m1-0000000000000001.2"),
                &token
            ),
            "Bearer <secret>, cursor m1-0000000000000001.2"
        );
        let other = "b".repeat(43);
        assert_eq!(scrub(&format!("code {other}."), "x"), "code <secret>.");
        assert_eq!(
            scrub("019af463-8f9b-7001-8203-040506070809", ""),
            "019af463-8f9b-7001-8203-040506070809"
        );
    }

    #[test]
    fn the_check_fails_once_a_server_whose_answers_carry_no_proof_under_the_key_given() {
        let api = start(false);
        let other = ProofKey::from_bytes(draw()).text();
        let failures = run(&api.address().to_string(), api.token().as_str(), &other);
        let proofs: Vec<&Failure> = failures
            .iter()
            .filter(|failure| failure.place.starts_with("the proof of "))
            .collect();
        assert!(
            proofs.len() == 1 && proofs[0].what.contains(PROOF),
            "a run of the check with a proof key that is not the server's fails the proof of the first answer, and of no later one, in Check::proof_held of mock_api/check.rs:\n{}",
            listed(&failures)
        );
        assert!(
            failures
                .iter()
                .any(|failure| failure.place.starts_with("a nonce in upper case")),
            "the case of the nonces fails as well, since it holds its answers to the key given:\n{}",
            listed(&failures)
        );
        assert!(
            failures
                .iter()
                .all(|failure| !failure.to_string().contains(&other)),
            "a failure of the check holds the proof key given: every text of run goes through the scrub of run_within in mock_api/check.rs"
        );
    }

    #[test]
    fn the_check_needs_the_origin_of_development() {
        let home = std::env::temp_dir().join(format!(
            "hive-mock-api-{}",
            draw()[..8]
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        ));
        let api = MockApi::start(Options {
            origins: Vec::new(),
            ..Options::new(seed::folder(), home.clone(), draw())
        })
        .expect("a server");
        let failures = run(
            &api.address().to_string(),
            api.token().as_str(),
            &api.proof().text(),
        );
        drop(api);
        let _ = std::fs::remove_dir_all(&home);
        assert!(
            failures
                .iter()
                .any(|failure| failure.place.contains("the origin of development")),
            "a server that was started without DEV_ORIGIN passes the case of the origin of development"
        );
    }

    /// How a wrong server in front of the mock makes its client wait.
    #[derive(Clone, Copy, Debug)]
    enum Wrong {
        /// It takes every request and answers none.
        Silent,
        /// It takes every connection and closes it unanswered once it read the request.
        Closes,
        /// It answers as the mock does, each request [`SLOW`] late.
        Slow,
        /// It answers as the mock does, and then holds the connection open.
        Holds,
        /// It answers as the mock does, and holds open the connection of a plain request that says
        /// `Connection: close`, one with no body or a body of its `Content-Length`, its answer
        /// saying no `Connection: close`: it closes as asked only after a request that frames its
        /// body in chunks, and after a stream.
        IgnoresClose,
        /// Its streams never give `caught_up`: it passes every frame of the mock but that one.
        NoCaughtUp,
        /// The `next` of a page of events names the cursor that the page started after, so that
        /// its pages come back.
        Back,
        /// It gives every `left` of a read after the events of the read, on a page and on the
        /// backlog of a stream, each item as the mock gave it.
        LeftsLast,
        /// As [`Wrong::LeftsLast`] on the backlog of a stream only, so that the check meets it
        /// there.
        StreamLeftsLast,
        /// The `405` of a route, to a `GET` or a `POST` on the path of a route that takes the other
        /// method, has an empty `Allow`.
        EmptyAllow,
        /// Its list of the inbox gives items that expired, each in the place of one that waits.
        ClosedItems,
    }

    /// The wait of the check against a wrong server: shorter than [`client::CLIENT_WAIT`], so that
    /// a test of it ends soon, and long enough for an answer of the mock through the wrong server
    /// on a machine under load.
    const WRONG_WAIT: Wait = Wait::from_secs(10);

    /// The last failures of a run, one a line, for a message: the end of the check is where it
    /// stopped.
    fn last(failures: &[Failure]) -> String {
        failures[failures.len().saturating_sub(8)..]
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// How long a test waits for the check against a wrong server to end: far past what the check
    /// takes, and bounded, so that a check that waits for ever fails the test and does not hang it.
    const WRONG_ENDS: Wait = Wait::from_secs(150);

    /// A wrong server in front of `api`, on a thread of its own: its address.
    fn wrong(api: &MockApi, how: Wrong) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a listener of the wrong server");
        let address = listener
            .local_addr()
            .expect("the address of the wrong server")
            .to_string();
        let upstream = api.address();
        let own = address.clone();
        std::thread::spawn(move || {
            for connection in listener.incoming() {
                let Ok(connection) = connection else {
                    continue;
                };
                let own = own.clone();
                std::thread::spawn(move || relay(connection, &own, upstream, how));
            }
        });
        address
    }

    /// A share of a socket that its reader owns, so that a thread of its own reads the socket that
    /// the relay writes. It reads through `&TcpStream`.
    struct Share(Arc<TcpStream>);

    impl Read for Share {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            (&*self.0).read(buf)
        }
    }

    /// Takes the requests of a client one after another and answers each from the mock at
    /// `upstream`, as `how` says, until the client ends the connection or an answer ends it. A
    /// `Host` that names the wrong server, `own`, names the mock on its way there.
    ///
    /// It asks the mock over one connection while the mock keeps it, and a new one where the mock
    /// closed it, and passes each answer on as the mock gave it, `Connection: close` among it, so
    /// that a client keeps its connection to the wrong server as it would keep one to the mock (the
    /// module doc of `client.rs`, The connection that a check keeps). An answer that says
    /// `Connection: close` ends the connection of the client in stages, as the mock ends one. The
    /// connection to the mock that the relay keeps at its end, and that of a stream that its client
    /// ended, it ends with a reset, as the client ends the one that it keeps and a stream.
    ///
    /// The relay shares the socket of its client with the reader of that socket, and the socket
    /// of the mock with the thread that passes on what the client of a stream sends, each through
    /// an `Arc`, and clones neither, as the mock clones none (the doc of `Held` in `serve.rs`). A
    /// process that inherited a clone would hold back each close that the relay makes by its drop
    /// alone: of a connection that it closes unanswered, and of one that it held after its answer.
    fn relay(socket: TcpStream, own: &str, upstream: std::net::SocketAddr, how: Wrong) {
        let socket = Arc::new(socket);
        let _ = socket.set_nodelay(true);
        let mut client: &TcpStream = &socket;
        let mut reader = io::BufReader::new(Share(Arc::clone(&socket)));
        // A client that waits is held until it closes: the wrong server reads on to the close.
        let hold = |reader: &mut io::BufReader<Share>| {
            let _ = io::copy(reader, &mut io::sink());
        };
        let mut kept: Option<Upstream> = None;
        while let Some(request) = request_of(&mut reader, own, upstream) {
            if matches!(how, Wrong::Silent) {
                return hold(&mut reader);
            }
            if matches!(how, Wrong::Closes) {
                return;
            }
            if matches!(how, Wrong::Slow) {
                client::pause(SLOW);
            }
            let first = String::from_utf8_lossy(&request)
                .lines()
                .next()
                .unwrap_or_default()
                .to_owned();
            let Some((mut up, head)) = asked_of_mock(kept.take(), upstream, &request) else {
                return;
            };
            if head.to_ascii_lowercase().contains("text/event-stream") {
                return passed_as_stream(up, &head, reader, client, how);
            }
            let mut answer = head.into_bytes();
            let Ok(body) = body_after(&answer, first.starts_with("HEAD "), &mut up.answers) else {
                return;
            };
            answer.extend_from_slice(&body);
            let closes = says_close(&answer);
            if closes {
                // The mock closes the connection after this answer: the relay reads its close.
                let _ = io::copy(&mut up.answers, &mut io::sink());
            } else {
                kept = Some(up);
            }
            if matches!(how, Wrong::Back) && first.starts_with("GET /v1/events?") {
                answer = back(&answer, &first);
            }
            if matches!(how, Wrong::LeftsLast) && first.starts_with("GET /v1/events?") {
                answer = lefts_last(&answer);
            }
            if matches!(how, Wrong::EmptyAllow)
                && (first.starts_with("GET ") || first.starts_with("POST "))
                && answer.starts_with(b"HTTP/1.1 405")
            {
                answer = empty_allow(&answer);
            }
            if matches!(how, Wrong::ClosedItems) && first.starts_with("GET /v1/inbox?") {
                answer = expired(&answer);
            }
            if matches!(how, Wrong::Holds) && !closes {
                answer = closing(&answer);
            }
            let ignores =
                matches!(how, Wrong::IgnoresClose) && says_close(&request) && !in_chunks(&request);
            if ignores {
                answer = unclosed(&answer);
            }
            if client.write_all(&answer).is_err() {
                break;
            }
            if ignores {
                // It holds the connection for a request that the client does not send.
                continue;
            }
            if closes || matches!(how, Wrong::Holds) {
                // A server that does not hold the connection closes it in stages, as the mock
                // does: a body that it did not pass on, such as one in chunks, is read on to the
                // client's close.
                if !matches!(how, Wrong::Holds) {
                    let _ = client.shutdown(std::net::Shutdown::Write);
                }
                hold(&mut reader);
                break;
            }
        }
        if let Some(up) = kept {
            let _ = socket2::SockRef::from(&*up.socket).set_linger(Some(Wait::ZERO));
        }
    }

    /// A connection of the wrong server to the mock, with the reader of its answers.
    struct Upstream {
        socket: Arc<TcpStream>,
        answers: io::BufReader<Share>,
    }

    /// One request of the client of the wrong server, its head and the body that its
    /// `Content-Length` gives, a `Host` that names the wrong server, `own`, naming the mock at
    /// `upstream`. `None` where the client ended the connection, or a request did not read.
    fn request_of(
        reader: &mut io::BufReader<Share>,
        own: &str,
        upstream: std::net::SocketAddr,
    ) -> Option<Vec<u8>> {
        let mut request = Vec::new();
        let mut length = 0;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                return None;
            }
            if let Some((name, value)) = line.split_once(':') {
                if name.eq_ignore_ascii_case("content-length") {
                    length = value.trim().parse().unwrap_or(0);
                }
                if name.eq_ignore_ascii_case("host") && value.trim() == own {
                    line = format!("{name}: {upstream}\r\n");
                }
            }
            request.extend_from_slice(line.as_bytes());
            if line == "\r\n" {
                break;
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).ok()?;
        request.extend_from_slice(&body);
        Some(request)
    }

    /// Sends `request` to the mock and reads the head of its answer: on the connection that the
    /// relay kept, and on a new one where there is none or the mock closed the kept one before it
    /// answered. Gives the connection and the head, or `None` where the mock gave no head.
    fn asked_of_mock(
        kept: Option<Upstream>,
        upstream: std::net::SocketAddr,
        request: &[u8],
    ) -> Option<(Upstream, String)> {
        for kept in kept.into_iter().map(Some).chain([None]) {
            let mut up = match kept {
                Some(up) => up,
                None => {
                    let socket = Arc::new(TcpStream::connect(upstream).ok()?);
                    let _ = socket.set_nodelay(true);
                    Upstream {
                        answers: io::BufReader::new(Share(Arc::clone(&socket))),
                        socket,
                    }
                }
            };
            if (&*up.socket).write_all(request).is_err() {
                continue;
            }
            let mut head = String::new();
            loop {
                let mut line = String::new();
                if up.answers.read_line(&mut line).unwrap_or(0) == 0 {
                    break;
                }
                head.push_str(&line);
                if line == "\r\n" {
                    return Some((up, head));
                }
            }
        }
        None
    }

    /// The body of an answer of the mock whose head is `head`, read from `answers`: the bytes that
    /// its `Content-Length` gives, none of an answer to `HEAD`, and else what comes up to the
    /// close of the mock. The mock of these tests sends no answer in chunks.
    fn body_after(
        head: &[u8],
        to_head: bool,
        answers: &mut io::BufReader<Share>,
    ) -> io::Result<Vec<u8>> {
        let mut body = Vec::new();
        if to_head {
            return Ok(body);
        }
        let length = String::from_utf8_lossy(head).lines().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().ok())
                .flatten()
        });
        match length {
            Some(length) => {
                body.resize(length, 0);
                answers.read_exact(&mut body)?;
            }
            None => {
                answers.read_to_end(&mut body)?;
            }
        }
        Ok(body)
    }

    /// Whether the head of an answer says `Connection: close`.
    fn says_close(answer: &[u8]) -> bool {
        let text = String::from_utf8_lossy(answer);
        let head = text.split("\r\n\r\n").next().unwrap_or_default();
        head.split("\r\n").any(|line| {
            line.split_once(':').is_some_and(|(name, value)| {
                name.eq_ignore_ascii_case("connection")
                    && value.trim().eq_ignore_ascii_case("close")
            })
        })
    }

    /// Whether the head of a request frames its body in chunks: it names a `Transfer-Encoding`.
    fn in_chunks(request: &[u8]) -> bool {
        let text = String::from_utf8_lossy(request);
        let head = text.split("\r\n\r\n").next().unwrap_or_default();
        head.split("\r\n").any(|line| {
            line.split_once(':')
                .is_some_and(|(name, _)| name.eq_ignore_ascii_case("transfer-encoding"))
        })
    }

    /// An answer of the mock without its `Connection: close`, for a wrong server that then keeps
    /// the connection open.
    fn unclosed(answer: &[u8]) -> Vec<u8> {
        let text = String::from_utf8_lossy(answer);
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            return answer.to_vec();
        };
        let head: Vec<&str> = head
            .split("\r\n")
            .filter(|line| {
                !line.split_once(':').is_some_and(|(name, value)| {
                    name.eq_ignore_ascii_case("connection")
                        && value.trim().eq_ignore_ascii_case("close")
                })
            })
            .collect();
        format!("{}\r\n\r\n{body}", head.join("\r\n")).into_bytes()
    }

    /// An answer of the mock that says `Connection: close` as well, for a wrong server that then
    /// holds the connection.
    fn closing(answer: &[u8]) -> Vec<u8> {
        let text = String::from_utf8_lossy(answer);
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            return answer.to_vec();
        };
        format!("{head}\r\nConnection: close\r\n\r\n{body}").into_bytes()
    }

    /// How long the end of a stream that its client ended waits for the relay to stop passing it on,
    /// which it does at the next frame or comment of the mock: far past the silence of the mocks of
    /// these tests, 20 ms.
    const STREAM_ENDS: Wait = Wait::from_secs(1);

    /// Passes a stream of the mock on to its client from the head of its answer, `head`, each frame
    /// as `how` says, and ends it for the client once the mock or the client ended it. What the
    /// client sends on the stream goes to the mock, and its end as well, so that the stream of the
    /// mock ends as it would without the wrong server between them: a thread takes the reader of
    /// the client and a share of the socket of the mock, and once the client ended the stream it
    /// ends the connection to the mock with a reset, as the client ends a stream. The reset goes
    /// out when the relay lets go of its share at the next frame or comment of the mock, which the
    /// thread waits for within [`STREAM_ENDS`], and else it shuts the connection down, which the
    /// mock reads as the end of the stream as well.
    fn passed_as_stream(
        up: Upstream,
        head: &str,
        mut reader: io::BufReader<Share>,
        mut client: &TcpStream,
        how: Wrong,
    ) {
        // Dropped once the relay let go of its share of the socket of the mock, at the end.
        let (passing, passed) = std::sync::mpsc::channel::<()>();
        let ending = Arc::clone(&up.socket);
        std::thread::spawn(move || {
            let _ = io::copy(&mut reader, &mut &*ending);
            let _ = socket2::SockRef::from(&*ending).set_linger(Some(Wait::ZERO));
            if let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
                passed.recv_timeout(STREAM_ENDS)
            {
                let _ = ending.shutdown(std::net::Shutdown::Both);
            }
        });
        let mut up = up.answers;
        if client.write_all(head.as_bytes()).is_ok() {
            let mut lefts = String::new();
            while let Ok(Some(frame)) = client::next_frame(&mut up) {
                if matches!(how, Wrong::LeftsLast | Wrong::StreamLeftsLast) {
                    if matches!(
                        Frame::read(&frame),
                        Ok(Some(Frame::Event(EventItem::Left { .. })))
                    ) {
                        lefts.push_str(&frame);
                        continue;
                    }
                    if frame.contains("event: caught_up")
                        && client.write_all(lefts.as_bytes()).is_err()
                    {
                        break;
                    }
                }
                let wanted =
                    !(matches!(how, Wrong::NoCaughtUp) && frame.contains("event: caught_up"));
                if wanted && client.write_all(frame.as_bytes()).is_err() {
                    break;
                }
            }
        }
        // Ends the stream for the client. The thread that reads the client ends with it: at
        // once on Linux, where a shutdown ends the read under way, and on Windows when the
        // client ends the connection in its turn.
        let _ = client.shutdown(std::net::Shutdown::Both);
        drop(up);
        drop(passing);
    }

    /// An answer of the mock to a page of events whose `next` names the cursor that the page
    /// started after, where the request names one.
    fn back(answer: &[u8], first: &str) -> Vec<u8> {
        let text = String::from_utf8_lossy(answer);
        let after = first
            .split(['?', '&', ' '])
            .find_map(|pair| pair.strip_prefix("after="));
        let (Some(after), Some((head, body))) = (after, text.split_once("\r\n\r\n")) else {
            return answer.to_vec();
        };
        let Ok(mut page) = serde_json::from_str::<Value>(body) else {
            return answer.to_vec();
        };
        if !page["next"].is_string() {
            return answer.to_vec();
        }
        page["next"] = Value::from(after);
        with_body(head, &page)
    }

    /// A page of the inbox of the mock on which every item expired.
    fn expired(answer: &[u8]) -> Vec<u8> {
        let text = String::from_utf8_lossy(answer);
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            return answer.to_vec();
        };
        let Ok(mut page) = serde_json::from_str::<Value>(body) else {
            return answer.to_vec();
        };
        for item in page["items"].as_array_mut().into_iter().flatten() {
            item["state"] = Value::from("expired");
        }
        with_body(head, &page)
    }

    /// The answer of the head `head` with `page` as its body, whose length the head then says.
    fn with_body(head: &str, page: &Value) -> Vec<u8> {
        let body = page.to_string();
        let head: Vec<String> = head
            .split("\r\n")
            .map(|line| match line.split_once(':') {
                Some((name, _)) if name.eq_ignore_ascii_case("content-length") => {
                    format!("{name}: {}", body.len())
                }
                _ => line.to_owned(),
            })
            .collect();
        format!("{}\r\n\r\n{body}", head.join("\r\n")).into_bytes()
    }

    /// An answer of the mock to a page of events with every `left` of the page moved after its
    /// events, each item in the bytes that the mock gave it, so that the length of the body stands.
    fn lefts_last(answer: &[u8]) -> Vec<u8> {
        let text = String::from_utf8_lossy(answer);
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            return answer.to_vec();
        };
        let Ok(items) = item_texts(body.as_bytes()) else {
            return answer.to_vec();
        };
        let (lefts, events): (Vec<&String>, Vec<&String>) = items.iter().partition(|item| {
            matches!(
                serde_json::from_str::<EventItem>(item),
                Ok(EventItem::Left { .. })
            )
        });
        let listed = |items: &[&String]| -> String {
            items
                .iter()
                .map(|item| item.as_str())
                .collect::<Vec<_>>()
                .join(",")
        };
        let was = listed(&items.iter().collect::<Vec<_>>());
        let now = listed(&[events, lefts].concat());
        format!("{head}\r\n\r\n{}", body.replacen(&was, &now, 1)).into_bytes()
    }

    /// An answer of the mock with an empty `Allow`.
    fn empty_allow(answer: &[u8]) -> Vec<u8> {
        let text = String::from_utf8_lossy(answer);
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            return answer.to_vec();
        };
        let head: Vec<String> = head
            .split("\r\n")
            .map(|line| match line.split_once(':') {
                Some((name, _)) if name.eq_ignore_ascii_case("allow") => format!("{name}: "),
                _ => line.to_owned(),
            })
            .collect();
        format!("{}\r\n\r\n{body}", head.join("\r\n")).into_bytes()
    }

    /// How late the wrong server [`Wrong::Slow`] answers each request.
    const SLOW: Wait = Wait::from_millis(200);

    /// The bound of a run against [`Wrong::Slow`]: a few seconds, where a run at its pace would
    /// take many minutes.
    const SLOW_RUN_MOST: Wait = Wait::from_secs(3);

    /// Runs the check against a wrong server on a thread, and gives its failures once it ended
    /// within [`WRONG_ENDS`].
    fn checked_against(how: Wrong) -> Vec<Failure> {
        let api = start(false);
        let address = wrong(&api, how);
        let token = api.token().as_str().to_owned();
        let proof = api.proof().text();
        let run_most = if matches!(how, Wrong::Slow) {
            SLOW_RUN_MOST
        } else {
            RUN_MOST
        };
        let (told, tell) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = told.send(run_bounded(&address, &token, &proof, WRONG_WAIT, run_most));
        });
        tell.recv_timeout(WRONG_ENDS).unwrap_or_else(|_| {
            panic!(
                "the check against a server that is wrong as {how:?} still runs after {WRONG_ENDS:?}: each wait of the check is held to its wait by the timeout of each read and the watch of client.rs, and the first wait that runs out stops it (the module doc of check.rs, Every wait is bounded)"
            )
        })
    }

    /// Holds that the check ended at a wait that ran out: its last failure says that it stops, and
    /// the one before says `waited`.
    fn stopped_at(how: Wrong, waited: &str) {
        let failures = checked_against(how);
        let ends = match failures.as_slice() {
            [.., said, stop] => {
                stop.place == "the check"
                    && stop.what.starts_with("it stops")
                    && said.what.contains(waited)
            }
            _ => false,
        };
        assert!(
            ends,
            "the check against a server that is wrong as {how:?} does not end with a failure that says {waited:?} and one line that it stops there: fail() and exchange() in check.rs, and the reader and the watch of client.rs. Failures:\n{}",
            last(&failures)
        );
    }

    #[test]
    fn the_check_ends_at_a_server_that_never_answers() {
        stopped_at(Wrong::Silent, "the head of the answer did not come within");
    }

    #[test]
    fn the_stop_of_the_check_says_what_stopped_it_whatever_case_fails_first_after_it() {
        let mut check = Check::new("127.0.0.1:9", "token");
        let why = "the run of the check did not end within its bound";
        check.stall.set(why);
        check.fail("a case asked before the stop", "a failure of its own");
        check.fail("a later case", "never recorded");
        let places: Vec<&str> = check
            .failures
            .iter()
            .map(|failure| failure.place.as_str())
            .collect();
        assert!(
            places
                == [
                    "a case asked before the stop",
                    "the stop of the check",
                    "the check"
                ]
                && check.failures[1].what == why
                && check.failures[2].what.starts_with("it stops"),
            "the first failure after a stop, of a case that the stop did not end, is not followed by a line that says what stopped the check and one that it stops: fail() in check.rs. Failures: {:?}",
            check.failures
        );
    }

    #[test]
    fn the_check_ends_at_a_server_that_closes_every_connection_unanswered() {
        stopped_at(Wrong::Closes, "the server gave no answer");
    }

    #[test]
    fn the_check_ends_at_a_server_slow_on_every_request_within_the_bound_of_its_caller() {
        stopped_at(
            Wrong::Slow,
            &format!("did not end within its bound, {SLOW_RUN_MOST:?}"),
        );
    }

    #[test]
    fn the_check_asks_nothing_once_its_bound_came_within_a_pause_before_it_asks_again() {
        // The refusals before the bound: after the eighth, the check pauses AGAIN_MOST before it
        // asks again, as the test of the pauses holds.
        const REFUSED: usize = 8;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a listener of the test");
        let address = listener
            .local_addr()
            .expect("the address of the listener")
            .to_string();
        let mut check = Check::new(&address, "token");
        check.wait = WRONG_WAIT;
        let stall = check.stall.clone();
        let body = serde_json::to_vec(&Problem::new(
            ErrorCode::Busy,
            "the server holds as many streams as it serves",
        ))
        .expect("a problem of the test");
        let mut answer = format!(
            "HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/problem+json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        answer.extend_from_slice(&body);
        let (ends, ended) = std::sync::mpsc::channel::<()>();
        let server = std::thread::spawn(move || {
            let (mut refused, mut after) = (0, 0);
            for socket in listener.incoming() {
                let Ok(mut socket) = socket else {
                    break;
                };
                if ended.try_recv().is_ok() {
                    break;
                }
                if stall.why().is_some() {
                    after += 1;
                }
                // The whole head is read before the answer, so that the close after it is no
                // reset.
                let mut head = Vec::new();
                let mut part = [0; 1024];
                while !head.windows(4).any(|end| end == b"\r\n\r\n") {
                    match io::Read::read(&mut socket, &mut part) {
                        Ok(0) | Err(_) => break,
                        Ok(read) => head.extend_from_slice(&part[..read]),
                    }
                }
                let _ = io::Write::write_all(&mut socket, &answer);
                drop(socket);
                refused += 1;
                if refused == REFUSED {
                    // The bound of the run, as its thread sets it, within the pause of AGAIN_MOST
                    // that follows: a fifth of it after the close of the refusal.
                    client::pause(AGAIN_MOST / 5);
                    stall.set("the bound of the run, which the test set");
                }
            }
            (refused, after)
        });
        let opened = check.open("a stream refused as busy", "/v1/events/live", &[]);
        let _ = ends.send(());
        let _ = std::net::TcpStream::connect(&address);
        let (refused, after) = server.join().expect("the server of the test ends");
        assert!(
            opened.is_none(),
            "the check gives no stream of a server that refuses every one"
        );
        assert_eq!(
            (refused, after),
            (REFUSED, 0),
            "the check asks for the stream {refused} times, {after} of them after its bound came, where it stops at the bound that came within the pause after the eighth refusal: Check::open in check.rs looks at the stall before every request, one after a pause included, so that a run asks nothing after the bound of run_bounded. Failures: {:?}",
            check.failures
        );
    }

    #[test]
    fn a_wait_of_zero_from_the_caller_of_the_check_counts_as_a_millisecond() {
        let api = start(false);
        let address = wrong(&api, Wrong::Silent);
        let token = api.token().as_str().to_owned();
        let proof = api.proof().text();
        let (told, tell) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = told.send(run_bounded(&address, &token, &proof, Wait::ZERO, RUN_MOST));
        });
        let failures = tell.recv_timeout(WRONG_ENDS).unwrap_or_else(|_| {
            panic!(
                "the check with a wait of zero against a server that never answers still runs after {WRONG_ENDS:?}: run_bounded in check.rs"
            )
        });
        assert!(
            failures
                .iter()
                .any(|failure| failure.what.contains("did not come within 1ms")),
            "the check with a wait of zero against a server that never answers does not stop at a wait of 1 ms: run_bounded in check.rs takes a wait of zero as a millisecond, since a socket takes no timeout of zero. Failures:\n{}",
            last(&failures)
        );
    }

    #[test]
    fn the_check_ends_at_a_server_that_holds_the_connection_after_its_answer() {
        stopped_at(Wrong::Holds, "the close of the connection after the answer");
    }

    #[test]
    fn the_check_ends_at_a_server_that_keeps_the_connection_of_a_plain_request_that_says_close() {
        // The first request of a run, GET /v1/installation, says Connection: close, and is the
        // one plain request that does: a server that keeps its connection open fails there.
        stopped_at(
            Wrong::IgnoresClose,
            "GET /v1/installation: the close of the connection after the answer",
        );
    }

    #[test]
    fn the_check_ends_at_a_stream_that_never_reaches_caught_up() {
        stopped_at(Wrong::NoCaughtUp, "caught_up");
    }

    /// How long the test of a process started meanwhile waits for the close of a connection: far
    /// past what a close takes on a busy machine, and short beside the life of that process, which
    /// ends only with the test.
    const CLOSED_WITHIN: Wait = Wait::from_secs(10);

    /// A process that runs while a test holds it: `sort`, which every system has, reading from a
    /// pipe that this holds open, so that it ends only when this is dropped, which kills it and
    /// waits for its end. As every process that the test kit starts, it inherits each socket of
    /// the test process that can be inherited.
    struct Meanwhile(std::process::Child);

    impl Meanwhile {
        fn start() -> Self {
            let process = std::process::Command::new("sort")
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .expect("the process of the test starts: sort, which every system has");
            Self(process)
        }
    }

    impl Drop for Meanwhile {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// A process that starts while the mock holds a stream and the wrong server holds a
    /// connection keeps neither open once its server closed it: each client reads the close at
    /// once, and not when that process ends. A process inherits each socket of its parent that
    /// can be inherited, and on Windows a socket that `try_clone` made can be, so the mock and the
    /// wrong server share each socket and clone none. The mock ends the stream with a shutdown,
    /// which a client reads whatever a process holds. The wrong server ends its connection by its
    /// close alone, which a client reads only once no process holds the socket: on Windows a
    /// clone of that socket in the relay fails this test.
    #[test]
    fn a_process_started_meanwhile_keeps_no_connection_open_after_its_server_closed_it() {
        let api = start_still(false);
        let token = api.token().as_str().to_owned();
        let address = wrong(&api, Wrong::Holds);
        // A stream of the mock, read up to its caught_up: the mock holds the connection, and
        // writes nothing more to it while its log is still and its silence lasts.
        let mut stream = TcpStream::connect(api.address()).expect("a connection to the mock");
        stream
            .set_read_timeout(Some(CLOSED_WITHIN))
            .expect("a timeout of the read");
        let asked = format!(
            "GET /v1/events/live HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {token}\r\n\r\n",
            api.address()
        );
        stream
            .write_all(asked.as_bytes())
            .expect("the client asks the mock for a stream");
        let mut frames = io::BufReader::new(&stream);
        let (status, _) = client::read_head(&mut frames).expect("the head of the stream");
        assert_eq!(status, 200, "the mock serves the stream");
        loop {
            let frame = client::next_frame(&mut frames)
                .expect("the stream reads")
                .expect("the stream goes on up to its caught_up");
            if matches!(Frame::read(&frame), Ok(Some(Frame::CaughtUp(_)))) {
                break;
            }
        }
        // An answer of the wrong server, read whole: the wrong server holds the connection after
        // it, and reads on to the close of its client.
        let mut held = TcpStream::connect(&address).expect("a connection to the wrong server");
        held.set_read_timeout(Some(CLOSED_WITHIN))
            .expect("a timeout of the read");
        let asked = format!(
            "GET /v1/installation HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {token}\r\n\r\n"
        );
        held.write_all(asked.as_bytes())
            .expect("the client asks the wrong server");
        let mut answer = io::BufReader::new(&held);
        let (status, headers) =
            client::read_head(&mut answer).expect("the head of the answer of the wrong server");
        assert_eq!(status, 200, "the wrong server answers as the mock does");
        let mut body = Vec::new();
        client::body_of(&mut answer, &headers)
            .and_then(|mut framed| framed.read_to_end(&mut body))
            .expect("the body of the answer of the wrong server");
        let meanwhile = Meanwhile::start();
        // The client of the wrong server is done, and the wrong server closes the connection in
        // its turn, by its close alone.
        held.shutdown(std::net::Shutdown::Write)
            .expect("the client of the wrong server shuts its sending side down");
        let read = answer.read(&mut [0; 1]);
        let shown = format!("{:?}", read.as_ref().map_err(io::Error::kind));
        assert!(
            closed(read),
            "the close of the wrong server did not come within {CLOSED_WITHIN:?} of the close of its client, whose read gave {shown}: a process that started while the wrong server held the connection holds it open. relay() in mock_api/check.rs shares the socket of its client through an Arc and clones none, since Windows lets a process inherit a clone"
        );
        // The mock stops, and shuts the connection of the stream down.
        drop(api);
        let read = frames.read(&mut [0; 1]);
        let shown = format!("{:?}", read.as_ref().map_err(io::Error::kind));
        assert!(
            closed(read),
            "the close of a stream of the mock did not come within {CLOSED_WITHIN:?} of the stop of the mock, and the read of its client gave {shown}: the stop shuts every connection down (Drop of MockApi in mock_api/serve.rs), and a process that started while the mock held the connection holds none of its sockets (Held in mock_api/serve.rs)"
        );
        drop(meanwhile);
    }

    /// How many streams the mock of the test of a late notice refuses before it gives a place
    /// back: as many as the check asks again until its pause is the longest.
    const REFUSALS: u64 = 8;

    // The pause of the check doubles from AGAIN_FIRST at each refusal, up to AGAIN_MOST.
    const _: () = assert!(
        AGAIN_FIRST.as_millis() << (REFUSALS - 2) < AGAIN_MOST.as_millis()
            && AGAIN_FIRST.as_millis() << (REFUSALS - 1) >= AGAIN_MOST.as_millis(),
        "the pause of the check is the longest at the last of the refusals, and not before"
    );

    #[test]
    fn a_server_that_notices_a_reset_a_moment_later_gives_the_check_the_same_result() {
        let api = start_still(false);
        // The place of a stream comes back once the mock has refused REFUSALS more streams as busy
        // after its client reset it, so the case is met on every run. One time is left in it: a
        // still mock comments after a silence of 160 s (`start_still`), and a comment written to
        // a stream that its client reset gives the place back by that write. The test takes about
        // two seconds.
        api.notice(Notice::AfterBusy(REFUSALS));
        let mut check = Check::new(&api.address().to_string(), api.token().as_str());
        let place = "streams of a server that notices a reset late";
        // Each stream is read up to its `caught_up`, after which the mock writes nothing to it
        // while the test runs. A write that met the reset would give the place back at once, and
        // the stream after these would find a place with no refusal before it.
        let mut held = Vec::new();
        for _ in 0..STREAMS_MOST {
            let Some(mut stream) = check.open(place, "/v1/events/live", &[]) else {
                break;
            };
            if stream.status != 200 {
                continue;
            }
            match stream.backlog(0) {
                Ok(_) => held.push(stream),
                Err(why) => check.fail(place, why),
            }
        }
        assert_eq!(
            held.len(),
            STREAMS_MOST,
            "the mock serves the most streams at once, each up to its caught_up: {:?}",
            check.failures
        );
        drop(held);
        let status = check
            .open(place, "/v1/events/live", &[])
            .map(|stream| stream.status);
        // The status first, and the party at fault by the count of tries. A check that gave up
        // before the mock had refused REFUSALS streams is at fault itself, as one that takes the
        // first `503 busy` for its answer, unless a failure below says that a request of it failed
        // otherwise. One that asked on that often and got no place has met a mock that did not
        // give the place back, or a client that did not end its streams.
        let again = check.again;
        assert!(
            status == Some(200),
            "a stream opened right after the check reset {STREAMS_MOST} others is {status:?} after {again} times asked again, where {}. Failures: {:?}",
            if again < REFUSALS {
                format!(
                    "a 503 busy while the check holds fewer than STREAMS_MOST is asked again until the server gives a place back, which the mock of this test does after {REFUSALS} refusals. The check gave up before that: open() in check.rs (the module doc, The place of an ended stream), unless a failure below says that a request failed otherwise"
                )
            } else {
                format!(
                    "the mock of this test gives the place of a stream back once it has refused {REFUSALS} more. The check asked on and no place came back: the watch of a stream of the mock did not see the reset of its client or did not count the refusals (watch() and Notice::AfterBusy in mock_api/serve.rs), or the client did not end its streams (Drop of Connection in mock_api/client.rs)"
                )
            },
            check.failures
        );
        assert!(
            check.again >= REFUSALS,
            "a stream opened right after the check reset {STREAMS_MOST} others, each read up to its caught_up, is served after {} times asked again, where the mock of this test keeps the place of a stream until it has refused {REFUSALS} more (Notice::AfterBusy in mock_api/serve.rs): a place came back by another way than the watch of its stream, as by a write of the mock to a stream that its client reset. Failures: {:?}",
            check.again,
            check.failures
        );
        // The case of one stream past the most sees its refusal at the most, the places of the
        // streams before it coming back late.
        check.streams_most();
        assert!(
            check.failures.is_empty(),
            "the case of one stream past the most fails against a server that notices a reset late: {:?}",
            check.failures
        );
    }

    #[test]
    fn the_check_ends_at_a_server_that_never_gives_the_place_of_a_stream_back() {
        let api = start_still(false);
        api.notice(Notice::Never);
        let address = api.address().to_string();
        let token = api.token().as_str().to_owned();
        let proof = api.proof().text();
        let (told, tell) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = told.send(run_bounded(&address, &token, &proof, WRONG_WAIT, RUN_MOST));
        });
        let failures = tell.recv_timeout(WRONG_ENDS).unwrap_or_else(|_| {
            panic!(
                "the check against a server that never gives the place of a stream back still runs after {WRONG_ENDS:?}: open() in check.rs asks a stream again for at most the wait of the check"
            )
        });
        let ends = match failures.as_slice() {
            [.., said, stop] => {
                stop.place == "the check"
                    && stop.what.starts_with("it stops")
                    && said
                        .what
                        .contains("does not give the place of a stream back")
            }
            _ => false,
        };
        assert!(
            ends,
            "the check against a server that never gives the place of a stream back does not end with a failure that says so and one line that it stops there: open() in check.rs. Failures:\n{}",
            last(&failures)
        );
    }

    /// Holds that the check against a server wrong as `how` fails a read whose place says `read`
    /// for positions that do not rise.
    fn fails_rising(how: Wrong, read: &str) {
        let failures = checked_against(how);
        assert!(
            failures.iter().any(|failure| {
                failure.place.contains(read)
                    && failure
                        .what
                        .contains("where the positions of a read rise strictly")
            }),
            "the check against a server wrong as {how:?} does not fail a read {read} for positions that do not rise: Check::rising in check.rs, called on every read of events. Failures:\n{}",
            last(&failures)
        );
    }

    #[test]
    fn the_check_fails_a_server_that_gives_every_left_of_a_read_after_its_events() {
        fails_rising(Wrong::LeftsLast, "by pages of 1000");
    }

    #[test]
    fn the_check_fails_a_stream_that_gives_every_left_of_its_backlog_after_its_events() {
        fails_rising(Wrong::StreamLeftsLast, "by the backlog of the stream");
    }

    /// The walk of the lists alone, and not the whole check, so that a machine under load is asked little.
    #[test]
    fn the_check_fails_a_list_of_the_inbox_that_gives_a_closed_item() {
        let api = start(false);
        let mut check = Check::new(&wrong(&api, Wrong::ClosedItems), api.token().as_str());
        check.pages();
        let [failure] = &check.failures[..] else {
            panic!(
                "the walk of the lists of a server whose inbox lists closed items has one failure, and no other list has any: {}",
                last(&check.failures)
            );
        };
        assert!(
            failure.place == "the pages of /v1/inbox"
                && failure.what.starts_with("the list gives the item "),
            "Check::pages in check.rs holds the list to closed_in_the_list, and says: {failure}"
        );
    }

    #[test]
    fn the_check_fails_a_405_of_a_route_with_an_empty_allow() {
        let failures = checked_against(Wrong::EmptyAllow);
        assert!(
            failures.iter().any(|failure| {
                failure.place.starts_with("the 405 of GET ")
                    && failure
                        .what
                        .starts_with("it has Allow \"\", where it has \"")
            }),
            "the check against a server whose 405 of a route has an empty Allow does not say so: Check::allow_held in check.rs, where every answer passes. Failures:\n{}",
            last(&failures)
        );
    }

    #[test]
    fn the_check_ends_at_pages_whose_cursors_come_back() {
        let failures = checked_against(Wrong::Back);
        assert!(
            failures
                .iter()
                .any(|failure| failure.what.contains("come back to")),
            "the check against a server whose next comes back does not say so: the walks of check.rs and check/follow.rs end where a next names a place that they read after already. Failures:\n{}",
            last(&failures)
        );
    }
}
