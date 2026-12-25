//! The projection of the messages: each message with its delivery, and the next one that is due to
//! an agent.
//!
//! **A message is delivered by one prompt of its own.** The prompt has an id that is derived from
//! the message ([`prompt_of`]). `session.prompted` names that id, so the log says into which session
//! the message went, and `session.prompt_reached` says that the harness gave the prompt back: the
//! agent took it in, at the start of a turn or into the one that ran. That sign alone is the arrival.
//! Without it a message was handed over, and nobody says that it was delivered.
//!
//! **Once, whatever the receiver does.** A message that arrived is never due again. One that was
//! written into a session and has not arrived there is on its way while that session stands as it
//! stood, also across a restart of the daemon, which the session outlives. It is due under the same
//! id and with nothing more to write ([`Handing::written`]): a daemon that was killed between the
//! log and the harness hands it over then, and where the harness has it already, the keeper of the
//! session refuses an id that it wrote before. Nothing but a `stop` is due to the agent until it
//! arrives, so messages come in the order in which they were sent: by their time, which
//! [`mod@super::send`] makes later than that of every message before. A `stop` is due before
//! everything.
//!
//! Where the session ended without the sign, or its harness was started again, the prompt is gone
//! with it. The message is then handed over once more, to whichever session the agent has, its next
//! generation among them, and says that it may have been read before ([`Handing::again`]). A daemon
//! says where a receiver stands ([`Receiver`]) only once it holds every event of the sessions before,
//! what their streams still held among them. Each handing over is written later than the one before
//! it ([`Handing::at`]), so the latest is the one that the log took last, whatever the clock did.
//!
//! **No message is lost in silence.** One that was handed over [`HANDED_MOST`] times without the
//! sign, whose receiver ended or gives no sign any more, or that its session keeps without a sign for
//! [`SILENT_MINUTES`], will not arrive ([`State::Lost`]). It waits for nobody then, and
//! [`Messages::lost`] gives it with who is told: its sender, once and as the word of Hive, or the
//! person where the sender cannot be told. A `stop`, a `done` and a `blocked` that are lost go to the
//! person at once ([`is_the_persons`]): no bound holds a `stop`, so a sender that is told would send it
//! again for ever, and past the bound a worker cannot say a second time that it is done. An agent that
//! has no session for [`AWAY_HOURS`] loses nothing, nor does one that stays in one turn for as long. The
//! person is told that messages wait for the first, and that a `stop` waits for the second
//! ([`Messages::stuck`]).
//!
//! **One word tells all that two agents lost.** Messages from one agent to another arrive in order, so
//! those that will not arrive are the first of what is open between the two. The word names the latest
//! of them, and says by that that it and every one before it did not arrive.
//!
//! **A loss is written down once and stands.** It is written with the telling back: by the
//! `session.prompted` of the word to the sender ([`notice_of`]), or by the `needs_you.raised` of the
//! item for the person ([`item_of`]). From then on the messages are lost wherever their receiver stands.
//! An agent that ended can be taken up again, and it is not given what its sender was told did not
//! arrive. A `stop` that was lost holds back no later one.
//!
//! **The daemon gives an idle agent one prompt a look:** a `stop` that is due to it ([`Messages::due`]),
//! or else the word that messages of its own are lost where [`Messages::lost`] gives one, and else what is
//! due to it. So an agent that is stopped is not given the losses of ten workers first, a turn each.
//!
//! **An item for the person is raised for the agent and in no session**, in the job that found what it
//! says, under the id that [`Messages::lost`], [`Messages::stuck`] or [`Messages::closed`] gives, so that
//! no second look raises it too. The inbox withdraws the item of a session where that session ends, as at
//! a rotation, and nobody would be asked again. A daemon withdraws one that has nothing left to decide:
//! that of a bound with the tick that frees the pair.
//!
//! **The state grows with the log.** It keeps every message, prompt, sign and word of the person, also of
//! runs that ended, and takes no part in the fold (`docs/concepts/storage.md`, what ended is let go). A
//! look reads the open messages alone: neither those that arrived nor those of which somebody was told.
//!
//! The state depends on the set of events and not on the order in which they came, as the rule of a
//! projection of `hive-store` asks. It keeps the messages, of the prompts of all sessions those whose
//! id says that it was made from a message ([`is_of_message`]), the items that were raised for one, and
//! when the person said another word to an agent ([`mod@super::exchange`]).

use std::collections::{BTreeMap, BTreeSet};

use hive_core::body::BodyRef;
use hive_core::event::agent::MessageType;
use hive_core::event::{Data, EventId, ReadEvent};
use hive_core::id::{AgentId, ExternalId, RANDOM_BYTES, RunId, SessionId};
use hive_core::needs::NeedsYouId;
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::{Projection, Reads, Stored};
use sha2::{Digest, Sha256};
use uuid::{Builder, Uuid};

use super::Refusal;
use super::exchange::{Exchange, is_bounded, word_of_person};
use crate::tasks::later;

/// The kinds that the projection reads.
pub const KINDS: &[&str] = &[
    "agent.message_sent",
    "session.prompted",
    "session.prompt_reached",
    "turn.reported",
    "needs_you.answered",
    "needs_you.raised",
];

