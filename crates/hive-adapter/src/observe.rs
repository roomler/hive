//! Observing: what the harness emits, turned into events; and the reply to a hook.

use core::fmt;

use hive_core::clock::{Clock, Entropy};
use hive_core::event::workspace::Folder;
use hive_core::event::{Event, EventId, Source};
use hive_core::id::{
    AgentId, ExternalId, NodeId, PersonId, ReportedName, RunId, SessionId, TurnId, WorkspaceId,
};
use hive_core::name::HarnessName;
use hive_core::placement::AccountRef;
use hive_core::spine::{EndCause, TurnEnd};
use hive_core::time::Timestamp;
use hive_rules::contract::{Answer, Ask, Point};

use super::control::Control;
use super::conversation::{Line, Whose};
use super::declare::{Declaration, HarnessVersion, IdScope, Tested};

/// An adapter: Hive's translator for one harness. Everything Hive knows of the harness is in it.
pub trait Adapter: Send + Sync {
    /// What it declares of its harness.
    fn declaration(&self) -> &Declaration;

    /// Turns one input from one source of the harness into events, for sessions Hive launched and
    /// for sessions the person started by hand.
    ///
    /// The rules every adapter keeps:
    ///
    /// - It makes each event with `Event::new` and with nothing else. The source of an event is
    ///   the source of the input it came from, and it writes no kind that only Hive writes.
    /// - It writes an event of a kind with no key only from the source that its declaration names
    ///   for that kind ([`crate::Writers::unkeyed`]), and an event of a keyed kind with a made id,
    ///   where the harness gave no id of the occurrence, only from the source named for it in
    ///   [`crate::Writers::unidentified`].
    /// - A session that the person started has the tree [`Tree::by_hand`] derives from the
    ///   harness, the node where its ids are unique on one node only, and the harness's own id of
    ///   the session. A session that Hive launched has the tree that Hive gave it
    ///   ([`Known::session`]).
    /// - It never cuts an id. An id that the harness gave and that is no external id is left out
    ///   of an event whose kind allows that, and otherwise the reading is dropped and reported in
    ///   [`Observed::skipped`].
    /// - A name the harness reports is a label, never an identity.
    /// - It writes no end of a session that Hive ended ([`Known::ended`]). Hive wrote that end, as
    ///   what it meant.
    /// - It writes no `session.started` of a session whose start Hive holds ([`Known::started`]).
    ///   A session starts once, and its folder is that of the first start of it that Hive takes.
    /// - Outside text reaches the rules only as the texts of [`Observed::ask`], which the
    ///   sanitizer's rules check first.
    /// - What a session asks to do with a tool, in a request for a permission, is in no event. It
    ///   is handed over beside them, in [`Observed::asked`], for the daemon to sanitise and to
    ///   keep as a body.
    /// - It reads the time and draws randomness through `cx` and through nothing else. A time the
    ///   harness stated is the time of its event, and the clock's time only stands where the
    ///   harness stated none.
    /// - A version it was not tested against, or no version, is observed with a warning
    ///   ([`Warning`]), and gives no ask and no token.
    /// - An input that reported or stated a version that it was tested against may give the token
    ///   of that version ([`Observed::tested`]), and no input gives a token of any other version.
    ///   An input states a version where its sender states it beside the input ([`Input::stated`]).
    ///   An ask comes only with the token.
    /// - Given the same input, the same `cx` and the same resume, it gives the same
    ///   [`Observed`]. A transcript observed in parts, each with the resume of the part before,
    ///   gives the events of one pass.
    fn observe(&self, input: Input<'_>, cx: &Cx<'_>) -> Result<Observed, ObserveError>;

    /// The reply to a hook at a point, in the harness's own form, for the answer of the rule list.
    ///
    /// Without a token that this adapter's declaration gives ([`Declaration::gives`]), the reply
    /// is the one that lets everything go on, whatever the answer: an untested version is never
    /// steered. With one, the reply says what the answer says that the point can take, by the
    /// declaration ([`Declaration::points`]) and by the most that an answer may do at the point
    /// ([`Point::most`]): its refusal or hold ([`Answer::go`]), its rewrite and its context, and
    /// nothing of the record of the rules that matched.
    ///
    /// The token is the one that the [`Observed`] of this very input gave ([`Observed::tested`]),
    /// and not one that the daemon kept from an earlier input of the session. A session can be
    /// taken up by hand on another version of the harness, and a token kept from before is then of
    /// the version before. The calls of [`crate::Control`] compare their token with the version
    /// that the session's harness reported; the reply has no version to compare with but the one
    /// that this input reported, so its token is this input's.
    ///
    /// The reply never grants a permission. At [`Point::PermissionRequested`] no rewrite reaches
    /// the reply, whatever the declaration says, since a rewritten request is a yes in the
    /// harness's own form. An answer that goes on with no context is replied there as the answer
    /// that no rule matched: the list did not decide, and the harness asks as it would without
    /// Hive. A yes comes as the answer to the needs-you item that a rule raised, given by the
    /// person or by a standing rule, and goes back as an answer from outside
    /// ([`crate::Capability::AnswerPermission`]). A refusal is a no.
    fn reply(&self, point: Point, answer: &Answer, tested: Option<&Tested>) -> Vec<u8>;

    /// Launching, steering, carrying over and stopping, where the adapter does them. An adapter
    /// that only observes has none.
    fn control(&self) -> Option<&dyn Control>;

