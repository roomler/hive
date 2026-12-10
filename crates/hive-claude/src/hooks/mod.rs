//! The hooks of Claude Code: the input of one hook, read into events.
//!
//! A hook hands the harness's own JSON to its command on standard input, or posts it. Every input
//! names its point (`hook_event_name`) and the session (`session_id`), and a hook that fires
//! inside a sub-agent names that sub-agent too (`agent_id`). The reading takes the keys it knows
//! and ignores every other, so a release that adds a key changes nothing.
//!
//! The walking skeleton reads four points. Block B12 reads the rest, and answers the points that
//! wait for an answer.
//!
//! | Point | Event | Its id |
//! |---|---|---|
//! | `SessionStart` | `session.started`, with the id that the harness gave the session, where Hive holds no start of it | derived from the session and that id |
//! | `SubagentStart` | `agent.started`: a worker of the session's agent, hosted in its session, named by its type | derived from the session and the worker's `agent_id` |
//! | `SubagentStop` | `agent.finished` of that worker, as `done` | derived from the session and the worker's `agent_id` |
//! | `SessionEnd` | `session.ended`, as `closed` | derived from the session and the id that the harness gave it |
//!
//! Every id is derived from what the harness gave, and none is made. So an input that a hook sends
//! again, as a spool of the shim will (block B12), gives the events of the first time under the
//! same ids, and the store keeps the first of each and writes nothing new.
//!
//! The harness states no time in a hook, so the time of an event is the clock's. Nor does it state
//! its own version, so every input that reads is observed with [`Warning::NoVersion`]: observed,
//! and never steered.
//!
//! Two inputs of the four points give no event. One is a start of a session whose start Hive
//! holds ([`hive_adapter::Known::started`]): the harness reports a start again when the session is
//! resumed or compacted, and the folder (`cwd`) may have moved in between, but a session starts
//! once, and its folder is that of the first start of it that Hive took. The other is the end of a
//! session that Hive ended ([`hive_adapter::Known::ended`]): Hive wrote that end, as what it meant.
//!
//! The type of a sub-agent may be empty. A skill that runs forked shows as an agent whose
//! `SubagentStop` has an empty `agent_type` and no `SubagentStart` before it, and the agents that
//! the harness runs for itself end the same way. Such an end is read as every end: the end of the
//! worker of its `agent_id`. How the tree shows a worker whose start never came is the
//! projection's to say. A start of an empty type, or of a type that is no name of an agent, names
//! its worker `worker`.

use hive_adapter::{Cx, Declaration, Observed, Skipped, Tree, Warning};
use hive_core::event::{
    Data, Event, EventFields, EventId, EventKey, Kind, KindName, Source, agent, session,
};
use hive_core::id::{AgentId, ExternalId, ReportedName, WorkspaceId};
use hive_core::name::AgentName;
use hive_core::spine::{AgentOutcome, AgentRole, EndCause, Hosting};
use hive_rules::contract::{Answer, Point};
use serde::Deserialize;

/// Why an input that is no JSON of a hook is skipped.
pub const NOT_A_HOOK: Skipped = Skipped::Unreadable {
    what: "an input that does not read as the input of a hook of Claude Code",
};

/// Why an input of a point that the adapter does not read yet is skipped: the point as the harness
/// named it. Block B12 reads the other points. An input that names no point is no input of a hook.
pub fn not_read_yet(point: &str) -> Skipped {
    ReportedName::from_reported(point).map_or(NOT_A_HOOK, |point| Skipped::PointNotRead { point })
}

/// Why a start of a session that names no folder is skipped: its workspace is derived from the
/// folder (`hive_core::id::WorkspaceId::derived`).
pub const NO_FOLDER: Skipped = Skipped::Unreadable {
    what: "a start of a session that names no folder",
};

