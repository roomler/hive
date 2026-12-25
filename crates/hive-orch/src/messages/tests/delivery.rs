//! A message is delivered once, whatever the receiver does between the sending and the delivery.

use std::collections::{BTreeSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};

use hive_core::actor::Actor;
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::event::agent::{MessageSent, MessageType};
use hive_core::event::{Data, Event, EventFields, EventId, Source, session, turn};
use hive_core::id::{AgentId, ExternalId, NodeId, RANDOM_BYTES, RunId, SessionId, TurnId};
use hive_core::needs::{NeedsYouId, NeedsYouKind, RaisedItem, RaisedItemFields};
use hive_core::strategy::config;
use hive_core::time::Timestamp;
use hive_store::contract::suite::check_order_of_arrival;
use hive_store::contract::{MemoryStore, Store, StoreId, Writer, catch_up, rebuild};
use proptest::prelude::*;

use super::super::record::{
    AWAY_HOURS, Due, Lost, Messages, Receiver, SILENT_MINUTES, Stands, State, Tells, Why, item_of,
    notice_of, prompt_of,
};
use super::{agent_id, start, words};
use crate::tasks::later;

pub(super) fn store() -> MemoryStore {
    static SEED: AtomicU64 = AtomicU64::new(0);
    let entropy = SeededEntropy::new(SEED.fetch_add(1, Ordering::Relaxed));
    let clock = SimulatedClock::new(Timestamp::MIN);
    MemoryStore::new(StoreId::new(draw(&clock, &entropy).unwrap()))
}

/// The harness of the receiver in its keeper, with the daemon in front of it. The two live and end
/// each for itself. Every event takes a second of a clock that can be set back.
struct Play {
    events: u64,
    /// The clock, in milliseconds since the start.
    clock: i64,
    texts: Vec<String>,
    /// The generation of the receiver, and when its harness was last started.
    generation: u8,
    since: Timestamp,
    /// The ids that the keeper wrote to the harness that runs now, none of them twice.
    keeper: BTreeSet<ExternalId>,
    /// The prompts that the harness holds and has not taken.
    queue: VecDeque<ExternalId>,
    works: bool,
    /// Whether the receiver ended, and whether the sender works.
    ended: bool,
    lead_works: bool,
    /// What the stream holds and the daemon has not read: the prompts that came back.
    stream: Vec<ExternalId>,
    /// The messages in the order in which they were sent.
    sent: Vec<EventId>,
    /// The prompts of messages that the agent took in: what the receiver really got.
    got: Vec<ExternalId>,
    /// The messages of which their sender was told that they are lost.
    lost: Vec<ExternalId>,
}

/// The agent that sends, and the one that receives.
const LEAD: u8 = 1;
const WORKER: u8 = 2;

impl Play {
    fn new() -> Self {
        Self {
            events: 0,
            clock: 0,
            texts: Vec::new(),
            generation: 1,
            since: start(),
            keeper: BTreeSet::new(),
            queue: VecDeque::new(),
            works: false,
            ended: false,
            lead_works: false,
            stream: Vec::new(),
            sent: Vec::new(),
            got: Vec::new(),
            lost: Vec::new(),
        }
    }

    fn random(&self, of: u8) -> [u8; RANDOM_BYTES] {
        let mut random = [0; RANDOM_BYTES];
        random[0] = of;
        random[1..9].copy_from_slice(&self.events.to_be_bytes());
        random
    }

    fn session(&self) -> SessionId {
        SessionId::new(start(), super::random(3, self.generation))
    }

    fn tick(&mut self) -> Timestamp {
        self.clock += 1_000;
        self.now()
    }

    fn write(
        &mut self,
        agent: u8,
        turn: Option<TurnId>,
        actor: Option<Actor>,
        data: Data,
    ) -> EventId {
        let session = (agent == WORKER).then(|| self.session());
        self.write_at((agent, session, turn), actor, data)
    }

    /// Writes an event of a session that need not be the one where the receiver stands.
    fn write_in(&mut self, agent: u8, session: SessionId, data: Data) {
        self.write_at((agent, Some(session), None), None, data);
    }

    fn write_at(
        &mut self,
        place: (u8, Option<SessionId>, Option<TurnId>),
        actor: Option<Actor>,
        data: Data,
    ) -> EventId {
        let at = self.tick();
        self.write_on(at, place, actor, data)
    }

    fn write_on(
        &mut self,
        at: Timestamp,
        (agent, session, turn): (u8, Option<SessionId>, Option<TurnId>),
        actor: Option<Actor>,
        data: Data,
    ) -> EventId {
        // Each event has an id of its own, also one of the same time as another.
        self.events += 1;
        let mut fields = EventFields {
            id: EventId::new(at, self.random(7)),
            at,
            node: NodeId::new(start(), super::random(6, 1)),
            source: Source::Hive,
            run: Some(RunId::new(start(), super::random(1, 1))),
            agent: Some(agent_id(agent)),
            session,
            turn,
            actor,
            data,
        };
        // An event that names an id of the harness has the id of its occurrence.
        if let Some(key) = fields.key() {
            fields.id = EventId::derived(&key);
        }
        let event = Event::new(fields).unwrap();
        self.texts.push(serde_json::to_string(&event).unwrap());
        event.id
    }

    fn send(&mut self) {
        self.send_a(MessageType::Nudge);
    }