/// How often a message is handed over: to the session where its receiver stands, and once more where
/// that one ended and never said that it came.
pub const HANDED_MOST: usize = 2;

/// How long a session may keep a message without giving it back, in minutes. A harness that waits for
/// a prompt takes it in at once, so an agent that waits again this long after was not given it.
pub const SILENT_MINUTES: u64 = 10;

/// How long an agent may have no session while messages wait for it, or stay in one turn while a `stop`
/// does, in hours, before the person is told.
pub const AWAY_HOURS: u64 = 24;

/// The four bytes in the id of every prompt and of every item that the messages make.
const OF_MESSAGE: [u8; 4] = *b"msg:";

/// The id of the prompt that carries a message: a UUID of version 4 by its shape, as a harness
/// takes the id of a prompt, derived from the id of the event `agent.message_sent`.
pub fn prompt_of(message: EventId) -> ExternalId {
    made_from("message", message)
}

/// The id of the prompt that tells the sender of a message that it, and those before it to the same
/// agent that did not arrive, will not.
pub fn notice_of(message: EventId) -> ExternalId {
    made_from("lost", message)
}

/// The id of the item that tells the person that a message will not arrive, and with it those of its sort
/// before it from the same agent to the same agent. The daemon raises the item under this id, and by it
/// the log says that the person was told.
pub fn item_of(message: &Message) -> NeedsYouId {
    item_from(&format!("item\0{}", message.id), message.at)
}

/// The id of an item that the messages make, from what it is about.
fn item_from(about: &str, at: Timestamp) -> NeedsYouId {
    let digest = Sha256::digest(about);
    let mut random = [0; RANDOM_BYTES];
    random.copy_from_slice(&digest[..RANDOM_BYTES]);
    random[3..7].copy_from_slice(&OF_MESSAGE);
    NeedsYouId::new(at, random)
}

/// Whether the messages made the id of an item. The random bytes of an id are its last ten.
fn is_item_of_message(item: NeedsYouId) -> bool {
    item.as_bytes()[9..13] == OF_MESSAGE
}

/// Whether the loss of a type of message is told to the person and not to its sender. A sender that is
/// told of a lost `stop` sends it again, and no bound ends that. A `done` and a `blocked` go once past a
/// bound, so the sender could not say it again.
pub fn is_the_persons(message: MessageType) -> bool {
    matches!(
        message,
        MessageType::Stop | MessageType::Done | MessageType::Blocked
    )
}

fn made_from(what: &str, message: EventId) -> ExternalId {
    let digest = Sha256::digest(format!("{what}\0{message}"));
    let mut bytes = [0; 16];
    bytes[..4].copy_from_slice(&OF_MESSAGE);
    bytes[4..].copy_from_slice(&digest[..12]);
    let id = Builder::from_random_bytes(bytes).into_uuid().to_string();
    // A UUID is written in letters that an external id takes as they are.
    ExternalId::try_from(id).expect("a UUID is an external id")
}

/// Whether the id of a prompt was made from a message: the message itself, or the word to its sender
/// that it will not arrive.
fn is_of_message(prompt: &ExternalId) -> bool {
    let id = Uuid::parse_str(prompt.as_str());
    id.is_ok_and(|id| id.as_bytes().starts_with(&OF_MESSAGE))
}

/// A message, as its event says it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Message {
    /// The event of the message, which is its id.
    pub id: EventId,
    /// The id of the prompt that carries it ([`prompt_of`]).
    pub prompt: ExternalId,
    /// When it was sent.
    pub at: Timestamp,
    /// The run of both agents.
    pub run: Option<RunId>,
    /// The agent that sent it.
    pub from: AgentId,
    /// The agent that it is for.
    pub to: AgentId,
    /// Its type.
    pub message: MessageType,
    /// What it says, as a body, or `None` where its type says it all.
    pub body: Option<BodyRef>,
}

/// Where a receiver stands, as the tree of its run holds it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Receiver {
    /// The agent.
    pub agent: AgentId,
    /// Whether its harness takes an id with a prompt and gives the prompt back under it: that of its
    /// session, or of the last one where it has none now. To one that does not, no message is ever
    /// due: nothing would say that it arrived, and it would be given again and again. Its sender is
    /// refused ([`super::Refusal::NoSign`]), and what waited for it since an earlier session is lost.
    pub signs: bool,
    /// Since when this daemon sees it wait for a prompt: the latest of the start of the daemon, of when it
    /// saw the agent begin to wait, and of when it looked again after a gap of its own that is longer than
    /// its looks are apart, as where the machine slept. A daemon that starts hands over once more what the log says
    /// was handed over, and a prompt can wait in the harness through a long turn, or while the machine
    /// sleeps. So no silence of before counts ([`SILENT_MINUTES`]).
    pub watched: Timestamp,
    /// Where it stands.
    pub stands: Stands,
}

