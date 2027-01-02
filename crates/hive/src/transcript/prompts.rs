//! Whose a prompt is that Hive handed to a session, where the transcript does not say it.
//!
//! The line of a prompt that came to a session on its stream names nobody. Hive wrote it there itself,
//! and recorded before it did (`session.prompted`) who asked for it and under which id it went to the
//! harness, which writes that id into the line. So where a line of the session's own transcript says
//! nothing of who gave its prompt, and names the id of a prompt that Hive handed to this very session
//! at the asking of the person, the prompt is the person's. A prompt that anybody else asked for, an
//! agent, a schedule or a rule, stays `unstated`, and so does each prompt that the record does not name.
//!
//! # What this rests on
//!
//! - **The record is Hive's.** An event counts where its source is Hive and its node this one, and where
//!   it is of a session that Hive launched here, or went on with at somebody's word (`session.resumed` of Hive with an
//!   actor). No harness, no import and no other node adds one.
//! - **The id is asked for in the session it was given to.** So a line that a fork, a resume under
//!   another id or a program copied into the file of another session is the person's in none but the one.
//! - **No text and no time is compared.** The same words under another id are of nobody named.
//! - **A worker's transcript is never asked about**, and neither is a line of a worker in the file of
//!   its session.
//!
//! What it does not keep out: a session runs as the user and may write its own transcript. A line that
//! it writes there under an id of the person's reads as the person's, as does one in which it writes that
//! a human gave it, which no record is asked for. The same id twice in a file reads as the person's
//! twice. No page tells the line that the harness wrote from the other, and the record holds the text as
//! a reference alone, which nothing but its store may compare. The conversation is read by the person,
//! and nothing in Hive acts on whose a line of it is.
//!
//! # What a page costs
//!
//! The log is asked only for a line that is of nobody named and has an id. The events of the session are
//! read on a reader of the part's own through the index of their session, once from the first and then
//! from where the last reading stopped. So are those of a session that the person started: Hive may go on with it at any
//! time, so nothing at its begin says that it did not. The harness says in most lines that were typed in a terminal that a
//! human gave them, and not in each, so the log of a session of a terminal is read once as well where such a line is shown.

use std::collections::BTreeMap;
use std::num::NonZeroUsize;
use std::sync::{Mutex, PoisonError};

use hive_adapter::{By, Line};
use hive_core::actor::Actor;
use hive_core::event::{Data, ReadEvent, Source};
use hive_core::id::{ExternalId, NodeId, SessionId};
use hive_store::contract::{Entry, Position, ReadError, Reader, Scope};
use uuid::Uuid;

/// How many events are read at once.
const PAGE: NonZeroUsize = NonZeroUsize::new(500).unwrap();

/// Of how many sessions the prompts are held at the most.
const SESSIONS_MOST: usize = 32;

/// What gives the id under which the prompt of a line was handed to one harness, where its line names
/// nobody who gave it.
pub type ReadsHanded = fn(&[u8]) -> Option<ExternalId>;

/// The prompts that Hive handed to the sessions which somebody reads.
pub struct Prompts {
    node: NodeId,
    held: Mutex<Held>,
}

struct Held {
    /// The reader of the log, until the daemon stops.
    reader: Option<Box<dyn Reader>>,
    of: BTreeMap<SessionId, Handed>,
}

/// What is known of one session.
#[derive(Default)]
struct Handed {
    /// Up to where its events were read.
    until: Option<Position>,
    /// Whether Hive launched it or went on with it.
    is_held: bool,
    /// The id of each prompt, and whether the person asked for it, by the id of its event.
    prompts: BTreeMap<Uuid, (ExternalId, bool)>,
}

impl Prompts {
    /// The prompts of the sessions of `node`, read from its log by `reader`, or none where it has none.
    pub fn new(node: NodeId, reader: Option<Box<dyn Reader>>) -> Self {
        Self {
            node,
            held: Mutex::new(Held {
                reader,
                of: BTreeMap::new(),
            }),
        }
    }