    /// The point of a hook and its token, read from the hook's body alone, without the daemon:
    /// what the handler of a hook needs to reply for the rule list while the daemon cannot be
    /// reached. `stated` is the version that the handler was given beside the body
    /// ([`Input::stated`]).
    ///
    /// `Some` only where the body is a hook at a point that the declaration names
    /// ([`Declaration::points`]), and then with the token that observing the same body with the
    /// same stated version gives ([`Observed::tested`]), or `None` where it gives none. It reads
    /// no clock and writes nothing. The default answers `None` for every body: an adapter whose
    /// handler does not reply without the daemon lets every point go on.
    fn hooked(
        &self,
        bytes: &[u8],
        stated: Option<&HarnessVersion>,
    ) -> Option<(Point, Option<Tested>)> {
        let _ = (bytes, stated);
        None
    }

    /// One line of a transcript of the harness, without its end, as what was said in it, for the
    /// person who reads the conversation ([`crate::conversation`]).
    ///
    /// `None` for every line of every transcript where the adapter reads no conversations, which is
    /// what the default does, and never for one line alone. Otherwise the rules are:
    ///
    /// - It reads the line alone. It keeps no state between two lines, so that a page can start at
    ///   any of them, and it reads no clock, no file and no version.
    /// - It refuses no line and fails at none, whatever its bytes are: what is no JSON is
    ///   [`Line::NoJson`], and a form that it does not know is [`Line::Unknown`] and never passed
    ///   over, so that the person is told that something was left out.
    /// - Of a line that it knows in part it gives every part that it knows, with a
    ///   [`What::Unknown`](crate::conversation::What::Unknown) in the place of each that it does not.
    /// - A record of the harness's own is [`Line::Passed`] only where the adapter knows it as one.
    /// - It gives every text whole, and cleans and cuts none.
    /// - It says that the person said something only where the line says so ([`crate::By`]).
    fn read_line(&self, line: &[u8], whose: Whose) -> Option<Line> {
        let _ = (line, whose);
        None
    }
}

/// One input from one source of a harness.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct Input<'a> {
    /// The source it came through.
    pub source: &'a Source,
    /// What came, as it came: a hook's body, a line of a stream, a status line, a batch of
    /// telemetry, or the next part of a transcript, which ends at the end of a line.
    pub bytes: &'a [u8],
    /// Where an import goes on from, as the [`Observed::resume`] of the part before gave it, or
    /// `None` at the start of a transcript and for every other input.
    pub resume: Option<&'a Resume>,
    /// The version of the harness that the sender of the input stated beside it, or `None`. A
    /// hook of a session that Hive launched states it through a variable that the launch sets,
    /// since the body of a hook of some harnesses names no version. It counts as a version that
    /// the input reported, for the token ([`Observed::tested`]). Every input that came with no such
    /// statement has `None`.
    pub stated: Option<&'a HarnessVersion>,
}

impl<'a> Input<'a> {
    /// An input with no resume.
    pub fn new(source: &'a Source, bytes: &'a [u8]) -> Self {
        Self {
            source,
            bytes,
            resume: None,
            stated: None,
        }
    }

    /// The next part of an import, which goes on from where the part before left it.
    pub fn resumed(source: &'a Source, bytes: &'a [u8], resume: &'a Resume) -> Self {
        Self {
            source,
            bytes,
            resume: Some(resume),
            stated: None,
        }
    }

    /// The same input, with the version of the harness that its sender stated beside it, or
    /// `None` where it stated none.
    pub fn with_stated(self, stated: Option<&'a HarnessVersion>) -> Self {
        Self { stated, ..self }
    }
}

/// What an adapter reads from outside: the node, the clock, the source of randomness, what Hive
/// knows of its own sessions, and the person of the home where the daemon knows one. It reads
/// nothing else from outside.
#[derive(Clone, Copy)]
#[non_exhaustive]
pub struct Cx<'a> {
    /// The node the input came from.
    pub node: NodeId,
    /// The clock, for the time of an event whose source states none, and for made ids.
    pub clock: &'a dyn Clock,
    /// The source of randomness, for made ids.
    pub entropy: &'a dyn Entropy,
    /// What Hive knows of its sessions: those it launched and ended, those whose start it holds,
    /// what stands open in them, and how their turns ended.
    pub known: &'a dyn Known,
    /// The person of the home: the person whom the installation serves, as the daemon of the home
    /// knows them, or `None` where the daemon knows no person. A session that the person started
    /// by hand runs under no actor that Hive gave it, so this is the person that an adapter names
    /// for what the person did in such a session, as a prompt that the person typed, where its
    /// harness tells that act from one of the harness's own. Where it is `None`, an adapter names
    /// no person, and writes what it would write where its harness does not tell who acted.
    pub person: Option<PersonId>,
}

impl<'a> Cx<'a> {
    /// What an adapter reads, from these, with no person of the home ([`Cx::with_person`]).
    pub fn new(
        node: NodeId,
        clock: &'a dyn Clock,
        entropy: &'a dyn Entropy,
        known: &'a dyn Known,
    ) -> Self {
        Self {
            node,
            clock,
            entropy,
            known,
            person: None,
        }
    }

    /// The same, with the person of the home where the daemon knows one, and with no person
    /// where it knows none.
    #[must_use]
    pub fn with_person(self, person: Option<PersonId>) -> Self {
        Self { person, ..self }
    }
}

