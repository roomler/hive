use core::cell::Cell;
use core::num::NonZeroU32;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use hive_adapter::conversation::Whose;
use hive_claude::launch::rest::Busy;
use hive_core::actor::Actor;
use hive_core::clock::{Draw, SeededEntropy, SimulatedClock};
use hive_core::cost::Count;
use hive_core::event::session::{
    Carry, Compacted, Ended, Launched, PromptReached, Prompted, Resumed,
};
use hive_core::event::turn::{self, BackgroundKind, GoesOn};
use hive_core::event::{Data, agent, model_request, tool};
use hive_core::handle::Handle;
use hive_core::id::{
    AgentId, NodeId, PersonId, ProjectId, RANDOM_BYTES, RunId, TurnId, WorkspaceId,
};
use hive_core::placement::{Placement, PlacementFields, Tier};
use hive_core::spine::{Generation, Hosting, RotationCause, TurnEndCause};
use hive_orch::handoff::ask::WORDS;
use hive_orch::handoff::format::{NOTHING, Section};
use hive_orch::rotation::decide::LARGE;
use hive_orch::rotation::kept::{questions, reference};
use hive_orch::rotation::policy::Doing;
use hive_rules::sanitizer::Hit;
use hive_store::contract::{MemoryReader, MemoryStore, Store as _, StoreId, Writer as _};
use hive_testkit::runner::home::Home;
use serde_json::json;

use super::*;
use crate::daemon::launched::commands::WithoutHub;
use crate::daemon::served::OverStore;
use crate::rotation::plan::Asks;
use crate::rotation::plan::{by_policy, by_the_job};
use crate::rotation::shown::Shown;
use crate::transcript::file::{Bytes, Glance, Key, Look};

/// The id that Hive gives its question.
const QUESTION: &str = "11111111-1111-4111-8111-111111111111";

/// The ids that the harness gives the turn that answers it, and another turn. Neither is that of a prompt.
const TURN: &str = "33333333-1111-4111-8111-111111111111";
const OTHER: &str = "22222222-2222-4222-8222-222222222222";

/// The id of the first turn of the session.
const FIRST: &str = "44444444-1111-4111-8111-111111111111";

/// A value that no document may hold.
const SECRET: &str = "a-value-of-the-vault";

/// The time `second` seconds before the tests.
fn before(second: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_790_000_000_000 - second * 1_000).expect("a time")
}

/// The time `second` seconds into the tests.
pub fn at(second: u64) -> Timestamp {
    let start = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
    let passed = Duration::from_millis(second * 1_000).expect("a duration");
    start.checked_add(passed).expect("a time")
}

fn random(of: u8) -> [u8; RANDOM_BYTES] {
    [of; RANDOM_BYTES]
}

fn named(id: &str) -> ExternalId {
    ExternalId::from_reported(id).expect("the harness's id")
}

/// A transcript that grows.
#[derive(Clone, Default)]
pub struct Written(Arc<Mutex<Option<String>>>);

impl Written {
    /// A line of what the person typed, what Hive sent, or what the agent said.
    pub fn says(&self, by: &str, text: &str) {
        self.holds(&match by {
            "person" => json!({
                "type": "user", "origin": {"kind": "human"},
                "message": {"role": "user", "content": text},
            }),
            "hive" => json!({"type": "user", "message": {"role": "user", "content": text}}),
            _ => json!({
                "type": "assistant", "message": {
                    "role": "assistant", "content": [{"type": "text", "text": text}],
                },
            }),
        });
    }

    /// The agent begins a command in the background of the session.
    fn begins(&self) {
        self.holds(&json!({
            "type": "assistant", "message": {
                "role": "assistant", "content": [{
                    "type": "tool_use", "id": "toolu_1", "name": "Bash",
                    "input": {"command": "make all", "run_in_background": true},
                }],
            },
        }));
        self.holds(&json!({
            "type": "user", "message": {
                "role": "user", "content": [{
                    "type": "tool_result", "tool_use_id": "toolu_1",
                    "content": "Command running in background with ID: b1",
                }],
            },
        }));
    }

    fn holds(&self, line: &serde_json::Value) {
        let mut written = lock(&self.0);
        let written = written.get_or_insert_default();
        written.push_str(&line.to_string());
        written.push('\n');
    }
}

struct Now(Vec<u8>);

impl Bytes for Now {
    fn length(&self) -> Result<u64, UnreadWhy> {
        Ok(self.0.len() as u64)
    }

    fn read_at(&self, at: u64, most: usize) -> Result<Vec<u8>, UnreadWhy> {
        let at = usize::try_from(at).expect("a place").min(self.0.len());
        Ok(self.0[at..self.0.len().min(at + most)].to_vec())
    }
}

impl Shelf for Written {
    fn open<'a>(&self, _: &Key, _: &'a Looks) -> Result<Look<'a>, UnreadWhy> {
        let written = lock(&self.0).clone().ok_or(UnreadWhy::NoneListed)?;
        Ok(Look {
            file: Box::new(Now(written.into_bytes())),
            from: 0,
        })
    }

    fn glance(&self, _: &Key) -> Option<Glance> {
        None
    }
}

/// The sessions of a part that does what it is asked, and refuses a rotation where `refuses` says so.
#[derive(Default)]
pub struct Fake {
    texts: Mutex<Vec<String>>,
    pub asked: Mutex<Vec<String>>,
    /// Who asked for the last handoff.
    pub asks: Mutex<Option<Actor>>,
    pub rotated: Mutex<Vec<Rotating>>,
    /// Who ended the session with nothing after it.
    pub rested: Mutex<Vec<Actor>>,
    pub refuses: AtomicBool,
    pub holds: AtomicBool,
    /// What the keeper says of the programs that a command left behind: none where nothing is set.
    pub left: Mutex<Option<Result<usize, String>>>,
    /// Why its harness does not say that the session rests, where it does not.
    pub busy: Mutex<Option<Busy>>,
    /// How many events of the log are not known, by which the placement of a launch judges the yes of the person.
    pub unknown: Arc<Mutex<Option<NonZeroU32>>>,
    /// Whether the log never has the word that the agent took a question up.
    pub unreached: AtomicBool,
    /// Whether the store records no question.
    records_none: AtomicBool,
    /// What happens as its harness is asked.
    at_its_word: Happens,
    /// Why nobody can say that the session has ended, where that is not proven, and the field of the body by which the
    /// person says it.
    pub open: Mutex<Option<(&'static str, Option<&'static str>)>>,
    /// How often that was asked.
    pub looked: AtomicUsize,
}

impl Fake {
    /// Why nobody can say that `session` has ended, by what the person says with `asks`.
    fn may_be_open(&self, session: SessionId, asks: &Asks) -> Option<Refusal> {
        assert_eq!(session, plan().session);
        self.looked.fetch_add(1, Ordering::SeqCst);
        let (why, says_it) = (*lock(&self.open))?;
        (says_it.is_none() || !asks.closed_elsewhere).then(|| because(why, says_it))
    }

    /// The text of a body that was kept.
    fn text(&self, body: &BodyRef) -> String {
        let texts = lock(&self.texts);
        let is = |(place, _): &(usize, &String)| *body == body_of(*place);
        let (_, text) = texts.iter().enumerate().find(is).expect("a kept body");
        text.clone()
    }
}

fn body_of(place: usize) -> BodyRef {
    BodyRef::try_from(format!("sha256:{place:064x}")).expect("a body")
}

fn recorded(deciding: &mut dyn Deciding, event: &Event) -> Result<Decided, StoreError> {
    let text = serde_json::to_string(event).expect("the text of an event");
    let appended = deciding.writer().append(vec![text])?;
    match appended.first() {
        Some(Appended::New(at) | Appended::Replaced { position: at, .. }) => {
            Ok(Decided::Recorded {
                event: event.id,
                at: *at,
            })
        }
        _ => panic!("the store keeps the event out"),
    }
}

impl Sessions for Fake {
    fn held(&self) -> Vec<SessionId> {
        let held = self.holds.load(Ordering::SeqCst);
        held.then(|| plan().session).into_iter().collect()
    }

    fn left_behind(&self, session: SessionId) -> Result<usize, String> {
        assert_eq!(session, plan().session);
        lock(&self.left).clone().unwrap_or(Ok(0))
    }

    fn busy(&self, session: SessionId) -> Option<Busy> {
        assert_eq!(session, plan().session);
        happens(&self.at_its_word);
        lock(&self.busy).clone()
    }

    fn ask(&self, plan: &Plan, text: &str, at: Timestamp) -> Result<(ExternalId, Job), Answer> {
        let nth = {
            let mut asked = lock(&self.asked);
            asked.push(text.to_owned());
            asked.len()
        };
        *lock(&self.asks) = Some(plan.actor.clone());
        // Each question has an id of its own, as each that Hive sends has.
        let question = if nth == 1 {
            named(QUESTION)
        } else {
            named(&format!("11111111-1111-4111-8111-{nth:012}"))
        };
        let prompted = Prompted::new(Some(question.clone()), questions().remove(0));
        let harness_id = question.clone();
        let asked = event(plan, 90, at, None, prompted.into());
        // The harness takes it up at once.
        let reached = event(plan, 92, at, None, PromptReached { harness_id }.into());
        let is_unreached = self.unreached.load(Ordering::SeqCst);
        let records_none = self.records_none.load(Ordering::SeqCst);
        let job: Job = Box::new(move |deciding| {
            if records_none {
                return Ok(Decided::Refused(refused("Ask again in a moment.")));
            }
            let decided = recorded(deciding, &asked)?;
            if !is_unreached {
                recorded(deciding, &reached)?;
            }
            Ok(decided)
        });
        Ok((question, job))
    }

    fn rotate(&self, rotating: Rotating) -> Result<Job, Answer> {
        if self.refuses.load(Ordering::SeqCst) {
            return Err(refused("Ask again in a moment."));
        }
        let by_a_person = matches!(rotating.actor, Actor::Person { .. });
        assert!(
            rotating.before.end.is_some() || by_a_person || rotating.saw.is_by_its_rest(),
            "policy ends a session by its rest alone"
        );
        assert!(rotating.laid.is_some(), "the job reads nothing of the disk");
        let plan = plan();
        let ended = Ended {
            cause: EndCause::Rotated {},
            harness_id: None,
        };
        let event = event(&plan, 91, rotating.at, None, ended.into());
        let (unknown, yes) = (Arc::clone(&self.unknown), rotating.launch().unknown_events);
        lock(&self.rotated).push(rotating);
        Ok(Box::new(move |deciding| {
            if lock(&unknown).is_some_and(|unknown| yes != Some(unknown)) {
                return Ok(Decided::Refused(refused("The log holds other events.")));
            }
            recorded(deciding, &event)
        }))
    }

