//! What stands open in each session, which the daemon tells an adapter that closes it where its
//! harness ends a turn (`hive_adapter::Known::standing`): the calls of tools that no end followed,
//! and the requests of permissions that no decision followed. Beside them, the ends of each turn
//! (`hive_adapter::Known::turn_ends`), with which an adapter closes a call that Hive takes after
//! the end of its turn, though the call came before that end.
//!
//! It is a projection of the log, which the hub follows beside its others, and of which the writer
//! of the store keeps a view of its own, as it keeps one of the tree (the module doc of `hub.rs`).
//! Its state depends on the set of events and never on the order in which they came, so the
//! inputs that waited in the spool count in the order of their times:
//!
//! - A call is paired with its end by the harness's id of the call, in its session, whatever their
//!   times say: an end is keyed by its call, so no end of another call has its id.
//! - A call that names no id of the harness is paired by its tool, as `tool.finished` says: of the
//!   calls of one agent and tool that name none, and the ends of that agent and tool that name
//!   none, each end in the order of their times takes the earliest open call at or before it.
//! - A request stands until a decision of the same agent and tool at or after its time. Of those
//!   decisions only the latest time of each turn counts, so the projection keeps that time alone.
//! - Each `turn.ended` of a turn is one end of it, with its agent, its time and its cause.
//!
//! The answer lists the calls and the requests of a session each in the order of their times, and
//! of two at one time in the order of their ids, and the ends of a turn alike.
//!
//! The daemon asks what stands as of the time of an input ([`Outstanding::standing_at`]): the
//! calls and the requests at or before that time, which no end or decision followed at any time.
//! An input of an end of a turn that reaches Hive after a later call of its turn, as where a hook
//! of the person's keeps the agent going and the first end waited in the spool, then closes
//! nothing of that call, which its own end or a later end of the turn closes.
//!
//! The same holds where the system's clock steps back between the `PreToolUse` of a call and the
//! end of its turn, a known limit: the end is stamped before the call, finds nothing of it at its
//! time, and closes nothing of it, and the call, which is then after the latest end of its turn,
//! stays open until its session ends.
//!
//! # What it forgets
//!
//! An end of a turn closes what stands in the turn at its time, by the closings that an adapter
//! writes beside it, so the projection keeps of a turn that ended its id and its ends while its
//! session stands, and of a session that ended the time of its end alone:
//!
//! - At an end of a turn (`turn.ended`) it drops the calls of that turn, their ends, its requests
//!   and its decisions at or before the time of the end, and keeps the end. An event of the turn
//!   at or before its latest end that comes later, as a hook that waited in the spool, is not
//!   taken: an adapter closes what such an input opens from the ends of its turn, or the hub takes
//!   the input of that end again after it (the module doc of the hub, The ends taken again),
//!   whose closings are of the same time as the end, and so not taken either. An event of the
//!   turn after its latest end is taken, since the turn went on: a harness that lets a hook keep
//!   its agent going at the end of a turn gives the turn a second end, which closes what came
//!   between the two.
//! - At an end of a session (`session.ended`) it drops what the session holds at or before the
//!   time of the end, the ends of its turns among it, and keeps that time alone, so that an event
//!   of the session at or before it, which comes later, is not taken. A session that is taken up
//!   again after its end goes on with what comes after that time, and its next end drops that.
//!
//! So what it holds grows with what stands open, with the ends of the turns of each session that
//! stands, and with one time for each ended session, and not with the calls of the log.
//!
//! One input is left open by this: an input of a session that Hive takes after the end of that
//! session, though its hook ran before that end, finds no end of its turn, and an adapter leaves
//! open the call that it opens. The daemon takes the hooks of the spool from before an end of a
//! session first (`listen.rs`), so only a hook that was still on its way, and not in the spool,
//! comes so, and a hook whose file of the spool the system did not let the daemon read until the
//! passes marked it, which an end passes over (`listen.rs`, `Drain::missed`).

use std::collections::{BTreeMap, BTreeSet};

use hive_adapter::{EndedTurn, OpenCall, OpenRequest, Standing};
use hive_core::event::{Data, Event, EventId, ReadEvent};
use hive_core::id::{AgentId, ExternalId, SessionId, TurnId};
use hive_core::spine::{TurnEnd, TurnEndCause};
use hive_core::time::Timestamp;
use hive_store::contract::{Projection, Reads, Stored};

/// Where an event stands in the order of the answer: its time, then its id.
type Point = (Timestamp, EventId);

/// What stands open in each session, as the log holds it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Outstanding {
    sessions: BTreeMap<SessionId, Held>,
    /// The time of the latest end of each session that ended (the module doc, What it forgets).
    ended: BTreeMap<SessionId, Timestamp>,
}