impl fmt::Debug for Cx<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Cx")
            .field("node", &self.node)
            .field("person", &self.person)
            .finish()
    }
}

/// What Hive knows of the sessions on the node of an input, as the daemon tells an adapter: those
/// that it launched and ended, those whose start or whose end it holds, those that started alone, what
/// stands open in them, and how their turns ended.
pub trait Known: Send + Sync {
    /// The tree of a session that Hive launched, by the harness's own id of it, or `None` for a
    /// session that Hive did not launch.
    fn session(&self, harness_id: &ExternalId) -> Option<Tree>;

    /// What Hive meant by ending a session, where Hive ended it. The daemon records it before it
    /// stops the session, so it is known before the harness reports the end.
    fn ended(&self, session: SessionId) -> Option<EndCause>;

    /// Whether Hive holds a start of the session: a `session.started` of it, from any source, that
    /// Hive took before this input. A harness reports a start again for a session that it takes up
    /// again, as Claude Code does for a resume and for a compaction, and the folder may have moved
    /// in between. The folder of a session is that of the first start of it that Hive takes, so an
    /// adapter writes no second `session.started` of a session that started, and a later start
    /// counts as no difference.
    fn started(&self, session: SessionId) -> bool;

    /// When the session ended, where Hive holds an end of it that stands before this input, from any
    /// source and of any cause, a presumed loss included. It is `None` where the session has not ended,
    /// where it went on after its end, and where Hive does not know it.
    ///
    /// [`Known::ended`] says what Hive meant by an end that it made. This says that the session is over
    /// for Hive, whoever ended it. A harness may start a session anew under the id of one that ended, and
    /// report that as a start like any other: Hive holds a start of the session, so an adapter writes no
    /// second one, and where it wrote nothing the session would stay ended while a process runs in it. An
    /// adapter writes such a start as the resume that it is. An input that a spool brings late may be from
    /// before the end, so an adapter compares the time of its input with this one.
    ///
    /// The default answers `None`, so that every implementor builds unchanged, and an adapter told so takes
    /// no session for one that ended.
    fn ended_at(&self, _session: SessionId) -> Option<Timestamp> {
        None
    }

    /// What stands open in a session, as Hive holds it before this input: the calls of tools of
    /// which Hive holds a `tool.called` and no `tool.finished`, and the requests of permissions
    /// that no decision of the same agent and tool followed ([`Standing`]).
    ///
    /// A harness may end a turn, or let the person interrupt it, while calls and requests stand in
    /// it that no point of the harness ever closes, as a call whose question the person refused.
    /// An adapter closes them where its harness ends the turn, in kinds of the core: a call with
    /// `tool.finished` and a request with `permission.decided`, each under the key of what it
    /// closes. It closes only what this answer names, and what stays open is the reader's, which
    /// closes it with its session.
    ///
    /// It is answered over every input of the session that Hive took before this one, the inputs
    /// that waited in the spool included, in the order of their times and not of their arrival.
    /// A call is paired with its end by the harness's id of the call, or by its tool where it
    /// names none, as `tool.finished` says. A request stands until a decision of the same agent
    /// and tool follows it.
    ///
    /// The default answers that nothing stands, so that every implementor builds unchanged, and an
    /// adapter told that nothing stands closes nothing.
    fn standing(&self, _session: SessionId) -> Standing {
        Standing::default()
    }

    /// The ends of a turn of a session that Hive holds before this input, each with the agent
    /// whose turn it ended, in the order of their times ([`EndedTurn`]).
    ///
    /// The input of a point may reach Hive after the end of its turn, though the point came before
    /// that end: the hooks of a harness that run side by side reach Hive in any order. An adapter
    /// that closes what a turn leaves open where its harness ends the turn ([`Known::standing`])
    /// reads here whether the turn of such an input had ended at a time at or after the time of the
    /// input, and closes what the input opens as the first such end closed what stood. A turn ends
    /// once as a rule. A harness that lets a hook keep its agent going at the end of a turn gives
    /// that turn a further end each time, and an end before the time of an input closed nothing of
    /// it.
    ///
    /// It is answered over every input of the session that Hive took before this one, the inputs
    /// that waited in the spool included, whatever their order of arrival.
    ///
    /// The default answers that no turn ended, so that every implementor builds unchanged, and an
    /// adapter told so closes nothing at an input that opens.
    fn turn_ends(&self, _session: SessionId, _turn: TurnId) -> Vec<EndedTurn> {
        Vec::new()
    }

    /// The account under which a session that Hive launched runs, as Hive placed it, or `None`
    /// for a session that Hive did not launch. A harness that reads the limits of its account
    /// into its own stream names no account there, and Hive alone knows which one it gave the
    /// session, so an adapter names the account of such a reading from here.
    ///
    /// The default answers `None`, so that every implementor builds unchanged, and an adapter
    /// told so writes no reading of limits that it cannot name an account for.
    fn account(&self, _session: SessionId) -> Option<AccountRef> {
        None
    }

    /// Whether Hive started the session alone ([`Launch::alone`](crate::Launch::alone)).
    ///
    /// The hooks of a harness are off in such a session, so an adapter has another writer there for what
    /// they write in every other one. Two sources may name one turn by two ids, so the source that ends the
    /// turns of the session starts them as well, and an adapter told so writes no turn, and nothing that
    /// stands in one, from any other source.
    ///
    /// Hive answers so for as long as it holds the session, also after the session ended and after the
    /// daemon started anew: a transcript may be read long after its session.
    ///
    /// The default answers no, so that every implementor builds unchanged, and an adapter told so writes
    /// what it wrote before.
    fn started_alone(&self, _session: SessionId) -> bool {
        false
    }
}