    /// Lets the reader of the log go. No prompt is the person's by the record from then on.
    pub fn close(&self) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.reader = None;
        held.of.clear();
    }

    /// What was said in `line`, a line of the transcript of `session` itself whose text is `text`, with
    /// the person named where the line names nobody and the record says that the prompt is the person's.
    /// `handed` reads the id of the prompt from the line.
    pub fn settled(
        &self,
        session: SessionId,
        text: &[u8],
        handed: ReadsHanded,
        line: Line,
    ) -> Line {
        let Line::Items(mut said) = line else {
            return line;
        };
        let nobodys = said.iter().any(|said| said.by == By::Unstated);
        if nobodys && handed(text).is_some_and(|prompt| self.of_the_person(session, &prompt)) {
            for said in &mut said {
                if said.by == By::Unstated {
                    said.by = By::Person;
                }
            }
        }
        Line::Items(said)
    }

    /// Whether Hive handed `prompt` to `session` at the asking of the person, and at nobody else's. Where
    /// the log does not read it is not known, and so it is not said.
    fn of_the_person(&self, session: SessionId, prompt: &ExternalId) -> bool {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let Held { reader, of } = &mut *held;
        let Some(reader) = reader else {
            return false;
        };
        if of.len() >= SESSIONS_MOST && !of.contains_key(&session) {
            of.clear();
        }
        let handed = of.entry(session).or_default();
        if handed.read_on(reader.as_ref(), session, self.node).is_err() {
            of.remove(&session);
            return false;
        }
        let mut asked = (handed.prompts.values()).filter(|(id, _)| id == prompt);
        let first = asked.next().is_some_and(|(_, person)| *person);
        handed.is_held && first && asked.all(|(_, person)| *person)
    }
}

impl Handed {
    /// Reads the events of `session` that the log took since the last reading.
    fn read_on(
        &mut self,
        reader: &dyn Reader,
        session: SessionId,
        here: NodeId,
    ) -> Result<(), ReadError> {
        let scope = Scope::Session(session);
        let mut anew = false;
        loop {
            let page = match reader.read(&scope, self.until.as_ref(), PAGE) {
                Ok(page) => page,
                // The log was put back or made shorter: what was read of it may stand no more.
                Err(ReadError::Stale(_)) if !anew => {
                    anew = true;
                    *self = Self::default();
                    continue;
                }
                Err(error) => return Err(error),
            };
            for entry in &page.entries {
                self.prompts.remove(&entry.id());
                match of_hive(entry, here) {
                    Some((Data::SessionLaunched(_), _) | (Data::SessionResumed(_), Some(_))) => {
                        self.is_held = true;
                    }
                    Some((Data::SessionPrompted(prompted), actor)) => {
                        if let Some(prompt) = &prompted.prompt {
                            let person = matches!(actor, Some(Actor::Person { .. }));
                            self.prompts.insert(entry.id(), (prompt.clone(), person));
                        }
                    }
                    _ => {}
                }
            }
            let stands = page.until == self.until;
            self.until = page.until;
            if !page.more || stands {
                break;
            }
        }
        Ok(())
    }
}