/// What the log holds of the calls and the requests of one session, each with its turn, and of
/// the ends of its turns.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Held {
    /// Each call, by its point.
    calls: BTreeMap<Point, OpenCall>,
    /// The harness's ids of the calls that an end names, each with the point and the turn of its
    /// end.
    ended: BTreeMap<ExternalId, (Point, TurnId)>,
    /// The ends that name no id of the harness, by their agent and their tool, each with its turn.
    unnamed: BTreeMap<(AgentId, ExternalId), BTreeMap<Point, TurnId>>,
    /// Each request, by its point.
    requests: BTreeMap<Point, OpenRequest>,
    /// The time of the latest decision of each agent and tool in each turn.
    decided: BTreeMap<(AgentId, ExternalId), BTreeMap<TurnId, Timestamp>>,
    /// The ends of each turn, by their points, with the agent whose turn each ended and its cause.
    ends: BTreeMap<TurnId, BTreeMap<Point, (AgentId, TurnEndCause)>>,
}

impl Held {
    /// Whether it holds nothing.
    fn is_empty(&self) -> bool {
        self.calls.is_empty()
            && self.ended.is_empty()
            && self.unnamed.is_empty()
            && self.requests.is_empty()
            && self.decided.is_empty()
            && self.ends.is_empty()
    }

    /// The time of the latest end of the turn `turn`, where it ended.
    fn latest_end(&self, turn: TurnId) -> Option<Timestamp> {
        self.ends
            .get(&turn)
            .and_then(|ends| ends.keys().next_back())
            .map(|(at, _)| *at)
    }

    /// Drops what it holds of the turn `turn` at or before `at`, the time of an end of it, and
    /// keeps that end.
    fn end_turn(&mut self, turn: TurnId, point: Point, end: (AgentId, TurnEndCause)) {
        let at = point.0;
        let closed = |of: TurnId, when: Timestamp| of == turn && when <= at;
        self.calls
            .retain(|(when, _), call| !closed(call.turn, *when));
        self.ended.retain(|_, ((when, _), of)| !closed(*of, *when));
        for ends in self.unnamed.values_mut() {
            ends.retain(|(when, _), of| !closed(*of, *when));
        }
        self.unnamed.retain(|_, ends| !ends.is_empty());
        self.requests
            .retain(|(when, _), request| !closed(request.turn, *when));
        for turns in self.decided.values_mut() {
            turns.retain(|of, decided| !closed(*of, *decided));
        }
        self.decided.retain(|_, turns| !turns.is_empty());
        self.ends.entry(turn).or_default().insert(point, end);
    }

    /// Drops what it holds at or before `at`, the time of an end of its session.
    fn end_session(&mut self, at: Timestamp) {
        let after = |point: &Point| point.0 > at;
        self.calls.retain(|point, _| after(point));
        self.ended.retain(|_, (point, _)| after(point));
        for ends in self.unnamed.values_mut() {
            ends.retain(|point, _| after(point));
        }
        self.unnamed.retain(|_, ends| !ends.is_empty());
        self.requests.retain(|point, _| after(point));
        for turns in self.decided.values_mut() {
            turns.retain(|_, decided| *decided > at);
        }
        self.decided.retain(|_, turns| !turns.is_empty());
        for ends in self.ends.values_mut() {
            ends.retain(|point, _| after(point));
        }
        self.ends.retain(|_, ends| !ends.is_empty());
    }
}

impl Outstanding {
    /// The calls and the requests that stand open in a session (the module doc); nothing for a
    /// session of which the log holds neither.
    pub fn standing(&self, session: SessionId) -> Standing {
        self.standing_at(session, Timestamp::MAX)
    }

    /// The calls and the requests that stand open in a session as of the time `at` (the module
    /// doc): those of [`Outstanding::standing`] whose times are at or before it.
    pub fn standing_at(&self, session: SessionId, at: Timestamp) -> Standing {
        let Some(held) = self.sessions.get(&session) else {
            return Standing::default();
        };
        let mut paired = BTreeSet::new();
        for ((agent, tool), ends) in &held.unnamed {
            let mut open = held
                .calls
                .iter()
                .filter(|(_, call)| {
                    call.harness_id.is_none() && call.agent == *agent && call.tool == *tool
                })
                .map(|(point, _)| *point)
                .peekable();
            for (at, _) in ends.keys() {
                if let Some(point) = open.next_if(|(called, _)| called <= at) {
                    paired.insert(point);
                }
            }
        }
        let calls = held
            .calls
            .iter()
            .filter(|(point, _)| point.0 <= at)
            .filter(|(point, call)| match &call.harness_id {
                Some(id) => !held.ended.contains_key(id),
                None => !paired.contains(*point),
            })
            .map(|(_, call)| call.clone())
            .collect();
        let requests = held
            .requests
            .iter()
            .filter(|((asked, _), _)| *asked <= at)
            .filter(|((asked, _), request)| {
                held.decided
                    .get(&(request.agent, request.tool.clone()))
                    .and_then(|turns| turns.values().max())
                    .is_none_or(|decided| decided < asked)
            })
            .map(|(_, request)| request.clone())
            .collect();
        Standing::new(calls, requests)
    }