/// An end of a turn that Hive holds ([`Known::turn_ends`]): the agent whose turn it ended, and when
/// and why, as its `turn.ended` says.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct EndedTurn {
    /// The agent whose turn ended: the session's own agent, or a worker that the harness started
    /// in the session.
    pub agent: AgentId,
    /// When and why the turn ended.
    pub end: TurnEnd,
}

impl EndedTurn {
    /// An end of a turn, from what its `turn.ended` holds.
    pub fn new(agent: AgentId, end: TurnEnd) -> Self {
        Self { agent, end }
    }
}

/// What stands open in a session, as Hive holds it ([`Known::standing`]): the calls that no end
/// followed and the requests that no decision followed, each list in the order of the times of
/// its events. Nothing stands where both lists are empty, as in [`Standing::default`].
#[derive(Clone, PartialEq, Eq, Debug, Default)]
#[non_exhaustive]
pub struct Standing {
    /// The calls of tools of which Hive holds a `tool.called` and no `tool.finished`.
    pub calls: Vec<OpenCall>,
    /// The requests of permissions that Hive holds and that no decision of the same agent and tool
    /// followed.
    pub requests: Vec<OpenRequest>,
}

impl Standing {
    /// What stands, from these calls and requests.
    pub fn new(calls: Vec<OpenCall>, requests: Vec<OpenRequest>) -> Self {
        Self { calls, requests }
    }

    /// Whether nothing stands.
    pub fn is_empty(&self) -> bool {
        self.calls.is_empty() && self.requests.is_empty()
    }
}

/// A call of a tool that stands open: Hive holds its `tool.called` and no `tool.finished`.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct OpenCall {
    /// The harness's own id of the call, under which an end of it is keyed, or `None` where its
    /// `tool.called` names none.
    pub harness_id: Option<ExternalId>,
    /// The tool, as the harness names it.
    pub tool: ExternalId,
    /// The agent that made the call: the session's own agent, or a worker that the harness
    /// started in the session.
    pub agent: AgentId,
    /// The turn in which the call was made.
    pub turn: TurnId,
}

impl OpenCall {
    /// A call that stands open, from what its `tool.called` holds and where it stands.
    pub fn new(
        harness_id: Option<ExternalId>,
        tool: ExternalId,
        agent: AgentId,
        turn: TurnId,
    ) -> Self {
        Self {
            harness_id,
            tool,
            agent,
            turn,
        }
    }
}

/// A request of a permission that stands open: Hive holds its `permission.requested`, and no
/// decision of the same agent and tool followed it.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct OpenRequest {
    /// The tool that the request was for, as the harness names it.
    pub tool: ExternalId,
    /// The agent that asked: the session's own agent, or a worker that the harness started in the
    /// session.
    pub agent: AgentId,
    /// The turn in which the agent asked.
    pub turn: TurnId,
}

impl OpenRequest {
    /// A request that stands open, from what its `permission.requested` holds and where it stands.
    pub fn new(tool: ExternalId, agent: AgentId, turn: TurnId) -> Self {
        Self { tool, agent, turn }
    }
}

/// Where a session stands in the tree: its run, its agent and the session.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[non_exhaustive]
pub struct Tree {
    /// The run.
    pub run: RunId,
    /// The agent.
    pub agent: AgentId,
    /// The session.
    pub session: SessionId,
}

impl Tree {
    /// The tree of a session that Hive launched, as Hive made it.
    pub fn new(run: RunId, agent: AgentId, session: SessionId) -> Self {
        Self {
            run,
            agent,
            session,
        }
    }

    /// The tree of a session that the person started by hand, derived and never made: the session
    /// from the harness, the node where the harness's ids are unique on that node only
    /// ([`IdScope`]), and the harness's own id of the session, and the run and the agent that Hive
    /// makes up around it from the session. Every adapter and every node derives one tree from one
    /// session.
    pub fn by_hand(
        harness: &HarnessName,
        scope: IdScope,
        node: NodeId,
        harness_id: &ExternalId,
    ) -> Self {
        let node = match scope {
            IdScope::Node => Some(node),
            IdScope::Everywhere => None,
        };
        let session = SessionId::derived(harness, node, harness_id);
        Self {
            run: RunId::derived(session),
            agent: AgentId::derived(session),
            session,
        }
    }
}