    fn send_a(&mut self, message: MessageType) {
        let sent = MessageSent {
            to: agent_id(WORKER),
            message,
            body: words(),
        };
        let clock = self.tick();
        let receiver = standing(WORKER, self.stands());
        let exchange = (self.messages()).exchange(agent_id(LEAD), &receiver, None, clock);
        let at = exchange.last.map_or(clock, |last| later(clock, last));
        let id = self.write_on(at, (LEAD, None, None), None, sent.into());
        self.sent.push(id);
    }

    fn messages(&self) -> Messages {
        let mut store = store();
        store.append(self.texts.clone()).unwrap();
        let mut messages = Messages::default();
        rebuild(&mut messages, &store.reader()).unwrap();
        messages
    }

    fn stands(&self) -> Stands {
        if self.ended {
            Stands::Ended
        } else if self.works {
            working()
        } else {
            Stands::Idle {
                session: self.session(),
                since: self.since,
            }
        }
    }

    fn due(&self) -> Option<Due> {
        let receiver = standing(WORKER, self.stands());
        self.messages().due(&receiver, self.now())
    }

    fn now(&self) -> Timestamp {
        Timestamp::from_unix_millis(start().unix_millis() + self.clock).unwrap()
    }

    /// Where each agent stands: the sender waits for a prompt, or works.
    fn stands_of(&self, agent: AgentId) -> Receiver {
        if agent == agent_id(WORKER) {
            return standing(WORKER, self.stands());
        }
        let stands = if self.lead_works {
            working()
        } else {
            idle(LEAD)
        };
        standing(LEAD, stands)
    }

    /// What is lost and not told yet, as everybody stands.
    fn losses(&self) -> Vec<Lost> {
        self.messages()
            .lost(|agent| self.stands_of(agent), self.now())
    }

    /// The daemon tells the sender what is lost, once it is idle, and the sender takes it in. What only
    /// the person is told becomes an item.
    fn tell(&mut self) {
        let mut words_to_the_sender = 0;
        for lost in self.losses() {
            match lost.tells {
                Tells::Later => continue,
                Tells::Person { item } => {
                    self.write(LEAD, None, None, raised(item));
                }
                Tells::Sender { notice, by } => {
                    words_to_the_sender += 1;
                    let prompted = session::Prompted::new(Some(notice.clone()), words().unwrap());
                    let place = (LEAD, Some(by.session), None);
                    self.write_on(by.at, place, None, prompted.into());
                    let reached = session::PromptReached { harness_id: notice };
                    self.write_in(LEAD, by.session, reached.into());
                }
            }
            let prompts = lost.messages.into_iter().map(|message| message.prompt);
            self.lost.extend(prompts);
        }
        assert!(words_to_the_sender <= 1, "one word a look");
    }

    /// The daemon reads what the stream holds, into the log.
    fn read(&mut self) {
        for harness_id in std::mem::take(&mut self.stream) {
            let reached = session::PromptReached { harness_id };
            self.write(WORKER, None, None, reached.into());
        }
    }

    /// The daemon reads the stream and gives what is due: first the log, then the keeper, unless it
    /// is killed between the two. The session goes on either way.
    fn deliver(&mut self, killed: bool) {
        self.read();
        self.tell();
        let Some(due) = self.due() else {
            return;
        };
        assert_eq!(due.by.session, self.session());
        let messages = self.messages();
        let receiver = standing(WORKER, self.stands());
        let before = messages.to(agent_id(WORKER));
        for before in before.take_while(|before| before.id != due.message.id) {
            let state = messages.state(before, &receiver, self.now());
            assert!(
                matches!(state, State::Arrived { .. } | State::Lost),
                "a message is due before the one that was sent before it arrived or was lost"
            );
        }
        if !due.by.written {
            let body = words().unwrap();
            let prompted = session::Prompted::new(Some(due.message.prompt.clone()), body);
            let place = (WORKER, Some(due.by.session), None);
            self.write_on(due.by.at, place, None, prompted.into());
        }
        if !killed && self.keeper.insert(due.message.prompt.clone()) {
            self.queue.push_back(due.message.prompt);
        }
    }

    /// The agent takes in the prompts that wait in the harness: the turn that runs takes them all,
    /// and an idle agent begins a turn with the first.
    fn take(&mut self) {
        let most = if self.works { self.queue.len() } else { 1 };
        for _ in 0..most {
            if let Some(prompt) = self.queue.pop_front() {
                self.stream.push(prompt.clone());
                self.got.push(prompt);
                self.works = true;
            }
        }
    }

    /// The harness ends, and with it its keeper, the turn and every prompt that it had not taken.
    /// The agent goes on in its next generation, or in the same session. The daemon reads what is
    /// left of the stream before it says where the agent stands.
    fn restart(&mut self, rotates: bool) {
        self.read();
        self.ended = false;
        self.queue.clear();
        self.keeper.clear();
        self.works = false;
        self.generation += u8::from(rotates);
        self.since = self.tick();
    }
}

/// An agent whose harness gives a prompt back under its id, with a daemon that never stopped.
fn standing(agent: u8, stands: Stands) -> Receiver {
    Receiver {
        agent: agent_id(agent),
        signs: true,
        watched: start(),
        stands,
    }
}

/// An agent that waits for a prompt in a session of its own, since the start of the test.
fn idle(agent: u8) -> Stands {
    Stands::Idle {
        session: SessionId::new(start(), super::random(9, agent)),
        since: start(),
    }
}

