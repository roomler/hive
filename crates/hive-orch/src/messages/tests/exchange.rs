//! Two agents do not talk on for ever with nobody else in it.

use std::collections::BTreeMap;

use hive_core::actor::Actor;
use hive_core::event::agent::MessageType;
use hive_core::event::{
    Data, Event, EventFields, EventId, KindName, ReportKey, Source, needs, session, task, turn,
};
use hive_core::id::{
    AgentId, ExternalId, NodeId, PersonId, RANDOM_BYTES, RunId, SessionId, TurnId,
};
use hive_core::needs::{NeedsYouId, NeedsYouKind, RaisedItem, RaisedItemFields};
use hive_core::strategy::config;
use hive_core::task::{
    Checker, ChecklistItemId, ChecklistItemSpec, Evidence, ExitStatus, TaskId, TaskStatus,
};
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::suite::check_order_of_arrival;
use hive_store::contract::{MemoryStore, Position, Store, Writer, catch_up};
use hive_store::projections::tasks::{Lead, Tasks};
use proptest::prelude::*;

use super::super::*;
use super::{agent, agent_id, delivery::store, random, start, words};

const LEAD: u8 = 1;
const WORKER: u8 = 2;
const OTHER: u8 = 3;
/// One that the worker started.
const BELOW: u8 = 4;
/// One of which the log does not say who started it.
const UNKNOWN: u8 = 0;

/// A run whose agents talk, with its log and what the daemon reads from it.
struct Log {
    /// The agent that started each agent. One that is not named was started by the lead.
    parents: BTreeMap<u8, u8>,
    /// The clock, in milliseconds since the start.
    clock: i64,
    written: u64,
    texts: Vec<String>,
    store: MemoryStore,
    at: Option<Position>,
    messages: Messages,
    tasks: Tasks,
}

impl Log {
    fn new() -> Self {
        Self {
            parents: BTreeMap::new(),
            clock: 0,
            written: 0,
            texts: Vec::new(),
            store: store(),
            at: None,
            messages: Messages::default(),
            tasks: Tasks::default(),
        }
    }

    /// The time of the clock, which goes on by a second each time.
    fn now(&mut self) -> Timestamp {
        self.clock += 1_000;
        Timestamp::from_unix_millis(start().unix_millis() + self.clock).unwrap()
    }

    fn write(&mut self, agent: u8, actor: Option<Actor>, data: Data) -> EventId {
        let at = self.now();
        self.write_at(at, agent, actor, data)
    }

    fn write_at(&mut self, at: Timestamp, agent: u8, actor: Option<Actor>, data: Data) -> EventId {
        self.written += 1;
        let mut id = [0; RANDOM_BYTES];
        id[0] = 7;
        id[1..9].copy_from_slice(&self.written.to_be_bytes());
        let in_session = matches!(
            data,
            Data::SessionPrompted(_) | Data::SessionPromptReached(_) | Data::TurnReported(_)
        );
        let of_turn = matches!(data, Data::TurnReported(_));
        let mut fields = EventFields {
            id: EventId::new(at, id),
            at,
            node: NodeId::new(start(), random(6, 1)),
            source: Source::Hive,
            run: Some(run()),
            agent: Some(agent_id(agent)),
            session: in_session.then(|| session_of(agent)),
            turn: of_turn.then(|| TurnId::new(start(), random(4, agent))),
            actor,
            data,
        };
        // An event that names an id of the harness has the id of its occurrence, and a report that of
        // what it is about.
        if let Some(key) = fields.key() {
            fields.id = EventId::derived(&key);
        }
        if let Data::TurnReported(reported) = &fields.data {
            fields.source = Source::Hook;
            fields.id = EventId::reported(&ReportKey {
                about: reported.about,
                kind: KindName::of::<turn::Reported>(),
                source: Source::Hook,
            });
        }
        let event = Event::new(fields).unwrap();
        let text = serde_json::to_string(&event).unwrap();
        self.texts.push(text.clone());
        self.store.append(vec![text]).unwrap();
        let reader = self.store.reader();
        catch_up(&mut self.tasks, &reader, self.at.as_ref()).unwrap();
        self.at = catch_up(&mut self.messages, &reader, self.at.as_ref()).unwrap();
        event.id
    }