/// What an adapter made of one input.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
#[non_exhaustive]
pub struct Observed {
    /// The events, in the order they happened.
    pub events: Vec<Event>,
    /// Where an import goes on from, after this part of a transcript. The caller writes it in the
    /// same batch as the events of the part, and gives it back with the next part.
    pub resume: Option<Resume>,
    /// What passed a hook point and waits for the answer of the rule list, where the input was a
    /// hook that waits, at a point that the declaration names, of a tested version. Its `can` is
    /// what the declaration says the point lets an answer do. An ask comes only with a token
    /// ([`Observed::tested`]).
    pub ask: Option<Ask>,
    /// The token of the session of this input: `Some` only where the input reported or stated the
    /// version of its harness ([`Input::stated`]) and the adapter was tested against that version, and then the token of that
    /// version, which the adapter takes from its declaration ([`Declaration::tested`]). The daemon
    /// gives it back with the reply to the hook of this input ([`Adapter::reply`]), and keeps it
    /// with the session for the calls that steer the session.
    pub tested: Option<Tested>,
    /// The readings dropped, each with why.
    pub skipped: Vec<Skipped>,
    /// What the person should know of the input.
    pub warnings: Vec<Warning>,
    /// The sessions that the input came from, each once, each with the folder that the input said
    /// it works in ([`Seen`]), so that the folder of a session reaches the ingest without an event
    /// of its own. An observation made as before, from `Observed::default`, names none, and
    /// [`Observed::with_seen`] names them.
    pub seen: Vec<Seen>,
    /// What the session asks to do in each request for a permission among the events, where the
    /// input said it ([`Asked`]), at most once for each request. The person grants a call and not
    /// a tool, so the daemon shows them these words: it passes them through its sanitizer, stores
    /// what passed as a body, and writes `permission.reported` with that body in the job that
    /// writes the request, before the inbox raises the item of the request. Where the sanitizer
    /// passes nothing, nothing of them is stored and no report is written.
    pub asked: Vec<Asked>,
}

impl Observed {
    /// This observation, with the sessions that its input came from.
    #[must_use]
    pub fn with_seen(mut self, seen: Vec<Seen>) -> Self {
        self.seen = seen;
        self
    }
}

/// What a session asks to do with a tool, in the words of its harness, for one request for a
/// permission ([`Observed::asked`]).
///
/// The agent wrote the words, and they may hold a secret. So they stand in no event, they are no
/// body before the sanitizer of the daemon passed them, and printing this type for debugging shows
/// how long they are and nothing of them.
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Asked {
    /// The event `permission.requested` of the same observation that they belong to.
    pub request: EventId,
    /// The whole input of the call as the harness gave it, with nothing left out and nothing cut:
    /// the person decides on what they are shown, so a part that is missing here is one that they
    /// grant unseen.
    pub words: String,
}

impl Asked {
    /// The words of the request `request`.
    pub fn new(request: EventId, words: String) -> Self {
        Self { request, words }
    }
}

impl fmt::Debug for Asked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Asked")
            .field("request", &self.request)
            .field("words", &format_args!("{} bytes", self.words.len()))
            .finish()
    }
}

/// A session that an input came from, as its adapter read the input ([`Observed::seen`]).
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct Seen {
    /// The session, as the adapter named it in the events of the input ([`Tree`]).
    pub session: SessionId,
    /// The harness's own id of the session.
    pub harness_id: ExternalId,
    /// The folder that the input said the session works in, as it said it, byte for byte, with the
    /// workspace that the adapter derived from that text on the node of the input
    /// ([`Folder::workspace`]). `None` where the input said no folder.
    pub folder: Option<(Folder, WorkspaceId)>,
}

impl Seen {
    /// A session that an input came from, with the harness's own id of it and, where the input said
    /// one, its folder with the workspace derived from it.
    pub fn new(
        session: SessionId,
        harness_id: ExternalId,
        folder: Option<(Folder, WorkspaceId)>,
    ) -> Self {
        Self {
            session,
            harness_id,
            folder,
        }
    }
}

/// Where an import goes on from: opaque to everyone but the adapter that gave it.
///
/// It is what the adapter needs to go on from the end of the part it read, such as how many lines
/// it has read and what the start of the transcript said. It is 1 to 1024 characters of ASCII
/// letters and digits and `-`, `_`, `.`, `:`, `=` and `,`, so it holds no separator of a path and
/// no path as it is written. That is all its grammar holds: no grammar tells the name of a host or
/// a user from a count, or a folder written in another form from other digits. An adapter puts no
/// place of a machine into a resume in any form, and the adapter suite holds it to that over the
/// places that the transcripts of its recording name (`a_resume_names_no_place_of_a_machine`).
/// The caller writes it in the same batch as the events of the part it
/// follows, so that the events of an import and how far it got are one change of the store.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Resume(String);

impl Resume {
    /// The longest resume, in characters.
    pub const MAX_LEN: usize = 1024;

    /// A resume, from its text, or `None` where the text is not 1 to 1024 characters of the
    /// letters, digits and signs that a resume holds.
    pub fn new(text: String) -> Option<Self> {
        let sign = |b: u8| matches!(b, b'-' | b'_' | b'.' | b':' | b'=' | b',');
        let ok = (1..=Self::MAX_LEN).contains(&text.len())
            && text.bytes().all(|b| b.is_ascii_alphanumeric() || sign(b));
        ok.then_some(Self(text))
    }

    /// Its text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A reading an adapter dropped, and why.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum Skipped {
    /// An id the harness gave is no external id, and the kind cannot go without it, so the id is
    /// not cut to fit and the reading is dropped.
    BadId {
        /// What the id was of.
        what: &'static str,
    },
    /// The input is in a form the adapter does not read.
    Unreadable {
        /// What it could not read.
        what: &'static str,
    },
    /// The input is of a point of the harness's hooks that the adapter does not read, yet or at
    /// all, and gives no reading. Such a point may come with every call of a tool, so the daemon
    /// says it once for each harness and point, where it says every other skip each time.
    PointNotRead {
        /// The point, as the harness named it.
        point: ReportedName,
    },
    /// An event needed a made id, and the source of randomness gave no bytes.
    NoId {
        /// What the event was of.
        what: &'static str,
    },
}

/// What the person should know of an input.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum Warning {
    /// The harness's version is not one the adapter was tested against: observed, not steered.
    Untested(HarnessVersion),
    /// The harness reported no version, or none that reads as one: observed, not steered.
    NoVersion,
}