/// The input of a hook: the keys that the skeleton reads, of the many that the harness writes.
///
/// The page "Hooks reference" of the documentation of Claude Code
/// (<https://code.claude.com/docs/en/hooks>) gives the fields of each input. Every input has
/// `session_id`, `transcript_path`, `cwd`, `permission_mode` and `hook_event_name`, and
/// `agent_id` and `agent_type` where the hook fires inside a sub-agent. The four points that the
/// skeleton reads add these:
///
/// | Point | Its own fields |
/// |---|---|
/// | `SessionStart` | `source` (`startup`, `resume`, `clear`, `compact` or `fork`), `model`, `agent_type` where the session was started with `--agent`, and `session_title`; on a resume or a fork after an answer also `seconds_since_last_response`, `context_tokens`, `prompt_cache_likely_expired` and `estimated_cache_write_usd` |
/// | `SubagentStart` | `agent_id` and `agent_type` |
/// | `SubagentStop` | `stop_hook_active`, `agent_id`, `agent_type`, `agent_transcript_path`, `last_assistant_message`, `background_tasks` and `session_crons` |
/// | `SessionEnd` | `reason` (`clear`, `resume`, `logout`, `prompt_input_exit` or `other`) |
///
/// A recorded session of release 2.1.332 shows the four points with these fields, and the reading
/// and the dialect of the test kit follow the recording where the two differ:
///
/// | Point | Its fields, as recorded |
/// |---|---|
/// | `SessionStart` | `session_id`, `transcript_path`, `cwd`, `scratchpad_dir`, `hook_event_name`, `source` and `model`, and no `permission_mode` and no field of an agent |
/// | `SubagentStart` | `session_id`, `transcript_path`, `cwd`, `scratchpad_dir`, `prompt_id`, `agent_id`, `agent_type` and `hook_event_name` |
/// | `SubagentStop` | those of `SubagentStart`, and `permission_mode`, `effort`, `stop_hook_active`, `agent_transcript_path`, `last_assistant_message`, which one stop lacks, `background_tasks`, each with `id`, `type`, `status`, `description` and `agent_type`, and `session_crons` |
/// | `SessionEnd` | `session_id`, `transcript_path`, `cwd`, `scratchpad_dir`, `prompt_id`, `hook_event_name` and `reason` |
///
/// Every hook that fires inside a sub-agent carries the `session_id` of the session that started
/// it, with the sub-agent's own `agent_id` and its `agent_type`. The id of a sub-agent is 17
/// characters: `a` and 16 hexadecimal digits in lower case. Its type is a name such as `Explore`
/// or `general-purpose`, or empty (the module doc).
///
/// The reading takes `hook_event_name`, `session_id`, `cwd`, `agent_id` and `agent_type`, and no
/// other. Neither the page nor the recording names a version of the harness in any input.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
pub struct HookInput {
    /// The point: `SessionStart`, `SubagentStart`, and so on.
    pub hook_event_name: String,
    /// The harness's id of the session.
    pub session_id: String,
    /// The folder that the session works in. The workspace of a start is derived from it as it
    /// stands, byte for byte and of any length (`hive_core::id::WorkspaceId::derived`).
    #[serde(default)]
    pub cwd: Option<String>,
    /// The harness's id of the sub-agent, where the hook is about one.
    #[serde(default)]
    pub agent_id: Option<String>,
    /// The type of that sub-agent, such as `Explore`.
    #[serde(default)]
    pub agent_type: Option<String>,
}

/// The events of one input of a hook.
pub fn observe(declaration: &Declaration, bytes: &[u8], cx: &Cx<'_>) -> Observed {
    let mut observed = Observed::default();
    let Ok(input) = serde_json::from_slice::<HookInput>(bytes) else {
        observed.skipped.push(NOT_A_HOOK);
        return observed;
    };
    // No input of a hook states the version of its harness (the doc of HookInput).
    observed.warnings.push(Warning::NoVersion);
    let Ok(session) = ExternalId::from_reported(&input.session_id) else {
        observed.skipped.push(Skipped::BadId {
            what: "the harness's id of the session",
        });
        return observed;
    };
    let tree = cx.known.session(&session).unwrap_or_else(|| {
        Tree::by_hand(
            &declaration.harness,
            declaration.session_ids,
            cx.node,
            &session,
        )
    });
    let place = Place { tree, cx };
    match input.hook_event_name.as_str() {
        "SessionStart" => place.session_started(declaration, &input, &session, &mut observed),
        "SubagentStart" => place.worker_started(&input, &mut observed),
        "SubagentStop" => place.worker_finished(&input, &mut observed),
        "SessionEnd" => place.session_ended(&session, &mut observed),
        point => observed.skipped.push(not_read_yet(point)),
    }
    observed
}

/// What the harness reads as the answer to a hook. The skeleton answers nothing, which lets the
/// harness go on: the points that wait for an answer are block B12's.
pub fn reply(_point: Point, _answer: &Answer) -> Vec<u8> {
    Vec::new()
}

/// The session of an input, in the tree.
struct Place<'a> {
    tree: Tree,
    cx: &'a Cx<'a>,
}