    /// The agent that started an agent, where one did.
    fn parent(&self, number: u8) -> Option<u8> {
        let parent = self.parents.get(&number).copied().unwrap_or(LEAD);
        (number != LEAD).then_some(parent)
    }

    fn exchange(&self, from: u8, to: u8) -> Exchange {
        let lead = |agent: AgentId| {
            let lead = (1..=u8::MAX).find(|number| agent_id(*number) == agent);
            lead.map_or(Lead::Unknown, |number| {
                let parent = self.parent(number).map(agent_id);
                parent.map_or(Lead::Nobody, Lead::Agent)
            })
        };
        let proved = (self.tasks).proved(run(), [agent_id(from), agent_id(to)], lead);
        let clock = Timestamp::from_unix_millis(start().unix_millis() + self.clock).unwrap();
        (self.messages).exchange(agent_id(from), &receiver(to), proved, clock)
    }

    /// Sends a message where the rules let it go.
    fn say(&mut self, from: u8, to: u8, message: MessageType) -> Result<EventId, Refusal> {
        let named = |number: u8| {
            let name = format!("agent-{number}");
            agent(number, &name, self.parent(number))
        };
        let (from_agent, to_agent) = (named(from), named(to));
        let way = To {
            agent: &to_agent,
            signs: true,
            exchange: self.exchange(from, to),
        };
        let clock = self.now();
        let bounds = Bounds::default();
        let (at, sent) = send(&from_agent, &way, message, words(), &bounds, clock)?;
        assert!(way.exchange.last.is_none_or(|last| at > last));
        Ok(self.write_at(at, from, None, sent.into()))
    }

    /// Hands every message that waits for an agent over, and the agent takes each in.
    fn deliver(&mut self, to: u8) -> Vec<EventId> {
        let mut came = Vec::new();
        while let Some(due) = self.messages.due(&receiver(to), start()) {
            let harness_id = due.message.prompt;
            let from = Actor::Agent {
                agent: due.message.from,
            };
            let prompted = session::Prompted::new(Some(harness_id.clone()), words().unwrap());
            self.write(to, Some(from), prompted.into());
            let reached = session::PromptReached { harness_id };
            self.write(to, None, reached.into());
            came.push(due.message.id);
        }
        came
    }

    /// The worker asks and the lead answers, each message delivered, until one of them is refused.
    fn talk(&mut self) -> (usize, Refusal) {
        for said in 0..1_000 {
            let (from, to, message) = if said % 2 == 0 {
                (WORKER, LEAD, MessageType::Question)
            } else {
                (LEAD, WORKER, MessageType::Answer)
            };
            if let Err(refusal) = self.say(from, to, message) {
                return (said, refusal);
            }
            self.deliver(to);
        }
        panic!("the talk ends");
    }
}

fn run() -> RunId {
    RunId::new(start(), random(1, 1))
}

fn session_of(agent: u8) -> SessionId {
    SessionId::new(start(), random(3, agent))
}

fn receiver(agent: u8) -> Receiver {
    Receiver {
        agent: agent_id(agent),
        signs: true,
        watched: start(),
        stands: Stands::Idle {
            session: session_of(agent),
            since: start(),
        },
    }
}

fn person() -> Option<Actor> {
    let person = PersonId::new(start(), random(8, 1));
    Some(Actor::Person { person })
}

fn by(number: u8) -> Option<Actor> {
    let agent = agent_id(number);
    Some(Actor::Agent { agent })
}

fn prompt() -> Data {
    session::Prompted::new(None, words().unwrap()).into()
}

/// A prompt of the person under an id as Hive draws one for each prompt that it sends.
fn prompt_of_hive() -> Data {
    let id = ExternalId::from_reported("6f1d3c52-8a0b-4e7d-9c11-2b5a7e90d3f4").unwrap();
    session::Prompted::new(Some(id), words().unwrap()).into()
}