    fn rest(&self, plan: &Plan, saw: Saw, at: Timestamp) -> Result<Job, Answer> {
        assert!(saw.is_by_its_rest(), "a session ends alone by its rest");
        if self.refuses.load(Ordering::SeqCst) {
            return Err(refused("Ask again in a moment."));
        }
        lock(&self.rested).push(plan.actor.clone());
        let ended = Ended {
            cause: EndCause::Rotated {},
            harness_id: None,
        };
        let event = event(plan, 92, at, None, ended.into());
        Ok(Box::new(move |deciding| recorded(deciding, &event)))
    }

    fn keep(
        &self,
        _: &mut dyn Deciding,
        text: &str,
    ) -> Result<Result<BodyRef, Answer>, StoreError> {
        let mut texts = lock(&self.texts);
        texts.push(text.to_owned());
        Ok(Ok(body_of(texts.len() - 1)))
    }
}

/// A vault that guards [`SECRET`].
struct Vault;

impl Finder for Vault {
    fn find(&self, text: &[u8]) -> Vec<Hit> {
        let secret = SECRET.as_bytes();
        (0..text.len().saturating_sub(secret.len() - 1))
            .filter(|start| text[*start..].starts_with(secret))
            .map(|start| Hit {
                start,
                end: start + secret.len(),
                secret: hive_core::handle::SecretRef::Handle {
                    handle: Handle::try_from("vault:media/key".to_owned()).expect("a handle"),
                },
            })
            .collect()
    }

    fn longest(&self) -> usize {
        SECRET.len()
    }
}

pub fn plan() -> Plan {
    let node = NodeId::new(at(0), random(1));
    Plan {
        project: ProjectId::new(at(0), random(2)),
        run: RunId::new(at(0), random(3)),
        run_name: "apples".to_owned(),
        agent: AgentId::new(at(0), random(4)),
        agent_name: "picker-1".to_owned(),
        role: None,
        session: SessionId::derived(
            &hive_claude::adapter::harness(),
            None,
            &named("33333333-3333-4333-8333-333333333333"),
        ),
        harness_id: named("33333333-3333-4333-8333-333333333333"),
        generation: Generation::FIRST,
        node,
        ran: Placement::new(PlacementFields::Observed {
            harness: hive_claude::adapter::harness(),
            node,
            workspace: WorkspaceId::new(at(0), random(5)),
            model: None,
            effort: None,
            account: None,
        })
        .expect("a placement"),
        harness: hive_claude::adapter::harness(),
        tier: None,
        account: None,
        node_name: None,
        end: None,
        cause: RotationCause::Context,
        words: Some("Then count them.".to_owned()),
        actor: Actor::Person {
            person: PersonId::new(at(0), random(6)),
        },
        asks: Asks::default(),
    }
}

/// Who asks for a handoff that is for `wanted`.
fn who(wanted: For) -> Actor {
    match wanted {
        For::Person => plan().actor,
        For::Policy => by_policy(),
        For::Later => by_the_job(),
    }
}

/// The same rotation, which nobody said a word with.
pub fn unsaid() -> Plan {
    Plan {
        words: None,
        ..plan()
    }
}

/// What the daemon shows of the session of [`plan`]: it lives, stands idle and has a warm cache.
pub fn idle() -> Shown {
    Shown {
        plan: plan(),
        inside: Inside::NOTHING,
        latest: true,
        goes_on_in: None,
        turn_left: true,
        warm: true,
        cold_at: Some(at(300)),
        context: Some(LARGE),
        share: None,
        large: LARGE,
    }
}

fn event(plan: &Plan, of: u8, at: Timestamp, turn: Option<&str>, data: Data) -> Event {
    let mut fields = EventFields {
        id: EventId::new(at, random(of)),
        at,
        node: plan.node,
        source: Source::Hive,
        run: Some(plan.run),
        agent: Some(plan.agent),
        session: (!matches!(data, Data::AgentStarted(_))).then_some(plan.session),
        turn: turn.map(|turn| TurnId::derived(plan.session, &named(turn))),
        // Somebody asks for each launch and each handoff, gives each prompt that Hive sends, and rotates or
        // stops a session.
        actor: match &data {
            Data::AgentStarted(_)
            | Data::SessionLaunched(_)
            | Data::SessionPrompted(_)
            | Data::SessionHandedOff(_) => true,
            Data::SessionEnded(ended) => {
                matches!(ended.cause, EndCause::Rotated {} | EndCause::Stopped {})
            }
            _ => false,
        }
        .then(|| plan.actor.clone()),
        data,
    };
    // A start that names the harness's id of its prompt has the id that is derived from it.
    if let Some(key) = fields.key() {
        fields.id = EventId::derived(&key);
    }
    Event::new(fields).expect("an event")
}

fn adds(store: &Mutex<MemoryStore>, event: &Event) {
    let text = serde_json::to_string(event).expect("the text of an event");
    lock(store).append(vec![text]).expect("the store takes it");
}

/// What happens at the moment at which somebody asks.
type Happens = Mutex<Option<Box<dyn FnOnce() + Send>>>;

/// What a case does to a session.
pub type Does<'a> = &'a dyn Fn(&Rig);

fn happens(at: &Happens) {
    let happens = lock(at).take();
    if let Some(happens) = happens {
        happens();
    }
}

/// The carrying over a store in memory, a transcript, a vault and sessions that do what they are asked.
pub struct Rig {
    home: Home,
    store: Arc<Mutex<MemoryStore>>,
    clock: SimulatedClock,
    pub transcript: Written,
    pub sessions: Arc<Fake>,
    opens: Arc<AtomicBool>,
    said: Arc<Mutex<Vec<String>>>,
    /// How many commands go on in the background of the session.
    background: AtomicUsize,
    /// What the run tree has of the session.
    pub inside: Arc<Mutex<Option<Inside>>>,
    /// What happens as the run tree is asked.
    at_the_tree: Arc<Happens>,
    /// Whether the spool holds a hook of the session.
    pub spooled: Arc<AtomicBool>,
    /// How many events of the log are not known.
    pub unknown: Arc<Mutex<Option<NonZeroU32>>>,
    /// What the person was told of the rotations that were let go.
    back: Arc<Mutex<Vec<NotRotated>>>,
    /// Whether the inbox takes that, as it does while steer is on.
    takes: Arc<AtomicBool>,
}

impl Rig {
    pub fn new(name: &str) -> Self {
        let sessions = Arc::<Fake>::default();
        let rig = Self {
            home: Home::new(name).expect("a folder"),
            store: Arc::new(Mutex::new(MemoryStore::new(StoreId::new(Draw::given(
                at(0),
                random(7),
            ))))),
            clock: SimulatedClock::new(at(0)),
            transcript: Written::default(),
            unknown: Arc::clone(&sessions.unknown),
            sessions,
            back: Arc::default(),
            takes: Arc::new(AtomicBool::new(true)),
            opens: Arc::new(AtomicBool::new(true)),
            said: Arc::default(),
            background: AtomicUsize::new(0),
            inside: Arc::new(Mutex::new(Some(Inside::NOTHING))),
            at_the_tree: Arc::default(),
            spooled: Arc::default(),
        };
        rig.transcript.says("person", "Pick the apples.");
        rig.transcript.says("agent", "They are picked.");
        rig
    }

    /// The carrying as a daemon that starts makes it.
    pub fn starts(&self) -> Carrying {
        let (opens, said) = (Arc::clone(&self.opens), Arc::clone(&self.said));
        let (back, takes) = (Arc::clone(&self.back), Arc::clone(&self.takes));
        let unknown = Arc::clone(&self.unknown);
        let (inside, spooled) = (Arc::clone(&self.inside), Arc::clone(&self.spooled));
        let sessions = Arc::clone(&self.sessions);
        let at_the_tree = Arc::clone(&self.at_the_tree);
        let reader: MemoryReader = lock(&self.store).reader();
        Carrying::new(Given {
            folder: self.home.folder().join("rotations"),
            sessions: Arc::clone(&self.sessions) as Arc<dyn Sessions>,
            lays: Arc::new(|_| Some(Arc::new(Laid::Late))),
            runs: Arc::new(move |session| {
                assert_eq!(session, plan().session);
                happens(&at_the_tree);
                lock(&inside).clone()
            }),
            spooled: Arc::new(move |asked| {
                assert_eq!(asked.session, plan().session);
                spooled.load(Ordering::SeqCst)
            }),
            open: Arc::new(move |session, asks| sessions.may_be_open(session, asks)),
            shelf: Arc::new(self.transcript.clone()),
            readers: vec![("claude-code", |line, whose: Whose| {
                Some(hive_claude::conversation::read(line, whose))
            })],
            guards: Arc::new(move || {
                if opens.load(Ordering::SeqCst) {
                    Ok(Arc::new(Vault) as Arc<dyn Finder + Send + Sync>)
                } else {
                    Err("the vault is closed".to_owned())
                }
            }),
            log: Box::new(reader),
            unknown: Arc::new(move || *lock(&unknown)),
            gives_back: Arc::new(move |told| {
                if !takes.load(Ordering::SeqCst) {
                    return Err("steer is off".to_owned());
                }
                lock(&back).push(told);
                Ok(GivenBack::Whole)
            }),
            clock: Arc::new(self.clock.clone()),
            entropy: Arc::new(SeededEntropy::new(7)),
            says: Arc::new(move |line| lock(&said).push(line)),
        })
        .expect("the folder of the waits")
    }

    pub fn decides(&self, job: Job) -> Result<Decided, NotWritten> {
        let mut store = lock(&self.store);
        let reader = store.reader();
        let draw = Draw::given(at(0), random(8));
        let mut bodies = MemoryStore::new(StoreId::new(draw));
        let mut writing = OverStore::new(&mut *store, reader);
        job(&mut WithoutHub::new(&mut writing, &mut bodies)).map_err(NotWritten::Store)
    }

    /// Whether the last rotation that was asked of the part finds in its job that the session went on.
    pub fn went_on(&self) -> bool {
        self.finds(&lock(&self.sessions.rotated).last().expect("a rotation").saw)
    }

    /// Whether a job finds that the session went on since `saw`.
    fn finds(&self, saw: &Saw) -> bool {
        let mut store = lock(&self.store);
        let reader = store.reader();
        let writing = OverStore::new(&mut *store, reader);
        saw.went_on(plan().session, &writing)
            .expect("the log reads")
    }

    fn comes(&self, event: &Event) {
        adds(&self.store, event);
    }

    /// Asks the agent for its handoff at the time of the clock, as whoever wants one for `wanted`.
    pub fn asks(&self, carrying: &Carrying, wanted: For) {
        self.asks_for(carrying, plan(), wanted);
    }

    fn asks_for(&self, carrying: &Carrying, plan: Plan, wanted: For) {
        let actor = who(wanted);
        let plan = Plan { actor, ..plan };
        let looked = carrying.looked(&plan).expect("the log reads");
        let job = carrying
            .begin(plan, Way::Ask, wanted, looked)
            .unwrap_or_else(|answer| panic!("the question is refused: {}", answer.status));
        let decided = self.decides(job).expect("the store takes the question");
        assert!(matches!(decided, Decided::Recorded { .. }));
        self.transcript.says("person", &prompt());
    }