impl Place<'_> {
    fn fields(&self, id: EventId, data: Data) -> EventFields {
        EventFields {
            id,
            at: self.cx.clock.now(),
            node: self.cx.node,
            source: Source::Hook,
            run: Some(self.tree.run),
            agent: Some(self.tree.agent),
            session: Some(self.tree.session),
            turn: None,
            actor: None,
            data,
        }
    }

    /// The id of an event of a kind keyed by its occurrence, from the harness's own id of it, under
    /// the session of the input.
    fn keyed<K: Kind>(&self, harness_id: &ExternalId) -> EventId {
        EventId::derived(&EventKey {
            session: self.tree.session,
            kind: KindName::of::<K>(),
            harness_id: harness_id.clone(),
        })
    }

    /// The worker that a start or an end of a sub-agent is about, as the harness names it, under
    /// the session of the input, and the id of its agent.
    fn worker(
        &self,
        input: &HookInput,
        observed: &mut Observed,
    ) -> Option<(agent::Worker, AgentId)> {
        let id = input
            .agent_id
            .as_deref()
            .and_then(|id| ExternalId::from_reported(id).ok());
        let Some(id) = id else {
            observed.skipped.push(Skipped::BadId {
                what: "the harness's id of a sub-agent",
            });
            return None;
        };
        let agent = AgentId::worker(self.tree.session, &id);
        let worker = agent::Worker {
            session: self.tree.session,
            harness_id: id,
        };
        Some((worker, agent))
    }

    fn session_started(
        &self,
        declaration: &Declaration,
        input: &HookInput,
        session: &ExternalId,
        observed: &mut Observed,
    ) {
        if self.cx.known.started(self.tree.session) {
            // A resume or a compaction of a session that started: its folder stays that of the
            // first start of it that Hive took (the module doc).
            return;
        }
        // The folder as the harness reported it, of any length and in any script: the workspace
        // is derived from its bytes, and the event holds the id and nothing of the folder.
        let Some(folder) = input.cwd.as_deref().filter(|cwd| !cwd.is_empty()) else {
            observed.skipped.push(NO_FOLDER);
            return;
        };
        let started = session::Started {
            harness: declaration.harness.clone(),
            workspace: WorkspaceId::derived(self.cx.node, folder),
            harness_id: Some(session.clone()),
        };
        let id = self.keyed::<session::Started>(session);
        write(observed, self.fields(id, started.into()));
    }

    fn worker_started(&self, input: &HookInput, observed: &mut Observed) {
        let Some((worker, agent)) = self.worker(input, observed) else {
            return;
        };
        let id = self.keyed::<agent::Started>(&worker.harness_id);
        let kind = input.agent_type.as_deref();
        let name = kind
            .map(str::to_ascii_lowercase)
            .and_then(|text| text.parse::<AgentName>().ok())
            .or_else(|| "worker".parse().ok());
        let Some(name) = name else {
            return;
        };
        let started = agent::Started {
            parent: Some(self.tree.agent),
            step: None,
            template: None,
            name,
            role: kind
                .and_then(ReportedName::from_reported)
                .map(|name| AgentRole::Reported { name }),
            hosting: Hosting::InSession,
            brief: None,
            worker: Some(worker),
        };
        let fields = EventFields {
            agent: Some(agent),
            session: None,
            ..self.fields(id, started.into())
        };
        write(observed, fields);
    }

    fn worker_finished(&self, input: &HookInput, observed: &mut Observed) {
        let Some((worker, agent)) = self.worker(input, observed) else {
            return;
        };
        let id = self.keyed::<agent::Finished>(&worker.harness_id);
        let finished = agent::Finished {
            outcome: AgentOutcome::Done,
            worker: Some(worker),
        };
        let fields = EventFields {
            agent: Some(agent),
            session: None,
            ..self.fields(id, finished.into())
        };
        write(observed, fields);
    }

    fn session_ended(&self, session: &ExternalId, observed: &mut Observed) {
        if self.cx.known.ended(self.tree.session).is_some() {
            // Hive ended the session and wrote its end, as what it meant.
            return;
        }
        let ended = session::Ended {
            cause: EndCause::Closed {},
            harness_id: Some(session.clone()),
        };
        let id = self.keyed::<session::Ended>(session);
        write(observed, self.fields(id, ended.into()));
    }
}

/// Makes an event and keeps it, or skips the input where it breaks a rule of its kind.
fn write(observed: &mut Observed, fields: EventFields) {
    match Event::new(fields) {
        Ok(event) => observed.events.push(event),
        Err(_) => observed.skipped.push(Skipped::Unreadable {
            what: "an input whose event breaks a rule of its kind",
        }),
    }
}

#[cfg(test)]
mod tests {
    use hive_adapter::{Adapter, Cx, Input, Known, Observed, Skipped, Tree, Warning};
    use hive_core::clock::{Entropy, NoEntropy, SeededEntropy, SimulatedClock};
    use hive_core::event::{Data, EventId, EventKey, Keying, KindName, Source, agent, session};
    use hive_core::id::{
        AgentId, ExternalId, NodeId, RANDOM_BYTES, ReportedName, RunId, SessionId, WorkspaceId,
    };
    use hive_core::name::AgentName;
    use hive_core::spine::{AgentOutcome, AgentRole, EndCause, Hosting};
    use hive_core::strategy::{config, reported_text};
    use hive_core::time::Timestamp;
    use proptest::prelude::*;
    use serde_json::{Value, json};

    use super::{NO_FOLDER, NOT_A_HOOK};
    use crate::adapter::{ClaudeCode, declaration, harness};

    /// The time of the clock of the tests: 2030-01-01T00:00:00Z.
    const START_MS: i64 = 1_893_456_000_000;

    /// The harness's id of the session of the tests, invented in the form that the harness gives.
    const SESSION: &str = "0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a60";

    /// The folder of that session, invented.
    const FOLDER: &str = "/work/shop";

    /// The transcript of that session, invented in the form of the page.
    const TRANSCRIPT: &str =
        "~/.claude/projects/-work-shop/0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a60.jsonl";

    /// The scratch folder of that session, invented.
    const SCRATCH: &str = "~/.claude/scratchpad/0f6c1a52";

    /// The harness's id of a prompt of that session, invented.
    const PROMPT: &str = "5b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36";

    /// The harness's id of a sub-agent of that session, invented in the recorded form: `a` and 16
    /// hexadecimal digits, 17 characters in all.
    const WORKER: &str = "a3e81c0d29f4b6a71";