/// The report of a turn that somebody prompted in the harness itself.
fn typed(number: u8) -> Data {
    let about = EventId::new(start(), random(10, number));
    let on = turn::ReportOn::Started {};
    turn::Reported { about, on }.into()
}

/// An item for the person under an id.
fn raised(id: NeedsYouId) -> Data {
    let item = RaisedItem::new(RaisedItemFields {
        id,
        kind: NeedsYouKind::Question {},
        question: words().unwrap(),
        options: Vec::new(),
        recommended: None,
        deadline: None,
    });
    item.unwrap().into()
}

/// The task of an agent.
fn task_of(owner: u8) -> TaskId {
    TaskId::new(start(), random(4, owner))
}

fn moved(owner: u8, checklist: Option<Vec<ChecklistItemSpec>>) -> Data {
    let updated = task::Updated {
        task: task_of(owner),
        status: TaskStatus::Doing,
        owner: Some(agent_id(owner)),
        checklist,
    };
    updated.into()
}

fn line_id(number: u8) -> ChecklistItemId {
    ChecklistItemId::new(start(), random(5, number))
}

fn line(number: u8, by: Checker) -> ChecklistItemSpec {
    ChecklistItemSpec {
        id: line_id(number),
        text: words().unwrap(),
        by,
    }
}

/// The lines of a task: of a script, of a verifier, of the person and of the owner.
fn lines() -> Vec<ChecklistItemSpec> {
    let command = words().unwrap();
    let role = "reviewer".parse().unwrap();
    vec![
        line(1, Checker::Script { command }),
        line(2, Checker::Verifier { role }),
        line(3, Checker::Person {}),
        line(4, Checker::Agent {}),
    ]
}

/// A task that somebody made for an agent.
fn made(owner: u8) -> Data {
    let created = task::Created {
        id: task_of(owner),
        title: words(),
        description: None,
        owner: Some(agent_id(owner)),
        checklist: lines(),
        ticket: None,
        harness_id: None,
    };
    created.into()
}

fn ticked(owner: u8, line: u8, evidence: Evidence) -> Data {
    let checked = task::ItemChecked {
        task: task_of(owner),
        item: line_id(line),
        evidence,
    };
    checked.into()
}

fn passed() -> Evidence {
    Evidence::Script {
        exit: ExitStatus::Code { code: 0 },
        took: Duration::from_millis(1_200).unwrap(),
        output: None,
    }
}

fn reviewed() -> Evidence {
    let review = words().unwrap();
    Evidence::Verifier { review }
}

fn own() -> Evidence {
    Evidence::Agent {
        commit: None,
        workspace: None,
    }
}