/// Where the session of an agent stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stands {
    /// Its session waits for a prompt. `since` is when the harness of the session was last started:
    /// the time of the session's start, or of its latest resume.
    Idle {
        /// The session.
        session: SessionId,
        /// When its harness was last started.
        since: Timestamp,
    },
    /// A turn runs. The agent gets its messages at its next turn.
    Working {
        /// When the turn began, as the log says it.
        since: Timestamp,
    },
    /// It has no session now, as between two generations.
    Between {
        /// Since when: the end of its last session, or its own start where it had none yet.
        since: Timestamp,
    },
    /// It ended, and reads nothing unless it is taken up again.
    Ended,
}

/// How a prompt is handed over to an idle agent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Handing {
    /// The session of the agent.
    pub session: SessionId,
    /// The time at which `session.prompted` is written: by the clock, and later than the start of the
    /// session and than every handing over of the prompt before.
    pub at: Timestamp,
    /// Whether `session.prompted` stands in the log for this session already. Then the daemon writes
    /// nothing and hands the same prompt over once more, which gives the agent nothing twice.
    pub written: bool,
    /// Whether it was handed over before, to a session that ended and did not say that it came. The
    /// text says so then, as the agent may have read it.
    pub again: bool,
}

/// A message to give to a session now.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Due {
    /// The message.
    pub message: Message,
    /// How it is handed over.
    pub by: Handing,
}

/// Messages of one agent to another that will not arrive, and are told in one word.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Lost {
    /// The messages, in the order in which they were sent: at least one, all from one agent to one other.
    pub messages: Vec<Message>,
    /// What is known of why.
    pub why: Why,
    /// Who is told now.
    pub tells: Tells,
}

/// What is known of why messages will not arrive, as it stands when somebody is told. It says no more
/// than what holds then of each of them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    /// Their receiver ended.
    Ended,
    /// No sign came, and one of them at least was handed over.
    NoSign,
    /// None was ever handed over: their receiver had ended for a time, or gives no sign.
    NotGiven,
}

/// Who is told that messages will not arrive.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Tells {
    /// Their sender, which is idle, by a prompt in which Hive speaks ([`super::text::lost`]).
    Sender {
        /// The id of the prompt ([`notice_of`]).
        notice: ExternalId,
        /// How it is handed over.
        by: Handing,
    },
    /// Their sender, which works, has no session now or is given another word first: once it is idle.
    Later,
    /// The person, by an item of the inbox ([`super::text::given_up`]): the loss is one that only the
    /// person is told ([`is_the_persons`]), or the sender ended too, has no session for
    /// [`AWAY_HOURS`], or nothing would say that a prompt reached it.
    Person {
        /// The id of the item ([`item_of`]).
        item: NeedsYouId,
    },
}

/// An agent that has no session for [`AWAY_HOURS`] while messages wait for it, or that stays in one turn for
/// as long while a `stop` does. They still go to its next session or turn, and the person is told once that
/// they wait ([`super::text::stuck`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Stuck {
    /// The agent.
    pub agent: AgentId,
    /// Whether it stays in a turn, and has no session otherwise.
    pub works: bool,
    /// Since when.
    pub since: Timestamp,
    /// The id of the item for the person, one for each time that the agent is without a session, and one for
    /// each such turn.
    pub item: NeedsYouId,
    /// The messages that wait, in the order in which they were sent.
    pub messages: Vec<Message>,
}

/// How far a message came.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    /// It was given to no session, or to one that ended without the sign, and is handed over yet.
    Waits,
    /// It was handed over to the session where the receiver stands, and has not arrived.
    Sent {
        /// The session.
        session: SessionId,
        /// When.
        at: Timestamp,
    },
    /// The agent took it in, in this session.
    Arrived {
        /// The session.
        session: SessionId,
        /// When.
        at: Timestamp,
    },
    /// It will not arrive: somebody was told so, its receiver ended or gives no sign, or it was handed
    /// over as often as it may be, or its session keeps it without a sign.
    Lost,
}

/// An event by its time and its id, which order the messages.
pub type At = (Timestamp, Uuid);

/// Events of a prompt, each with its agent and its session.
type Places = BTreeMap<At, (AgentId, SessionId)>;

/// By what somebody was told that a message, and those of its sort before it, did not arrive.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Told {
    /// The word to its sender was handed over.
    notice: bool,
    /// The item for the person was raised.
    item: bool,
}

/// The sender, the receiver and whether a loss is the person's to know: what one word can be about.
type Sort = (AgentId, AgentId, bool);

/// The projection of the messages, as the module says.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Messages {
    /// The messages, by their receiver and in the order in which they were sent.
    to: BTreeMap<AgentId, BTreeMap<At, Message>>,
    /// Where each prompt of a message was sent.
    sent: BTreeMap<ExternalId, Places>,
    /// Where a prompt of a message was given back.
    reached: BTreeMap<ExternalId, Places>,
    /// The message of each prompt, by its receiver.
    of: BTreeMap<ExternalId, (AgentId, At)>,
    /// The messages that did not arrive and of which nobody was told, by their receiver, made again from the
    /// events of a message each time they change, so that a look reads no others.
    open: BTreeMap<AgentId, BTreeSet<At>>,
    /// The items for the person that the messages made.
    items: BTreeMap<NeedsYouId, BTreeSet<At>>,
    /// The message that each word to a sender would name, and each item, by its receiver.
    notices: BTreeMap<ExternalId, (AgentId, At)>,
    names: BTreeMap<NeedsYouId, (AgentId, At)>,
    /// The messages that such a word or item named, made again from the events each time they change.
    told: BTreeMap<Sort, BTreeMap<At, Told>>,
    /// Every other word that the person said to an agent.
    words: BTreeMap<AgentId, BTreeSet<At>>,
    /// Where each event is held, so that one that comes again costs itself and no other.
    held: BTreeMap<Uuid, Held>,
}