    /// The keys that the reading takes (the doc of `HookInput`).
    const READ: &[&str] = &[
        "hook_event_name",
        "session_id",
        "cwd",
        "agent_id",
        "agent_type",
    ];

    /// The input of `SessionStart`, with the recorded fields (the doc of `HookInput`) and
    /// invented values.
    fn session_start() -> Value {
        json!({
            "session_id": SESSION,
            "transcript_path": TRANSCRIPT,
            "cwd": FOLDER,
            "scratchpad_dir": SCRATCH,
            "hook_event_name": "SessionStart",
            "source": "startup",
            "model": "a-model",
        })
    }

    /// The input of `SubagentStart`, with the recorded fields.
    fn subagent_start() -> Value {
        json!({
            "session_id": SESSION,
            "transcript_path": TRANSCRIPT,
            "cwd": FOLDER,
            "scratchpad_dir": SCRATCH,
            "prompt_id": PROMPT,
            "agent_id": WORKER,
            "agent_type": "Explore",
            "hook_event_name": "SubagentStart",
        })
    }

    /// The input of `SubagentStop`, with the recorded fields.
    fn subagent_stop() -> Value {
        json!({
            "session_id": SESSION,
            "transcript_path": TRANSCRIPT,
            "cwd": FOLDER,
            "scratchpad_dir": SCRATCH,
            "prompt_id": PROMPT,
            "agent_id": WORKER,
            "agent_type": "Explore",
            "hook_event_name": "SubagentStop",
            "permission_mode": "default",
            "effort": "medium",
            "stop_hook_active": false,
            "agent_transcript_path": "~/.claude/projects/-work-shop/0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a60/subagents/agent-a3e81c0d29f4b6a71.jsonl",
            "last_assistant_message": "The search found two places to change.",
            "background_tasks": [{
                "id": "b7c1",
                "type": "agent",
                "status": "running",
                "description": "Read the notes.",
                "agent_type": "general-purpose",
            }],
            "session_crons": [],
        })
    }

    /// The input of `SessionEnd`, with the recorded fields.
    fn session_end() -> Value {
        json!({
            "session_id": SESSION,
            "transcript_path": TRANSCRIPT,
            "cwd": FOLDER,
            "scratchpad_dir": SCRATCH,
            "prompt_id": PROMPT,
            "hook_event_name": "SessionEnd",
            "reason": "prompt_input_exit",
        })
    }

    /// The input of each point that the reading reads, in the order of a session.
    fn every_point() -> [Value; 4] {
        [
            session_start(),
            subagent_start(),
            subagent_stop(),
            session_end(),
        ]
    }

    fn start() -> Timestamp {
        Timestamp::from_unix_millis(START_MS)
            .unwrap_or_else(|error| panic!("the start of the tests is a time: {error:?}"))
    }

    fn node() -> NodeId {
        NodeId::new(start(), [7; RANDOM_BYTES])
    }

    fn external(text: &str) -> ExternalId {
        ExternalId::from_reported(text)
            .unwrap_or_else(|error| panic!("{text} is an external id: {error:?}"))
    }

    /// The tree of the session of the tests, started by hand.
    fn by_hand() -> Tree {
        let declared = declaration();
        Tree::by_hand(
            &declared.harness,
            declared.session_ids,
            node(),
            &external(SESSION),
        )
    }

    /// Hive launched no session, ended none and holds the start of none.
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

    /// Hive launched no session and ended none, and holds the start of the session of the tests.
    struct Held;

    impl Known for Held {
        fn session(&self, _: &ExternalId) -> Option<Tree> {
            None
        }

        fn ended(&self, _: SessionId) -> Option<EndCause> {
            None
        }

        fn started(&self, session: SessionId) -> bool {
            session == by_hand().session
        }
    }

    /// Hive launched every session, in this tree, and ended it where `ended` says so.
    struct Launched {
        tree: Tree,
        ended: bool,
    }

    impl Known for Launched {
        fn session(&self, _: &ExternalId) -> Option<Tree> {
            Some(self.tree)
        }

        fn ended(&self, session: SessionId) -> Option<EndCause> {
            (self.ended && session == self.tree.session).then_some(EndCause::Stopped {})
        }

        fn started(&self, _: SessionId) -> bool {
            false
        }
    }

    /// A source of randomness that has none.
    struct Empty;