/// A question and its answer go to and fro ten times and no more, until the pair is freed by what
/// neither of the two can make. What they do themselves frees them not, nor does what names no actor,
/// a rule, a third agent, a verifier that stands below the one whose task it is, or a change of a task by
/// anybody.
#[test]
fn a_pair_of_agents_talks_until_its_bound() {
    let mut log = Log::new();
    log.parents.insert(BELOW, WORKER);
    // The lead owns a task that the person gave it, and the others have theirs from the lead.
    log.write(LEAD, person(), made(LEAD));
    for owner in [WORKER, OTHER] {
        log.write(owner, by(LEAD), made(owner));
    }
    // A script and a verifier of lines that the worker wrote into its own task.
    let command = words().unwrap();
    let role: hive_core::name::RoleName = "reviewer".parse().unwrap();
    let mut longer = lines();
    longer.push(line(5, Checker::Script { command }));
    longer.push(line(6, Checker::Verifier { role: role.clone() }));
    // And three of verifiers that the lead wrote into it.
    let mut given = lines();
    for number in [7, 8, 9] {
        let role = role.clone();
        given.push(line(number, Checker::Verifier { role }));
    }
    let refused = (10, Refusal::TooMany(10));
    assert_eq!(log.talk(), refused);
    let first = log.exchange(LEAD, WORKER);
    assert_eq!((first.sent.len(), first.since), (10, None));
    assert_eq!(
        first.sent,
        log.exchange(WORKER, LEAD).sent,
        "the pair is one, whoever sends"
    );
    let rule = Actor::Rule {
        rule: "keep-on".parse().unwrap(),
        project: None,
    };
    let list = task::Updated {
        task: TaskId::derived(session_of(WORKER), &ExternalId::from_reported("3").unwrap()),
        status: TaskStatus::Doing,
        owner: Some(agent_id(WORKER)),
        checklist: None,
    };
    for (to, actor, data) in [
        (WORKER, by(LEAD), prompt()),
        (WORKER, by(OTHER), prompt()),
        (WORKER, None, prompt()),
        (WORKER, Some(rule), prompt()),
        (OTHER, person(), prompt()),
        (WORKER, None, list.into()),
        (WORKER, by(WORKER), moved(WORKER, Some(longer))),
        (WORKER, by(LEAD), moved(WORKER, Some(given))),
        (WORKER, by(OTHER), moved(WORKER, None)),
        (WORKER, person(), moved(WORKER, None)),
        (WORKER, by(WORKER), ticked(WORKER, 4, own())),
        (WORKER, by(LEAD), ticked(WORKER, 2, reviewed())),
        // Its own, one of another agent below the lead, and one of which nobody knows who started it.
        (WORKER, by(BELOW), ticked(WORKER, 7, reviewed())),
        (LEAD, by(OTHER), ticked(LEAD, 2, reviewed())),
        (WORKER, by(UNKNOWN), ticked(WORKER, 9, reviewed())),
        (WORKER, None, ticked(WORKER, 5, passed())),
        (WORKER, by(OTHER), ticked(WORKER, 6, reviewed())),
        (WORKER, by(LEAD), typed(1)),
        (OTHER, None, ticked(OTHER, 1, passed())),
        (OTHER, person(), ticked(OTHER, 3, Evidence::Person {})),
    ] {
        let what = format!("{actor:?} {data:?}");
        log.write(to, actor, data);
        assert_eq!(log.talk().0, 0, "nothing that frees the pair: {what}");
    }
    assert!(log.say(OTHER, LEAD, MessageType::Milestone).is_ok());
    assert_eq!(log.talk().0, 0, "nor does a message of another agent");

    let item = NeedsYouId::new(start(), random(9, 1));
    let answered = needs::Answered::new(item, Some(0), None);
    let mut since = None;
    for (to, actor, data) in [
        (WORKER, person(), prompt()),
        (WORKER, person(), prompt_of_hive()),
        (LEAD, person(), typed(2)),
        (LEAD, person(), answered.into()),
        (WORKER, None, ticked(WORKER, 1, passed())),
        // The lead started this one for the work of its worker.
        (WORKER, by(OTHER), ticked(WORKER, 8, reviewed())),
        (WORKER, person(), ticked(WORKER, 3, Evidence::Person {})),
        (WORKER, person(), ticked(WORKER, 3, Evidence::Person {})),
    ] {
        let what = format!("{actor:?} {data:?}");
        log.write(to, actor, data);
        let exchange = log.exchange(LEAD, WORKER);
        assert_eq!(exchange.sent, [], "{what}");
        assert!(exchange.since > since, "what freed it last: {what}");
        since = exchange.since;
        assert_eq!(log.talk(), refused, "after {what}");
    }
    for (to, actor, data) in [
        (WORKER, None, ticked(WORKER, 1, passed())),
        (WORKER, by(OTHER), ticked(WORKER, 8, reviewed())),
    ] {
        log.write(to, actor, data);
        assert_eq!(log.talk().0, 0, "a line that ticks again frees nobody");
    }
    let texts = log.texts;
    check_order_of_arrival(store, Messages::default, Messages::clone, &texts);
}