/// An agent in a turn that began with the test.
fn working() -> Stands {
    Stands::Working { since: start() }
}

/// An agent without a session, since the start of the test.
fn between() -> Stands {
    Stands::Between { since: start() }
}

/// The ids of what is lost, by word.
fn ids(lost: &[Lost]) -> Vec<Vec<EventId>> {
    let ids = |lost: &Lost| lost.messages.iter().map(|message| message.id).collect();
    lost.iter().map(ids).collect()
}

/// The line of the ticket: a message that was sent to an agent before its rotation is given to
/// its next generation, whether the first one never saw it or lost it with its session.
#[test]
fn a_message_from_before_a_rotation_reaches_the_next_generation() {
    for lost in [false, true] {
        let mut play = Play::new();
        play.works = true;
        play.send();
        assert_eq!(
            play.due(),
            None,
            "an agent that works gets it at its next turn"
        );
        let first = play.session();
        if lost {
            play.works = false;
            play.deliver(false);
            let due = play.due().expect("it is on its way");
            assert!(
                due.by.written && !due.by.again,
                "and is written once for the session"
            );
        }
        play.restart(true);
        let due = play
            .due()
            .expect("the next generation is given the message");
        assert_ne!(first, play.session());
        assert_eq!(
            (due.by.session, due.message.id, due.by.written),
            (play.session(), play.sent[0], false)
        );
        assert_eq!(due.by.again, lost, "the text says that it comes again");
        assert_eq!(due.message.from, agent_id(LEAD));
        play.deliver(false);
        play.take();
        play.read();
        play.works = false;
        assert_eq!(play.due(), None, "it arrived");
        assert_eq!(play.got.len(), 1);
        let messages = play.messages();
        let message = messages.to(agent_id(WORKER)).next().unwrap();
        assert!(matches!(
            messages.state(message, &standing(WORKER, play.stands()), play.now()),
            State::Arrived { session, .. } if session == play.session()
        ));
    }
}

/// Only the sign of the receiver itself, in the session that the message was handed over to, is its
/// arrival: not that of another agent, of another session, or the start of a turn.
#[test]
fn a_message_arrives_by_the_sign_of_its_receiver_alone() {
    let session = SessionId::new(start(), super::random(3, 1));
    let other = SessionId::new(start(), super::random(3, 9));
    // The sign of another agent, in the session of the receiver, is one that no harness gives.
    for (agent, of, arrives) in [
        (WORKER, session, true),
        (LEAD, session, false),
        (WORKER, other, false),
    ] {
        let mut play = Play::new();
        play.send();
        play.deliver(false);
        assert_eq!(play.session(), session);
        let harness_id = prompt_of(play.sent[0]);
        let turn = TurnId::new(start(), play.random(4));
        let started = turn::Started {
            harness_id: Some(harness_id.clone()),
        };
        play.write(WORKER, Some(turn), None, started.into());
        assert!(play.due().is_some_and(|due| due.by.written), "a turn alone");
        play.write_in(agent, of, session::PromptReached { harness_id }.into());
        assert_eq!(play.due().is_none(), arrives, "agent {agent} in {of}");
    }
}

/// A prompt under the id of a message that was handed over to another agent, and that the other one took
/// in, is no arrival: the receiver has not read it.
#[test]
fn a_message_that_another_agent_was_given_did_not_arrive() {
    let mut play = Play::new();
    play.send();
    let prompt = prompt_of(play.sent[0]);
    let session = SessionId::new(start(), super::random(3, 9));
    let prompted = session::Prompted::new(Some(prompt.clone()), words().unwrap());
    play.write_in(LEAD, session, prompted.into());
    let reached = session::PromptReached { harness_id: prompt };
    play.write_in(LEAD, session, reached.into());
    let due = play.due().expect("the receiver is still to be given it");
    assert_eq!((due.message.id, due.by.written), (play.sent[0], false));
    assert!(!due.by.again, "nor was it handed over to the receiver");
}

/// An agent between two generations and one that ended are given nothing.
#[test]
fn nothing_is_due_to_an_agent_without_a_session() {
    let mut play = Play::new();
    play.send();
    let messages = play.messages();
    for stands in [working(), between(), Stands::Ended] {
        assert_eq!(messages.due(&standing(WORKER, stands), start()), None);
    }
    assert!(play.due().is_some());
    let receiver = Receiver {
        signs: false,
        ..standing(WORKER, play.stands())
    };
    assert_eq!(
        messages.due(&receiver, start()),
        None,
        "nor to one whose harness never says that a prompt came"
    );
}

/// The id of a prompt is that of its message alone, and has the shape of a UUID of version 4.
#[test]
fn a_prompt_is_named_after_its_message() {
    let id = |number| EventId::new(start(), super::random(7, number));
    let prompt = prompt_of(id(1));
    assert_eq!(prompt, prompt_of(id(1)));
    assert_ne!(prompt, prompt_of(id(2)));
    let uuid = uuid::Uuid::parse_str(prompt.as_str()).unwrap();
    assert_eq!(uuid.get_version_num(), 4);
    assert_ne!(prompt, notice_of(id(1)), "nor is the word that it was lost");
}