/// Where the projection holds an event.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Held {
    To(AgentId, At),
    Sent(ExternalId, At),
    Reached(ExternalId, At),
    Item(NeedsYouId, At),
    Word(AgentId, At),
}

impl Messages {
    /// The messages to an agent, in the order in which they were sent, those that arrived among
    /// them.
    pub fn to(&self, agent: AgentId) -> impl Iterator<Item = &Message> {
        self.to.get(&agent).into_iter().flat_map(BTreeMap::values)
    }

    /// Where a message arrived: the session that it was handed over to, in which the receiver took it
    /// in, and when.
    fn arrival(&self, prompt: &ExternalId, to: AgentId) -> Option<(SessionId, Timestamp)> {
        let sent = self.sent.get(prompt)?;
        let reached = self.reached.get(prompt)?.iter();
        reached
            .filter(|(_, (agent, _))| *agent == to)
            .find(|(_, place)| sent.values().any(|sent| sent == *place))
            .map(|((at, _), (_, session))| (*session, *at))
    }

    /// How far a message came, for its receiver as it stands now, by the clock.
    pub fn state(&self, message: &Message, receiver: &Receiver, clock: Timestamp) -> State {
        match self.came(&message.prompt, receiver, clock) {
            State::Waits | State::Sent { .. } if self.is_told(message) => State::Lost,
            state => state,
        }
    }

    /// Whether its sender or the person was told that a message did not arrive: by the word that names it,
    /// or by one that names a later one of its sort.
    fn is_told(&self, message: &Message) -> bool {
        let at = (message.at, Uuid::from_bytes(*message.id.as_bytes()));
        self.told_of(message, at).next().is_some()
    }

    /// The words that tell of a message, from `at` on, each with the message that it names.
    fn told_of(&self, message: &Message, at: At) -> impl Iterator<Item = (&At, &Told)> {
        let told = self.told.get(&sort_of(message)).into_iter();
        told.flat_map(move |told| told.range(at..))
    }

    /// Where a prompt was handed over to an agent, in the order of the log, each with the time: every
    /// handing over is written later than the one before ([`Handing::at`]).
    fn handed(
        &self,
        prompt: &ExternalId,
        to: AgentId,
    ) -> impl DoubleEndedIterator<Item = (Timestamp, SessionId)> {
        let sent = self.sent.get(prompt).into_iter().flatten();
        sent.filter(move |(_, (agent, _))| *agent == to)
            .map(|((at, _), (_, session))| (*at, *session))
    }

    /// How far a prompt came, for the agent that it is for as it stands.
    fn came(&self, prompt: &ExternalId, receiver: &Receiver, clock: Timestamp) -> State {
        let to = receiver.agent;
        if let Some((session, at)) = self.arrival(prompt, to) {
            return State::Arrived { session, at };
        }
        let since = match receiver.stands {
            _ if !receiver.signs => return State::Lost,
            Stands::Ended => return State::Lost,
            Stands::Idle { session, since } => Some((session, since)),
            // Whether a turn that runs, or the next session, is the one that it was handed over to
            // is not said here: it is judged once the agent is idle again.
            Stands::Working { .. } | Stands::Between { .. } => None,
        };
        let Some((at, session)) = self.handed(prompt, to).next_back() else {
            return State::Waits;
        };
        if since.is_none_or(|(now, since)| now == session && at >= since) {
            // An agent that works may take it in yet.
            let is_silent = since.is_some() && is_silent(at.max(receiver.watched), clock);
            return if is_silent {
                State::Lost
            } else {
                State::Sent { session, at }
            };
        }
        if self.handed(prompt, to).count() < HANDED_MOST {
            State::Waits
        } else {
            State::Lost
        }
    }

    /// How a prompt that did not arrive and still may is handed over to an agent now, where the agent is
    /// idle.
    fn handing(
        &self,
        prompt: &ExternalId,
        receiver: &Receiver,
        clock: Timestamp,
    ) -> Option<Handing> {
        let Stands::Idle { session, since } = receiver.stands else {
            return None;
        };
        let written = match self.came(prompt, receiver, clock) {
            State::Waits => false,
            State::Sent { .. } => true,
            State::Arrived { .. } | State::Lost => return None,
        };
        let handed = || self.handed(prompt, receiver.agent);
        let before = handed().count().saturating_sub(usize::from(written));
        let last = handed()
            .next_back()
            .map_or(since, |(last, _)| last.max(since));
        Some(Handing {
            session,
            at: later(clock, last),
            written,
            again: before > 0,
        })
    }