/// The person is asked about a closed pair once for each time that it was freed, whichever of the two is
/// refused, and once more at the ceiling. Their answer to the one that was refused frees the pair.
#[test]
fn a_closed_pair_is_told_to_the_person_once() {
    let mut log = Log::new();
    log.write(WORKER, by(LEAD), made(WORKER));
    let refusal = log.talk().1;
    let asks = |log: &Log, refusal| {
        let pairs = [(WORKER, LEAD), (LEAD, WORKER)];
        pairs.map(|(from, to)| {
            let pair = [agent_id(from), agent_id(to)];
            (log.messages).closed(pair, &log.exchange(from, to), refusal)
        })
    };
    let [item, same] = asks(&log, refusal);
    let first = item.expect("the person is asked");
    assert_eq!(same, item, "the pair is one, whoever is refused");
    let ceiling = |log: &Log| asks(log, Refusal::Ceiling(CEILING))[0];
    let other = ceiling(&log);
    assert!(other.is_some_and(|other| other != first));
    let waits = Refusal::Waits(MessageType::Stop);
    for refusal in [waits, Refusal::Full(20), Refusal::NoSign] {
        assert_eq!(asks(&log, refusal), [None; 2], "{refusal:?} closes no pair");
    }
    log.write(WORKER, None, raised(first));
    assert_eq!(asks(&log, refusal), [None; 2], "asked once");
    log.write(WORKER, None, ticked(WORKER, 1, passed()));
    assert_eq!(log.talk().1, refusal);
    let [again, _] = asks(&log, refusal);
    let again = again.expect("once more, as a line freed the pair since");
    assert_ne!(again, first);
    assert_eq!(ceiling(&log), other, "a tick opens no ceiling");
    log.write(WORKER, None, raised(again));
    assert_eq!(log.talk().0, 0);
    let answered = needs::Answered::new(again, Some(0), None);
    log.write(WORKER, person(), answered.into());
    assert_ne!(ceiling(&log), other, "a word of the person does");
    assert_eq!(log.talk().0, EXCHANGED, "the answer frees the pair");
}

/// A pair that was freed is not closed again by one who takes the task after the tick, so nobody is refused
/// without a word to the person.
#[test]
fn a_task_that_moves_after_the_tick_takes_nothing_back() {
    let mut log = Log::new();
    log.write(WORKER, by(LEAD), made(WORKER));
    assert_eq!(log.talk().0, EXCHANGED);
    log.write(WORKER, None, ticked(WORKER, 1, passed()));
    let before = log.exchange(LEAD, WORKER);
    let taken = task::Updated {
        task: task_of(WORKER),
        status: TaskStatus::Doing,
        owner: Some(agent_id(LEAD)),
        checklist: None,
    };
    log.write(WORKER, by(LEAD), taken.into());
    assert_eq!(log.exchange(LEAD, WORKER), before);
    assert_eq!(log.talk().0, EXCHANGED);
}