/// A `stop` is due before every message that waits, also before one that is on its way.
#[test]
fn a_stop_is_due_before_everything() {
    let mut play = Play::new();
    play.send();
    play.deliver(false);
    play.send();
    play.send_a(MessageType::Stop);
    let due = play.due().unwrap();
    assert_eq!((due.message.id, due.by.written), (play.sent[2], false));
    let harness_id = due.message.prompt;
    let prompted = session::Prompted::new(Some(harness_id.clone()), words().unwrap());
    play.write(WORKER, None, None, prompted.into());
    let due = play.due().unwrap();
    assert_eq!((due.message.id, due.by.written), (play.sent[2], true));
    play.write(
        WORKER,
        None,
        None,
        session::PromptReached { harness_id }.into(),
    );
    let due = play.due().unwrap();
    assert_eq!(
        (due.message.id, due.by.written),
        (play.sent[0], true),
        "then the one that is on its way"
    );
}

/// A message is handed over to a session and once more where that one ended, or where the harness of
/// the same session was started again, and not a third time. The next one is due then.
#[test]
fn a_message_is_handed_over_twice_and_no_more() {
    for rotates in [true, false] {
        let mut play = Play::new();
        play.send();
        play.send();
        for again in [false, true] {
            let due = play.due().unwrap();
            let by = (due.message.id, due.by.written, due.by.again);
            assert_eq!(by, (play.sent[0], false, again));
            play.deliver(false);
            assert!(play.due().unwrap().by.written, "it is on its way");
            assert_eq!(play.due().unwrap().by.again, again);
            play.restart(rotates);
        }
        let messages = play.messages();
        let first = messages.to(agent_id(WORKER)).next().unwrap();
        let receiver = standing(WORKER, play.stands());
        assert_eq!(messages.state(first, &receiver, play.now()), State::Lost);
        let [lost] = &play.losses()[..] else {
            panic!("one is lost")
        };
        assert_eq!((lost.messages[0].id, lost.why), (first.id, Why::NoSign));
        assert_eq!(lost.messages.len(), 1);
        let due = play.due().unwrap();
        assert_eq!((due.message.id, due.by.again), (play.sent[1], false));
    }
}

/// A session is written to after its start, whatever the clock says, or the message would count as
/// one of before that start and be given again.
#[test]
fn a_message_is_handed_over_after_the_start_of_the_session() {
    let mut play = Play::new();
    play.send();
    play.restart(true);
    let receiver = standing(WORKER, play.stands());
    let due = play.messages().due(&receiver, start()).unwrap();
    assert!(due.by.at > play.since);
    play.clock += 1;
    let due = play.messages().due(&receiver, play.now()).unwrap();
    assert_eq!(due.by.at, play.now());
}