    /// The messages to an agent that did not arrive and still may, as the agent stands, in the order
    /// in which they were sent.
    fn waiting(&self, receiver: &Receiver, clock: Timestamp) -> impl Iterator<Item = &Message> {
        let receiver = *receiver;
        let open = self.open.get(&receiver.agent).into_iter().flatten();
        open.filter_map(move |at| self.to.get(&receiver.agent)?.get(at))
            .filter(move |message| self.state(message, &receiver, clock) != State::Lost)
    }

    /// The message to give to an agent now, where the agent is idle: the first `stop` that did not
    /// arrive, or else the first of the others.
    ///
    /// It is asked in the job of the writer that writes `session.prompted` for it, against the copy
    /// of that writer: two looks before either writes would both give it.
    pub fn due(&self, receiver: &Receiver, clock: Timestamp) -> Option<Due> {
        let waiting = || self.waiting(receiver, clock);
        let stop = waiting().find(|message| message.message == MessageType::Stop);
        let message = stop.or_else(|| waiting().next())?;
        Some(Due {
            by: self.handing(&message.prompt, receiver, clock)?,
            message: message.clone(),
        })
    }

    /// The messages that will not arrive and of which neither their sender took in the word nor the person
    /// was told, with who is told now: what no other function gives any more. One word tells all of one
    /// sort between two agents, and a sender is given one word a look. It is asked in the job of
    /// the writer, as [`Messages::due`] is, where an agent ended, where a session did, where a session
    /// keeps a message without a sign, and where a sender that is to be told is idle. `stands` says
    /// where an agent stands.
    pub fn lost(&self, stands: impl Fn(AgentId) -> Receiver, clock: Timestamp) -> Vec<Lost> {
        let mut all = Vec::new();
        for (to, open) in &self.open {
            let receiver = stands(*to);
            let mut sorts: BTreeMap<Sort, Vec<(At, &Message)>> = BTreeMap::new();
            // Those of a sort from the first one that still may arrive on are told once it did or did not.
            let mut held = BTreeSet::new();
            for at in open {
                let Some(message) = self.to.get(to).and_then(|messages| messages.get(at)) else {
                    continue;
                };
                let sort = sort_of(message);
                if self.state(message, &receiver, clock) != State::Lost {
                    held.insert(sort);
                } else if !held.contains(&sort) {
                    sorts.entry(sort).or_default().push((*at, message));
                }
            }
            for ((from, _, persons), lost) in sorts {
                let sender = (!persons).then(|| stands(from));
                self.tell(&lost, &receiver, sender.as_ref(), clock, &mut all);
            }
        }
        one_a_sender(&mut all);
        all
    }

    /// Adds who is told of the lost messages of one sort: the person where there is no `sender` to tell.
    fn tell(
        &self,
        lost: &[(At, &Message)],
        receiver: &Receiver,
        sender: Option<&Receiver>,
        clock: Timestamp,
        all: &mut Vec<Lost>,
    ) {
        // Each message under the one that its word names: the word that went, or a new one for the rest.
        let mut words: BTreeMap<At, Vec<&Message>> = BTreeMap::new();
        for (at, message) in lost {
            let told = || self.told_of(message, *at);
            if told().any(|(_, told)| told.item) {
                continue;
            }
            let went = told()
                .find(|(_, told)| told.notice)
                .map(|(names, _)| *names);
            let names = went.or_else(|| lost.last().map(|(last, _)| *last));
            words.entry(names.unwrap_or(*at)).or_default().push(message);
        }
        let mut before: Option<Vec<Message>> = None;
        for (names, messages) in words {
            let mut messages: Vec<Message> = messages.into_iter().cloned().collect();
            let to = self.to.get(&receiver.agent);
            let Some(named) = to.and_then(|messages| messages.get(&names)) else {
                continue;
            };
            let notice = notice_of(named.id);
            let word = sender.map(|sender| (self.came(&notice, sender, clock), sender));
            let tells = match word {
                Some((State::Arrived { .. }, _)) => continue,
                Some((State::Waits | State::Sent { .. }, sender)) if !is_away(sender, clock) => {
                    self.handing(&notice, sender, clock)
                        .map_or(Tells::Later, |by| Tells::Sender { notice, by })
                }
                _ => Tells::Person {
                    item: item_of(named),
                },
            };
            // What the person is told of two words is one item.
            if matches!(tells, Tells::Person { .. }) {
                if let Some(mut earlier) = before.take() {
                    all.pop();
                    earlier.append(&mut messages);
                    messages = earlier;
                }
                before = Some(messages.clone());
            } else {
                before = None;
            }
            let was_handed =
                |message: &Message| self.handed(&message.prompt, message.to).next().is_some();
            let why = if receiver.stands == Stands::Ended {
                Why::Ended
            } else if messages.iter().any(was_handed) {
                Why::NoSign
            } else {
                Why::NotGiven
            };
            all.push(Lost {
                messages,
                why,
                tells,
            });
        }
    }