/// An input the adapter cannot take at all: of a source it does not read.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum ObserveError {
    /// The adapter reads nothing of this source.
    NotMySource,
}

impl fmt::Display for ObserveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotMySource => f.write_str("the adapter reads nothing of this source"),
        }
    }
}

impl std::error::Error for ObserveError {}

#[cfg(test)]
mod tests {
    use super::*;

    /// An adapter that keeps the default of `hooked` reads no point and no token from any body, so
    /// its handler lets every point go on while the daemon cannot be reached.
    #[test]
    fn an_adapter_that_does_not_reply_without_the_daemon_hooks_nothing() {
        let toy = crate::suite::toy::make();
        let version =
            HarnessVersion::from_reported("2.1").unwrap_or_else(|error| panic!("{error}"));
        for body in [&b"{}"[..], b"", b"not json"] {
            assert!(toy.hooked(body, None).is_none());
            assert!(toy.hooked(body, Some(&version)).is_none());
        }
    }

    /// The words of a request may hold a secret, so printing an observation for debugging shows how
    /// many bytes they are and none of them.
    #[test]
    fn the_words_of_a_request_are_not_printed_for_debugging() {
        let request = EventId::new(hive_core::time::Timestamp::MIN, [1; 10]);
        let words = "deploy --token not-a-real-token";
        let observed = Observed {
            asked: vec![Asked::new(request, words.to_owned())],
            ..Observed::default()
        };
        for printed in [format!("{observed:?}"), format!("{observed:#?}")] {
            assert!(!printed.contains("token"), "{printed}");
            assert!(printed.contains("31 bytes"), "{printed}");
            assert!(printed.contains(&request.to_string()), "{printed}");
        }
    }

    /// A resume holds the letters, digits and signs of its grammar, 1 to 1024 of them, and so no
    /// separator of a path, no path as it is written, and nothing outside ASCII.
    #[test]
    fn a_resume_holds_no_path_as_written() {
        for text in [
            "lines=3",
            "lines=3,v=1.0",
            "a",
            &"x".repeat(Resume::MAX_LEN),
        ] {
            assert_eq!(
                Resume::new(text.to_owned()).map(|resume| resume.as_str().to_owned()),
                Some(text.to_owned()),
                "{text}"
            );
        }
        for text in [
            "",
            "/home/x",
            "C:\\x",
            "a b",
            "é",
            "lines=3\n",
            &"x".repeat(Resume::MAX_LEN + 1),
        ] {
            assert_eq!(
                Resume::new(text.to_owned()),
                None,
                "{text:?} is no resume: look at Resume::new in crates/hive-adapter/src/observe.rs"
            );
        }
    }

    /// The tree of a session by hand is derived from the harness, the node where the ids are
    /// unique on it only, and the harness's id, and its run and agent from the session.
    #[test]
    fn a_session_by_hand_has_one_tree() {
        let harness: HarnessName = "some-harness"
            .parse()
            .unwrap_or_else(|error| panic!("{error:?}"));
        let id = ExternalId::from_reported("s-1").unwrap_or_else(|error| panic!("{error:?}"));
        let node = NodeId::new(hive_core::time::Timestamp::MIN, [1; 10]);
        let other = NodeId::new(hive_core::time::Timestamp::MIN, [2; 10]);
        let on = |scope, node| Tree::by_hand(&harness, scope, node, &id);
        let tree = on(IdScope::Node, node);
        assert_eq!(tree.session, SessionId::derived(&harness, Some(node), &id));
        assert_eq!(tree.agent, AgentId::derived(tree.session));
        assert_eq!(tree.run, RunId::derived(tree.session));
        assert_ne!(tree, on(IdScope::Node, other));
        assert_eq!(
            on(IdScope::Everywhere, node),
            on(IdScope::Everywhere, other)
        );
        assert_eq!(
            on(IdScope::Everywhere, node).session,
            SessionId::derived(&harness, None, &id)
        );
    }

    /// An observation made as before, from `Observed::default` with its fields set, as every
    /// adapter makes one, names no session that its input came from. `Observed::with_seen` names
    /// them, each with its folder and the workspace of that folder where the input said one, and
    /// changes nothing else.
    #[test]
    fn an_observation_names_the_sessions_it_saw_only_where_its_adapter_sets_them() {
        let mut made = Observed::default();
        made.skipped.push(Skipped::Unreadable { what: "a hook" });
        made.warnings.push(Warning::NoVersion);
        assert_eq!(
            made.seen,
            Vec::new(),
            "an observation made as before names no session: look at Observed::seen in crates/hive-adapter/src/observe.rs"
        );
        let harness: HarnessName = "some-harness"
            .parse()
            .unwrap_or_else(|error| panic!("{error:?}"));
        let node = NodeId::new(hive_core::time::Timestamp::MIN, [1; 10]);
        let first = ExternalId::from_reported("s-1").unwrap_or_else(|error| panic!("{error:?}"));
        let second = ExternalId::from_reported("s-2").unwrap_or_else(|error| panic!("{error:?}"));
        let session = |id: &ExternalId| Tree::by_hand(&harness, IdScope::Node, node, id).session;
        let folder = Folder::new("/srv/alder/birch").unwrap_or_else(|error| panic!("{error}"));
        let workspace = folder.workspace(node);
        let seen = vec![
            Seen::new(session(&first), first, Some((folder, workspace))),
            Seen::new(session(&second), second, None),
        ];
        let observed = made.clone().with_seen(seen.clone());
        assert_eq!(observed.seen, seen);
        assert_eq!(
            Observed {
                seen: Vec::new(),
                ..observed
            },
            made,
            "with_seen changes nothing but the sessions: look at Observed::with_seen in crates/hive-adapter/src/observe.rs"
        );
    }

