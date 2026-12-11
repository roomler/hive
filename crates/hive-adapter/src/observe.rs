//! Observing: what the harness emits, turned into events; and the reply to a hook.

use core::fmt;

use hive_core::clock::{Clock, Entropy};
use hive_core::event::workspace::Folder;
use hive_core::event::{Event, Source};
use hive_core::id::{AgentId, ExternalId, NodeId, ReportedName, RunId, SessionId, WorkspaceId};
use hive_core::name::HarnessName;
use hive_core::spine::EndCause;
use hive_rules::contract::{Answer, Ask, Point};

use super::control::Control;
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
    /// - It reads the time and draws randomness through `cx` and through nothing else. A time the
    ///   harness stated is the time of its event, and the clock's time only stands where the
    ///   harness stated none.
    /// - A version it was not tested against, or no version, is observed with a warning
    ///   ([`Warning`]), and gives no ask and no token.
    /// - An input that reported a version that it was tested against may give the token of that
    ///   version ([`Observed::tested`]), and no input gives a token of any other version. An ask
    ///   comes only with the token.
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
    /// person or by a standing rule, and goes back through [`crate::Steer::AnswerPermission`]. A
    /// refusal is a no.
    fn reply(&self, point: Point, answer: &Answer, tested: Option<&Tested>) -> Vec<u8>;

    /// Launching, steering, carrying over and stopping, where the adapter does them. An adapter
    /// that only observes has none.
    fn control(&self) -> Option<&dyn Control>;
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
}

impl<'a> Input<'a> {
    /// An input with no resume.
    pub fn new(source: &'a Source, bytes: &'a [u8]) -> Self {
        Self {
            source,
            bytes,
            resume: None,
        }
    }

    /// The next part of an import, which goes on from where the part before left it.
    pub fn resumed(source: &'a Source, bytes: &'a [u8], resume: &'a Resume) -> Self {
        Self {
            source,
            bytes,
            resume: Some(resume),
        }
    }
}

/// What an adapter reads from outside: the node, the clock, the source of randomness, and what
/// Hive knows of its own sessions. It reads nothing else from outside.
#[derive(Clone, Copy)]
#[non_exhaustive]
pub struct Cx<'a> {
    /// The node the input came from.
    pub node: NodeId,
    /// The clock, for the time of an event whose source states none, and for made ids.
    pub clock: &'a dyn Clock,
    /// The source of randomness, for made ids.
    pub entropy: &'a dyn Entropy,
    /// What Hive knows of the sessions it launched and ended.
    pub known: &'a dyn Known,
}

impl<'a> Cx<'a> {
    /// What an adapter reads, from these.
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
        }
    }
}

impl fmt::Debug for Cx<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Cx").field("node", &self.node).finish()
    }
}

/// What Hive knows of the sessions on the node of an input, as the daemon tells an adapter: those
/// that it launched and ended, and those whose start it holds.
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
    /// The token of the session of this input: `Some` only where the input reported the version of
    /// its harness and the adapter was tested against that version, and then the token of that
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
}

impl Observed {
    /// This observation, with the sessions that its input came from.
    #[must_use]
    pub fn with_seen(mut self, seen: Vec<Seen>) -> Self {
        self.seen = seen;
        self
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
        let node = NodeId::new(hive_core::time::Timestamp::MIN, [1; 10]);
        let clock = hive_core::clock::SimulatedClock::new(hive_core::time::Timestamp::MIN);
        let entropy = hive_core::clock::SeededEntropy::new(7);
        let cx = Cx::new(node, &clock, &entropy, &Nothing);
        assert_eq!(format!("{cx:?}"), format!("Cx {{ node: {node:?} }}"));
        let resume = Resume::new(String::from("lines=3")).unwrap_or_else(|| panic!("a resume"));
        let input = Input::resumed(&Source::TranscriptImport, b"{}", &resume);
        assert_eq!(input.resume, Some(&resume));
        assert_eq!(Input::new(&Source::Hook, b"{}").resume, None);
        assert_eq!(
            ObserveError::NotMySource.to_string(),
            "the adapter reads nothing of this source"
        );
    }
}