    /// The agents that have no session for [`AWAY_HOURS`] while messages wait for them, and those that stay in
    /// one turn for as long while a `stop` waits for them, of which the person was not told yet. No later
    /// `stop` is sent to such an agent, as the first is not read, so nobody else would hear of it.
    pub fn stuck(&self, stands: impl Fn(AgentId) -> Receiver, clock: Timestamp) -> Vec<Stuck> {
        let stuck = self.open.keys().filter_map(|agent| {
            let receiver = stands(*agent);
            let (of, since) = match receiver.stands {
                Stands::Between { since } => ("away", since),
                Stands::Working { since } => ("turn", since),
                Stands::Idle { .. } | Stands::Ended => return None,
            };
            let works = of == "turn";
            let item = item_from(&format!("{of}\0{agent}\0{since}"), since);
            if !is_a_day(since, clock) || self.items.contains_key(&item) {
                return None;
            }
            let messages: Vec<_> = self.waiting(&receiver, clock).cloned().collect();
            let mut types = messages.iter().map(|message| message.message);
            let tells = types.any(|message| !works || message == MessageType::Stop);
            tells.then_some(Stuck {
                agent: *agent,
                works,
                since,
                item,
                messages,
            })
        });
        stuck.collect()
    }

    /// The id of the item that asks the person about two agents whose pair a refusal says is closed
    /// ([`Refusal::TooMany`], [`Refusal::Ceiling`]), or `None` where the refusal closes no pair or the
    /// person was asked since the pair was last freed. The daemon raises it for the agent that was
    /// refused ([`super::text::closed`]), so the answer of the person is a word to it and frees the pair,
    /// and in no session, in the job that refuses. The item of [`Refusal::TooMany`] is withdrawn by the
    /// tick that frees the pair, as nothing is left to decide. That of [`Refusal::Ceiling`] stands until a
    /// word of the person, which alone opens the pair again.
    pub fn closed(
        &self,
        pair: [AgentId; 2],
        exchange: &Exchange,
        refusal: Refusal,
    ) -> Option<NeedsYouId> {
        let (bound, freed) = match refusal {
            Refusal::TooMany(_) => ("bound", exchange.since),
            Refusal::Ceiling(_) => ("ceiling", exchange.word),
            _ => return None,
        };
        let (one, other) = (pair[0].min(pair[1]), pair[0].max(pair[1]));
        let by = freed.map(|(_, id)| id.to_string()).unwrap_or_default();
        let at = freed.map(|(at, _)| at).or_else(|| other.made_at());
        let about = format!("{bound}\0{one}\0{other}\0{by}");
        let item = item_from(&about, at.unwrap_or(Timestamp::MIN));
        (!self.items.contains_key(&item)).then_some(item)
    }

    /// The time at which the daemon writes what the person says to an agent, a prompt or an answer: that
    /// of the clock, or a later one where a message to or from the agent is not earlier. So a word that
    /// comes after a message in the log is later than it, and frees the pair also where the clock was
    /// set back. A tick on a task of the agent and the end of a script take it as their clock for the same
    /// reason ([`crate::tasks::tick`]).
    pub fn word_at(&self, agent: AgentId, clock: Timestamp) -> Timestamp {
        let to = self.to.get(&agent).and_then(BTreeMap::last_key_value);
        let from = self.to.values().filter_map(|messages| {
            let mut latest = messages.iter().rev();
            latest.find(|(_, message)| message.from == agent)
        });
        let last = from.chain(to).map(|((at, _), _)| *at).max();
        last.map_or(clock, |last| later(clock, last))
    }

    /// What stands between two agents before `from` sends `to` a message, by the clock, with the latest
    /// tick on a task of one of the two that frees the pair ([`Tasks::proved`]).
    ///
    /// [`Tasks::proved`]: hive_store::projections::tasks::Tasks::proved
    pub fn exchange(
        &self,
        from: AgentId,
        to: &Receiver,
        proved: Option<At>,
        clock: Timestamp,
    ) -> Exchange {
        let pair = [from, to.agent];
        let words = pair
            .iter()
            .filter_map(|agent| self.words.get(agent)?.last());
        let word = words.copied().max();
        let since = word.max(proved);
        let letters = pair.iter().filter_map(|agent| self.to.get(agent));
        let latest = letters.clone().filter_map(BTreeMap::last_key_value);
        let last = latest.map(|(at, _)| *at).chain(since).max();
        let mut sent: Vec<(&At, MessageType)> = letters
            .flat_map(|messages| {
                let messages = messages.iter().rev();
                messages.take_while(|(at, _)| Some(**at) > word)
            })
            .filter(|(_, message)| pair.contains(&message.from) && is_bounded(message.message))
            .map(|(at, message)| (at, message.message))
            .collect();
        sent.sort_by_key(|(at, _)| **at);
        let freed = sent.partition_point(|(at, _)| Some(**at) <= since);
        let unspoken: Vec<_> = sent.into_iter().map(|(_, message)| message).collect();
        let waiting = || self.waiting(to, clock);
        Exchange {
            waiting: waiting()
                .filter(|message| is_bounded(message.message))
                .count(),
            open: waiting()
                .filter(|message| message.from == from)
                .map(|message| message.message)
                .collect(),
            sent: unspoken[freed..].to_vec(),
            since,
            unspoken,
            word,
            last: last.map(|(at, _)| at),
        }
    }