    /// What an adapter is handed shows the node and nothing of the clock, and the error of a
    /// source it does not read says so.
    #[test]
    fn what_an_adapter_is_handed_shows_no_clock() {
        let node = NodeId::new(hive_core::time::Timestamp::MIN, [1; 10]);
        let clock = hive_core::clock::SimulatedClock::new(hive_core::time::Timestamp::MIN);
        let entropy = hive_core::clock::SeededEntropy::new(7);
        let cx = Cx::new(node, &clock, &entropy, &Nothing);
        assert_eq!(
            format!("{cx:?}"),
            format!("Cx {{ node: {node:?}, person: None }}")
        );
        let resume = Resume::new(String::from("lines=3")).unwrap_or_else(|| panic!("a resume"));
        let input = Input::resumed(&Source::TranscriptImport, b"{}", &resume);
        assert_eq!(input.resume, Some(&resume));
        assert_eq!(Input::new(&Source::Hook, b"{}").resume, None);
        // An input states no version, unless its sender states one beside it.
        assert!(Input::new(&Source::Hook, b"{}").stated.is_none());
        assert!(input.stated.is_none());
        let version =
            HarnessVersion::from_reported("2.1").unwrap_or_else(|error| panic!("{error}"));
        let stated = Input::new(&Source::Hook, b"{}").with_stated(Some(&version));
        assert!(stated.stated == Some(&version));
        assert_eq!(stated.resume, None);
        assert!(stated.with_stated(None).stated.is_none());
        assert_eq!(
            ObserveError::NotMySource.to_string(),
            "the adapter reads nothing of this source"
        );
    }

    /// What Hive knows of nothing: an implementor of the three questions that every implementor
    /// answered before [`Known::standing`] came, and no more.
    struct Nothing;

    impl Known for Nothing {
        fn session(&self, _: &ExternalId) -> Option<Tree> {
            None
        }
        fn ended(&self, _: SessionId) -> Option<EndCause> {
            None
        }
        fn started(&self, _: SessionId) -> bool {
            false
        }
    }

    /// What Hive holds open in one session: a call of the session's own agent and a request of a
    /// worker, and nothing in any other session.
    struct Held {
        session: SessionId,
        standing: Standing,
    }

    impl Known for Held {
        fn session(&self, _: &ExternalId) -> Option<Tree> {
            None
        }
        fn ended(&self, _: SessionId) -> Option<EndCause> {
            None
        }
        fn started(&self, _: SessionId) -> bool {
            true
        }
        fn standing(&self, session: SessionId) -> Standing {
            if session == self.session {
                self.standing.clone()
            } else {
                Standing::default()
            }
        }
    }

    /// An id of the harness, from its text.
    fn external(text: &str) -> ExternalId {
        ExternalId::from_reported(text).unwrap_or_else(|error| panic!("{error:?}"))
    }

    /// An implementor that answers only the questions that came before `standing` builds as it
    /// did, and is taken to hold nothing open: an adapter that asks it closes nothing.
    #[test]
    fn nothing_stands_where_an_implementor_does_not_answer() {
        let node = NodeId::new(hive_core::time::Timestamp::MIN, [1; 10]);
        let clock = hive_core::clock::SimulatedClock::new(hive_core::time::Timestamp::MIN);
        let entropy = hive_core::clock::SeededEntropy::new(7);
        let cx = Cx::new(node, &clock, &entropy, &Nothing);
        let session = SessionId::new(hive_core::time::Timestamp::MIN, [3; 10]);
        let standing = cx.known.standing(session);
        assert!(
            standing.is_empty(),
            "the default of Known::standing answers that nothing stands: look at it in crates/hive-adapter/src/observe.rs, {standing:?}"
        );
        assert_eq!(standing, Standing::default());
        assert_eq!(standing, Standing::new(Vec::new(), Vec::new()));
        let turn = TurnId::new(hive_core::time::Timestamp::MIN, [4; 10]);
        assert_eq!(
            cx.known.turn_ends(session, turn),
            Vec::new(),
            "the default of Known::turn_ends answers that no turn ended: look at it in crates/hive-adapter/src/observe.rs"
        );
        assert_eq!(
            cx.known.ended_at(session),
            None,
            "the default of Known::ended_at answers that no session ended: look at it in crates/hive-adapter/src/observe.rs"
        );
        assert_eq!(
            cx.known.account(session),
            None,
            "the default of Known::account names no account: look at it in crates/hive-adapter/src/observe.rs"
        );
        assert!(
            !cx.known.started_alone(session),
            "the default of Known::started_alone says that no session started alone: look at it in crates/hive-adapter/src/observe.rs"
        );
    }

    /// What Hive holds of the ends of the turns of one session.
    struct Ended {
        session: SessionId,
        turn: TurnId,
        ends: Vec<EndedTurn>,
    }