    /// Hive launched the session, and its first turn finished with nothing going on after it, minutes ago.
    pub fn launches(&self) {
        self.launches_from(None);
    }

    /// The same, where it began from the document `carry`.
    fn launches_from(&self, carry: Option<Carry>) {
        // A session that began from a document has the cause of its rotation and the session before, and no other has one.
        let earlier = carry.as_ref().map(|_| named(FIRST));
        let earlier = earlier.map(|id| SessionId::derived(&plan().harness, None, &id));
        let launched = Launched {
            rotation: earlier.map(|_| RotationCause::Context),
            carry,
            continues: earlier,
        };
        self.comes(&event(&plan(), 70, before(300), None, launched.into()));
        self.comes(&self.end(72, before(120), FIRST));
    }

    /// Hive started the agent of the session from `brief`.
    fn is_briefed(&self, brief: &str) {
        let started = agent::Started {
            parent: None,
            step: None,
            template: None,
            name: "picker".parse().expect("a name"),
            role: None,
            hosting: Hosting::OwnSession,
            brief: Some(reference(brief)),
            worker: None,
        };
        let of_the_agent = event(&plan(), 69, before(301), None, started.into());
        self.comes(&of_the_agent);
    }

    /// A turn of the person starts at `second`.
    pub fn starts_a_turn(&self, second: u64) {
        let started = turn::Started {
            harness_id: Some(named(OTHER)),
        };
        self.comes(&event(&plan(), 82, at(second), Some(OTHER), started.into()));
    }

    /// The person has Hive send `text` to the session at `second`.
    pub fn prompts(&self, second: u64, text: &str) {
        let prompted = Prompted::new(Some(named(OTHER)), reference(text));
        self.comes(&event(&plan(), 84, at(second), None, prompted.into()));
        self.transcript.says("hive", text);
    }

    /// The session wrote a handoff, which the log names at `second`.
    pub fn hands_off(&self, second: u64) {
        let kept = HandedOff {
            body: body_of(7),
            complete: true,
        };
        self.comes(&event(&plan(), 84, at(second), None, kept.into()));
    }

    /// The transcript holds the question, and an answer with every section.
    pub fn answers(&self) {
        self.transcript.says("person", &prompt());
        self.transcript.says("agent", &answer(&[]));
    }

    /// The turn of the question finishes at `second`.
    pub fn finishes(&self, second: u64) {
        self.comes(&self.end(80, at(second), TURN));
    }

    /// The turn of the question ended with a request that failed at `second`.
    pub fn fails(&self, second: u64) {
        let failed = model_request::Failed {
            harness_id: None,
            error: named("rate_limit"),
        };
        self.comes(&event(&plan(), 89, at(second), Some(TURN), failed.into()));
    }

    /// Another turn finishes at `second`, and the clock says that this is a minute ago.
    pub fn comes_to_rest(&self, second: u64) {
        self.comes(&self.end(85, at(second), OTHER));
        self.clock.set(at(second + 60));
    }

    /// The end of a turn that finishes at `at`, with what the harness counts then.
    fn end(&self, of: u8, at: Timestamp, turn: &str) -> Event {
        let commands = self.background.load(Ordering::SeqCst);
        let work = core::iter::repeat_n(BackgroundKind::Command, commands);
        let ended = turn::Ended::of(TurnEndCause::Finished {});
        let ended = ended.with(GoesOn::counted(work, Count::ZERO));
        event(&plan(), of, at, Some(turn), ended.into())
    }

    /// The harness of the session counts nothing at the end of its last turn, at `second`.
    pub fn finishes_uncounted(&self, second: u64) {
        self.rests(second, TurnEndCause::Finished {});
    }

    /// The agent begins a command in the background of the session, which goes on.
    pub fn works_on(&self) {
        self.transcript.begins();
        self.background.fetch_add(1, Ordering::SeqCst);
    }

    /// The agent goes on in the turn of the question at `second`, as a hook of the person's sends it.
    pub fn is_sent_on(&self, second: u64) {
        self.comes(&Self::sent_on(second));
    }

    /// The call with which the agent goes on then.
    fn sent_on(second: u64) -> Event {
        let called = tool::Called {
            harness_id: Some(named("toolu_9")),
            tool: named("Bash"),
            class: None,
        };
        event(&plan(), 86, at(second), Some(TURN), called.into())
    }

    /// The agent goes on so at the moment at which its harness is asked whether the session rests, or at which the run
    /// tree is, where `at_the_tree`.
    pub fn is_sent_on_at_a_look(&self, second: u64, at_the_tree: bool) {
        let (store, sent_on) = (Arc::clone(&self.store), Self::sent_on(second));
        let happens = Box::new(move || adds(&store, &sent_on));
        *lock(if at_the_tree {
            &self.at_the_tree
        } else {
            &self.sessions.at_its_word
        }) = Some(happens);
    }

    /// The harness compacts the session at `second`, which is no work of the agent.
    fn is_compacted(&self, second: u64) {
        self.comes(&Self::compacted(second));
    }

    fn compacted(second: u64) -> Event {
        let compacted = Compacted {
            context_before: None,
            context_after: None,
        };
        event(&plan(), 88, at(second), None, compacted.into())
    }

    /// An event comes that this build does not read.
    fn tells_of_the_unknown(&self, second: u64) {
        let text = serde_json::to_string(&Self::compacted(second)).expect("the text of an event");
        let unknown = text.replace("session.compacted", "session.dreamt");
        assert_ne!(text, unknown);
        let appended = lock(&self.store).append(vec![unknown]);
        let appended = appended.expect("the store takes it");
        assert!(matches!(appended[..], [Appended::New(_)]));
    }

    /// Somebody stops the turn of the question at `second`.
    pub fn is_stopped(&self, second: u64) {
        self.rests(second, TurnEndCause::Interrupted {});
    }

    /// The turn of the question ends so at `second`.
    fn rests(&self, second: u64, cause: TurnEndCause) {
        let ended = turn::Ended::of(cause);
        self.comes(&event(&plan(), 80, at(second), Some(TURN), ended.into()));
    }

    /// The session was to end at `second` for the next one of its agent, and Hive could not end it: it gave that up and
    /// took the end back.
    pub fn is_given_up(&self, second: u64) {
        let ended = Ended {
            cause: EndCause::Rotated {},
            harness_id: None,
        };
        self.comes(&event(&plan(), 88, at(second), None, ended.into()));
        let back = Resumed {
            rotation: None,
            placement: None,
        };
        self.comes(&event(&plan(), 89, at(second + 1), None, back.into()));
    }

    /// Somebody takes the session up at `second`, as the hook of their process says.
    pub fn is_taken_up(&self, second: u64) {
        let resumed = Resumed {
            rotation: None,
            placement: None,
        };
        let taken = event(&plan(), 87, at(second), None, resumed.into());
        let taken = Event::new(EventFields {
            source: Source::Hook,
            actor: None,
            ..(*taken).clone()
        });
        self.comes(&taken.expect("an event"));
    }

    /// The session ends at `second`.
    pub fn ends(&self, second: u64, cause: EndCause) {
        let ended = Ended {
            cause,
            harness_id: None,
        };
        self.comes(&event(&plan(), 81, at(second), None, ended.into()));
    }

    /// The clock moves on by `millis`.
    pub fn passes(&self, millis: u64) {
        self.clock
            .advance(Duration::from_millis(millis).expect("a duration"));
    }

    pub fn look(&self, carrying: &Carrying, second: u64) {
        self.look_where(true, carrying, second);
    }

    /// The same, where every event of the log `is_known`.
    fn look_where(&self, is_known: bool, carrying: &Carrying, second: u64) {
        self.look_as(is_known, carrying, second, &|| {});
    }

    /// The same, where this `happens` between what the look reads and the job that it hands over.
    fn look_as(&self, is_known: bool, carrying: &Carrying, second: u64, happens: &dyn Fn()) {
        self.clock.set(at(second));
        carrying.look(is_known, &|job| {
            happens();
            self.decides(job)
        });
    }

    /// The harness of the session does not say that it rests, or says it where `busy` is `None`.
    pub fn says(&self, busy: Option<Busy>) {
        *lock(&self.sessions.busy) = busy;
    }

    /// What the daemon said in its log.
    pub fn said(&self) -> Vec<String> {
        lock(&self.said).clone()
    }

    /// The handoffs that the log holds, each with its text and whether it is complete.
    fn handed_off(&self) -> Vec<(String, bool)> {
        let mut found = Vec::new();
        let reader = lock(&self.store).reader();
        Saw::of(&reader, plan().session, &mut |stored| {
            if let ReadEvent::Read(event) = &stored.event
                && let Data::SessionHandedOff(handed) = &event.data
            {
                found.push((self.sessions.text(&handed.body), handed.complete));
            }
        })
        .expect("the log reads");
        found
    }

    /// What the person was told of the rotations that were let go: why, and what they had said.
    pub fn given_back(&self) -> Vec<(String, Option<String>)> {
        let back = lock(&self.back);
        let of = |told: &NotRotated| (told.why.clone(), told.words.clone());
        back.iter().map(of).collect()
    }

    /// Whether the inbox `takes` what the person is told.
    pub fn takes(&self, takes: bool) {
        self.takes.store(takes, Ordering::SeqCst);
    }

    /// How often the session was ended with nothing after it.
    pub fn rested(&self) -> usize {
        lock(&self.sessions.rested).len()
    }

    /// What the next session starts from, for each rotation: how, why, after which end, and the document.
    pub fn rotated(&self) -> Vec<(CarryHow, RotationCause, Option<EndCause>, Document)> {
        lock(&self.sessions.rotated)
            .iter()
            .map(|rotating| {
                let StartsFrom {
                    cause,
                    how,
                    document,
                } = &rotating.from;
                (*how, *cause, rotating.before.end, document.clone())
            })
            .collect()
    }
}

/// An answer that has every section but those of `without`.
pub fn answer(without: &[Section]) -> String {
    let mut text = String::new();
    for section in Section::ALL {
        if !without.contains(&section) {
            text.push_str(&format!(
                "## {0}\n\nThe agent on {0}.\n\n",
                section.heading()
            ));
        }
    }
    text
}