    /// How many messages to an agent a look reads.
    #[cfg(test)]
    pub(super) fn open_to(&self, agent: AgentId) -> usize {
        self.open.get(&agent).map_or(0, BTreeSet::len)
    }

    /// Files the message of a prompt among the open ones, or takes it from there, by whether it
    /// arrived or somebody was told that it will not.
    fn file(&mut self, prompt: &ExternalId) {
        let Some(&(agent, at)) = self.of.get(prompt) else {
            return;
        };
        let message = self.to.get(&agent).and_then(|messages| messages.get(&at));
        let is_done = self.arrival(prompt, agent).is_some()
            || message.is_some_and(|message| self.is_settled(message, at));
        if is_done {
            self.unfile(agent, at);
        } else {
            self.open.entry(agent).or_default().insert(at);
        }
    }

    /// Files the messages again that a word can tell of which names the one at `at`: that one, and those of
    /// its sort before it.
    fn file_until(&mut self, sort: &Sort, at: At) {
        let to = self.to.get(&sort.1).into_iter();
        let prompts: Vec<_> = (to.flat_map(|messages| messages.range(..=at)))
            .filter(|(_, message)| sort_of(message) == *sort)
            .map(|(_, message)| message.prompt.clone())
            .collect();
        for prompt in prompts {
            self.file(&prompt);
        }
    }

    /// Whether the telling of a loss is over: the person has the item, or the sender, where it is the one to
    /// tell, took in the word that went first. No event of its receiver makes the message open again.
    fn is_settled(&self, message: &Message, at: At) -> bool {
        if self.told_of(message, at).any(|(_, told)| told.item) {
            return true;
        }
        if is_the_persons(message.message) {
            return false;
        }
        let mut words = self.told_of(message, at).filter(|(_, told)| told.notice);
        let named = words.next().map(|(names, _)| names);
        let to = self.to.get(&message.to);
        let named = named.and_then(|names| to?.get(names));
        named.is_some_and(|named| self.arrival(&notice_of(named.id), message.from).is_some())
    }

    /// Writes down whether a word names a message, where the message, the word or the item changed.
    fn mark(&mut self, named: Option<(AgentId, At)>) {
        let Some((to, at)) = named else {
            return;
        };
        let Some(message) = self.to.get(&to).and_then(|messages| messages.get(&at)) else {
            return;
        };
        let told = Told {
            notice: (self.handed(&notice_of(message.id), message.from))
                .next()
                .is_some(),
            item: self.items.contains_key(&item_of(message)),
        };
        let sort = sort_of(message);
        let before = self.told.get(&sort).and_then(|told| told.get(&at));
        if before.copied().unwrap_or_default() == told {
            return;
        }
        if told == Told::default() {
            take_out(&mut self.told, &sort, at);
        } else {
            self.told.entry(sort).or_default().insert(at, told);
        }
        self.file_until(&sort, at);
    }

    /// Files the messages again of which a word to a sender tells, where the sender took it in or did not
    /// after all.
    fn word_moved(&mut self, notice: &ExternalId) {
        let Some(&(to, at)) = self.notices.get(notice) else {
            return;
        };
        let message = self.to.get(&to).and_then(|messages| messages.get(&at));
        if let Some(sort) = message.map(sort_of) {
            self.file_until(&sort, at);
        }
    }

    /// Takes a message from among the open ones.
    fn unfile(&mut self, agent: AgentId, at: At) {
        take_one(&mut self.open, &agent, at);
    }

    /// Takes an event back, where it was taken in.
    fn take_back(&mut self, id: Uuid) {
        match self.held.remove(&id) {
            Some(Held::To(agent, at)) => {
                let message = self.to.get(&agent).and_then(|messages| messages.get(&at));
                let message = message.cloned();
                self.unfile(agent, at);
                take_out(&mut self.to, &agent, at);
                if let Some(message) = message {
                    self.of.remove(&message.prompt);
                    self.notices.remove(&notice_of(message.id));
                    self.names.remove(&item_of(&message));
                    let sort = sort_of(&message);
                    take_out(&mut self.told, &sort, at);
                    self.file_until(&sort, at);
                }
            }
            Some(Held::Sent(prompt, at)) => {
                take_out(&mut self.sent, &prompt, at);
                self.file(&prompt);
                self.mark(self.notices.get(&prompt).copied());
                self.word_moved(&prompt);
            }
            Some(Held::Reached(prompt, at)) => {
                take_out(&mut self.reached, &prompt, at);
                self.file(&prompt);
                self.word_moved(&prompt);
            }
            Some(Held::Item(item, at)) => {
                take_one(&mut self.items, &item, at);
                self.mark(self.names.get(&item).copied());
            }
            Some(Held::Word(agent, at)) => take_one(&mut self.words, &agent, at),
            None => {}
        }
    }
}

/// What one word can be about with a message.
fn sort_of(message: &Message) -> Sort {
    (message.from, message.to, is_the_persons(message.message))
}