    impl Known for Ended {
        fn session(&self, _: &ExternalId) -> Option<Tree> {
            None
        }
        fn ended(&self, _: SessionId) -> Option<EndCause> {
            None
        }
        fn started(&self, _: SessionId) -> bool {
            true
        }
        fn turn_ends(&self, session: SessionId, turn: TurnId) -> Vec<EndedTurn> {
            if (session, turn) == (self.session, self.turn) {
                self.ends.clone()
            } else {
                Vec::new()
            }
        }
    }

    /// An implementor that holds the ends of a turn gives them to an adapter through what the
    /// adapter is handed, for that turn of that session alone, each with its agent, its time and
    /// its cause, and nothing stands open for it.
    #[test]
    fn the_ends_of_a_turn_reach_an_adapter_as_hive_holds_them() {
        let at = hive_core::time::Timestamp::MIN;
        let later = at
            .checked_add(
                hive_core::time::Duration::from_millis(5).unwrap_or_else(|e| panic!("{e:?}")),
            )
            .unwrap_or_else(|| panic!("a later time"));
        let session = SessionId::new(at, [3; 10]);
        let (turn, other) = (TurnId::new(at, [7; 10]), TurnId::new(at, [8; 10]));
        let own = AgentId::new(at, [5; 10]);
        let ends = vec![
            EndedTurn::new(
                own,
                TurnEnd {
                    at,
                    cause: hive_core::spine::TurnEndCause::Finished {},
                },
            ),
            EndedTurn::new(
                own,
                TurnEnd {
                    at: later,
                    cause: hive_core::spine::TurnEndCause::Interrupted {},
                },
            ),
        ];
        let held = Ended {
            session,
            turn,
            ends: ends.clone(),
        };
        let node = NodeId::new(at, [1; 10]);
        let clock = hive_core::clock::SimulatedClock::new(at);
        let entropy = hive_core::clock::SeededEntropy::new(7);
        let cx = Cx::new(node, &clock, &entropy, &held);
        assert_eq!(cx.known.turn_ends(session, turn), ends);
        assert_eq!(cx.known.turn_ends(session, turn)[1].agent, own);
        assert_eq!(cx.known.turn_ends(session, turn)[1].end.at, later);
        assert!(
            cx.known.turn_ends(session, other).is_empty(),
            "another turn"
        );
        assert!(cx.known.standing(session).is_empty());
    }

    /// An implementor that holds what stands open gives it to an adapter through what the adapter
    /// is handed, for its session alone: each call with its id of the harness or none, its tool,
    /// its agent and its turn, and each request with its tool, its agent and its turn, in the
    /// order in which it holds them.
    #[test]
    fn what_stands_in_a_session_reaches_an_adapter_as_hive_holds_it() {
        let at = hive_core::time::Timestamp::MIN;
        let (session, other) = (SessionId::new(at, [3; 10]), SessionId::new(at, [4; 10]));
        let (own, worker) = (AgentId::new(at, [5; 10]), AgentId::new(at, [6; 10]));
        let turn = TurnId::new(at, [7; 10]);
        let calls = vec![
            OpenCall::new(Some(external("toolu_01")), external("Bash"), own, turn),
            OpenCall::new(None, external("Read"), worker, turn),
        ];
        let requests = vec![OpenRequest::new(external("Write"), worker, turn)];
        let held = Held {
            session,
            standing: Standing::new(calls.clone(), requests.clone()),
        };
        let node = NodeId::new(at, [1; 10]);
        let clock = hive_core::clock::SimulatedClock::new(at);
        let entropy = hive_core::clock::SeededEntropy::new(7);
        let cx = Cx::new(node, &clock, &entropy, &held);
        let standing = cx.known.standing(session);
        assert!(!standing.is_empty());
        assert_eq!(standing.calls, calls);
        assert_eq!(standing.requests, requests);
        assert_eq!(standing.calls[0].harness_id, Some(external("toolu_01")));
        assert_eq!(standing.calls[1].harness_id, None);
        assert_eq!(
            (standing.calls[1].tool.as_str(), standing.calls[1].agent),
            ("Read", worker)
        );
        assert_eq!(
            (
                standing.requests[0].tool.as_str(),
                standing.requests[0].turn
            ),
            ("Write", turn)
        );
        assert!(cx.known.standing(other).is_empty(), "another session");
        // A request alone, or a call alone, is something that stands.
        assert!(!Standing::new(Vec::new(), requests).is_empty());
        assert!(!Standing::new(calls, Vec::new()).is_empty());
    }

    /// What an adapter is handed names no person of the home until the daemon gives one, and
    /// giving one changes nothing else. Giving none takes it back.
    #[test]
    fn the_person_of_the_home_is_named_only_where_the_daemon_gives_one() {
        let at = hive_core::time::Timestamp::MIN;
        let node = NodeId::new(at, [1; 10]);
        let person = PersonId::new(at, [2; 10]);
        let clock = hive_core::clock::SimulatedClock::new(at);
        let entropy = hive_core::clock::SeededEntropy::new(7);
        let cx = Cx::new(node, &clock, &entropy, &Nothing);
        assert_eq!(
            cx.person, None,
            "Cx::new names no person: look at it in crates/hive-adapter/src/observe.rs"
        );
        let with = cx.with_person(Some(person));
        assert_eq!(with.person, Some(person));
        assert_eq!(with.node, node);
        assert_eq!(
            format!("{with:?}"),
            format!("Cx {{ node: {node:?}, person: Some({person:?}) }}")
        );
        assert_eq!(with.with_person(None).person, None);
        assert_eq!(format!("{:?}", with.with_person(None)), format!("{cx:?}"));
    }
}