/// What the event of `entry` says and who is its actor, where Hive wrote it on the node `here`.
fn of_hive(entry: &Entry, here: NodeId) -> Option<(&Data, Option<&Actor>)> {
    match &entry.event()?.event {
        ReadEvent::Read(event) if event.source == Source::Hive && event.node == here => {
            Some((&event.data, event.actor.as_ref()))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize as Limit;
    use std::sync::Arc;

    use hive_adapter::{Raw, Said, What};
    use hive_core::event::session::{Launched, Prompted, Resumed};
    use hive_core::event::{Event, EventFields, EventId};
    use hive_core::id::{ProjectId, RANDOM_BYTES, RunId};
    use hive_core::name::RunName;
    use hive_core::time::Timestamp;
    use hive_store::contract::{
        Counts, Difference, MemoryStore, Page, Store as _, StoreError, StoreId, Stored, Writer as _,
    };

    use super::*;

    const AT: i64 = 1_894_000_000_000;

    /// The id of the number `n` of a kind of ids.
    fn id<T: std::str::FromStr<Err: std::fmt::Debug>>(n: u32) -> T {
        format!("01a1b016-1680-7002-8001-{n:012}")
            .parse()
            .expect("an id")
    }

    fn here() -> NodeId {
        id(2)
    }

    fn prompt(text: &str) -> ExternalId {
        ExternalId::from_reported(text).expect("the id of a prompt")
    }

    fn person() -> Option<Actor> {
        Some(Actor::Person { person: id(7) })
    }

    fn agent() -> Option<Actor> {
        Some(Actor::Agent { agent: id(8) })
    }

    /// One event of a log.
    #[derive(Clone)]
    struct Says {
        event: u32,
        session: u32,
        node: NodeId,
        source: Source,
        actor: Option<Actor>,
        data: Data,
    }

    impl Says {
        /// That Hive launched the session `session` here.
        fn launched(event: u32, session: u32) -> Self {
            Self {
                event,
                session,
                node: here(),
                source: Source::Hive,
                actor: person(),
                data: Launched {
                    rotation: None,
                    carry: None,
                    continues: None,
                }
                .into(),
            }
        }

        /// That Hive goes on with the session `session` here at the asking of `actor`, or of nobody.
        fn goes_on(event: u32, session: u32, actor: Option<Actor>) -> Self {
            Self {
                actor,
                data: Resumed {
                    rotation: None,
                    placement: None,
                }
                .into(),
                ..Self::launched(event, session)
            }
        }

        /// That Hive handed it the prompt `given` at the asking of `actor`.
        fn prompted(event: u32, session: u32, given: &str, actor: Option<Actor>) -> Self {
            let body = format!("sha256:{}", "a".repeat(64));
            let body = body.try_into().expect("a reference");
            Self {
                actor,
                data: Prompted::new(Some(prompt(given)), body).into(),
                ..Self::launched(event, session)
            }
        }

        fn text(self) -> String {
            let mut random = [0; RANDOM_BYTES];
            random[6..].copy_from_slice(&self.event.to_be_bytes());
            let at = Timestamp::from_unix_millis(AT).expect("a time");
            let event = Event::new(EventFields {
                id: EventId::new(at, random),
                at,
                node: self.node,
                source: self.source,
                run: Some(id::<RunId>(1)),
                agent: Some(id(3)),
                session: Some(id(self.session)),
                turn: None,
                actor: self.actor,
                data: self.data,
            });
            serde_json::to_string(&event.expect("an event")).expect("the text of an event")
        }
    }

    fn log() -> MemoryStore {
        let at = Timestamp::from_unix_millis(AT).expect("a time");
        MemoryStore::new(StoreId::new(hive_core::clock::Draw::given(
            at,
            [7; RANDOM_BYTES],
        )))
    }

    fn write(log: &mut MemoryStore, says: impl IntoIterator<Item = Says>) {
        let texts: Vec<String> = says.into_iter().map(Says::text).collect();
        log.append(texts).expect("the log takes them");
    }

    /// The prompts of this node over a log that holds `says`.
    fn over(says: impl IntoIterator<Item = Says>) -> Prompts {
        let mut log = log();
        write(&mut log, says);
        Prompts::new(here(), Some(Box::new(log.reader())))
    }

    #[test]
    fn a_prompt_is_the_persons_where_hive_handed_it_to_this_session_for_them() {
        let prompts = over([
            Says::launched(1, 10),
            Says::prompted(2, 10, "the-brief", person()),
            Says::prompted(3, 10, "a-later-one", person()),
        ]);
        assert!(prompts.of_the_person(id(10), &prompt("the-brief")));
        assert!(prompts.of_the_person(id(10), &prompt("a-later-one")));
        assert!(!prompts.of_the_person(id(10), &prompt("of-no-record")));
    }

    #[test]
    fn a_prompt_that_the_record_does_not_give_the_person_is_not_theirs() {
        let theirs = Says::prompted(2, 10, "p", person());
        let launched = Says::launched(1, 10);
        for (what, says) in [
            (
                "an agent's",
                vec![launched.clone(), Says::prompted(2, 10, "p", agent())],
            ),
            (
                "nobody's",
                vec![launched.clone(), Says::prompted(2, 10, "p", None)],
            ),
            (
                "one handed to another session, whose line was copied",
                vec![
                    launched.clone(),
                    Says::launched(3, 11),
                    Says {
                        session: 11,
                        ..theirs.clone()
                    },
                ],
            ),
            (
                "one of a session that Hive did not launch",
                vec![theirs.clone()],
            ),
            (
                "one of a session of which a stop was not carried out",
                vec![Says::goes_on(1, 10, None), theirs.clone()],
            ),
            (
                "one of a session that a harness took up again",
                vec![
                    Says {
                        source: Source::Hook,
                        ..Says::goes_on(1, 10, person())
                    },
                    theirs.clone(),
                ],
            ),
            (
                "one of another node",
                vec![
                    launched.clone(),
                    Says {
                        node: id(9),
                        ..theirs.clone()
                    },
                ],
            ),
            (
                "one that a harness says",
                vec![
                    launched.clone(),
                    Says {
                        source: Source::Hook,
                        ..theirs.clone()
                    },
                ],
            ),
            (
                "one of a session that another node launched",
                vec![
                    Says {
                        node: id(9),
                        ..launched.clone()
                    },
                    theirs.clone(),
                ],
            ),
            (
                "an id that an agent's prompt has too",
                vec![launched, theirs, Says::prompted(3, 10, "p", agent())],
            ),
        ] {
            let prompts = over(says);
            assert!(!prompts.of_the_person(id(10), &prompt("p")), "{what}");
        }
    }

    fn said(by: By) -> Said {
        Said {
            at: None,
            by,
            request: None,
            what: What::Words(Raw::new("invented words")),
        }
    }

    fn by(line: &Line) -> Vec<By> {
        match line {
            Line::Items(said) => said.iter().map(|said| said.by).collect(),
            _ => Vec::new(),
        }
    }

    #[test]
    fn only_what_the_line_says_of_nobody_named_is_settled() {
        let prompts = over([Says::launched(1, 10), Says::prompted(2, 10, "p", person())]);
        let reads: ReadsHanded =
            |text| ExternalId::from_reported(std::str::from_utf8(text).ok()?).ok();
        let all = [
            By::Tool,
            By::Unstated,
            By::Harness,
            By::Caller,
            By::Agent,
            By::Unstated,
        ];
        let line = Line::Items(all.map(said).to_vec());
        let settled = prompts.settled(id(10), b"p", reads, line.clone());
        assert_eq!(
            by(&settled),
            [
                By::Tool,
                By::Person,
                By::Harness,
                By::Caller,
                By::Agent,
                By::Person
            ]
        );
        // The same line twice in a file reads the same twice, and under another id it is nobody's.
        assert_eq!(prompts.settled(id(10), b"p", reads, line.clone()), settled);
        assert_eq!(prompts.settled(id(10), b"q", reads, line.clone()), line);
        assert_eq!(prompts.settled(id(11), b"p", reads, line.clone()), line);
        // Neither the id of a line that names somebody nor that of one with no item is asked for.
        let never: ReadsHanded = |_| panic!("the line names who gave it");
        for line in [
            Line::Items(vec![said(By::Agent)]),
            Line::Passed,
            Line::NoJson,
        ] {
            assert_eq!(prompts.settled(id(10), b"p", never, line.clone()), line);
        }
    }

    #[test]
    fn a_daemon_that_stopped_or_whose_log_does_not_open_names_nobody() {
        let prompts = over([Says::launched(1, 10), Says::prompted(2, 10, "p", person())]);
        assert!(prompts.of_the_person(id(10), &prompt("p")));
        prompts.close();
        assert!(!prompts.of_the_person(id(10), &prompt("p")));
        assert!(!Prompts::new(here(), None).of_the_person(id(10), &prompt("p")));
    }

    /// A reader that keeps from where each reading began and how many events it gave.
    struct Counting {
        of: Box<dyn Reader>,
        read: Arc<Mutex<Vec<(bool, usize)>>>,
    }

    impl Reader for Counting {
        fn store(&self) -> StoreId {
            self.of.store()
        }
        fn read(
            &self,
            scope: &Scope,
            after: Option<&Position>,
            limit: Limit,
        ) -> Result<Page, ReadError> {
            let page = self.of.read(scope, after, limit)?;
            let mut read = self.read.lock().expect("the readings");
            read.push((after.is_some(), page.entries.len()));
            Ok(page)
        }
        fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError> {
            self.of.get(id)
        }
        fn counts(&self) -> Result<Counts, StoreError> {
            self.of.counts()
        }
        fn difference(&self, id: Uuid) -> Result<Option<Difference>, StoreError> {
            self.of.difference(id)
        }
        fn run_named(&self, of: ProjectId, name: &RunName) -> Result<Option<RunId>, StoreError> {
            self.of.run_named(of, name)
        }
    }

    #[test]
    fn a_second_question_reads_only_what_the_log_took_since() {
        let mut log = log();
        write(
            &mut log,
            [Says::launched(1, 10), Says::prompted(2, 10, "p", person())],
        );
        let read = Arc::new(Mutex::default());
        let counting = Counting {
            of: Box::new(log.reader()),
            read: Arc::clone(&read),
        };
        let prompts = Prompts::new(here(), Some(Box::new(counting)));
        let took = || std::mem::take(&mut *read.lock().expect("the readings"));
        assert!(prompts.of_the_person(id(10), &prompt("p")));
        assert_eq!(took(), [(false, 2)]);
        // The record of a prompt is written before it is sent, so it is there when its line is.
        assert!(!prompts.of_the_person(id(10), &prompt("q")));
        assert_eq!(took(), [(true, 0)]);
        write(&mut log, [Says::prompted(3, 10, "q", person())]);
        assert!(prompts.of_the_person(id(10), &prompt("q")));
        assert!(prompts.of_the_person(id(10), &prompt("p")));
        assert_eq!(took(), [(true, 1), (true, 0)]);
    }

    /// The person started the session, and Hive goes on with it long after. The record of their words stands right before the
    /// one of the return, and the log is read from its first event once.
    #[test]
    fn a_prompt_is_the_persons_in_a_session_with_which_hive_goes_on() {
        let mut log = log();
        let many = u32::try_from(PAGE.get()).expect("a small number");
        let by_hand = |n| Says {
            source: Source::Hook,
            ..Says::prompted(n, 10, "by-hand", None)
        };
        write(&mut log, (1..many).map(by_hand));
        let read = Arc::new(Mutex::default());
        let counting = Counting {
            of: Box::new(log.reader()),
            read: Arc::clone(&read),
        };
        let prompts = Prompts::new(here(), Some(Box::new(counting)));
        assert!(!prompts.of_the_person(id(10), &prompt("by-hand")));
        // The record of their words ends one page, and that of the return begins the next.
        write(&mut log, [Says::prompted(many, 10, "p", person())]);
        assert!(!prompts.of_the_person(id(10), &prompt("p")));
        write(&mut log, [Says::goes_on(many + 1, 10, person())]);
        assert!(prompts.of_the_person(id(10), &prompt("p")));
        assert!(!prompts.of_the_person(id(10), &prompt("by-hand")));
        let read = read.lock().expect("the readings");
        let whole = usize::try_from(many + 1).expect("a small number");
        assert_eq!(read.iter().map(|(_, took)| took).sum::<usize>(), whole);
        assert_eq!(read.iter().filter(|(goes_on, _)| !goes_on).count(), 1);
    }

    #[test]
    fn a_long_session_is_read_to_its_end_and_many_sessions_are_not_held() {
        let last = u32::try_from(PAGE.get()).expect("a small number") + 2;
        let long = (2..=last).map(|n| Says::prompted(n, 10, &format!("p-{n}"), person()));
        let others = (0..40).map(|n| Says::launched(last + 1 + n, 100 + n));
        let prompts = over(
            [Says::launched(1, 10)]
                .into_iter()
                .chain(long)
                .chain(others),
        );
        let newest = prompt(&format!("p-{last}"));
        assert!(prompts.of_the_person(id(10), &newest));
        for n in 0..40 {
            assert!(!prompts.of_the_person(id(100 + n), &newest));
        }
        let held = prompts.held.lock().expect("what is held").of.len();
        assert!(held <= SESSIONS_MOST, "{held} are held");
        assert!(prompts.of_the_person(id(10), &newest));
    }
}