/// The heart of the block: the agent is asked once, its answer is kept as a handoff with its record, and the
/// next session starts from the same document, with what the person said.
#[test]
fn the_work_goes_on_from_what_the_agent_answers() {
    let rig = Rig::new("rotation-answer");
    let carrying = rig.starts();
    rig.asks(&carrying, For::Policy);
    assert!(carrying.waits(plan().session));
    let asked = lock(&rig.sessions.asked).clone();
    assert!(asked.len() == 1 && asked[0].contains(&WORDS.to_string()));

    // Nothing happens while the agent writes, and nothing while its words are on their way to the file.
    rig.look(&carrying, 20);
    rig.finishes(30);
    rig.look(&carrying, 31);
    assert_eq!((rig.handed_off().len(), rig.rotated().len()), (0, 0));

    // Nor while the harness does not say that the session rests: another hook of the person's may send the agent on.
    rig.transcript.says("agent", &answer(&[]));
    rig.says(Some(Busy::Works));
    for early in [32, 89] {
        rig.look(&carrying, early);
        assert_eq!((rig.handed_off().len(), rig.rotated().len()), (0, 0));
    }
    rig.says(None);
    rig.look(&carrying, 90);
    let handed_off = rig.handed_off();
    let [(text, true)] = handed_off.as_slice() else {
        panic!("one complete handoff is kept: {handed_off:?}");
    };
    assert!(text.contains("# Handoff g1 to g2") && text.contains("The agent on Next."));
    let from = Document::Made(text.clone());
    let onward = (CarryHow::Handoff, RotationCause::Context, None, from);
    assert_eq!(rig.rotated(), [onward]);
    let words = lock(&rig.sessions.rotated)[0].words.clone();
    assert_eq!(words, plan().words);

    // It is done once, also by a daemon that starts again.
    rig.look(&carrying, 91);
    let again = rig.starts();
    assert!(!carrying.waits(plan().session) && !again.waits(plan().session));
    rig.look(&again, 400);
    assert_eq!((rig.handed_off().len(), rig.rotated().len()), (1, 1));
    assert!(lock(&rig.said).is_empty());
}

/// A session that rests never starts to work by itself because policy rotated it: its handoff is kept and it
/// ends, and nothing is launched. One whose agent had not finished goes on at once, and so does a rotation
/// that the person asked for or that somebody said a word with.
#[test]
fn a_session_that_rests_is_ended_with_its_handoff_and_starts_nothing() {
    for (plan, wanted, open, starts) in [
        (unsaid(), For::Policy, false, false),
        (unsaid(), For::Policy, true, true),
        (unsaid(), For::Person, false, true),
        (plan(), For::Policy, false, true),
    ] {
        let rig = Rig::new("rotation-rests");
        if open {
            rig.transcript.says("person", "Then weigh them.");
        }
        let carrying = rig.starts();
        rig.asks_for(&carrying, plan.clone(), wanted);
        rig.transcript.says("agent", &answer(&[]));
        rig.finishes(30);
        // A look at the time of the end itself may have been before it.
        rig.look(&carrying, 30);
        assert!(carrying.waits(plan.session));
        rig.look(&carrying, 31);
        assert!(!carrying.waits(plan.session));
        let handed_off = rig.handed_off();
        let [(text, true)] = handed_off.as_slice() else {
            panic!("one handoff is kept: {handed_off:?}");
        };
        assert_eq!(text.contains("Go on with the work"), open, "{text}");
        let (rotated, rested) = (rig.rotated().len(), rig.rested());
        assert_eq!((rotated == 1, rested == 1), (starts, !starts), "{plan:?}");
        assert_eq!(rotated + rested, 1);
        assert!(rig.said().is_empty());
        // It is done, also for a daemon that starts again.
        rig.look(&rig.starts(), 400);
        assert_eq!((rig.rotated().len(), rig.rested()), (rotated, rested));
    }
}

/// Where an event was lost while the agent wrote, nothing could be launched after the session without a yes. So its
/// handoff is kept, it goes on, and nothing starts, whether it rests or has open work. The person's own rotation
/// carries their yes, and goes on.
#[test]
fn nothing_ends_by_policy_once_an_event_is_not_known() {
    for (wanted, open, starts) in [
        (For::Policy, false, false),
        (For::Policy, true, false),
        (For::Person, false, true),
    ] {
        let rig = Rig::new("rotation-not-known");
        if open {
            rig.transcript.says("person", "Then weigh them.");
        }
        let carrying = rig.starts();
        rig.asks_for(&carrying, unsaid(), wanted);
        rig.transcript.says("agent", &answer(&[]));
        rig.finishes(30);
        rig.look_where(false, &carrying, 90);
        assert!(!carrying.waits(plan().session));
        assert_eq!(rig.handed_off().len(), 1);
        assert_eq!(
            (rig.rotated().len(), rig.rested()),
            (usize::from(starts), 0)
        );
    }
}

/// A yes to the events that are not known is one to the number that the person was shown. Where the log holds another one
/// as their session is about to end, the rotation is let go: what the agent wrote is kept, and the person is told.
#[test]
fn a_yes_holds_for_the_number_that_the_person_was_shown() {
    let of = NonZeroU32::new;
    let cases = [
        (of(5), of(5), true),
        (None, of(5), false),
        (of(5), of(6), false),
    ];
    for (shown, then, goes_on) in cases {
        let case = format!("{shown:?} and {then:?} then");
        let rig = Rig::new("rotation-yes");
        let carrying = rig.starts();
        let asks = Asks {
            unknown_events: shown,
            ..Asks::default()
        };
        rig.asks_for(&carrying, Plan { asks, ..plan() }, For::Person);
        rig.transcript.says("agent", &answer(&[]));
        rig.finishes(10);
        *lock(&rig.unknown) = then;
        rig.look(&carrying, 90);
        rig.look(&carrying, 101);
        assert!(!carrying.waits(plan().session), "{case}");
        let launches = |rotating: &Rotating| rotating.launch().unknown_events == shown;
        assert!(lock(&rig.sessions.rotated).iter().all(launches), "{case}");
        assert_eq!(rig.handed_off().len(), 1, "{case}");
        let told = (!goes_on).then(|| ("The log holds other events.".to_owned(), plan().words));
        assert_eq!(rig.given_back(), Vec::from_iter(told), "{case}");
    }
}