/// One that gives a task and never owned it writes a new line for each round, and each frees the pair
/// once. The two come to the ceiling all the same, where no tick frees them, one of the person neither.
/// The end of the work and a stop get through, and a word of the person to either opens the pair again.
#[test]
fn a_giver_that_writes_a_new_line_each_round_comes_to_the_ceiling() {
    let mut log = Log::new();
    log.write(WORKER, by(LEAD), made(WORKER));
    let mut checklist = lines();
    let mut round = |log: &mut Log, number: u8| {
        let command = words().unwrap();
        checklist.push(line(number, Checker::Script { command }));
        log.write(WORKER, by(LEAD), moved(WORKER, Some(checklist.clone())));
        log.write(WORKER, None, ticked(WORKER, number, passed()));
    };
    let bound = Refusal::TooMany(EXCHANGED);
    let ceiling = Refusal::Ceiling(CEILING);
    for (number, to) in (10_u8..).step_by(20).zip([LEAD, WORKER, LEAD]) {
        for of in 0..10 {
            let refusal = if of == 9 { ceiling } else { bound };
            assert_eq!(log.talk(), (EXCHANGED, refusal), "round {of}");
            round(&mut log, number + of);
        }
        let before = log.exchange(LEAD, WORKER);
        assert_eq!((before.unspoken.len(), before.sent.len()), (CEILING, 0));
        assert_eq!(log.talk(), (0, ceiling), "a new line that ticks");
        let evidence = Evidence::Person {};
        log.write(WORKER, person(), ticked(WORKER, 3, evidence));
        assert_eq!(log.talk(), (0, ceiling), "a tick of the person");
        assert!(log.say(WORKER, LEAD, MessageType::Done).is_ok());
        assert_eq!(log.say(WORKER, LEAD, MessageType::Done), Err(ceiling));
        assert!(log.say(LEAD, WORKER, MessageType::Stop).is_ok());
        log.deliver(LEAD);
        log.deliver(WORKER);
        assert_eq!(log.exchange(WORKER, LEAD).word, before.word, "asked once");

        log.write(to, person(), prompt());
        let after = log.exchange(LEAD, WORKER);
        assert_eq!((after.unspoken.len(), after.sent.len()), (0, 0));
        assert!(after.word > before.word);
    }
}

/// Past the bound a worker says once that it is done and once that it is blocked, and the lead stops
/// it. A pause is held as a nudge is.
#[test]
fn past_the_bound_a_worker_still_ends_and_is_stopped() {
    let mut log = Log::new();
    let too_many = Err(Refusal::TooMany(10));
    // One of before the bound takes nothing from the one after it.
    assert!(log.say(WORKER, LEAD, MessageType::Done).is_ok());
    log.deliver(LEAD);
    assert_eq!(log.talk(), (9, Refusal::TooMany(10)));
    for message in [MessageType::Pause, MessageType::Resume, MessageType::Nudge] {
        assert_eq!(log.say(LEAD, WORKER, message), too_many, "{message:?}");
    }
    for message in [MessageType::Done, MessageType::Blocked] {
        assert!(log.say(WORKER, LEAD, message).is_ok(), "{message:?}");
        assert_eq!(log.say(WORKER, LEAD, message), too_many, "it waits");
    }
    log.deliver(LEAD);
    for message in [
        MessageType::Done,
        MessageType::Blocked,
        MessageType::Milestone,
    ] {
        assert_eq!(log.say(WORKER, LEAD, message), too_many, "{message:?}");
    }
    log.write(WORKER, person(), prompt());
    assert_eq!(log.talk(), (10, Refusal::TooMany(10)));
    assert!(log.say(WORKER, LEAD, MessageType::Done).is_ok(), "anew");
    for _ in 0..3 {
        assert!(log.say(LEAD, WORKER, MessageType::Stop).is_ok());
        assert_eq!(
            log.say(LEAD, WORKER, MessageType::Stop),
            Err(Refusal::Waits(MessageType::Stop))
        );
        log.deliver(WORKER);
    }
}

/// One pause waits for a receiver at a time, and a stop is read before the messages that were sent
/// before it.
#[test]
fn one_pause_waits_and_a_stop_goes_first() {
    let mut log = Log::new();
    let nudge = log.say(LEAD, WORKER, MessageType::Nudge).unwrap();
    let pause = log.say(LEAD, WORKER, MessageType::Pause).unwrap();
    assert_eq!(
        log.say(LEAD, WORKER, MessageType::Pause),
        Err(Refusal::Waits(MessageType::Pause))
    );
    let stop = log.say(LEAD, WORKER, MessageType::Stop).unwrap();
    assert_eq!(log.deliver(WORKER), [stop, nudge, pause]);
    assert!(log.say(LEAD, WORKER, MessageType::Pause).is_ok());
}