/// Lets each sender have one word: the one that is on its way to it, or else the first.
fn one_a_sender(all: &mut [Lost]) {
    let mut first: BTreeMap<AgentId, (bool, usize)> = BTreeMap::new();
    let place = |lost: &Lost| match (&lost.tells, lost.messages.first()) {
        (Tells::Sender { by, .. }, Some(message)) => Some((message.from, by.written)),
        _ => None,
    };
    for (at, lost) in all.iter().enumerate() {
        if let Some((from, written)) = place(lost) {
            let held = first.entry(from).or_insert((written, at));
            if written && !held.0 {
                *held = (written, at);
            }
        }
    }
    for (at, lost) in all.iter_mut().enumerate() {
        if place(lost).is_some_and(|(from, _)| first.get(&from).is_none_or(|held| held.1 != at)) {
            lost.tells = Tells::Later;
        }
    }
}

/// Whether an agent has no session for as long as it may while something waits for it.
fn is_away(receiver: &Receiver, clock: Timestamp) -> bool {
    match receiver.stands {
        Stands::Between { since } => is_a_day(since, clock),
        _ => false,
    }
}

/// Whether [`AWAY_HOURS`] went by since a time.
fn is_a_day(since: Timestamp, clock: Timestamp) -> bool {
    is_past(since, AWAY_HOURS * 3_600_000, clock)
}

/// Takes what an event gave out of what is held under a key, and the key with the last of it.
fn take_out<K: Ord, V>(held: &mut BTreeMap<K, BTreeMap<At, V>>, key: &K, at: At) {
    if let Some(events) = held.get_mut(key) {
        events.remove(&at);
        if events.is_empty() {
            held.remove(key);
        }
    }
}

/// Takes an event from among those that are held under a key, and the key with the last of them.
fn take_one<K: Ord>(held: &mut BTreeMap<K, BTreeSet<At>>, key: &K, at: At) {
    if let Some(events) = held.get_mut(key) {
        events.remove(&at);
        if events.is_empty() {
            held.remove(key);
        }
    }
}

/// Whether a session that was handed a prompt at `since` kept it without a sign for as long as it may.
fn is_silent(since: Timestamp, clock: Timestamp) -> bool {
    is_past(since, SILENT_MINUTES * 60_000, clock)
}

/// Whether more than `most` milliseconds went by since a time.
fn is_past(since: Timestamp, most: u64, clock: Timestamp) -> bool {
    let most = Duration::from_millis(most).ok();
    most.and_then(|most| since.checked_add(most))
        .is_some_and(|last| clock > last)
}

impl Projection for Messages {
    fn name(&self) -> &'static str {
        "messages"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(KINDS)
    }

    fn apply(&mut self, stored: &Stored) {
        let ReadEvent::Read(event) = &stored.event else {
            return;
        };
        let at = (event.at, stored.event.id());
        match (&event.data, event.agent, event.session) {
            (Data::AgentMessageSent(sent), Some(from), _) => {
                let prompt = prompt_of(event.id);
                let message = Message {
                    id: event.id,
                    prompt: prompt.clone(),
                    at: event.at,
                    run: event.run,
                    from,
                    to: sent.to,
                    message: sent.message,
                    body: sent.body.clone(),
                };
                self.notices.insert(notice_of(message.id), (sent.to, at));
                self.names.insert(item_of(&message), (sent.to, at));
                self.to.entry(sent.to).or_default().insert(at, message);
                self.held.insert(at.1, Held::To(sent.to, at));
                self.mark(Some((sent.to, at)));
                self.of.insert(prompt.clone(), (sent.to, at));
                self.file(&prompt);
            }
            (Data::SessionPromptReached(reached), Some(agent), Some(session)) => {
                let prompt = &reached.harness_id;
                if is_of_message(prompt) {
                    let places = self.reached.entry(prompt.clone()).or_default();
                    places.insert(at, (agent, session));
                    self.held.insert(at.1, Held::Reached(prompt.clone(), at));
                    self.file(prompt);
                    self.word_moved(prompt);
                }
            }
            (Data::SessionPrompted(prompted), Some(agent), Some(session))
                if prompted.prompt.as_ref().is_some_and(is_of_message) =>
            {
                if let Some(prompt) = &prompted.prompt {
                    let places = self.sent.entry(prompt.clone()).or_default();
                    places.insert(at, (agent, session));
                    self.held.insert(at.1, Held::Sent(prompt.clone(), at));
                    self.file(prompt);
                    self.mark(self.notices.get(prompt).copied());
                    self.word_moved(prompt);
                }
            }
            (Data::NeedsYouRaised(raised), _, _) => {
                if is_item_of_message(raised.id) {
                    self.items.entry(raised.id).or_default().insert(at);
                    self.held.insert(at.1, Held::Item(raised.id, at));
                    self.mark(self.names.get(&raised.id).copied());
                }
            }
            _ => {
                if let Some(agent) = word_of_person(event) {
                    self.words.entry(agent).or_default().insert(at);
                    self.held.insert(at.1, Held::Word(agent, at));
                }
            }
        }
    }

    /// Takes the event in place of the earlier one of its id, always: each event is held by itself,
    /// so what the others say stands without it.
    fn replace(&mut self, stored: &Stored) -> bool {
        self.take_back(stored.event.id());
        if self.reads().takes(stored) {
            self.apply(stored);
        }
        true
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}