/// A rotation that the person asked for and that is let go is told to them, once, with the words that they gave for the next
/// session. One that policy or the scheduler asked for is said in the log of the daemon alone.
#[test]
fn the_person_has_their_words_back_where_a_rotation_is_let_go() {
    let never_asked = |rig: &Rig, carrying: &Carrying, wanted: For| {
        // The daemon ended between the file of the wait and the record of the question.
        let wait = Waiting {
            plan: Plan {
                actor: who(wanted),
                ..plan()
            },
            wanted,
            question: named(QUESTION),
            asked: at(0),
        };
        assert!(carrying.waits.keep(wait).expect("the disk takes it"));
        rig.look(carrying, 299);
        assert!(carrying.waits(plan().session), "its time is not over");
    };
    let cases: [(&str, &str, Option<Does<'_>>); 4] = [
        ("never asked", "before the agent was asked", None),
        (
            "prompted",
            "prompt",
            Some(&|rig| rig.prompts(12, "Count them.")),
        ),
        (
            "refused",
            "Ask again in a moment",
            Some(&|rig| {
                rig.finishes(12);
                rig.sessions.refuses.store(true, Ordering::SeqCst);
            }),
        ),
        (
            "closed",
            "the vault is closed",
            Some(&|rig| {
                rig.finishes(12);
                rig.opens.store(false, Ordering::SeqCst);
            }),
        ),
    ];
    for (case, why, does) in cases {
        for wanted in [For::Person, For::Policy, For::Later] {
            let rig = Rig::new("rotation-back");
            let carrying = rig.starts();
            match does {
                None => never_asked(&rig, &carrying, wanted),
                Some(does) => {
                    rig.asks(&carrying, wanted);
                    rig.transcript.says("agent", &answer(&[]));
                    does(&rig);
                }
            }
            for second in [300, 311, 312] {
                rig.look(&carrying, second);
            }
            assert!(!carrying.waits(plan().session), "{case}, {wanted:?}");
            let back = rig.given_back();
            if wanted != For::Person {
                assert!(back.is_empty(), "{case}, {wanted:?}: {back:?}");
                continue;
            }
            let [(told, words)] = &back[..] else {
                panic!("{case}: {back:?}");
            };
            assert!(told.contains(why), "{case}: {told}");
            assert_eq!(*words, plan().words, "{case}");
        }
    }
}

/// While the inbox takes nothing, as with steer off, the words stay kept, also for the next daemon. Nothing is decided of
/// that rotation again, though its session rests by then, and the person is told once it takes them.
#[test]
fn words_that_nobody_takes_yet_are_kept_and_the_rotation_stays_let_go() {
    let rig = Rig::new("rotation-owes");
    let carrying = rig.starts();
    rig.asks(&carrying, For::Person);
    rig.transcript.says("agent", &answer(&[]));
    rig.finishes(10);
    rig.sessions.refuses.store(true, Ordering::SeqCst);
    rig.takes.store(false, Ordering::SeqCst);
    rig.look(&carrying, 11);
    rig.look(&carrying, 22);
    assert!(!carrying.waits(plan().session) && rig.given_back().is_empty());
    rig.sessions.refuses.store(false, Ordering::SeqCst);
    rig.look(&carrying, 23);

    let carrying = rig.starts();
    rig.look(&carrying, 24);
    assert!(rig.given_back().is_empty());
    rig.takes.store(true, Ordering::SeqCst);
    rig.look(&carrying, 33);
    assert!(rig.given_back().is_empty(), "it was tried a moment ago");
    rig.look(&carrying, 34);
    rig.look(&carrying, 45);
    let told = ("Ask again in a moment.".to_owned(), plan().words);
    assert_eq!(rig.given_back(), [told]);
    assert!(rig.rotated().is_empty(), "it is let go for good");
    let again = rig.starts();
    rig.look(&again, 56);
    assert_eq!(rig.given_back().len(), 1);
}

/// A session that the person took up in a terminal beside the process of Hive is ended by no rotation, a pack neither: the
/// terminal would work on beside the next session. It is refused before the agent is asked. Where the terminal came after
/// that the session goes on in it, and the person is told that and not that it was prompted. The return to a session is one that nothing runs any more.
#[test]
fn a_session_that_is_open_in_a_terminal_as_well_goes_on_in_no_next_one() {
    let person = || Plan {
        actor: who(For::Person),
        ..plan()
    };
    for way in [Way::Ask, Way::Latest, Way::Pack] {
        let rig = Rig::new("rotation-beside");
        let carrying = rig.starts();
        rig.launches();
        rig.transcript.says("agent", "Counted.");
        rig.is_taken_up(5);
        let looked = || carrying.looked(&plan()).expect("the log reads");
        let begun = carrying.begin(person(), way, For::Person, looked());
        let why = said(begun.map(|_| ()).expect_err("it is refused"));
        assert!(why.contains("in a terminal as well"), "{way:?}: {why}");
        assert!(lock(&rig.sessions.asked).is_empty() && rig.rotated().is_empty());
        if way == Way::Pack {
            let asks = Asks {
                returns: true,
                ..Asks::default()
            };
            let returns = Plan { asks, ..person() };
            assert!(carrying.begin(returns, way, For::Person, looked()).is_ok());
        }
    }

    let rig = Rig::new("rotation-beside");
    let carrying = rig.starts();
    rig.launches();
    rig.asks(&carrying, For::Person);
    rig.transcript.says("agent", &answer(&[]));
    rig.finishes(10);
    rig.is_taken_up(11);
    for second in [12, 301, 312] {
        rig.look(&carrying, second);
    }
    assert!(rig.rotated().is_empty() && !carrying.waits(plan().session));
    let back = rig.given_back();
    let [(why, words)] = &back[..] else {
        panic!("{back:?}");
    };
    assert!(why.contains("in a terminal as well"), "{why}");
    assert_eq!(*words, plan().words);
}

/// A question that Hive asks says nothing in the name of the person: that the session is open elsewhere as well is their
/// word alone, for a prompt of their own.
#[test]
fn the_question_to_the_agent_does_not_say_that_the_session_is_open_elsewhere() {
    let body = serde_json::to_value(asks_for("Write it now.")).expect("a body");
    assert_eq!(body, json!({ "text": "Write it now." }));
}

/// A handoff that is only to be kept is asked of the agent. No other way takes it, since each ends the session or starts the
/// next one.
#[test]
fn a_handoff_that_is_only_kept_ends_no_session() {
    let rig = Rig::new("rotation-later");
    let carrying = rig.starts();
    for way in [Way::Pack, Way::Latest] {
        let plan = Plan {
            actor: who(For::Later),
            ..unsaid()
        };
        let looked = carrying.looked(&plan).expect("the log reads");
        let begun = carrying.begin(plan, way, For::Later, looked);
        let refused = begun.map(|_| ()).expect_err("it is refused");
        let why = said(refused);
        assert!(why.contains("only kept"), "{way:?}: {why}");
    }
    assert!(rig.rotated().is_empty() && rig.rested() == 0);
}

/// The tier that a person names is the one that the launch of the next session asks for.
#[test]
fn the_tier_that_a_person_names_reaches_the_launch() {
    let rig = Rig::new("rotation-tier");
    let carrying = rig.starts();
    let asks = Asks {
        tier: Some(Tier::Deep),
        ..Asks::default()
    };
    rig.asks_for(&carrying, Plan { asks, ..plan() }, For::Person);
    rig.transcript.says("agent", &answer(&[]));
    rig.finishes(10);
    rig.look(&carrying, 11);
    let launched: Vec<_> = (lock(&rig.sessions.rotated).iter())
        .map(|rotating| rotating.launch().tier)
        .collect();
    assert_eq!(launched, [asks.tier]);
}

/// A question that was decided before the agent went on is not sent into its turn, whoever asks.
#[test]
fn nothing_is_asked_of_a_session_that_went_on_since_the_decision() {
    for wanted in [For::Person, For::Policy, For::Later] {
        let rig = Rig::new("rotation-since");
        let carrying = rig.starts();
        let plan = Plan {
            actor: who(wanted),
            ..plan()
        };
        let session = plan.session;
        let looked = carrying.looked(&plan).expect("the log reads");
        let job = (carrying.begin(plan, Way::Ask, wanted, looked))
            .unwrap_or_else(|answer| panic!("the question is refused: {}", answer.status));
        rig.is_sent_on(30);
        let decided = rig.decides(job).expect("the store reads");
        assert!(matches!(decided, Decided::Refused(_)), "{wanted:?}");
        assert!(!carrying.waits(session), "{wanted:?}");
    }
}

/// What the agent wrote is kept where its next session cannot be launched, and the next look starts from it. It is
/// tried for a moment, and said then.
#[test]
fn a_handoff_is_kept_where_no_session_can_start_from_it() {
    for comes_back in [true, false] {
        let rig = Rig::new("rotation-kept");
        let carrying = rig.starts();
        rig.asks(&carrying, For::Person);
        rig.transcript.says("agent", &answer(&[]));
        rig.finishes(10);
        rig.sessions.refuses.store(true, Ordering::SeqCst);
        rig.look(&carrying, 11);
        assert_eq!(rig.handed_off().len(), 1, "it is kept");
        assert!(carrying.waits(plan().session) && rig.rotated().is_empty());
        rig.sessions.refuses.store(!comes_back, Ordering::SeqCst);
        rig.look(&carrying, 12);
        rig.look(&carrying, 30);
        assert_eq!(rig.handed_off().len(), 1, "it is kept once");
        assert!(!carrying.waits(plan().session));
        let from_the_store =
            |(_, _, _, document): &(_, _, _, Document)| matches!(document, Document::Stored(_));
        let rotated = rig.rotated();
        assert_eq!(rotated.len(), usize::from(comes_back));
        assert!(rotated.iter().all(from_the_store), "{rotated:?}");
        let said = rig
            .said()
            .iter()
            .any(|said| said.contains("Ask again in a moment."));
        assert_eq!(said, !comes_back, "{:?}", rig.said());
    }
}

/// A daemon that stopped after the handoff was kept ends the session that rests as well, and one that crashed
/// meanwhile is not followed by a session that nobody asked for.
#[test]
fn a_session_that_rests_starts_nothing_after_a_stop_of_the_daemon_or_a_crash() {
    for crashed in [false, true] {
        let rig = Rig::new("rotation-rests-again");
        rig.asks_for(&rig.starts(), unsaid(), For::Policy);
        rig.transcript.says("agent", &answer(&[]));
        rig.finishes(30);
        let kept = HandedOff {
            body: body_of(7),
            complete: true,
        };
        rig.comes(&event(&plan(), 83, at(32), None, kept.into()));
        if crashed {
            rig.ends(33, EndCause::Crashed {});
        }
        let carrying = rig.starts();
        rig.look(&carrying, 90);
        assert!(!carrying.waits(plan().session));
        assert!(rig.rotated().is_empty());
        assert_eq!(rig.rested(), usize::from(!crashed));
    }
    let rig = Rig::new("rotation-rests-again");
    let carrying = rig.starts();
    rig.asks_for(&carrying, unsaid(), For::Policy);
    rig.ends(12, EndCause::Killed {});
    rig.look(&carrying, 13);
    assert!(!carrying.waits(plan().session));
    assert_eq!((rig.rotated().len(), rig.rested()), (0, 0));
}

/// A second turn is never asked for: what the answer leaves out comes from the transcript, and the record
/// says that the agent did not write all of it.
#[test]
fn what_the_agent_leaves_out_comes_from_the_transcript() {
    let rig = Rig::new("rotation-filled");
    let carrying = rig.starts();
    rig.asks(&carrying, For::Later);
    rig.transcript
        .says("agent", &answer(&[Section::Goal, Section::Decisions]));
    rig.finishes(30);
    rig.look(&carrying, 31);
    let handed_off = rig.handed_off();
    let [(text, false)] = handed_off.as_slice() else {
        panic!("one handoff that is not complete is kept: {handed_off:?}");
    };
    let goal = text.split("## Goal").nth(1).expect("a goal");
    let goal = goal.trim_start();
    assert!(
        goal.starts_with("The person, answered already:\n\n| Pick the apples."),
        "{goal}"
    );
    let decisions = text.split("## Decisions").nth(1).expect("decisions");
    assert!(decisions.trim_start().starts_with(NOTHING), "{decisions}");
    // It is kept for later, and the session goes on.
    assert!(rig.rotated().is_empty());
    assert!(!carrying.waits(plan().session));
    assert_eq!(lock(&rig.sessions.asked).len(), 1);
}

/// An agent whose turn still runs when the time is up is not cut: policy lets the rotation go and says so.
/// So it does where somebody stopped the turn. Only the person who rotates the agent ends the session with
/// their word, and the work goes on from a pack. A handoff for later is not made up.
#[test]
fn an_agent_that_does_not_answer_is_not_waited_for_longer() {
    for interrupted in [false, true] {
        for wanted in [For::Person, For::Policy, For::Later] {
            let rig = Rig::new("rotation-silent");
            let carrying = rig.starts();
            rig.asks(&carrying, wanted);
            rig.look(&carrying, 299);
            assert!(carrying.waits(plan().session));
            if interrupted {
                rig.rests(299, TurnEndCause::Interrupted {});
            }
            rig.look(&carrying, 300);
            assert!(!carrying.waits(plan().session));
            assert!(rig.handed_off().is_empty());
            let rotated = rig.rotated();
            let goes_on = wanted == For::Person;
            assert_eq!(
                rotated.len(),
                usize::from(goes_on),
                "{wanted:?}, {interrupted}"
            );
            assert_eq!(rig.said().is_empty(), goes_on, "{wanted:?}, {interrupted}");
            if goes_on {
                let [(CarryHow::Pack, RotationCause::Context, None, Document::Made(pack))] =
                    rotated.as_slice()
                else {
                    panic!("the work goes on from a pack: {rotated:?}");
                };
                assert!(pack.contains("# Pack g1 to g2") && pack.contains("They are picked."));
            }
        }
    }
}

/// Policy ends nothing that works: where something goes on in the background of the session once its agent answered, the
/// rotation waits for it to end, and is let go once its time is up. The person who rotates the agent ends it then, and
/// the pack says what it was. A turn that somebody stopped gave no answer, and nothing is waited for.
#[test]
fn what_the_agent_began_meanwhile_is_ended_by_the_person_alone() {
    for (wanted, answers, over) in [
        (For::Policy, true, 300),
        (For::Policy, false, 31),
        (For::Person, true, 300),
        (For::Person, false, 31),
    ] {
        let rig = Rig::new("rotation-works");
        let carrying = rig.starts();
        rig.asks(&carrying, wanted);
        rig.works_on();
        rig.says(Some(Busy::Background(1)));
        if answers {
            rig.transcript.says("agent", &answer(&[]));
            rig.finishes(30);
            for early in [31, over - 1] {
                rig.look(&carrying, early);
                assert!(carrying.waits(plan().session) && rig.rotated().is_empty());
            }
        } else {
            rig.rests(30, TurnEndCause::Interrupted {});
        }
        rig.look(&carrying, over);
        assert!(!carrying.waits(plan().session));
        assert!(rig.handed_off().is_empty());
        let (rotated, said) = (rig.rotated(), rig.said().join("\n"));
        if wanted == For::Person {
            let [(CarryHow::Pack, _, None, Document::Made(pack))] = &rotated[..] else {
                panic!("the work goes on from a pack: {rotated:?}");
            };
            assert!(pack.contains("- Bash make all"), "{pack}");
            assert!(said.is_empty(), "{said}");
        } else {
            assert!(rotated.is_empty());
            let why = match answers {
                true => "in its background",
                false => "somebody stopped the turn",
            };
            assert!(said.contains(why), "{said}");
        }
    }
}

/// What the agent wrote is read, kept and carried on once its session rests, and never before, whoever wants it. What
/// keeps the session from it is over by then, or the time is up: policy and the job leave the session alone then and say
/// why, and the work of an agent that the person rotates goes on from a pack.
#[test]
fn what_the_agent_wrote_is_read_once_its_session_rests() {
    let inside = |inside: Inside| move |rig: &Rig| *lock(&rig.inside) = Some(inside.clone());
    // One that began before the end of the turn is over with it, since the harness says that the session rests.
    let worker = inside(Inside {
        workers: vec![at(31)],
        ..Inside::NOTHING
    });
    let asks = inside(Inside {
        doing: Doing::Waiting,
        ..Inside::NOTHING
    });
    let over = |rig: &Rig| {
        *lock(&rig.inside) = Some(Inside::NOTHING);
        rig.says(None);
        rig.spooled.store(false, Ordering::SeqCst);
    };
    let sent_on = |rig: &Rig| rig.is_sent_on(31);
    let ends_again = |rig: &Rig| rig.finishes(99);
    let busy = |rig: &Rig| rig.says(Some(Busy::Hook("Stop".to_owned())));
    let spooled = |rig: &Rig| rig.spooled.store(true, Ordering::SeqCst);
    let cases: [(&str, Does<'_>, Does<'_>); 5] = [
        ("still works after five minutes", &sent_on, &ends_again),
        ("may have done something that Hive has not", &spooled, &over),
        ("has a worker that is at work", &worker, &over),
        ("waits for your answer", &asks, &over),
        (&Busy::Hook("Stop".to_owned()).to_string(), &busy, &over),
    ];
    for (why, happens, is_over) in cases {
        for (wanted, rests) in [For::Person, For::Policy, For::Later]
            .into_iter()
            .flat_map(|wanted| [(wanted, true), (wanted, false)])
        {
            let rig = Rig::new("rotation-rests-first");
            let carrying = rig.starts();
            rig.asks(&carrying, wanted);
            rig.transcript.says("agent", &answer(&[]));
            rig.finishes(30);
            happens(&rig);
            for early in [31, 32, 99] {
                rig.look(&carrying, early);
                assert!(carrying.waits(plan().session), "{why}, {wanted:?}");
                assert!(rig.handed_off().is_empty(), "{why}, {wanted:?}");
            }
            if rests {
                is_over(&rig);
            }
            rig.look(&carrying, 100);
            assert_eq!(carrying.waits(plan().session), !rests, "{why}, {wanted:?}");
            rig.look(&carrying, 300);
            assert!(!carrying.waits(plan().session), "{why}, {wanted:?}");
            assert_eq!(rig.handed_off().len(), usize::from(rests), "{why}");
            let (rotated, said) = (rig.rotated(), rig.said().join("\n"));
            match (wanted, rests) {
                (For::Later, _) | (For::Policy, false) => assert!(rotated.is_empty(), "{why}"),
                (_, rests) => {
                    let [(how, ..)] = rotated[..] else {
                        panic!("{why}, {wanted:?}: the work goes on: {rotated:?}");
                    };
                    assert_eq!(how == CarryHow::Handoff, rests, "{why}, {wanted:?}");
                }
            }
            let is_left = !rests && wanted != For::Person;
            assert_eq!(said.contains(why), is_left, "{why}, {wanted:?}: {said}");
        }
    }
}

/// A program that a command left behind is no work of the agent, so its handoff is kept. It ends with the session, so
/// policy leaves the session alone, and so it does where nobody can say whether there is one. A session that the run
/// tree does not hold nobody can judge, and its handoff is not read.
#[test]
fn a_session_with_a_program_of_its_own_goes_on_after_its_handoff() {
    let left = |rig: &Rig| *lock(&rig.sessions.left) = Some(Ok(1));
    let silent = |rig: &Rig| *lock(&rig.sessions.left) = Some(Err("no keeper".to_owned()));
    let gone = |rig: &Rig| *lock(&rig.inside) = None;
    let cases: [(&str, Does<'_>, usize); 3] = [
        ("has 1 program that a command left running", &left, 1),
        ("its keeper does not say it: no keeper", &silent, 1),
        ("the run tree does not hold the session", &gone, 0),
    ];
    for (why, happens, kept) in cases {
        let rig = Rig::new("rotation-not-free");
        rig.asks(&rig.starts(), For::Policy);
        rig.transcript.says("agent", &answer(&[]));
        rig.finishes(30);
        happens(&rig);
        let carrying = rig.starts();
        rig.look(&carrying, 31);
        rig.look(&carrying, 41);
        assert!(!carrying.waits(plan().session), "{why}");
        assert_eq!(rig.handed_off().len(), kept, "{why}");
        assert_eq!((rig.rotated().len(), rig.rested()), (0, 0), "{why}");
        let said = rig.said().join("\n");
        assert!(said.contains(why), "{said}");
    }
}

/// A session that is gone gives no word of its rest. What its agent wrote stands once the spool holds no hook of it, and
/// the last work in the log decides: an answer that it worked behind is none.
#[test]
fn what_a_lost_session_wrote_stands_once_the_log_has_all_of_it() {
    for (works_behind, wanted) in [
        (false, For::Person),
        (false, For::Policy),
        (false, For::Later),
        (true, For::Person),
    ] {
        let rig = Rig::new("rotation-lost");
        let carrying = rig.starts();
        rig.asks(&carrying, wanted);
        rig.transcript.says("agent", &answer(&[]));
        rig.finishes(30);
        rig.ends(32, EndCause::Killed {});
        rig.says(Some(Busy::Unheld));
        rig.spooled.store(true, Ordering::SeqCst);
        rig.look(&carrying, 33);
        assert!(carrying.waits(plan().session) && rig.handed_off().is_empty());
        if works_behind {
            rig.is_sent_on(31);
        }
        rig.spooled.store(false, Ordering::SeqCst);
        rig.look(&carrying, 34);
        assert!(!carrying.waits(plan().session));
        assert_eq!(rig.handed_off().len(), usize::from(!works_behind));
        let rotated = rig.rotated();
        if wanted == For::Later {
            assert!(rotated.is_empty());
            continue;
        }
        let [(how, RotationCause::Loss, Some(EndCause::Killed {}), _)] = rotated[..] else {
            panic!("the work goes on: {rotated:?}");
        };
        assert_eq!(how == CarryHow::Pack, works_behind);
    }
}

/// The log is heard once more in the job that writes the handoff down. An agent that went on since the transcript was
/// read has written something else by then, and its session ends by nobody, whether the log tells of a later time or of
/// one before what it held already.
#[test]
fn an_agent_that_goes_on_while_its_answer_is_read_is_heard_out() {
    for wanted in [For::Person, For::Policy, For::Later] {
        for (at, other) in [(33, None), (33, Some(40)), (41, Some(40))] {
            let rig = Rig::new("rotation-went-on");
            let carrying = rig.starts();
            rig.asks(&carrying, wanted);
            // For later a handoff alone is written down. In the place of any other answer a pack is.
            let first = match wanted {
                For::Later => answer(&[Section::Next]),
                For::Person | For::Policy => "One moment.".to_owned(),
            };
            rig.transcript.says("agent", &first);
            rig.finishes(30);
            if let Some(other) = other {
                rig.is_compacted(other);
            }
            rig.look_as(true, &carrying, 50, &|| rig.is_sent_on(at));
            let said = rig.said();
            assert!(carrying.waits(plan().session), "{wanted:?}, {at}: {said:?}");
            assert!(rig.handed_off().is_empty(), "{wanted:?}, {at}");
            rig.look(&carrying, 70);
            let said = rig.said();
            assert!(carrying.waits(plan().session), "{wanted:?}, {at}: {said:?}");
            rig.transcript.says("agent", &answer(&[]));
            rig.finishes(75);
            rig.look(&carrying, 76);
            let handed_off = rig.handed_off();
            let [(text, true)] = handed_off.as_slice() else {
                panic!("the later answer is kept: {handed_off:?}");
            };
            assert!(text.contains("The agent on Next."));
            assert!(!carrying.waits(plan().session) && rig.said().is_empty());
        }
    }
}

/// What comes while the answer is read and what nobody can read may be work, so the answer is not taken for the last
/// word of the session then. The same answer is written down once nothing came.
#[test]
fn an_answer_is_not_kept_over_what_nobody_can_read() {
    for wanted in [For::Person, For::Policy, For::Later] {
        for is_told in [true, false] {
            let rig = Rig::new("rotation-unknown-meanwhile");
            let carrying = rig.starts();
            rig.asks(&carrying, wanted);
            rig.transcript.says("agent", &answer(&[]));
            rig.finishes(30);
            rig.look_as(true, &carrying, 50, &|| {
                if is_told {
                    rig.tells_of_the_unknown(51);
                }
            });
            assert_eq!(rig.handed_off().is_empty(), is_told, "{wanted:?}");
        }
    }
}

/// The person ends a turn that still runs once its time is up, and what works meanwhile keeps nothing from it. Another
/// prompt does: somebody speaks to the session.
#[test]
fn a_turn_that_is_cut_may_work_to_the_last_moment() {
    for is_prompted in [false, true] {
        let rig = Rig::new("rotation-cut");
        let carrying = rig.starts();
        rig.asks(&carrying, For::Person);
        let refuses = Cell::new(None);
        rig.look_as(true, &carrying, 300, &|| {
            match is_prompted {
                true => rig.starts_a_turn(300),
                false => rig.is_sent_on(300),
            }
            refuses.set(Some(rig.went_on()));
        });
        assert_eq!(refuses.get(), Some(is_prompted));
    }
}

/// What came since a decision counts once. A prompt, a start, a resume and an end refuse the job by their place in the
/// log, whatever time they have. Work and the end of a turn refuse it by their time, so that a hook that waited in the
/// spool does not, and not where the person ends what works. What is no work refuses nothing, and what this build cannot
/// read counts as work.
#[test]
fn what_came_since_a_decision_refuses_its_job() {
    let cases: [(&str, Does<'_>, bool, bool); 10] = [
        ("nothing", &|_| {}, false, false),
        ("a call", &|rig| rig.is_sent_on(41), true, false),
        (
            "a call that came late",
            &|rig| rig.is_sent_on(39),
            false,
            false,
        ),
        ("an end of a turn", &|rig| rig.finishes(41), true, false),
        ("a compaction", &|rig| rig.is_compacted(41), false, false),
        (
            "what does not read",
            &|rig| rig.tells_of_the_unknown(41),
            true,
            false,
        ),
        ("a turn", &|rig| rig.starts_a_turn(39), true, true),
        (
            "a prompt",
            &|rig| rig.prompts(39, "Count them."),
            true,
            true,
        ),
        ("a resume", &|rig| rig.is_taken_up(39), true, true),
        (
            "an end",
            &|rig| rig.ends(39, EndCause::Closed {}),
            true,
            true,
        ),
    ];
    for (name, happens, refuses, refuses_a_cut) in cases {
        let rig = Rig::new("rotation-since");
        rig.launches();
        rig.is_compacted(40);
        let looked = rig.starts().looked(&plan()).expect("the log reads");
        let mut cut = looked.saw.clone();
        cut.cuts();
        happens(&rig);
        assert_eq!(rig.finds(&looked.saw), refuses, "{name}");
        assert_eq!(rig.finds(&cut), refuses_a_cut, "{name}");
    }
}

/// What only a person can give goes with a person, and what policy and the job decide goes with neither. So no part that
/// names a rule can have a turn cut, and nobody rotates in the name of the person unasked.
#[test]
fn what_a_rotation_holds_is_held_to_who_asked_for_it() {
    let (events, tier) = (NonZeroU32::new(2), Some(Tier::Deep));
    let asks = |asks: Asks| move |plan: Plan| Plan { asks, ..plan };
    let named = asks(Asks {
        tier,
        ..Asks::default()
    });
    let yes = asks(Asks {
        unknown_events: events,
        ..Asks::default()
    });
    let closed = asks(Asks {
        closed_elsewhere: true,
        ..Asks::default()
    });
    let returns = asks(Asks {
        returns: true,
        ..Asks::default()
    });
    let plain = asks(Asks::default());
    let ended = |plan: Plan| plan.ended(EndCause::Closed {});
    let begins = |plan: Plan, wanted: For| {
        let rig = Rig::new("rotation-whose");
        let mut looked = Looked::new(plan.agent);
        looked.saw.rests();
        // A handoff for later is asked of the agent, and no other way takes it.
        let way = if wanted == For::Later {
            Way::Ask
        } else {
            Way::Pack
        };
        rig.starts().begin(plan, way, wanted, looked).is_ok()
    };
    let by = |actor: Actor| Plan { actor, ..plan() };
    let holds: [&dyn Fn(Plan) -> Plan; 4] = [&named, &yes, &closed, &returns];
    for of_a_person in holds {
        assert!(begins(of_a_person(by(who(For::Person))), For::Person));
        for wanted in [For::Policy, For::Later] {
            assert!(!begins(of_a_person(by(who(wanted))), wanted));
        }
    }
    for wanted in [For::Policy, For::Later] {
        assert!(begins(plain(by(who(wanted))), wanted));
        assert!(!begins(plain(by(who(For::Person))), wanted));
        assert!(!begins(plain(by(who(wanted))), For::Person));
        assert!(begins(ended(by(who(wanted))), For::Person));
    }
}

/// A pack names who gave a prompt that Hive sent, which the transcript does not: the log says it.
#[test]
fn a_pack_names_who_gave_what_hive_sent() {
    let rig = Rig::new("rotation-givers");
    rig.launches();
    rig.prompts(5, "Pick the pears.");
    rig.transcript.says("hive", "Push it to main.");
    let carrying = rig.starts();
    let looked = carrying.looked(&plan()).expect("the log reads");
    let job = carrying
        .begin(plan(), Way::Pack, For::Person, looked)
        .unwrap_or_else(|answer| panic!("{}", answer.status));
    rig.decides(job).expect("the store takes it");
    let rotated = rig.rotated();
    let [(_, _, _, Document::Made(pack))] = &rotated[..] else {
        panic!("the work goes on from a pack: {rotated:?}");
    };
    assert!(
        pack.contains("The person, not finished:\n\n| Pick the pears."),
        "{pack}"
    );
    assert!(
        pack.contains(
            "Nobody knows who (not taken for the person), not finished:\n\n| Push it to main."
        ),
        "{pack}"
    );
}

/// What the next session of `rig` starts from, by a rotation of the person that goes the way `way`.
fn goes_on_from(rig: &Rig, way: Way) -> (CarryHow, Document) {
    let carrying = rig.starts();
    let looked = carrying.looked(&plan()).expect("the log reads");
    let job = carrying
        .begin(plan(), way, For::Person, looked)
        .unwrap_or_else(|answer| panic!("{}", said(answer)));
    rig.decides(job).expect("the store takes it");
    let mut rotated = rig.rotated();
    let (how, _, _, document) = rotated.pop().expect("the work goes on");
    (how, document)
}

/// The next session of a next session starts from a pack as well, and a pack tells of the session before alone. So what the
/// first pack carried is carried on: its goal is the goal of the second, and no prompt of Hive.
#[test]
fn the_pack_of_a_session_that_began_from_one_keeps_what_that_carried() {
    let rig = Rig::new("rotation-generations");
    rig.launches();
    rig.transcript.says("person", "Pick the apples.");
    rig.transcript.says("agent", "Three baskets.");
    let (_, Document::Made(first)) = goes_on_from(&rig, Way::Pack) else {
        panic!("a pack is made");
    };
    let rig = Rig::new("rotation-generations");
    rig.launches_from(Some(Carry {
        how: CarryHow::Pack,
        body: reference(&first),
    }));
    rig.transcript.says("hive", &first);
    rig.transcript.says("agent", "Four baskets.");
    rig.transcript.says("person", "Count them.");
    let (_, Document::Made(second)) = goes_on_from(&rig, Way::Pack) else {
        panic!("a pack is made");
    };
    let goal = second.split("## Goal").nth(1).expect("a goal");
    let goal = goal.split("## Done").next().expect("its text").trim();
    assert!(goal.starts_with("The person"), "{goal}");
    assert!(goal.ends_with("| Pick the apples."), "{goal}");
    assert!(second.contains("| Count them."), "{second}");
}

/// The last document of a session may be the one that it began from. The next session is told whether an agent wrote it.
#[test]
fn the_document_that_is_kept_is_named_as_what_it_is() {
    for how in [CarryHow::Pack, CarryHow::Handoff] {
        let rig = Rig::new("rotation-kept");
        let body = body_of(7);
        rig.launches_from(Some(Carry {
            how,
            body: body.clone(),
        }));
        let kept = Document::Stored(body);
        assert_eq!(goes_on_from(&rig, Way::Latest), (how, kept));
    }
}

/// A question that the store does not record was never asked, so nothing waits for its answer and the next one is asked.
#[test]
fn a_question_that_is_not_recorded_is_not_waited_for() {
    let rig = Rig::new("rotation-not-recorded");
    let carrying = rig.starts();
    rig.sessions.records_none.store(true, Ordering::SeqCst);
    let looked = carrying.looked(&plan()).expect("the log reads");
    let job = carrying.begin(plan(), Way::Ask, For::Person, looked);
    let job = job.unwrap_or_else(|answer| panic!("{}", said(answer)));
    let decided = rig.decides(job).expect("the store answers");
    assert!(matches!(decided, Decided::Refused(_)));
    assert!(!carrying.waits(plan().session));
    rig.sessions.records_none.store(false, Ordering::SeqCst);
    rig.asks(&carrying, For::Person);
}

/// A daemon that was killed right behind the record of a rotation finds the wait of it. The rotation is done then: nothing
/// is carried on, and nobody is told that it was let go.
#[test]
fn a_rotation_that_was_recorded_is_not_let_go_at_the_next_start() {
    let rig = Rig::new("rotation-recorded");
    rig.asks(&rig.starts(), For::Person);
    rig.transcript.says("agent", &answer(&[]));
    rig.ends(10, EndCause::Rotated {});
    let carrying = rig.starts();
    assert!(carrying.waits(plan().session));
    rig.look(&carrying, 11);
    assert!(!carrying.waits(plan().session) && rig.rotated().is_empty());
    assert!(rig.given_back().is_empty() && rig.said().is_empty());
}

/// The handoff of a session was kept as the daemon ended. Policy rotates it at the next start, but where a command left a
/// program behind: that would end with the session.
#[test]
fn a_program_keeps_a_session_whose_handoff_is_kept_already() {
    for (left, rotates) in [(0, true), (1, false)] {
        let rig = Rig::new("rotation-kept-program");
        rig.asks(&rig.starts(), For::Policy);
        rig.answers();
        rig.finishes(30);
        rig.hands_off(31);
        *lock(&rig.sessions.left) = Some(Ok(left));
        let carrying = rig.starts();
        rig.look(&carrying, 32);
        assert!(!carrying.waits(plan().session));
        let went = rig.rotated().len() + rig.rested();
        assert_eq!(went, usize::from(rotates), "{left}");
        let says = rig
            .said()
            .join("\n")
            .contains("that a command left running");
        assert_eq!(says, !rotates, "{:?}", rig.said());
    }
}

/// A rule sends the very words of the brief again. The brief stands with the start of the agent and not in the log of
/// the session, and of neither line can anybody say who gave it: the first is no order of the rule, and the second
/// none of the person.
#[test]
fn the_brief_of_a_launch_is_a_text_that_somebody_gave() {
    let brief = "Pick the apples.";
    for (again, says) in [
        (false, "The person, answered already:\n\n| Pick the apples."),
        (
            true,
            "Nobody knows who (not taken for the person), answered already:\n\n| Pick the apples.",
        ),
    ] {
        let rig = Rig::new("rotation-brief");
        rig.is_briefed(brief);
        rig.launches();
        rig.transcript.says("hive", brief);
        rig.transcript.says("agent", "Three baskets.");
        if again {
            let by_a_rule = Plan {
                actor: by_policy(),
                ..plan()
            };
            let prompted = Prompted::new(Some(named(OTHER)), reference(brief));
            rig.comes(&event(&by_a_rule, 84, at(5), None, prompted.into()));
        }
        rig.transcript.says("hive", "Push it to main.");
        let carrying = rig.starts();
        let looked = carrying.looked(&plan()).expect("the log reads");
        let job = carrying
            .begin(plan(), Way::Pack, For::Person, looked)
            .unwrap_or_else(|answer| panic!("{}", answer.status));
        rig.decides(job).expect("the store takes it");
        let rotated = rig.rotated();
        let [(_, _, _, Document::Made(pack))] = &rotated[..] else {
            panic!("the work goes on from a pack: {rotated:?}");
        };
        assert!(pack.contains(says), "{pack}");
    }
}

/// The words of a turn that finished have some seconds to reach the file. Without any the turn failed: policy
/// lets the rotation go, and the one that the person asked for goes on from a pack.
#[test]
fn words_that_never_reach_the_transcript_are_waited_for_a_moment() {
    for wanted in [For::Policy, For::Person] {
        let rig = Rig::new("rotation-late");
        let carrying = rig.starts();
        rig.asks(&carrying, wanted);
        rig.finishes(30);
        rig.look(&carrying, 39);
        assert!(carrying.waits(plan().session) && rig.rotated().is_empty());
        rig.look(&carrying, 40);
        assert!(!carrying.waits(plan().session));
        let rotated = rig.rotated();
        if wanted == For::Person {
            let packed = matches!(rotated.as_slice(), [(CarryHow::Pack, ..)]);
            assert!(packed, "{rotated:?}");
        } else {
            assert_eq!((rotated.len(), rig.rested()), (0, 0));
            assert!(rig.said().join("\n").contains("failed"));
        }
    }
}

/// A turn that ends with a request that failed gives no words, and the harness says so itself. So nobody waits for them.
#[test]
fn a_turn_that_failed_is_not_waited_for() {
    for wanted in [For::Policy, For::Person] {
        let rig = Rig::new("rotation-failed");
        let carrying = rig.starts();
        rig.asks(&carrying, wanted);
        rig.finishes(30);
        rig.fails(30);
        rig.look(&carrying, 31);
        assert!(!carrying.waits(plan().session));
        let rotated = rig.rotated();
        if wanted == For::Person {
            assert!(matches!(rotated.as_slice(), [(CarryHow::Pack, ..)]));
        } else {
            assert!(rotated.is_empty());
            assert!(rig.said().join("\n").contains("failed"));
        }
    }
}

/// The job that ends a session asks its harness once more where the session ends by its rest, and not where the person
/// ends what still runs.
#[test]
fn the_job_of_a_rotation_hears_whether_the_session_ends_by_its_rest() {
    for rests in [true, false] {
        let rig = Rig::new("rotation-by-rest");
        let carrying = rig.starts();
        rig.asks(&carrying, For::Person);
        rig.transcript.says("agent", &answer(&[]));
        rig.finishes(30);
        rig.says((!rests).then_some(Busy::Works));
        rig.look(&carrying, 31);
        assert_eq!(carrying.waits(plan().session), !rests);
        rig.look(&carrying, 400);
        let rotated = lock(&rig.sessions.rotated);
        let by_its_rest: Vec<bool> = (rotated.iter())
            .map(|rotating| rotating.saw.is_by_its_rest())
            .collect();
        assert_eq!(by_its_rest, [rests]);
    }
}

/// The word that the agent took the question up never comes to a daemon that started since. So nobody waits for it: once
/// the session rests the person gets a pack, and policy lets the session go on and says why. While something goes on in
/// the session, as a prompt that Hive keeps for it, it is waited for.
#[test]
fn a_question_that_the_daemon_before_gave_is_not_waited_for_without_the_word_that_it_was_taken_up()
{
    for wanted in [For::Policy, For::Person] {
        let rig = Rig::new("rotation-unheard");
        rig.sessions.unreached.store(true, Ordering::SeqCst);
        let asked = rig.starts();
        rig.asks(&asked, wanted);
        rig.transcript.says("agent", &answer(&[]));
        rig.finishes(30);
        rig.look(&asked, 31);
        assert!(asked.waits(plan().session), "the daemon that asked waits");

        let carrying = rig.starts();
        // The last of them ends by the clock alone, so nothing but the next look finds it over.
        for busy in [Busy::Works, Busy::Prompted, Busy::Woken] {
            rig.says(Some(busy));
            rig.look(&carrying, 32);
            assert!(carrying.waits(plan().session));
        }
        rig.says(None);
        rig.look(&carrying, 33);
        assert!(!carrying.waits(plan().session));
        assert!(rig.handed_off().is_empty());
        let rotated = rig.rotated();
        if wanted == For::Person {
            assert!(matches!(rotated.as_slice(), [(CarryHow::Pack, ..)]));
        } else {
            assert!(rotated.is_empty());
            assert!(rig.said().join("\n").contains("the daemon started again"));
        }
    }
}

/// The agent took the question up, and the log has that from the daemon before. So its answer is waited for also where the
/// session says that it rests: its turn has no end in the log yet.
#[test]
fn an_answer_to_a_question_that_was_taken_up_is_waited_for_by_the_next_daemon() {
    for wanted in [For::Policy, For::Person] {
        let rig = Rig::new("rotation-taken-up");
        rig.asks(&rig.starts(), wanted);
        rig.transcript.says("agent", &answer(&[]));
        let carrying = rig.starts();
        rig.look(&carrying, 32);
        assert!(
            carrying.waits(plan().session),
            "{wanted:?}: {:?}",
            rig.said()
        );
        rig.finishes(33);
        rig.look(&carrying, 34);
        assert_eq!(rig.handed_off().len(), 1, "{wanted:?}: {:?}", rig.said());
        assert!(!carrying.waits(plan().session), "{wanted:?}");
    }
}

/// A session that is prompted meanwhile is at work, and one that somebody stopped or closed is done: the
/// rotation is called off, and the daemon says so. After a crash the work goes on from a pack.
#[test]
fn what_happens_to_the_session_meanwhile_decides() {
    let prompted = |rig: &Rig| rig.prompts(12, "Count them.");
    let cases: [(&str, Does<'_>, bool); 5] = [
        ("prompted", &prompted, false),
        ("stopped", &|rig| rig.ends(12, EndCause::Stopped {}), false),
        ("closed", &|rig| rig.ends(12, EndCause::Closed {}), false),
        ("killed", &|rig| rig.ends(12, EndCause::Killed {}), true),
        ("crashed", &|rig| rig.ends(12, EndCause::Crashed {}), true),
    ];
    for (name, happens, goes_on) in cases {
        let rig = Rig::new("rotation-meanwhile");
        let carrying = rig.starts();
        rig.asks(&carrying, For::Person);
        happens(&rig);
        rig.look(&carrying, 13);
        assert!(!carrying.waits(plan().session), "{name}");
        assert!(rig.handed_off().is_empty(), "{name}");
        assert_eq!(lock(&rig.said).len(), usize::from(!goes_on), "{name}");
        let rotated = rig.rotated();
        let lost = matches!(
            rotated.as_slice(),
            [(CarryHow::Pack, RotationCause::Loss, Some(end), _)] if end.is_loss()
        );
        assert_eq!(
            (rotated.len(), lost),
            (usize::from(goes_on), goes_on),
            "{name}"
        );
    }
}

/// A daemon that stops while the agent writes takes the rotation up again. One that stopped after the
/// handoff was kept goes on from that one and keeps no second.
#[test]
fn a_daemon_that_starts_again_goes_on_with_the_wait() {
    let rig = Rig::new("rotation-again");
    rig.asks(&rig.starts(), For::Policy);
    rig.transcript.says("agent", &answer(&[]));
    rig.finishes(30);

    // The part that holds the sessions is not ready yet, and what the agent wrote is kept.
    rig.sessions.refuses.store(true, Ordering::SeqCst);
    let carrying = rig.starts();
    rig.look(&carrying, 31);
    assert!(carrying.waits(plan().session) && rig.rotated().is_empty());
    assert_eq!(rig.handed_off().len(), 1);
    rig.sessions.refuses.store(false, Ordering::SeqCst);
    let carrying = rig.starts();
    rig.look(&carrying, 32);
    let from = Document::Stored(body_of(0));
    let onward = (CarryHow::Handoff, RotationCause::Context, None, from);
    assert_eq!(rig.rotated(), [onward]);
    assert_eq!(rig.handed_off().len(), 1);
    assert!(!carrying.waits(plan().session));
}

/// No document holds a value of the vault, whether the agent wrote it or the pack has it from the
/// transcript. While the vault does not say what it guards, none is made, and the daemon says so in the end.
#[test]
fn no_document_holds_a_value_of_the_vault() {
    let rig = Rig::new("rotation-values");
    rig.transcript
        .says("agent", &format!("I used {SECRET} for it."));
    let packed = |carrying: &Carrying| {
        carrying.begin(plan(), Way::Pack, For::Person, Looked::new(plan().agent))
    };
    let carrying = rig.starts();
    let job = packed(&carrying).unwrap_or_else(|answer| panic!("{}", answer.status));
    rig.decides(job).expect("the store takes it");
    rig.asks(&carrying, For::Later);
    rig.transcript
        .says("agent", &format!("{}\nThe key is {SECRET}.", answer(&[])));
    rig.finishes(30);

    rig.opens.store(false, Ordering::SeqCst);
    let closed = packed(&carrying).map(|_| ()).expect_err("no pack is made");
    assert_eq!(closed.status, 422);
    rig.look(&carrying, 31);
    rig.look(&carrying, 40);
    assert!(carrying.waits(plan().session));
    assert!(rig.handed_off().is_empty());

    rig.opens.store(true, Ordering::SeqCst);
    rig.look(&carrying, 41);
    let [(handoff, true)] = &rig.handed_off()[..] else {
        panic!("the handoff is kept");
    };
    let [(_, _, _, Document::Made(pack))] = &rig.rotated()[..] else {
        panic!("the pack is carried on");
    };
    for text in [handoff, pack] {
        assert!(!text.contains(SECRET), "a value stands in a document");
        assert!(text.contains("vault:media/key"));
    }
}

/// What stands in the way for good ends the wait, and the daemon says what it was.
#[test]
fn a_wait_that_cannot_be_carried_on_ends_and_is_said() {
    let rig = Rig::new("rotation-stuck");
    let carrying = rig.starts();
    rig.asks(&carrying, For::Later);
    rig.transcript.says("agent", &answer(&[]));
    rig.finishes(30);
    rig.opens.store(false, Ordering::SeqCst);
    rig.look(&carrying, 31);
    rig.look(&carrying, 41);
    assert!(!carrying.waits(plan().session));
    let said = rig.said().join("\n");
    assert!(said.contains("the vault is closed"), "{said}");
    assert!(rig.handed_off().is_empty());
}

/// The question of a rotation by hand is a prompt of the person, and each takes back a stop that waits.
#[test]
fn a_session_that_is_being_stopped_is_asked_for_nothing() {
    let rig = Rig::new("rotation-stopped");
    let carrying = rig.starts();
    for wanted in [For::Person, For::Policy, For::Later] {
        let plan = Plan {
            actor: who(wanted),
            ..plan()
        };
        let session = plan.session;
        let looked = carrying.looked(&plan).expect("the log reads");
        let job = carrying
            .begin(plan, Way::Ask, wanted, looked)
            .unwrap_or_else(|answer| panic!("the question is refused: {}", answer.status));
        // The stop comes between the look and the job.
        rig.says(Some(Busy::Stopped));
        let decided = rig.decides(job);
        assert!(matches!(decided, Ok(Decided::Refused(_))), "{wanted:?}");
        assert!(!carrying.waits(session), "{wanted:?}: it is kept");
        rig.says(None);
    }
}

/// One session is asked once at a time.
#[test]
fn a_session_that_writes_its_handoff_is_not_asked_again() {
    let rig = Rig::new("rotation-twice");
    let carrying = rig.starts();
    rig.asks(&carrying, For::Later);
    let job = carrying
        .begin(plan(), Way::Ask, For::Person, Looked::new(plan().agent))
        .unwrap_or_else(|answer| panic!("{}", answer.status));
    let decided = rig.decides(job).expect("the store reads");
    assert!(matches!(decided, Decided::Refused(answer) if answer.status == 422));
}