    /// The ends of a turn of a session that the log holds, in the order of their times (the module
    /// doc); none for a turn that the log holds no end of, and none for a turn of a session that
    /// ended at or after them (the module doc, What it forgets).
    pub fn turn_ends(&self, session: SessionId, turn: TurnId) -> Vec<EndedTurn> {
        self.sessions
            .get(&session)
            .and_then(|held| held.ends.get(&turn))
            .map(|ends| {
                ends.iter()
                    .map(|((at, _), (agent, cause))| {
                        EndedTurn::new(
                            *agent,
                            TurnEnd {
                                at: *at,
                                cause: *cause,
                            },
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The time of the latest end of `session`, where the log holds one (the module doc, What it
    /// forgets).
    pub fn ended(&self, session: SessionId) -> Option<Timestamp> {
        self.ended.get(&session).copied()
    }

    /// Whether the projection keeps nothing of the turn `turn` of `session` but its ends, and with
    /// them its id (the module doc, What it forgets).
    #[cfg(test)]
    pub(crate) fn keeps_nothing_but_the_ends_of(&self, session: SessionId, turn: TurnId) -> bool {
        self.sessions.get(&session).is_none_or(|held| {
            !held.calls.values().any(|call| call.turn == turn)
                && !held.ended.values().any(|(_, of)| *of == turn)
                && !held
                    .unnamed
                    .values()
                    .flat_map(BTreeMap::values)
                    .any(|of| *of == turn)
                && !held.requests.values().any(|request| request.turn == turn)
                && !held.decided.values().any(|turns| turns.contains_key(&turn))
        })
    }

    /// Whether the projection keeps nothing of `session` but the time of its end (the module doc,
    /// What it forgets).
    #[cfg(test)]
    pub(crate) fn keeps_nothing_but_the_end_of(&self, session: SessionId) -> bool {
        !self.sessions.contains_key(&session) && self.ended.contains_key(&session)
    }
}

/// What an event of a turn opens: a call or a request, as [`Outstanding::standing`] lists it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Opens {
    /// A call of a tool (`tool.called`).
    Call(OpenCall),
    /// A request of a permission (`permission.requested`).
    Request(OpenRequest),
}

/// What `event` opens, where it is a call or a request that names its agent and its turn.
pub fn opens(event: &Event) -> Option<Opens> {
    let (Some(agent), Some(turn)) = (event.agent, event.turn) else {
        return None;
    };
    match &event.data {
        Data::ToolCalled(called) => Some(Opens::Call(OpenCall::new(
            called.harness_id.clone(),
            called.tool.clone(),
            agent,
            turn,
        ))),
        Data::PermissionRequested(requested) => Some(Opens::Request(OpenRequest::new(
            requested.tool.clone(),
            agent,
            turn,
        ))),
        _ => None,
    }
}

impl Projection for Outstanding {
    fn name(&self) -> &'static str {
        "outstanding"
    }

    fn version(&self) -> u32 {
        2
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(&[
            "tool.called",
            "tool.finished",
            "permission.requested",
            "permission.decided",
            "turn.ended",
            "session.ended",
        ])
    }

    fn apply(&mut self, stored: &Stored) {
        let ReadEvent::Read(event) = &stored.event else {
            return;
        };
        let Some(session) = event.session else {
            return;
        };
        // An event at or before the latest end of its session is of what that end forgot.
        if self.ended.get(&session).is_some_and(|end| event.at <= *end) {
            return;
        }
        if let Data::SessionEnded(_) = &event.data {
            self.ended.insert(session, event.at);
            if let Some(held) = self.sessions.get_mut(&session) {
                held.end_session(event.at);
                if held.is_empty() {
                    self.sessions.remove(&session);
                }
            }
            return;
        }
        // Each of the other kinds sits in a turn, so its event names its agent and its turn.
        let (Some(agent), Some(turn)) = (event.agent, event.turn) else {
            return;
        };
        let held = self.sessions.entry(session).or_default();
        let point = (event.at, event.id);
        if let Data::TurnEnded(ended) = &event.data {
            held.end_turn(turn, point, (agent, ended.cause));
            return;
        }
        // An event of a turn at or before its latest end is of what that end closed.
        if held.latest_end(turn).is_some_and(|end| event.at <= end) {
            return;
        }
        if let Some(opened) = opens(event) {
            match opened {
                Opens::Call(call) => {
                    held.calls.insert(point, call);
                }
                Opens::Request(request) => {
                    held.requests.insert(point, request);
                }
            }
            return;
        }
        match &event.data {
            Data::ToolFinished(finished) => match &finished.harness_id {
                Some(call) => {
                    held.ended.insert(call.clone(), (point, turn));
                }
                None => {
                    held.unnamed
                        .entry((agent, finished.tool.clone()))
                        .or_default()
                        .insert(point, turn);
                }
            },
            Data::PermissionDecided(decided) => {
                let latest = held
                    .decided
                    .entry((agent, decided.tool.clone()))
                    .or_default()
                    .entry(turn)
                    .or_insert(event.at);
                *latest = (*latest).max(event.at);
            }
            _ => {}
        }
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use hive_core::clock::Draw;
    use hive_core::event::permission::{self, PermissionVerdict};
    use hive_core::event::tool::{self, ToolOutcome};
    use hive_core::event::{
        Event, EventFields, EventKey, KindName, Source, session as ended, turn as over,
    };
    use hive_core::id::{NodeId, RANDOM_BYTES, RunId};
    use hive_core::spine::EndCause;
    use hive_core::time::Duration;
    use hive_store::contract::{MemoryStore, Store, StoreId, Writer, catch_up, rebuild};

    use super::*;

    /// Where the pairs are made.
    const PAIRED: &str = "Outstanding::standing in crates/hive/src/daemon/open.rs";

    fn time(second: u64) -> Timestamp {
        let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
        let since = Duration::from_millis(second * 1000).expect("a duration");
        start.checked_add(since).expect("a time")
    }

    fn random(of: u8, number: u8) -> [u8; RANDOM_BYTES] {
        let mut random = [0; RANDOM_BYTES];
        random[0] = of;
        random[1] = number;
        random
    }

    fn store() -> MemoryStore {
        MemoryStore::new(StoreId::new(Draw::given(time(0), [7; RANDOM_BYTES])))
    }

    fn session(number: u8) -> SessionId {
        SessionId::new(time(0), random(4, number))
    }

    /// The session's own agent, or a worker beside it.
    fn agent(number: u8) -> AgentId {
        AgentId::new(time(0), random(3, number))
    }

    fn turn(number: u8) -> TurnId {
        TurnId::new(time(0), random(5, number))
    }

    fn id(text: &str) -> ExternalId {
        ExternalId::from_reported(text).expect("an external id")
    }

    /// Where an event stands: its session, agent and turn.
    #[derive(Clone, Copy)]
    struct In {
        session: SessionId,
        agent: AgentId,
        turn: TurnId,
    }

    /// The own agent of session 1, in its turn 1.
    fn first() -> In {
        In {
            session: session(1),
            agent: agent(1),
            turn: turn(1),
        }
    }

    /// The texts of events of calls and requests, as `hive-core` writes them.
    #[derive(Default)]
    struct Log {
        made: u8,
        texts: Vec<String>,
    }

    impl Log {
        /// An event at a second after the start of the tests in the turn of `at`, keyed by the
        /// harness's id of its call under its kind where it names one.
        fn push(
            &mut self,
            second: u64,
            at: In,
            key: Option<(ExternalId, KindName)>,
            data: Data,
        ) -> &mut Self {
            self.push_in(second, at, Some(at.turn), key, data)
        }

        /// An event as [`Log::push`] writes one, in the turn `turn`, or in none.
        fn push_in(
            &mut self,
            second: u64,
            at: In,
            turn: Option<TurnId>,
            key: Option<(ExternalId, KindName)>,
            data: Data,
        ) -> &mut Self {
            self.made += 1;
            let id = key.map_or_else(
                || EventId::new(time(second), random(7, self.made)),
                |(harness_id, kind)| {
                    EventId::derived(&EventKey {
                        session: at.session,
                        kind,
                        harness_id,
                    })
                },
            );
            let fields = EventFields {
                id,
                at: time(second),
                node: NodeId::new(time(0), random(1, 1)),
                source: Source::Hook,
                run: Some(RunId::new(time(0), random(2, 1))),
                agent: Some(at.agent),
                session: Some(at.session),
                turn,
                actor: None,
                data,
            };
            let event = Event::new(fields).expect("the event keeps the rules of its kind");
            self.texts
                .push(serde_json::to_string(&event).expect("an event is written as JSON"));
            self
        }

        fn call(&mut self, second: u64, at: In, tool: &str, call: Option<&str>) -> &mut Self {
            let harness_id = call.map(id);
            let data = tool::Called {
                harness_id: harness_id.clone(),
                tool: id(tool),
                class: None,
            };
            let key = harness_id.map(|call| (call, KindName::of::<tool::Called>()));
            self.push(second, at, key, data.into())
        }

        fn end(&mut self, second: u64, at: In, tool: &str, call: Option<&str>) -> &mut Self {
            let harness_id = call.map(id);
            let data = tool::Finished {
                harness_id: harness_id.clone(),
                tool: id(tool),
                outcome: ToolOutcome::Ok,
            };
            let key = harness_id.map(|call| (call, KindName::of::<tool::Finished>()));
            self.push(second, at, key, data.into())
        }

        fn request(&mut self, second: u64, at: In, tool: &str) -> &mut Self {
            let data = permission::Requested {
                harness_id: None,
                tool: id(tool),
                class: None,
            };
            self.push(second, at, None, data.into())
        }

        fn decision(&mut self, second: u64, at: In, tool: &str) -> &mut Self {
            let data = permission::Decided {
                harness_id: None,
                tool: id(tool),
                verdict: PermissionVerdict::Allow,
            };
            self.push(second, at, None, data.into())
        }

        /// The end of the turn of `at`, as its harness ended it.
        fn turn_end(&mut self, second: u64, at: In) -> &mut Self {
            self.turn_end_as(second, at, TurnEndCause::Finished {})
        }

        /// The end of the turn of `at`, for `cause`.
        fn turn_end_as(&mut self, second: u64, at: In, cause: TurnEndCause) -> &mut Self {
            self.push(second, at, None, over::Ended { cause }.into())
        }

        /// The end of the session of `at`, closed.
        fn session_end(&mut self, second: u64, at: In) -> &mut Self {
            let data = ended::Ended {
                cause: EndCause::Closed {},
                harness_id: None,
            };
            self.push_in(second, at, None, None, data.into())
        }
    }

    /// The projection of a store that took the texts in one batch.
    fn open_of(texts: &[String]) -> Outstanding {
        let mut store = store();
        store
            .append(texts.to_vec())
            .expect("the store takes the events");
        let mut open = Outstanding::default();
        rebuild(&mut open, &store.reader()).expect("the store reads");
        open
    }

    /// The calls that stand in a session, by the harness's id of each, or by its tool.
    fn calls(open: &Outstanding, session: SessionId) -> Vec<String> {
        open.standing(session)
            .calls
            .iter()
            .map(|call| {
                call.harness_id.as_ref().map_or_else(
                    || format!("({})", call.tool.as_str()),
                    |id| id.as_str().to_owned(),
                )
            })
            .collect()
    }

    /// The tools of the requests that stand in a session.
    fn requests(open: &Outstanding, session: SessionId) -> Vec<String> {
        open.standing(session)
            .requests
            .iter()
            .map(|request| request.tool.as_str().to_owned())
            .collect()
    }

    /// The projection is the same whatever the order in which the texts came and however the
    /// store took them, kept up across each cut as rebuilt.
    fn same_in_every_order(texts: &[String]) {
        let whole = open_of(texts);
        for cut in 0..texts.len() {
            let mut turned = texts[cut..].to_vec();
            turned.extend_from_slice(&texts[..cut]);
            let reversed: Vec<String> = turned.iter().rev().cloned().collect();
            for order in [turned, reversed] {
                let mut store = store();
                let mut open = Outstanding::default();
                let mut at = None;
                for half in [&order[..cut], &order[cut..]] {
                    store
                        .append(half.to_vec())
                        .expect("the store takes the events");
                    at = catch_up(&mut open, &store.reader(), at.as_ref()).expect("it catches up");
                }
                assert_eq!(
                    open, whole,
                    "the order of arrival changes nothing: {PAIRED}"
                );
            }
        }
    }

    /// A call stands until its end, whichever of the two came first and whatever their times
    /// say, and the answer names its harness's id, tool, agent and turn. Another session, or one
    /// the log names nowhere, has nothing standing.
    #[test]
    fn a_call_stands_until_its_end_in_whatever_order_they_came() {
        let worker = In {
            agent: agent(2),
            ..first()
        };
        let other = In {
            session: session(2),
            ..first()
        };
        let mut log = Log::default();
        log.call(1, first(), "Read", Some("toolu_01"))
            .call(2, first(), "Bash", Some("toolu_02"))
            .call(3, worker, "Glob", Some("toolu_03"))
            .end(4, first(), "Read", Some("toolu_01"))
            .end(1, other, "Edit", Some("toolu_04"))
            .call(5, other, "Edit", Some("toolu_04"));
        let open = open_of(&log.texts);
        assert_eq!(
            open.standing(session(1)).calls,
            [
                OpenCall::new(Some(id("toolu_02")), id("Bash"), agent(1), turn(1)),
                OpenCall::new(Some(id("toolu_03")), id("Glob"), agent(2), turn(1)),
            ],
            "the calls that no end names, a worker's among them: {PAIRED}"
        );
        assert!(
            open.standing(session(2)).is_empty(),
            "an end written before its call ends it: {PAIRED}"
        );
        assert!(open.standing(session(3)).is_empty());
        same_in_every_order(&log.texts);
    }

    /// A call that names no id of the harness is paired with an end of its agent and tool that
    /// names none, the earliest open call at or before the end first; an end before every call
    /// of its tool pairs none.
    #[test]
    fn a_call_that_names_no_id_is_paired_by_its_tool() {
        let worker = In {
            agent: agent(2),
            ..first()
        };
        let mut log = Log::default();
        log.end(0, first(), "Read", None)
            .call(1, first(), "Read", None)
            .call(3, first(), "Read", None)
            .call(4, worker, "Read", None)
            .call(5, first(), "Glob", None)
            .end(6, first(), "Read", None)
            .call(7, first(), "Read", None);
        let open = open_of(&log.texts);
        let standing = open.standing(session(1)).calls;
        assert_eq!(
            calls(&open, session(1)),
            ["(Read)", "(Read)", "(Glob)", "(Read)"],
            "{PAIRED}"
        );
        assert_eq!(
            standing.iter().map(|call| call.agent).collect::<Vec<_>>(),
            [agent(1), agent(2), agent(1), agent(1)],
            "the call at 1 ended, and the worker's call stands: {PAIRED}"
        );
        same_in_every_order(&log.texts);
    }

    /// A request stands until a decision of its agent and tool at or after its time: not one of
    /// another tool, not one of another agent, and not one before it. A request asked again after
    /// a decision stands again.
    #[test]
    fn a_request_stands_until_a_decision_of_its_agent_and_tool_follows_it() {
        let worker = In {
            agent: agent(2),
            ..first()
        };
        let mut log = Log::default();
        log.decision(1, first(), "Bash")
            .request(2, first(), "Bash")
            .decision(3, first(), "Write")
            .decision(4, worker, "Bash")
            .request(5, first(), "Write");
        assert_eq!(
            requests(&open_of(&log.texts), session(1)),
            ["Bash", "Write"]
        );
        log.decision(5, first(), "Bash");
        assert_eq!(
            requests(&open_of(&log.texts), session(1)),
            ["Write"],
            "a decision answers the requests of its tool before it: {PAIRED}"
        );
        log.decision(5, first(), "Write");
        assert!(
            requests(&open_of(&log.texts), session(1)).is_empty(),
            "a decision at the time of its request answers it: {PAIRED}"
        );
        log.request(6, first(), "Bash");
        assert_eq!(requests(&open_of(&log.texts), session(1)), ["Bash"]);
        assert_eq!(
            open_of(&log.texts).standing(session(1)).requests,
            [OpenRequest::new(id("Bash"), agent(1), turn(1))]
        );
        same_in_every_order(&log.texts);
    }

    /// Each end of a turn is answered with its agent, its time and its cause, in the order of
    /// their times, whatever the order in which they came; a turn that the log holds no end of,
    /// and a session that it names nowhere, have none. The ends drop the call of their turn from
    /// before them, which the closings that the adapter writes beside them close, and leave a call
    /// of another turn standing.
    #[test]
    fn the_ends_of_a_turn_are_answered_in_the_order_of_their_times() {
        let worker = In {
            agent: agent(2),
            ..first()
        };
        let next = In {
            turn: turn(2),
            ..first()
        };
        let mut log = Log::default();
        log.call(1, first(), "Bash", Some("toolu_01"))
            .call(2, next, "Read", Some("toolu_02"))
            .turn_end_as(9, first(), TurnEndCause::Interrupted {})
            .turn_end_as(4, first(), TurnEndCause::Finished {})
            .turn_end_as(6, worker, TurnEndCause::Finished {});
        let open = open_of(&log.texts);
        let end = |agent: AgentId, second: u64, cause: TurnEndCause| {
            EndedTurn::new(
                agent,
                TurnEnd {
                    at: time(second),
                    cause,
                },
            )
        };
        assert_eq!(
            open.turn_ends(session(1), turn(1)),
            [
                end(agent(1), 4, TurnEndCause::Finished {}),
                end(agent(2), 6, TurnEndCause::Finished {}),
                end(agent(1), 9, TurnEndCause::Interrupted {}),
            ],
            "{PAIRED}"
        );
        assert!(open.turn_ends(session(1), next.turn).is_empty());
        assert!(open.turn_ends(session(2), turn(1)).is_empty());
        assert_eq!(calls(&open, session(1)), ["toolu_02"]);
        same_in_every_order(&log.texts);
    }

    /// The answer lists the calls and the requests in the order of their times, whatever the order
    /// in which they came.
    #[test]
    fn the_answer_is_in_the_order_of_the_times() {
        let mut log = Log::default();
        log.call(5, first(), "Bash", Some("toolu_05"))
            .call(2, first(), "Bash", Some("toolu_02"))
            .call(8, first(), "Read", Some("toolu_08"))
            .request(9, first(), "Read")
            .request(6, first(), "Bash");
        let open = open_of(&log.texts);
        assert_eq!(
            calls(&open, session(1)),
            ["toolu_02", "toolu_05", "toolu_08"]
        );
        assert_eq!(requests(&open, session(1)), ["Bash", "Read"]);
        same_in_every_order(&log.texts);
    }

    /// What stands as of a time holds the calls and the requests at or before it alone, and an end
    /// or a decision after it closes what it pairs with all the same.
    #[test]
    fn what_stands_as_of_a_time_is_what_came_at_or_before_it() {
        let mut log = Log::default();
        log.call(1, first(), "Read", Some("toolu_01"))
            .request(2, first(), "Bash")
            .call(3, first(), "Bash", Some("toolu_02"))
            .request(4, first(), "Write")
            .end(5, first(), "Read", Some("toolu_01"))
            .decision(6, first(), "Write");
        let open = open_of(&log.texts);
        let as_of = |second: u64| {
            let standing = open.standing_at(session(1), time(second));
            let calls: Vec<String> = standing
                .calls
                .iter()
                .filter_map(|call| call.harness_id.as_ref().map(|id| id.as_str().to_owned()))
                .collect();
            let requests: Vec<String> = standing
                .requests
                .iter()
                .map(|request| request.tool.as_str().to_owned())
                .collect();
            (calls, requests)
        };
        let none: Vec<String> = Vec::new();
        assert_eq!(
            as_of(0),
            (none.clone(), none.clone()),
            "nothing came at or before the start: {PAIRED}"
        );
        assert_eq!(
            as_of(2),
            (none, vec!["Bash".to_owned()]),
            "the call at 1 ended later, and the call at 3 came after the time: {PAIRED}"
        );
        assert_eq!(
            as_of(4),
            (vec!["toolu_02".to_owned()], vec!["Bash".to_owned()]),
            "the request at 4 has a decision later: {PAIRED}"
        );
        assert_eq!(
            open.standing_at(session(1), time(9)),
            open.standing(session(1))
        );
        assert!(open.standing_at(session(2), time(9)).is_empty());
    }

    /// An end of a turn drops the calls, their ends, the requests and the decisions of that turn
    /// from before it, whatever came before it, and an event of the turn from before it that comes
    /// after it, as a hook that waited in the spool, is not taken: the projection keeps nothing of
    /// an ended turn but its id and its end, while the other turn of the session stands as it did.
    #[test]
    fn an_ended_turn_leaves_nothing_but_its_id_and_its_ends() {
        let worker = In {
            agent: agent(2),
            ..first()
        };
        let second = In {
            turn: turn(2),
            ..first()
        };
        let mut log = Log::default();
        log.call(1, first(), "Read", Some("toolu_01"))
            .end(2, first(), "Read", Some("toolu_01"))
            .call(3, first(), "Bash", Some("toolu_02"))
            .call(3, worker, "Glob", None)
            .end(4, worker, "Glob", None)
            .call(4, first(), "Grep", None)
            .request(5, first(), "Bash")
            .decision(5, first(), "Write")
            .call(7, second, "Edit", Some("toolu_03"))
            .request(7, second, "Edit");
        let before = open_of(&log.texts);
        assert_eq!(
            calls(&before, session(1)),
            ["toolu_02", "(Grep)", "toolu_03"]
        );
        log.turn_end(6, first());
        let open = open_of(&log.texts);
        assert!(
            open.keeps_nothing_but_the_ends_of(session(1), turn(1)),
            "the turn that ended is dropped but for its end: {open:#?}"
        );
        let end = TurnEnd {
            at: time(6),
            cause: TurnEndCause::Finished {},
        };
        assert_eq!(
            open.turn_ends(session(1), turn(1)),
            [EndedTurn::new(agent(1), end)],
            "the end of the turn is kept while its session stands"
        );
        assert_eq!(calls(&open, session(1)), ["toolu_03"]);
        assert_eq!(requests(&open, session(1)), ["Edit"]);
        same_in_every_order(&log.texts);
        log.call(5, first(), "Write", Some("toolu_04"))
            .request(5, first(), "Write")
            .end(5, first(), "Bash", Some("toolu_02"));
        let late = open_of(&log.texts);
        assert_eq!(
            late, open,
            "an event of the ended turn that comes after its end is not taken"
        );
        same_in_every_order(&log.texts);
    }

    /// An end of a session drops what the session held at or before it, the ends of its turns
    /// among it, and keeps the time of the end alone. An event of the session at or before that
    /// time that comes later is not taken, and one after it, as of the session taken up again,
    /// stands until the next end, in whatever turn it is. Another session stands as it did.
    #[test]
    fn an_ended_session_leaves_nothing_but_the_time_of_its_end() {
        let earlier = In {
            turn: turn(2),
            ..first()
        };
        let resumed = In {
            turn: turn(3),
            ..first()
        };
        let other = In {
            session: session(2),
            ..first()
        };
        let mut log = Log::default();
        log.call(1, first(), "Read", Some("toolu_01"))
            .request(2, first(), "Bash")
            .turn_end(3, earlier)
            .call(4, other, "Read", Some("toolu_09"))
            .session_end(5, first());
        let open = open_of(&log.texts);
        assert!(
            open.keeps_nothing_but_the_end_of(session(1)),
            "the session that ended is dropped whole: {open:#?}"
        );
        assert!(
            open.turn_ends(session(1), earlier.turn).is_empty(),
            "the end of a turn goes with the end of its session"
        );
        assert_eq!(calls(&open, session(2)), ["toolu_09"]);
        same_in_every_order(&log.texts);
        log.call(4, first(), "Bash", Some("toolu_05"))
            .turn_end(5, first());
        assert_eq!(
            open_of(&log.texts),
            open,
            "an event of the session at or before its end that comes later is not taken"
        );
        same_in_every_order(&log.texts);
        log.call(6, resumed, "Edit", Some("toolu_06"))
            .call(7, earlier, "Glob", Some("toolu_07"));
        let again = open_of(&log.texts);
        assert_eq!(
            calls(&again, session(1)),
            ["toolu_06", "toolu_07"],
            "a call of the session taken up again stands, and so does one after the end of the \
             session in a turn that ended before it"
        );
        same_in_every_order(&log.texts);
        log.session_end(8, resumed);
        assert!(open_of(&log.texts).keeps_nothing_but_the_end_of(session(1)));
        same_in_every_order(&log.texts);
    }

    /// A turn that goes on after an end, as where a hook of the person's keeps its agent going at
    /// the end of a turn, keeps what comes after its latest end until its next end, which drops
    /// that in turn and is kept beside the first. An event of the turn at or before its latest end
    /// that comes later is not taken, whichever of its ends it came before.
    #[test]
    fn a_turn_that_goes_on_after_its_end_keeps_what_comes_after_it() {
        let mut log = Log::default();
        log.call(1, first(), "Read", Some("toolu_01"))
            .turn_end(3, first())
            .call(4, first(), "Bash", Some("toolu_02"))
            .request(4, first(), "Bash")
            .call(2, first(), "Glob", Some("toolu_00"));
        let open = open_of(&log.texts);
        assert_eq!(
            calls(&open, session(1)),
            ["toolu_02"],
            "the call after the end stands, and the call from before it is not taken"
        );
        assert_eq!(requests(&open, session(1)), ["Bash"]);
        same_in_every_order(&log.texts);
        log.turn_end_as(6, first(), TurnEndCause::Interrupted {})
            .call(5, first(), "Edit", Some("toolu_03"));
        let open = open_of(&log.texts);
        assert!(
            open.keeps_nothing_but_the_ends_of(session(1), turn(1)),
            "the second end drops what came between the two: {open:#?}"
        );
        let ends: Vec<_> = open
            .turn_ends(session(1), turn(1))
            .into_iter()
            .map(|ended| (ended.end.at, ended.end.cause))
            .collect();
        assert_eq!(
            ends,
            [
                (time(3), TurnEndCause::Finished {}),
                (time(6), TurnEndCause::Interrupted {}),
            ]
        );
        same_in_every_order(&log.texts);
    }
}