    impl Entropy for Empty {
        fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
            Err(NoEntropy)
        }
    }

    /// What the adapter makes of an input, at a time and with entropy of a seed.
    fn observed_at(
        input: &[u8],
        known: &dyn Known,
        at: Timestamp,
        entropy: &dyn Entropy,
    ) -> Observed {
        let clock = SimulatedClock::new(at);
        let cx = Cx::new(node(), &clock, entropy, known);
        ClaudeCode::observing()
            .observe(Input::new(&Source::Hook, input), &cx)
            .unwrap_or_else(|error| panic!("the adapter reads no hook: {error:?}"))
    }

    /// What the adapter makes of an input at the start of the tests, with entropy of the seed 7.
    fn observed(input: &Value, known: &dyn Known) -> Observed {
        let bytes = serde_json::to_vec(input)
            .unwrap_or_else(|error| panic!("an input of the tests is JSON: {error}"));
        observed_at(&bytes, known, start(), &SeededEntropy::new(7))
    }

    /// What the adapter makes of an input with no session that Hive knows.
    fn observed_input(input: &Value) -> Observed {
        observed(input, &Nothing)
    }

    /// The one event of an input, where it gave one and skipped nothing.
    fn one(observed: &Observed) -> &hive_core::event::Event {
        assert!(
            observed.skipped.is_empty(),
            "the input was skipped: {:?}",
            observed.skipped
        );
        match observed.events.as_slice() {
            [event] => event,
            events => panic!(
                "the input gave {} events, not one: {events:?}",
                events.len()
            ),
        }
    }

    /// Whether a text has the recorded form of the id of a sub-agent (the doc of `HookInput`).
    fn of_the_recorded_form(id: &str) -> bool {
        id.len() == 17
            && id.starts_with('a')
            && id
                .bytes()
                .skip(1)
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    }

    #[test]
    fn the_invented_id_of_a_worker_has_the_recorded_form() {
        assert!(
            of_the_recorded_form(WORKER),
            "{WORKER} is not `a` and 16 hexadecimal digits"
        );
        assert!(!of_the_recorded_form("a3e81c0d29f4b6a715"), "18 characters");
        assert!(!of_the_recorded_form("b3e81c0d29f4b6a71"), "no `a` first");
        assert!(!of_the_recorded_form("a3E81c0d29f4b6a71"), "a capital");
    }

    #[test]
    fn session_start_gives_the_keyed_start() {
        let observed = observed(&session_start(), &Nothing);
        let event = one(&observed);
        let tree = by_hand();
        let started = session::Started {
            harness: harness(),
            workspace: WorkspaceId::derived(node(), FOLDER),
            harness_id: Some(external(SESSION)),
        };
        assert_eq!(event.data, Data::SessionStarted(started));
        let key = EventKey {
            session: tree.session,
            kind: KindName::of::<session::Started>(),
            harness_id: external(SESSION),
        };
        assert_eq!(event.id, EventId::derived(&key));
        assert_eq!(
            (event.run, event.agent, event.session),
            (Some(tree.run), Some(tree.agent), Some(tree.session))
        );
        assert_eq!(
            (&event.source, event.at, event.node),
            (&Source::Hook, start(), node())
        );
        assert_eq!(event.actor, None);
    }

    #[test]
    fn a_second_session_start_gives_the_same_id() {
        let first = observed(&session_start(), &Nothing);
        let mut resumed = session_start();
        resumed["source"] = json!("resume");
        let bytes = serde_json::to_vec(&resumed)
            .unwrap_or_else(|error| panic!("an input of the tests is JSON: {error}"));
        let later = Timestamp::from_unix_millis(START_MS + 3_600_000)
            .unwrap_or_else(|error| panic!("an hour later is a time: {error:?}"));
        let second = observed_at(&bytes, &Nothing, later, &SeededEntropy::new(8));
        let (first, second) = (one(&first), one(&second));
        assert_eq!(first.id, second.id);
        assert_ne!(first.at, second.at, "the two starts are of two times");
    }

    #[test]
    fn a_compact_start_after_a_cd_gives_nothing_where_hive_holds_the_start() {
        let mut compacted = session_start();
        compacted["source"] = json!("compact");
        compacted["cwd"] = json!(format!("{FOLDER}/app"));
        let again = observed(&compacted, &Held);
        assert!(
            again.events.is_empty() && again.skipped.is_empty(),
            "a session starts once, in the folder of its first start: {:?}, {:?}",
            again.events,
            again.skipped
        );
        let mut other = compacted.clone();
        other["session_id"] = json!("9d3e5f71-0a2b-4c6d-8e1f-2a3b4c5d6e7f");
        assert!(
            matches!(one(&observed(&other, &Held)).data, Data::SessionStarted(_)),
            "the first start of another session is written, whatever its source"
        );
    }

    #[test]
    fn subagent_start_gives_a_worker_hosted_in_the_session() {
        let observed = observed(&subagent_start(), &Nothing);
        let event = one(&observed);
        let tree = by_hand();
        let worker = AgentId::worker(tree.session, &external(WORKER));
        assert_eq!(
            (event.run, event.agent, event.session),
            (Some(tree.run), Some(worker), None)
        );
        let Data::AgentStarted(started) = &event.data else {
            panic!("SubagentStart gave {:?}", event.data);
        };
        let explore: AgentName = "explore"
            .parse()
            .unwrap_or_else(|error| panic!("explore is a name of an agent: {error:?}"));
        let reported = ReportedName::from_reported("Explore")
            .unwrap_or_else(|| panic!("Explore is a reported name"));
        assert_eq!(started.parent, Some(tree.agent));
        assert_eq!(started.name, explore);
        assert_eq!(
            started.role,
            Some(AgentRole::Reported { name: reported }),
            "the role keeps the type as the harness spelled it"
        );
        assert_eq!(started.hosting, Hosting::InSession);
        assert!(started.step.is_none() && started.template.is_none() && started.brief.is_none());
        assert_eq!(
            (&event.source, event.at, event.actor.as_ref()),
            (&Source::Hook, start(), None)
        );
        assert_eq!(started.worker, Some(the_worker()));
        assert_eq!(
            event.id,
            keyed(KindName::of::<agent::Started>(), WORKER),
            "the id is derived from the session, the kind and the worker's agent_id"
        );
    }

    /// The worker of the tests, as the harness names it: the session and its agent_id.
    fn the_worker() -> agent::Worker {
        agent::Worker {
            session: by_hand().session,
            harness_id: external(WORKER),
        }
    }

    /// The id of an event of a kind keyed by the harness's id given, in the session of the tests.
    fn keyed(kind: KindName, harness_id: &str) -> EventId {
        EventId::derived(&EventKey {
            session: by_hand().session,
            kind,
            harness_id: external(harness_id),
        })
    }

    #[test]
    fn subagent_stop_finishes_that_worker() {
        let started = observed(&subagent_start(), &Nothing);
        let finished = observed(&subagent_stop(), &Nothing);
        let (started, finished) = (one(&started), one(&finished));
        let tree = by_hand();
        assert_eq!(
            (finished.run, finished.agent, finished.session),
            (Some(tree.run), started.agent, None),
            "the end is of the worker that the start started"
        );
        assert_eq!(
            finished.data,
            Data::AgentFinished(agent::Finished {
                outcome: AgentOutcome::Done,
                worker: Some(the_worker()),
            })
        );
        assert_eq!(finished.actor, None);
        assert_eq!(
            finished.id,
            keyed(KindName::of::<agent::Finished>(), WORKER)
        );
    }

    #[test]
    fn session_end_ends_the_session() {
        let observed = observed(&session_end(), &Nothing);
        let event = one(&observed);
        let tree = by_hand();
        assert_eq!(
            (event.run, event.agent, event.session),
            (Some(tree.run), Some(tree.agent), Some(tree.session))
        );
        assert_eq!(
            event.data,
            Data::SessionEnded(session::Ended {
                cause: EndCause::Closed {},
                harness_id: Some(external(SESSION)),
            })
        );
        assert_eq!(
            event.id,
            keyed(KindName::of::<session::Ended>(), SESSION),
            "the id is derived from the session, the kind and the session's id"
        );
    }

    /// An input that a hook sends again, later and with other randomness, as a spool of the shim
    /// will (block B12), gives the events of the first time under the same ids, so that the store
    /// keeps the first and writes nothing new.
    #[test]
    fn an_input_sent_again_gives_the_same_events() {
        let later = Timestamp::from_unix_millis(START_MS + 60_000)
            .unwrap_or_else(|error| panic!("a minute later is a time: {error:?}"));
        for input in every_point() {
            let bytes = serde_json::to_vec(&input)
                .unwrap_or_else(|error| panic!("an input of the tests is JSON: {error}"));
            let first = observed_at(&bytes, &Nothing, start(), &SeededEntropy::new(7));
            let again = observed_at(&bytes, &Nothing, later, &SeededEntropy::new(8));
            let (first, again) = (one(&first), one(&again));
            assert_eq!(
                (first.id, &first.data, first.agent, first.session),
                (again.id, &again.data, again.agent, again.session),
                "{}: an input sent again is the same event. Derive its id from the harness's id in crates/hive-claude/src/hooks/mod.rs",
                input["hook_event_name"]
            );
        }
    }

    /// The tree of a session that Hive launched: a run and an agent that Hive made, and the
    /// session that the harness's id of it derives, as for every session that the harness names.
    fn launched() -> Tree {
        let at = start();
        Tree::new(
            RunId::new(at, [1; RANDOM_BYTES]),
            AgentId::new(at, [2; RANDOM_BYTES]),
            SessionId::derived(&harness(), None, &external(SESSION)),
        )
    }

    #[test]
    fn an_end_that_hive_wrote_is_not_written_again() {
        let tree = launched();
        let ended = observed(&session_end(), &Launched { tree, ended: true });
        assert!(ended.events.is_empty(), "{:?}", ended.events);
        assert!(ended.skipped.is_empty(), "{:?}", ended.skipped);
        let running = observed(&session_end(), &Launched { tree, ended: false });
        assert_eq!(one(&running).session, Some(tree.session));
    }

    #[test]
    fn a_session_that_hive_launched_keeps_the_tree_that_hive_gave_it() {
        let tree = launched();
        let known = Launched { tree, ended: false };
        for input in every_point() {
            let observed = observed(&input, &known);
            let event = one(&observed);
            assert_eq!(event.run, Some(tree.run), "{input}");
            assert!(
                event.session == Some(tree.session) || event.data.name().starts_with("agent."),
                "{input}"
            );
        }
        let worker = observed(&subagent_start(), &known);
        assert_eq!(
            one(&worker).agent,
            Some(AgentId::worker(tree.session, &external(WORKER)))
        );
    }

    #[test]
    fn a_point_not_read_yet_is_skipped_with_why() {
        let prompt = json!({
            "session_id": SESSION,
            "transcript_path": TRANSCRIPT,
            "cwd": FOLDER,
            "permission_mode": "default",
            "hook_event_name": "UserPromptSubmit",
            "prompt": "Find the two places to change.",
        });
        let observed = observed(&prompt, &Nothing);
        assert!(observed.events.is_empty(), "{:?}", observed.events);
        let point = ReportedName::from_reported("UserPromptSubmit").expect("a name");
        assert_eq!(observed.skipped, vec![Skipped::PointNotRead { point }]);
    }

    #[test]
    fn an_input_that_is_no_hook_is_skipped_with_why() {
        let entropy = SeededEntropy::new(7);
        for bytes in [
            &b"not JSON"[..],
            br#"{"hook_event_name":"SessionStart"}"#,
            br#"["SessionStart"]"#,
        ] {
            let observed = observed_at(bytes, &Nothing, start(), &entropy);
            assert!(observed.events.is_empty(), "{:?}", observed.events);
            assert_eq!(observed.skipped, vec![NOT_A_HOOK]);
            assert!(observed.warnings.is_empty(), "no input of a hook was read");
        }
    }

    #[test]
    fn an_id_that_is_no_external_id_drops_the_reading_and_is_never_cut() {
        let long = "s".repeat(ExternalId::MAX_LEN + 1);
        for (key, value, what) in [
            (
                "session_id",
                long.as_str(),
                "the harness's id of the session",
            ),
            ("session_id", "", "the harness's id of the session"),
            ("agent_id", "", "the harness's id of a sub-agent"),
        ] {
            let mut input = subagent_start();
            input[key] = json!(value);
            let observed = observed(&input, &Nothing);
            assert!(observed.events.is_empty(), "{key}: {:?}", observed.events);
            assert_eq!(observed.skipped, vec![Skipped::BadId { what }], "{key}");
        }
        let mut nowhere = session_start();
        nowhere["cwd"] = json!("");
        assert_eq!(observed(&nowhere, &Nothing).skipped, vec![NO_FOLDER]);
        if let Some(fields) = nowhere.as_object_mut() {
            fields.remove("cwd");
        }
        assert_eq!(observed(&nowhere, &Nothing).skipped, vec![NO_FOLDER]);
    }

    /// A start in a folder that no external id could hold is kept, with the workspace of its
    /// bytes: a deep folder of Cyrillic names, 312 characters once percent-encoded, a deep folder
    /// of names in CJK, and a long path of Windows.
    #[test]
    fn a_start_in_a_folder_of_any_length_and_any_script_is_kept() {
        let long = format!(r"\\?\C:\{}", r"работа\".repeat(2_000));
        for folder in [
            "/home/user/Документи/Проекти/Клиентски портал/фронтенд/компоненти",
            "/home/user/文档/项目/客户门户/前端/组件/按钮/图标/大号/深色/新版/备份/最终",
            long.as_str(),
        ] {
            let mut start = session_start();
            start["cwd"] = json!(folder);
            let observed = observed(&start, &Nothing);
            let Data::SessionStarted(started) = &one(&observed).data else {
                panic!("a start gives session.started: {:?}", observed.events);
            };
            assert_eq!(started.workspace, WorkspaceId::derived(node(), folder));
        }
    }

    #[test]
    fn a_stop_of_an_empty_type_without_a_start_ends_its_worker_all_the_same() {
        // A skill that runs forked: a SubagentStop of an empty type, no SubagentStart before it,
        // and no last message.
        let mut forked = subagent_stop();
        forked["agent_type"] = json!("");
        if let Some(fields) = forked.as_object_mut() {
            fields.remove("last_assistant_message");
        }
        let observed = observed(&forked, &Nothing);
        let event = one(&observed);
        let tree = by_hand();
        assert_eq!(
            event.agent,
            Some(AgentId::worker(tree.session, &external(WORKER)))
        );
        assert_eq!(
            event.data,
            Data::AgentFinished(agent::Finished {
                outcome: AgentOutcome::Done,
                worker: Some(the_worker()),
            })
        );
        let without = |mut input: Value| {
            if let Some(fields) = input.as_object_mut() {
                fields.remove("agent_type");
            }
            input
        };
        assert_eq!(
            one(&observed_input(&without(subagent_stop()))).data,
            event.data,
            "a stop without the key reads alike"
        );
    }

    #[test]
    fn a_start_of_a_type_that_is_no_name_of_an_agent_names_its_worker_worker() {
        for kind in [json!(""), json!("  "), json!("Code Reviewer"), Value::Null] {
            let mut input = subagent_start();
            input["agent_type"] = kind.clone();
            let observed = observed(&input, &Nothing);
            let Data::AgentStarted(started) = &one(&observed).data else {
                panic!("the start of a type {kind} starts no worker");
            };
            assert_eq!(started.name.as_str(), "worker", "{kind}");
            let reported = kind.as_str().and_then(ReportedName::from_reported);
            assert_eq!(
                started.role,
                reported.map(|name| AgentRole::Reported { name }),
                "{kind}"
            );
        }
    }

    #[test]
    fn every_id_is_derived_and_needs_no_randomness() {
        for input in every_point() {
            let bytes = serde_json::to_vec(&input)
                .unwrap_or_else(|error| panic!("an input of the tests is JSON: {error}"));
            let observed = observed_at(&bytes, &Nothing, start(), &Empty);
            assert!(one(&observed).id.is_derived(), "{input}");
        }
    }

    #[test]
    fn every_input_of_a_hook_is_observed_with_no_version_and_never_steered() {
        let mut inputs = every_point().to_vec();
        inputs.push(json!({
            "session_id": SESSION,
            "cwd": FOLDER,
            "hook_event_name": "Stop",
        }));
        for input in inputs {
            let observed = observed(&input, &Nothing);
            assert_eq!(observed.warnings, vec![Warning::NoVersion], "{input}");
            assert!(
                observed.tested.is_none() && observed.ask.is_none(),
                "{input}"
            );
        }
    }

    /// Every kind that the hooks write is keyed by its occurrence and written under its derived
    /// id, so the declaration names no source of a kind with no key and none of a keyed kind with a
    /// made id.
    #[test]
    fn the_hooks_write_only_keyed_kinds_and_the_declaration_names_no_writer() {
        let adapter = ClaudeCode::observing();
        let writers = &adapter.declaration().writers;
        for input in every_point() {
            for event in observed(&input, &Nothing).events {
                assert_eq!(
                    (event.data.keying(), event.id.is_derived()),
                    (Keying::Occurrence, true),
                    "{}",
                    event.data.name()
                );
            }
        }
        assert!(
            writers.unkeyed.is_empty() && writers.unidentified.is_empty(),
            "{writers:?}"
        );
    }

    #[test]
    fn what_the_dialect_of_the_kit_says_reads_into_the_events_of_its_points() {
        use hive_testkit::fake::claude::input_of;
        use hive_testkit::fake::script::{SCRIPT, Script, Step};

        let session = |session: &str, parent: Option<&str>| Script {
            script: SCRIPT,
            harness: crate::adapter::HARNESS.into(),
            version: None,
            session: session.into(),
            parent: parent.map(str::to_owned),
            model: "a-model".into(),
            workspace: "shop".into(),
            start_ms: START_MS,
            steps: Vec::new(),
        };
        let coordinator = session(SESSION, None);
        let worker = session("explore", Some(SESSION));
        let start = Step::Start { resumed_from: None };
        let end = Step::End { exit: 0 };
        let mut kinds = Vec::new();
        let mut agents = Vec::new();
        for (script, step) in [
            (&coordinator, &start),
            (&worker, &start),
            (&worker, &Step::Stop),
            (&worker, &end),
            (&coordinator, &Step::Stop),
            (&coordinator, &end),
        ] {
            let Some(input) = input_of(script, step) else {
                continue;
            };
            let observed = observed(&input, &Nothing);
            let event = one(&observed);
            kinds.push(event.data.name());
            agents.push(event.agent);
        }
        assert_eq!(
            kinds,
            [
                "session.started",
                "agent.started",
                "agent.finished",
                "session.ended"
            ]
        );
        let tree = by_hand();
        let worker = AgentId::worker(tree.session, &external("explore"));
        assert_eq!(
            agents,
            [
                Some(tree.agent),
                Some(worker),
                Some(worker),
                Some(tree.agent)
            ]
        );
    }

    /// Any value of JSON, up to three levels deep.
    fn json_value() -> BoxedStrategy<Value> {
        let leaf = prop_oneof![
            Just(Value::Null),
            any::<bool>().prop_map(Value::Bool),
            any::<i64>().prop_map(|number| json!(number)),
            reported_text().prop_map(Value::String),
        ];
        leaf.prop_recursive(3, 24, 4, |inner| {
            prop_oneof![
                proptest::collection::vec(inner.clone(), 0..4).prop_map(Value::Array),
                proptest::collection::btree_map("[a-z_]{1,12}", inner, 0..4)
                    .prop_map(|map| Value::Object(map.into_iter().collect())),
            ]
        })
        .boxed()
    }

    /// Keys that the reading does not take, each with any value: the fields of the page that it
    /// leaves unread among them.
    fn unknown_keys() -> BoxedStrategy<Vec<(String, Value)>> {
        let named = prop_oneof![
            proptest::sample::select(vec![
                "transcript_path",
                "scratchpad_dir",
                "prompt_id",
                "permission_mode",
                "effort",
                "source",
                "model",
                "reason",
                "stop_hook_active",
                "last_assistant_message",
                "agent_transcript_path",
                "background_tasks",
                "session_crons",
            ])
            .prop_map(str::to_owned),
            "[a-z_]{1,24}".prop_filter("a key that the reading takes", |key| {
                !READ.contains(&key.as_str())
            }),
        ];
        proptest::collection::vec((named, json_value()), 0..6).boxed()
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn a_key_the_reading_does_not_know_changes_nothing(
            point in 0..4_usize,
            keys in unknown_keys(),
        ) {
            let plain = every_point()[point].clone();
            let mut more = plain.clone();
            for (key, value) in keys {
                more[key.as_str()] = value;
            }
            // The plain input is read into its one event, so that the two are not alike for
            // being refused alike.
            let read = observed(&plain, &Nothing);
            prop_assert_eq!(read.events.len(), 1);
            prop_assert!(read.skipped.is_empty(), "{:?}", read.skipped);
            prop_assert_eq!(observed(&more, &Nothing), read);
        }
    }
}