/// Twenty messages wait for one receiver and no more, whoever sent them. A worker still says once
/// that it is done, and a stop goes through.
#[test]
fn a_receiver_has_a_full_letter_box() {
    let mut log = Log::new();
    for number in 0..20 {
        let from = 10 + number;
        assert!(log.say(from, LEAD, MessageType::Milestone).is_ok());
    }
    let full = Err(Refusal::Full(20));
    assert_eq!(log.say(OTHER, LEAD, MessageType::Question), full);
    assert!(log.say(10, LEAD, MessageType::Done).is_ok());
    let done = log.say(OTHER, LEAD, MessageType::Done);
    assert!(done.is_ok(), "that of another worker takes nothing from it");
    assert_eq!(log.say(OTHER, LEAD, MessageType::Done), full);
    assert!(log.say(LEAD, WORKER, MessageType::Stop).is_ok());
    assert_eq!(
        log.exchange(LEAD, WORKER).waiting,
        0,
        "a stop takes no place of another message"
    );
}

/// A clock that is set back by an hour, after a word of the person and between two messages, changes
/// neither the bound nor the order.
#[test]
fn a_clock_that_is_set_back_changes_nothing() {
    let hour = 3_600_000;
    let mut log = Log::new();
    log.clock = hour;
    log.write(WORKER, person(), prompt());
    log.clock = 0;
    assert_eq!(log.talk(), (10, Refusal::TooMany(10)));

    let mut log = Log::new();
    log.clock = hour;
    let first = log.say(LEAD, WORKER, MessageType::Nudge).unwrap();
    log.clock = 0;
    let second = log.say(LEAD, WORKER, MessageType::Nudge).unwrap();
    assert_eq!(log.deliver(WORKER), [first, second]);
}

/// The daemon writes a word of the person later than every message to and from the agent, so it frees
/// the pair also where the clock was set back since.
#[test]
fn a_word_of_the_person_is_later_than_the_messages_before_it() {
    let hour = 3_600_000;
    for to in [LEAD, WORKER] {
        let mut log = Log::new();
        log.clock = hour;
        assert_eq!(log.talk(), (10, Refusal::TooMany(10)));
        log.clock = 0;
        let clock = log.now();
        let at = log.messages.word_at(agent_id(to), clock);
        assert!(Some(at) > log.exchange(LEAD, WORKER).last);
        log.write_at(at, to, person(), prompt());
        assert_eq!(log.talk(), (10, Refusal::TooMany(10)), "agent {to}");
    }
    // So do a tick of the person and the end of a script, by the owner of the task.
    for tick in [
        ticked(WORKER, 3, Evidence::Person {}),
        ticked(WORKER, 1, passed()),
    ] {
        let mut log = Log::new();
        log.clock = hour;
        log.write(WORKER, by(LEAD), made(WORKER));
        assert_eq!(log.talk(), (10, Refusal::TooMany(10)));
        log.clock = 0;
        let clock = log.now();
        let at = log.messages.word_at(agent_id(WORKER), clock);
        let who =
            matches!(&tick, Data::TaskItemChecked(tick) if tick.evidence == Evidence::Person {});
        log.write_at(at, WORKER, person().filter(|_| who), tick);
        assert_eq!(log.talk(), (10, Refusal::TooMany(10)));
    }
    let mut log = Log::new();
    let clock = log.now();
    assert_eq!(log.messages.word_at(agent_id(LEAD), clock), clock);
    log.say(LEAD, WORKER, MessageType::Nudge).unwrap();
    let clock = log.now();
    assert_eq!(log.messages.word_at(agent_id(OTHER), start()), start());
    assert_eq!(log.messages.word_at(agent_id(WORKER), clock), clock);
}

/// What an agent, a harness or a clock may do beside the messages, and none of it frees a pair.
fn beside() -> impl Strategy<Value = (u8, Option<u8>, u8)> {
    // The kind, who does it, where 0 is the person, and whose task or session it is.
    (0..6_u8, proptest::option::of(0..=5_u8), 1..=5_u8)
}

fn message() -> impl Strategy<Value = MessageType> {
    proptest::sample::select(super::ALL.to_vec())
}