/// The messages that will not arrive are told to their sender once, by a prompt of Hive that has a
/// sign of its own, and to the person where the sender ended too, gives no sign, or lost the word as
/// often as a prompt is handed over.
#[test]
fn a_message_that_will_not_arrive_is_told_back_once() {
    let mut play = Play::new();
    play.send();
    let from = SessionId::new(start(), super::random(9, LEAD));
    let look = |play: &Play, receiver: Stands, sender: Receiver| {
        let stands = |agent| {
            if agent == agent_id(WORKER) {
                standing(WORKER, receiver)
            } else {
                sender
            }
        };
        let lost = play.messages().lost(stands, play.now());
        lost.into_iter().map(|lost| lost.tells).collect::<Vec<_>>()
    };
    let sender = standing(LEAD, idle(LEAD));
    for stands in [play.stands(), working(), between()] {
        assert_eq!(look(&play, stands, sender), [], "it still may arrive");
    }
    let ended = Stands::Ended;
    let item = item_of(play.messages().to(agent_id(WORKER)).next().unwrap());
    let person = Tells::Person { item };
    for (stands, tells) in [
        (working(), Tells::Later),
        (between(), Tells::Later),
        (Stands::Ended, person.clone()),
    ] {
        assert_eq!(look(&play, ended, standing(LEAD, stands)), [tells]);
    }
    let silent = Receiver {
        signs: false,
        ..sender
    };
    assert_eq!(look(&play, ended, silent), std::slice::from_ref(&person));
    let told = |play: &Play, sender| match &look(play, ended, sender)[..] {
        [Tells::Sender { by, .. }] => (by.session, by.written, by.again),
        other => panic!("{other:?}"),
    };
    assert_eq!(told(&play, sender), (from, false, false));

    let notice = notice_of(play.sent[0]);
    let prompted = session::Prompted::new(Some(notice.clone()), words().unwrap());
    play.write_in(LEAD, from, prompted.clone().into());
    assert_eq!(told(&play, sender), (from, true, false), "on its way");
    let next = |play: &mut Play| {
        let since = play.tick();
        let session = SessionId::new(start(), super::random(9, 77));
        standing(LEAD, Stands::Idle { session, since })
    };
    let again = next(&mut play);
    let Stands::Idle { session, .. } = again.stands else {
        unreachable!()
    };
    assert_eq!(told(&play, again), (session, false, true));
    play.write_in(LEAD, session, prompted.into());
    let third = next(&mut play);
    assert_eq!(look(&play, ended, third), [person], "lost as well");
    let reached = session::PromptReached { harness_id: notice };
    play.write_in(LEAD, session, reached.into());
    for sender in [sender, again, standing(LEAD, ended)] {
        assert_eq!(look(&play, ended, sender), [], "it was told");
    }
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

/// A loss is written down with the telling, to the sender or to the person, and stands: a receiver that
/// ended and is taken up again is not given what was told did not arrive, and a new stop goes to it at
/// once. Until somebody is told, the message is given to the receiver that is taken up.
///
/// The person is told of the lost stop and its sender is not: no bound holds a stop, so a sender that is
/// told would send it again for ever.
#[test]
fn a_loss_that_was_told_stands_when_the_receiver_is_taken_up_again() {
    let mut play = Play::new();
    play.send();
    play.send_a(MessageType::Stop);
    play.ended = true;
    let lost = play.losses();
    let [nudge, stop] = &lost[..] else {
        panic!("a word for each of the two: {lost:?}")
    };
    assert!(lost.iter().all(|lost| lost.why == Why::Ended));
    assert!(matches!(nudge.tells, Tells::Sender { .. }), "{nudge:?}");
    let item = item_of(&stop.messages[0]);
    assert_eq!(stop.tells, Tells::Person { item });
    play.restart(true);
    assert!(play.due().is_some() && play.losses().is_empty(), "not told");

    play.ended = true;
    let other = NeedsYouId::new(start(), super::random(9, 1));
    let before = play.messages();
    play.write(LEAD, None, None, raised(other));
    assert_eq!(play.losses().len(), 2, "another item tells nothing");
    assert_eq!(play.messages(), before, "nor is it kept");
    play.write(LEAD, None, None, raised(item));
    assert_eq!(
        ids(&play.losses()),
        [[play.sent[0]]],
        "the nudge is told apart"
    );
    play.tell();
    assert_eq!(play.losses(), [], "told once");
    play.restart(true);
    assert_eq!((play.due(), play.losses()), (None, Vec::new()));
    let receiver = standing(WORKER, play.stands());
    let exchange = (play.messages()).exchange(agent_id(LEAD), &receiver, None, play.now());
    assert_eq!((exchange.open, exchange.waiting), (Vec::new(), 0));
    play.send_a(MessageType::Stop);
    assert_eq!(play.due().unwrap().message.id, play.sent[2]);

    // The order in which the events came does not change it.
    let texts = play.texts;
    check_order_of_arrival(store, Messages::default, Messages::clone, &texts);
}

/// All that two agents lost is one word, to the sender or, where that one cannot be told, one item. What
/// is lost after a word went is the next word, and a sender is given one a look.
#[test]
fn ten_lost_messages_are_one_word() {
    for sender_ended in [false, true] {
        let mut play = Play::new();
        (0..10).for_each(|_| play.send());
        play.ended = true;
        let sent = play.sent.clone();
        let stands = |play: &Play, agent| match play.stands_of(agent) {
            of if sender_ended && agent == agent_id(LEAD) => Receiver {
                stands: Stands::Ended,
                ..of
            },
            of => of,
        };
        let look = |play: &Play| (play.messages()).lost(|agent| stands(play, agent), play.now());
        let lost = look(&play);
        assert_eq!(ids(&lost), std::slice::from_ref(&sent));
        match &lost[0].tells {
            Tells::Sender { notice, .. } if !sender_ended => {
                assert_eq!(*notice, notice_of(sent[9]), "it names the last");
                play.tell();
                assert_eq!(play.lost.len(), 10);
            }
            Tells::Person { item } if sender_ended => {
                play.write(LEAD, None, None, raised(*item));
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(look(&play), [], "one word for all of them");
        let open = play.messages().open_to(agent_id(WORKER));
        assert_eq!(open, 0, "no look reads them again");
        play.send();
        assert_eq!(ids(&look(&play)), [[play.sent[10]]], "and one for the next");
        play.restart(true);
        assert_eq!(play.due().unwrap().message.id, play.sent[10]);
        let texts = play.texts;
        check_order_of_arrival(store, Messages::default, Messages::clone, &texts);
    }
}

/// A word that is on its way to a sender is about the messages that it names, and what is lost since waits
/// for the next one. Where neither arrives, the person is told of all in one item.
#[test]
fn a_word_to_a_sender_grows_no_more_once_it_went() {
    let mut play = Play::new();
    play.send();
    play.ended = true;
    let prompted = |play: &Play, of: usize| {
        let notice = notice_of(play.sent[of]);
        session::Prompted::new(Some(notice), words().unwrap())
    };
    let first = prompted(&play, 0);
    let session = SessionId::new(start(), super::random(9, LEAD));
    play.write_in(LEAD, session, first.clone().into());
    play.send();
    let lost = play.losses();
    assert_eq!(ids(&lost), [[play.sent[0]], [play.sent[1]]]);
    assert!(matches!(&lost[0].tells, Tells::Sender { by, .. } if by.written));
    assert_eq!(lost[1].tells, Tells::Later, "one word a look");

    let silent = |agent| Receiver {
        signs: agent == agent_id(WORKER),
        ..play.stands_of(agent)
    };
    let all = play.messages().lost(silent, play.now());
    assert_eq!(ids(&all), [play.sent.clone()]);
    let item = item_of(&all[0].messages[1]);
    assert_eq!(all[0].tells, Tells::Person { item });
}

/// Of the words about two receivers the one that is on its way to the sender goes on, and the other waits,
/// whichever of the two stands first.
#[test]
fn a_word_on_its_way_goes_before_every_other() {
    for went in [0, 1] {
        let mut play = Play::new();
        let sent = [WORKER, WORKER + 1].map(|to| {
            let sent = MessageSent {
                to: agent_id(to),
                message: MessageType::Nudge,
                body: words(),
            };
            play.write_at((LEAD, None, None), None, sent.into())
        });
        let prompted = session::Prompted::new(Some(notice_of(sent[went])), words().unwrap());
        let session = SessionId::new(start(), super::random(9, LEAD));
        play.write_in(LEAD, session, prompted.into());
        let stands = |agent| {
            let is_lead = agent == agent_id(LEAD);
            let stands = if is_lead { idle(LEAD) } else { Stands::Ended };
            Receiver {
                agent,
                ..standing(LEAD, stands)
            }
        };
        let lost = play.messages().lost(stands, play.now());
        assert_eq!(lost.len(), 2);
        for lost in lost {
            let on_its_way = lost.messages[0].id == sent[went];
            let is_told = matches!(&lost.tells, Tells::Sender { by, .. } if by.written);
            assert_eq!(is_told, on_its_way);
            assert_eq!(lost.tells == Tells::Later, !on_its_way);
        }
    }
}

/// The person is told of a lost `stop`, `done` and `blocked`, and their sender of every other type.
#[test]
fn a_lost_end_of_the_work_goes_to_the_person() {
    for message in super::ALL {
        let mut play = Play::new();
        play.send_a(message);
        play.ended = true;
        let ends = [MessageType::Stop, MessageType::Done, MessageType::Blocked];
        let tells = play.losses().remove(0).tells;
        let is_the_persons = matches!(tells, Tells::Person { .. });
        assert_eq!(is_the_persons, ends.contains(&message), "{message:?}");
    }
}

/// An item that comes again under its id with another text, and names no message then, tells nobody.
#[test]
fn an_item_that_is_replaced_tells_of_no_loss() {
    let mut play = Play::new();
    play.send_a(MessageType::Stop);
    play.ended = true;
    let Tells::Person { item } = play.losses().remove(0).tells else {
        panic!("a stop is the person's")
    };
    play.write(LEAD, None, None, raised(item));
    let mut other: serde_json::Value = serde_json::from_str(play.texts.last().unwrap()).unwrap();
    let another = NeedsYouId::new(start(), super::random(9, 1));
    other["data"]["id"] = serde_json::to_value(another).unwrap();
    let (mut store, mut messages) = (store(), Messages::default());
    store.append(play.texts.clone()).unwrap();
    let at = catch_up(&mut messages, &store.reader(), None).unwrap();
    let lost = |messages: &Messages| messages.lost(|agent| play.stands_of(agent), play.now());
    assert_eq!(lost(&messages), []);
    store.append(vec![other.to_string()]).unwrap();
    catch_up(&mut messages, &store.reader(), at.as_ref()).unwrap();
    assert_eq!(lost(&messages).len(), 1);
}

/// The person is told once of an agent that has no session for a day while messages wait for it, and of one
/// that stays in one turn for a day while a stop does, and the messages still go to its next session or turn. A sender that has none for a day is not waited for either.
#[test]
fn an_agent_that_stays_without_a_session_is_told_to_the_person_once() {
    let mut play = Play::new();
    play.send();
    play.send();
    let since = play.now();
    let away = |agent| standing(agent, Stands::Between { since });
    let stands = |agent| {
        away(if agent == agent_id(LEAD) {
            LEAD
        } else {
            WORKER
        })
    };
    let hour = 3_600_000;
    play.clock += i64::try_from(AWAY_HOURS).unwrap() * hour;
    assert_eq!(play.messages().stuck(stands, play.now()), []);
    play.clock += 1;
    let stuck = play.messages().stuck(stands, play.now());
    let [stuck] = &stuck[..] else {
        panic!("one agent has no session")
    };
    let waits: Vec<_> = stuck.messages.iter().map(|message| message.id).collect();
    assert_eq!((stuck.agent, stuck.since), (agent_id(WORKER), since));
    assert_eq!(waits, play.sent);
    assert_eq!(play.losses(), [], "nothing is lost");
    play.write(WORKER, None, None, raised(stuck.item));
    assert_eq!(play.messages().stuck(stands, play.now()), [], "told once");
    assert_eq!(play.due().unwrap().message.id, play.sent[0]);

    // A turn that does not end holds a stop back. What else waits is given at its end.
    let works = |_| standing(WORKER, working());
    assert_eq!(play.messages().stuck(works, play.now()), []);
    play.send_a(MessageType::Stop);
    let turn = play.messages().stuck(works, play.now());
    let [turn] = &turn[..] else {
        panic!("a stop waits for one agent")
    };
    assert!(turn.works && !stuck.works && turn.since == start() && turn.messages.len() == 3);
    assert_ne!(turn.item, stuck.item);
    let since = play.now();
    let later = |_| standing(WORKER, Stands::Working { since });
    assert_eq!(play.messages().stuck(later, play.now()), [], "another turn");
    play.write(WORKER, None, None, raised(turn.item));
    assert_eq!(play.messages().stuck(works, play.now()), [], "told once");

    play.ended = true;
    let of = |sender: Receiver| {
        let stands = |agent| {
            if agent == agent_id(WORKER) {
                play.stands_of(agent)
            } else {
                sender
            }
        };
        play.messages().lost(stands, play.now()).remove(0).tells
    };
    assert!(matches!(of(away(LEAD)), Tells::Person { .. }));
    let since = play.now();
    let just = standing(LEAD, Stands::Between { since });
    assert_eq!(of(just), Tells::Later);
}

/// A word to a sender that comes again as one of another message, or a message that comes again as one of
/// another type, tells of no loss any more: what was told by it is open again.
#[test]
fn a_word_or_a_message_that_is_replaced_tells_of_no_loss() {
    let mut play = Play::new();
    play.send();
    play.send();
    let runs = play.stands();
    play.ended = true;
    play.tell();
    assert_eq!(play.losses(), [], "one word told of both");
    let of = |play: &Play, kind: &str| {
        let mut texts = play.texts.iter().filter(|text| text.contains(kind));
        serde_json::from_str::<serde_json::Value>(texts.next_back().unwrap()).unwrap()
    };
    let mut word = of(&play, "session.prompted");
    let other = notice_of(EventId::new(start(), super::random(9, 1)));
    word["data"]["prompt"] = serde_json::to_value(other).unwrap();
    let mut message = of(&play, "agent.message_sent");
    message["data"]["message"] = serde_json::json!("stop");
    let both = [vec![play.sent[0], play.sent[1]]].to_vec();
    let apart = [vec![play.sent[0]], vec![play.sent[1]]].to_vec();
    for (replacement, lost) in [(word, both), (message, apart)] {
        let (mut store, mut messages) = (store(), Messages::default());
        store.append(play.texts.clone()).unwrap();
        let at = catch_up(&mut messages, &store.reader(), None).unwrap();
        store.append(vec![replacement.to_string()]).unwrap();
        catch_up(&mut messages, &store.reader(), at.as_ref()).unwrap();
        let open = messages.lost(|agent| play.stands_of(agent), play.now());
        assert_eq!(ids(&open), lost, "after {replacement}");
        let taken_up = standing(WORKER, runs);
        let due = messages.due(&taken_up, play.now());
        assert!(due.is_some(), "after {replacement}");
    }
}

/// Of messages of which one was handed over and gave no sign, and one never was, it is said that no sign
/// came: that holds of both, and that they could not be handed over does not.
#[test]
fn what_was_handed_over_once_says_that_no_sign_came() {
    let mut play = Play::new();
    play.send();
    play.send();
    play.deliver(false);
    let silent = |agent| Receiver {
        signs: agent == agent_id(LEAD),
        ..play.stands_of(agent)
    };
    let lost = play.messages().lost(silent, play.now());
    assert_eq!(ids(&lost), [play.sent.clone()]);
    assert_eq!(lost[0].why, Why::NoSign);
}

/// The latest handing over is the one that the log took last: after a clock that was set back the
/// message is on its way in the session that holds it, and nobody is told that it is lost.
#[test]
fn a_clock_that_is_set_back_between_two_sessions_loses_nothing() {
    let mut play = Play::new();
    play.send();
    play.deliver(false);
    play.clock -= 3_600_000;
    play.restart(true);
    play.deliver(false);
    let due = play.due().expect("it is on its way");
    assert!(due.by.written && due.by.again);
    assert_eq!(play.losses(), []);
    play.take();
    play.read();
    play.works = false;
    assert_eq!((play.due(), play.losses()), (None, Vec::new()));
}

/// A session that waits and never gives a message back was not given it, once it kept it for as long as
/// it may. That is told, and the next message is due. An agent that works may take it in yet, and
/// what was handed over before the daemon started is handed over anew first.
#[test]
fn a_message_that_a_living_session_never_gives_back_is_told_back() {
    let mut play = Play::new();
    play.send();
    play.send();
    play.deliver(false);
    let sent = play.now();
    play.clock += i64::try_from(SILENT_MINUTES * 60_000).unwrap();
    assert!(play.due().unwrap().by.written && play.losses().is_empty());
    play.clock += 1;
    let messages = play.messages();
    let first = messages.to(agent_id(WORKER)).next().unwrap();
    let idle = standing(WORKER, play.stands());
    let working = standing(WORKER, working());
    let started = Receiver {
        watched: play.now(),
        ..idle
    };
    for (receiver, lost) in [(idle, true), (working, false), (started, false)] {
        let state = messages.state(first, &receiver, play.now());
        assert_eq!(state == State::Lost, lost, "{receiver:?}");
        assert!(lost || matches!(state, State::Sent { at, .. } if at == sent));
    }
    assert!(messages.due(&started, play.now()).unwrap().by.written);
    let [lost] = &play.losses()[..] else {
        panic!("one is lost")
    };
    assert_eq!((lost.messages[0].id, lost.why), (play.sent[0], Why::NoSign));
    assert_eq!(play.due().unwrap().message.id, play.sent[1]);
    play.tell();
    play.restart(true);
    assert_eq!(play.due().unwrap().message.id, play.sent[1], "it stands");
}

/// A prompt can wait in the harness through a turn that is longer than the ten minutes, or while the
/// machine sleeps. They count from when the daemon looked again, of an agent too that waited before the
/// sleep, so nothing is told as lost that it takes in a moment later.
#[test]
fn the_silence_counts_from_when_the_agent_waits() {
    let mut play = Play::new();
    play.send();
    play.deliver(false);
    let minute = 60_000;
    play.clock += 11 * minute;
    let waits = Receiver {
        watched: play.now(),
        ..standing(WORKER, play.stands())
    };
    let messages = play.messages();
    let first = messages.to(agent_id(WORKER)).next().unwrap();
    let state = |clock| messages.state(first, &waits, clock);
    assert!(matches!(state(play.now()), State::Sent { .. }));
    play.clock += i64::try_from(SILENT_MINUTES).unwrap() * minute + 1;
    assert_eq!(state(play.now()), State::Lost);
}

/// What waits for an agent whose next session runs on a harness that gives no sign is told back, and
/// not kept for ever.
#[test]
fn a_receiver_that_gives_no_sign_any_more_loses_what_waits_for_it() {
    let mut play = Play::new();
    play.send();
    let silent = Receiver {
        signs: false,
        ..standing(WORKER, play.stands())
    };
    let messages = play.messages();
    assert_eq!(messages.due(&silent, play.now()), None);
    let of = |agent| {
        if agent == silent.agent {
            silent
        } else {
            standing(LEAD, idle(LEAD))
        }
    };
    let [lost] = &messages.lost(of, play.now())[..] else {
        panic!("one is lost")
    };
    assert!(matches!(lost.tells, Tells::Sender { .. }));
    assert_eq!(lost.why, Why::NotGiven);
}

/// A sign that comes again as that of another agent, or in a version that this build cannot read, is no
/// arrival any more.
#[test]
fn a_sign_that_is_replaced_takes_the_arrival_back() {
    let mut play = Play::new();
    play.send();
    play.deliver(false);
    play.take();
    play.works = false;
    let earlier = play.now();
    play.read();
    let receiver = standing(WORKER, play.stands());
    let sign = play.texts.last().unwrap();
    assert!(sign.contains("session.prompt_reached"));
    let sign: serde_json::Value = serde_json::from_str(sign).unwrap();
    let mut of_another = sign.clone();
    of_another["agent"] = serde_json::to_value(agent_id(LEAD)).unwrap();
    of_another["at"] = serde_json::to_value(earlier).unwrap();
    let mut unread = sign;
    unread["version"] = serde_json::json!(99);
    for replacement in [of_another, unread] {
        let (mut store, mut messages) = (store(), Messages::default());
        store.append(play.texts.clone()).unwrap();
        let at = catch_up(&mut messages, &store.reader(), None).unwrap();
        assert_eq!(messages.due(&receiver, play.now()), None, "it arrived");
        store.append(vec![replacement.to_string()]).unwrap();
        catch_up(&mut messages, &store.reader(), at.as_ref()).unwrap();
        let due = messages.due(&receiver, play.now());
        let due = due.unwrap_or_else(|| panic!("it is due again after {replacement}"));
        assert_eq!(due.message.id, play.sent[0]);
    }
}

/// The messages are the same whatever the order of arrival, and an event that comes again with
/// another text takes the place of the earlier one.
#[test]
fn the_messages_are_the_same_whatever_the_order_of_arrival() {
    let mut play = Play::new();
    play.send();
    play.send();
    play.deliver(false);
    play.take();
    play.restart(true);
    play.deliver(false);
    play.restart(false);
    play.deliver(false);
    play.take();
    play.read();
    assert_eq!(play.got.len(), 2);
    let texts = play.texts;
    check_order_of_arrival(store, Messages::default, Messages::clone, &texts);
}

proptest! {
    #![proptest_config(config())]

    /// The receiver plays any row of turns, ends and rotations, also of ends after which it is taken up
    /// again, the person types beside it, the sender works at times, the clock is set back, and the
    /// daemon is killed at the worst place while the session goes on. Then all comes to rest: each
    /// message was taken in once, or its sender was told that it is lost and it was never taken in, and
    /// what arrived came in the order in which it was sent.
    #[test]
    fn a_message_is_delivered_once(steps in proptest::collection::vec(0..14_u8, 1..40)) {
        let mut play = Play::new();
        let mut ends = false;
        for step in steps {
            match step {
                0 | 1 => play.send(),
                2 | 3 => play.deliver(false),
                4 => play.deliver(true),
                5 | 6 => play.take(),
                // The person types, and what waits in the harness goes into that turn.
                7 => play.works = !play.ended,
                8 => play.works = false,
                9 => play.lead_works = !play.lead_works,
                10 => play.clock -= 3_600_000,
                11 => {
                    // Its harness is gone, with all that it held.
                    play.restart(false);
                    play.ended = true;
                    ends = true;
                }
                _ => play.restart(play.events.is_multiple_of(2)),
            }
        }
        if play.ended {
            play.restart(true);
        }
        play.lead_works = false;
        for _ in 0..=play.sent.len() + 1 {
            play.works = false;
            play.take();
            play.works = false;
            play.deliver(false);
        }
        prop_assert_eq!(play.due(), None);
        prop_assert_eq!(play.losses(), Vec::new());
        let messages = play.messages();
        let handed = |prompt: &ExternalId| {
            let prompt = format!("\"{}\"", prompt.as_str());
            let of = |text: &&String| text.contains("session.prompted") && text.contains(&prompt);
            play.texts.iter().filter(of).count()
        };
        for prompt in &play.lost {
            prop_assert!(!play.got.contains(prompt));
            prop_assert!(ends || handed(prompt) == 2);
        }
        let mut sent: Vec<_> = play.sent.iter().map(|id| prompt_of(*id)).collect();
        let all = sent.len();
        sent.retain(|prompt| !play.lost.contains(prompt));
        prop_assert_eq!(&play.got, &sent);
        let receiver = standing(WORKER, play.stands());
        let exchange = messages.exchange(agent_id(LEAD), &receiver, None, play.now());
        prop_assert_eq!((exchange.waiting, exchange.sent.len()), (0, all));
        prop_assert_eq!((exchange.open, exchange.since), (Vec::new(), None));
    }
}