proptest! {
    #![proptest_config(config())]

    /// Two to five agents in any tree send each other messages in any row, and between them they, a
    /// harness, a rule and the person change tasks, tick what they can tick themselves and write
    /// events without an actor. With no word of the person and no tick from outside of a pair, each
    /// pair ends in refusals after ten messages, one `done` and one `blocked`.
    #[test]
    fn every_pair_ends_in_refusals_without_a_word_from_outside(
        parents in proptest::collection::vec(any::<proptest::sample::Index>(), 1..=4),
        steps in proptest::collection::vec(
            prop_oneof![
                3 => (any::<proptest::sample::Index>(), message()).prop_map(Ok),
                1 => beside().prop_map(Err),
            ],
            1..80,
        ),
    ) {
        let mut log = Log::new();
        let mut pairs: Vec<(u8, u8)> = Vec::new();
        for (number, parent) in (2..).zip(&parents) {
            let parent = u8::try_from(parent.index(usize::from(number) - 1) + 1).unwrap();
            log.parents.insert(number, parent);
            pairs.push((number, parent));
        }
        let agents = u8::try_from(parents.len() + 1).unwrap();
        for owner in 1..=agents {
            log.write(owner, by(LEAD), made(owner));
        }
        // The owner of a task wrote its lines, or a script and a verifier of them ticked once.
        for owner in 1..=agents {
            log.write(owner, None, ticked(owner, 1, passed()));
            log.write(owner, by(9), ticked(owner, 2, reviewed()));
        }
        let mut sent: BTreeMap<(u8, u8), Vec<MessageType>> = BTreeMap::new();
        let mut say = |log: &mut Log, pair: (u8, u8), message: MessageType| {
            let (worker, lead) = pair;
            let (from, to) = if message.is_up() { (worker, lead) } else { (lead, worker) };
            let said = log.say(from, to, message);
            log.deliver(to);
            if said.is_ok() && message != MessageType::Stop {
                sent.entry(pair).or_default().push(message);
            }
            said.err()
        };
        for step in steps {
            match step {
                Ok((pair, message)) => {
                    say(&mut log, pairs[pair.index(pairs.len())], message);
                }
                Err((kind, who, whose)) => {
                    let whose = whose.min(agents);
                    let who = who.map(|who| who.min(agents));
                    let actor = who.map_or(Some(None), |who| {
                        if who == 0 { None } else { Some(by(who)) }
                    });
                    match (kind, actor) {
                        // The harness's own list, or a prompt, of an agent or of nobody.
                        (0, Some(actor)) => { log.write(whose, actor, prompt()); }
                        // The owner ticks its own line, and the verifier is one of the two.
                        (1, _) => { log.write(whose, by(whose), ticked(whose, 4, own())); }
                        (2, _) if agents == 2 => {
                            log.write(whose, by(3 - whose), ticked(whose, 2, reviewed()));
                        }
                        // What was checked once is checked again.
                        (3, _) => {
                            log.write(whose, None, ticked(whose, 1, passed()));
                            log.write(whose, by(9), ticked(whose, 2, reviewed()));
                        }
                        (_, actor) => {
                            let actor = actor.unwrap_or_else(person);
                            log.write(whose, actor, moved(whose, None));
                        }
                    }
                }
            }
        }
        for pair in &pairs {
            let ended = (0..=10).any(|_| {
                let refused = say(&mut log, *pair, MessageType::Question);
                refused == Some(Refusal::TooMany(10))
            });
            prop_assert!(ended, "{pair:?} talks on");
        }
        for (pair, sent) in sent {
            let (first, past) = sent.split_at(sent.len().min(10));
            prop_assert_eq!(first.len(), 10, "{:?}", pair);
            let once = |message| past.iter().filter(|past| **past == message).count();
            let (done, blocked) = (once(MessageType::Done), once(MessageType::Blocked));
            prop_assert!(done <= 1 && blocked <= 1, "{:?} {:?}", pair, past);
            prop_assert_eq!(past.len(), done + blocked, "{:?} {:?}", pair, past);
        }
    }
}
