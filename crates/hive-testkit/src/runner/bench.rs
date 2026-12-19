//! The bench: a scenario played in one process, into a golden log.
//!
//! The bench does one place of the plan at a time, on one thread.
//!
//! - **A step of a session** goes through the engine and the dialect of the session's harness into
//!   bytes. A carrier of the same process ([`Direct`]) hands them to the adapter of that harness as
//!   the input of their surface's source, and the events of the adapter go into the log. An ask of the adapter
//!   is answered as the rules answer where no rule matches, [`Answer::go_on`], through the reply of
//!   the adapter, and the reply goes back to the engine: no list of rules runs on the bench. The ask
//!   before a prompt that the plan holds ([`Plan::held`]) is answered with a hold instead, by the
//!   rule [`HOLDS`], as the cache guard holds a prompt that nobody typed.
//! - **An event that Hive writes itself** is written as the scenario states it (the module doc of
//!   [`crate::scenario`], "What Hive writes"). Its text is read by `ReadEvent::from_text`, and the
//!   event is made again by `Event::new`: an entry that does not read in full as its kind fails the
//!   play. Around a session that Hive launched, the bench writes the launch and the rotations. An
//!   entry about a session that the person started may come before the first event of the
//!   session, as the start of a run around it does: its tree is then the one that the adapter of
//!   its harness derives for it ([`Tree::by_hand`]), and the start of such a run has the person as
//!   its actor. An entry that names its actor, a rule, has that actor, and its data is read as the
//!   version of its kind that the entry names, and brought up to the latest as a stored event is.
//! - **A wait** is given what the plan pairs with it as the session comes to it
//!   ([`Plan::steers`]): the follow-up, the interrupt or the stop of its drive, or for a wait for
//!   the workers their end, which the plan puts before the wait. The bench pairs nothing of its
//!   own.
//! - **A drive** whose stop no wait takes ends the script that the plan names at once: Hive
//!   stopped it at the person's word, so the bench writes its end as `stopped`, by the person,
//!   where Hive knows its session, and plays no step of it or of a later generation after. A
//!   command line and a call of the API change nothing on the bench, where no daemon runs: what
//!   they make Hive write is an entry of `hive:`.
//! - **At a checkpoint** the bench states the standing of the log so far
//!   ([`crate::golden::standing`]), in the world of the plan, with the project tree after every
//!   move at or before the checkpoint. Of two checkpoints after the same number of events, the
//!   later stays.
//!
//! An event whose text equals the last text under its id is not written again, and one that
//! differs is a new line: a store takes it in the place of the text that its id holds where it
//! comes first by the rule of the store, and keeps it out otherwise, as the format of a golden log
//! says ([`crate::mock_api::golden`]). After the first event the bench
//! writes an event of the kind `later.thing`, which no build knows, and on the last event that
//! reads the field `region`, which no build knows, as the seed log of the mock writes them: so
//! that whatever plays the log is held to keeping both.
//!
//! # What the bench states of the world
//!
//! The ids of the world are made at the place 0, in the order of the file: the home node, the
//! person, the other nodes, the projects and the accounts. An account of the world is a
//! subscription at the provider `hive-fake`. The prices of the requests are the kit's own list
//! ([`MODELS`]), and a node counts as online for an hour after it last reported. A session runs
//! on the home node, or on the node of the world that its file names, and reports from there.
//!
//! # Why the same log on every system
//!
//! - **The clock.** The bench holds a simulated clock, sets it to the time of each place before
//!   it plays the place, and hands it to the adapter. Nothing else reads a time.
//! - **The ids.** An id that is derived comes from the names of the scenario. An id that is made
//!   comes from that clock and from entropy seeded with the scenario's seed, drawn in the order of
//!   the places.
//! - **The order.** One place at a time, on one thread.
//! - **The line endings.** The writer of the log writes line feeds, and the repository keeps them
//!   (`.gitattributes`).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use hive_adapter::{Adapter, Cx, Input, Known, Tree};
use hive_api::contract::query::Day;
use hive_core::account::{Account, AccountFields, AccountKind, AccountName, ProviderName};
use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::cost::{CacheLifetime, Money, PriceTable, PriceTableFields, TokenClass, TokenRow};
use hive_core::event::{
    Data, Event, EventError, EventFields, EventId, Keying, KindName, ReadEvent, ReportKey, Source,
    Why, agent, needs, run, session,
};
use hive_core::id::{
    AccountId, AgentId, ExternalId, NodeId, PersonId, ProjectId, RunId, SessionId, WorkspaceId,
};
use hive_core::name::{AgentName, LandscapeName, ProjectName, RuleName, RunName, ScheduleName};
use hive_core::needs::{NeedsYouId, NeedsYouKind, NeedsYouOption, RaisedItem, RaisedItemFields};
use hive_core::placement::DialSetting;
use hive_core::spine::{EndCause, Hosting, Project, ProjectFields, RotationCause, Trigger};
use hive_core::time::{Duration, Timestamp};
use hive_rules::contract::{Answer, Go, Point};
use serde_json::Value;
use serde_json::value::RawValue;

use crate::fake::adapter::NativeAdapter;
use crate::fake::carry::{Carry, Direct};
use crate::fake::dialect::Dialect;
use crate::fake::engine::{Came, Emitted, Engine, Next};
use crate::fake::native::Native;
use crate::fake::script::{Awaited, Step};
use crate::golden::build::LogBuilder;
use crate::golden::format::{Checkpoint, GoldenLog, InstallationFacts, LogError, VIEWS};
use crate::golden::standing::{Standing, Stated};
use crate::scenario::HiveSays;
use crate::scenario::expand::{Place, Plan, Steered};

/// The rule in whose name the bench holds a prompt that the plan holds.
pub const HOLDS: &str = "scenario-holds";

/// The answer to the ask before a prompt that the plan holds.
fn hold() -> Answer {
    Answer {
        go: Go::Held {
            by: HOLDS
                .parse()
                .unwrap_or_else(|error| unreachable!("{HOLDS} is the name of a rule: {error:?}")),
            reason: "the scenario holds this prompt".to_owned(),
            item: None,
        },
        ..Answer::go_on()
    }
}

/// Why a play on the bench did not give a log.
#[derive(Debug)]
pub enum NotPlayed {
    /// A step that the adapter did not observe, with its place.
    Unobserved(u64, String),
    /// An event that Hive writes itself and that does not read as its kind, with its place.
    NotAnEvent(u64, String),
    /// A session that waits for something that the scenario never sends, or a step that the play
    /// does not reach.
    Stuck(String),
    /// The log that the play gave does not read.
    Log(LogError),
    /// A plan that the bench cannot play: a world whose names are no names of their kind, or a
    /// plan that does not hold one thing at each place.
    Unplayable(String),
}

impl std::fmt::Display for NotPlayed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unobserved(place, why) | Self::NotAnEvent(place, why) => {
                write!(f, "place {place}: {why}")
            }
            Self::Stuck(why) | Self::Unplayable(why) => f.write_str(why),
            Self::Log(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for NotPlayed {}

/// The adapter that the bench reads the sessions of one harness with.
pub type AdapterOf = dyn Fn(&str) -> Arc<dyn Adapter> + Send + Sync;

/// The dialect that the fake harness speaks the sessions of one harness in on the bench.
pub type DialectOf = dyn Fn(&str) -> Box<dyn Dialect> + Send + Sync;

/// One model of the kit's price list: what a million tokens of each class cost, in micro-dollars,
/// and the window of its context. The prices are invented, as every number of the kit is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Model {
    /// The model, as a session reports it.
    pub name: &'static str,
    /// Fresh input.
    pub input: u64,
    /// Output.
    pub output: u64,
    /// Input read from the cache.
    pub cache_read: u64,
    /// Input written to the cache for five minutes, the one lifetime that the native adapter
    /// states.
    pub cache_write: u64,
    /// The window of its context, in tokens.
    pub window: u64,
}

/// The kit's price list: the models that the scenarios of the kit name.
pub const MODELS: &[Model] = &[
    Model {
        name: crate::scenario::expand::MODEL,
        input: 1_000_000,
        output: 5_000_000,
        cache_read: 100_000,
        cache_write: 1_250_000,
        window: 200_000,
    },
    Model {
        name: "opus-5.5",
        input: 5_000_000,
        output: 25_000_000,
        cache_read: 500_000,
        cache_write: 6_250_000,
        window: 1_000_000,
    },
    Model {
        name: "sonnet-5.5",
        input: 3_000_000,
        output: 15_000_000,
        cache_read: 300_000,
        cache_write: 3_750_000,
        window: 1_000_000,
    },
    Model {
        name: "haiku-5.5",
        input: 1_000_000,
        output: 5_000_000,
        cache_read: 100_000,
        cache_write: 1_250_000,
        window: 200_000,
    },
];

/// How long a write to the cache lives, as the native adapter states it.
const CACHE_MS: u64 = 300_000;

/// How long a node counts as online after it last reported, in every world of the kit: the worlds
/// of the plans and the world of the seed log (`golden::standing::seed_world`).
pub(crate) const ONLINE_MS: u64 = 3_600_000;

/// The provider of every account of a world.
const PROVIDER: &str = "hive-fake";

/// The kind of the event that no build knows, which the bench writes after the first event.
pub const LATER_KIND: &str = "later.thing";

/// The kit's price list as a table of prices, in force from `from`.
pub fn prices(from: Timestamp) -> PriceTable {
    let lifetime = CacheLifetime::new(millis(CACHE_MS)).expect("five minutes is a lifetime");
    let mut tokens = Vec::new();
    for model in MODELS {
        let dial = DialSetting::from_reported(model.name).expect("a model of the list");
        let classes = [
            (TokenClass::Input {}, model.input),
            (TokenClass::Output {}, model.output),
            (TokenClass::CacheRead {}, model.cache_read),
            (TokenClass::CacheWrite { lifetime }, model.cache_write),
        ];
        for (class, per_million) in classes {
            tokens.push(TokenRow {
                model: dial.clone(),
                class,
                conditions: Vec::new(),
                prompt_above: None,
                from,
                per_million: Money::from_micros(per_million).expect("a price of the list"),
            });
        }
    }
    PriceTable::new(PriceTableFields {
        as_of: from,
        neutral: Vec::new(),
        tokens,
        uses: Vec::new(),
    })
    .expect("the kit's price list is a table of prices")
}

fn millis(ms: u64) -> Duration {
    Duration::from_millis(ms).expect("a span of the bench is a duration")
}

/// Plays a plan on the bench, in the native dialect and with its adapter for every harness.
pub fn play(plan: &Plan) -> Result<GoldenLog, NotPlayed> {
    let mut named = BTreeMap::new();
    for script in &plan.scripts {
        if named.contains_key(&script.harness) {
            continue;
        }
        let Ok(harness) = script.harness.parse() else {
            let first = script.steps.first().map_or(0, |timed| timed.turn_of);
            return Err(NotPlayed::Unobserved(
                first,
                format!(
                    "the session {} reports the harness `{}`, which is no name of a harness",
                    script.session, script.harness
                ),
            ));
        };
        let adapter: Arc<dyn Adapter> = Arc::new(NativeAdapter::observing(harness));
        named.insert(script.harness.clone(), adapter);
    }
    play_with(
        plan,
        &move |harness: &str| {
            Arc::clone(
                named
                    .get(harness)
                    .expect("the bench asks for the adapter of a harness of the plan"),
            )
        },
        &|_: &str| -> Box<dyn Dialect> { Box::new(Native) },
    )
}

/// Plays a plan on the bench with dialects and adapters of the caller's, one of each for each
/// harness that the plan names: the fake harness speaks the sessions of a harness in its dialect,
/// and the adapter of that harness reads what they say. A block that builds the adapter of a real
/// harness plays the same scenarios through it, in the dialect of that harness.
pub fn play_with(
    plan: &Plan,
    adapter_of: &AdapterOf,
    dialect_of: &DialectOf,
) -> Result<GoldenLog, NotPlayed> {
    let mut adapters: BTreeMap<String, Arc<dyn Adapter>> = BTreeMap::new();
    for script in &plan.scripts {
        if !adapters.contains_key(&script.harness) {
            adapters.insert(script.harness.clone(), adapter_of(&script.harness));
        }
    }
    let engines = plan
        .scripts
        .iter()
        .zip(&plan.sessions)
        .map(|(script, planned)| {
            Engine::new(
                script.clone(),
                dialect_of(&script.harness),
                planned.surfaces.clone(),
            )
        })
        .collect();
    let log = Recorder::new(plan, adapters)?;
    let mut taken = BTreeMap::new();
    for (at, steered) in plan.steers.iter().enumerate() {
        if let Some(Steered::Wait { script, step }) = steered {
            taken.insert((*script, *step), at);
        }
    }
    let bench = Bench {
        plan,
        engines,
        taken,
        stopped: vec![false; plan.scripts.len()],
        log,
    };
    bench.play()
}

/// The inbox at the end of a log: each needs-you item that was raised and that is neither answered,
/// expired nor withdrawn, in the order in which they were raised. An item put aside stays in it. It
/// is what `expect: inbox:` of a scenario counts.
pub fn inbox(log: &GoldenLog) -> Vec<NeedsYouId> {
    let mut open = Vec::new();
    for text in &log.texts {
        let Ok(raw) = RawValue::from_string(text.clone()) else {
            continue;
        };
        let Ok(ReadEvent::Read(event)) = ReadEvent::from_text(raw) else {
            continue;
        };
        match &event.data {
            Data::NeedsYouRaised(item) => open.push(item.id),
            Data::NeedsYouAnswered(data) => open.retain(|id| *id != data.item),
            Data::NeedsYouExpired(data) => open.retain(|id| *id != data.item),
            Data::NeedsYouWithdrawn(data) => open.retain(|id| *id != data.item),
            _ => {}
        }
    }
    open
}

/// What stands at one place of a plan.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Thing {
    /// A step of a script, by the script and the step.
    Step(usize, usize),
    /// An event of Hive, by its place in `Plan::hive`.
    Hive(usize),
    /// A drive, by its place in `Plan::drives`.
    Drive(usize),
}

/// The bench at work: the engines, and the recorder that everything they say goes to.
struct Bench<'p> {
    plan: &'p Plan,
    engines: Vec<Engine>,
    /// The drive that each wait takes, by its script and its step, as the plan pairs them.
    taken: BTreeMap<(usize, usize), usize>,
    /// Whether a stop that no wait took ended each script.
    stopped: Vec<bool>,
    log: Recorder<'p>,
}

impl Bench<'_> {
    fn play(mut self) -> Result<GoldenLog, NotPlayed> {
        let things = self.things()?;
        self.log.moved(0)?;
        self.log.checkpoints(0)?;
        for place in 1..=self.plan.last {
            let (thing, at_ms) = things[usize::try_from(place).unwrap_or(usize::MAX)];
            self.log.set_clock(at_ms);
            self.log.place = place;
            match thing {
                Thing::Step(script, step) => self.step(script, step, place)?,
                Thing::Hive(at) => {
                    let (_, says) = &self.plan.hive[at];
                    self.log.hive_says(place, says)?;
                }
                Thing::Drive(at) => self.drive(at)?,
            }
            self.log.moved(place)?;
            self.log.checkpoints(place)?;
        }
        self.stuck()?;
        self.log.finish()
    }

    /// What stands at each place, with its time, by the place.
    fn things(&self) -> Result<Vec<(Thing, u64)>, NotPlayed> {
        let last = usize::try_from(self.plan.last).unwrap_or(usize::MAX);
        let mut things: Vec<Option<(Thing, u64)>> = vec![None; last + 1];
        let mut put = |place: u64, thing: Thing, at_ms: u64| -> Result<(), NotPlayed> {
            let slot = usize::try_from(place)
                .ok()
                .and_then(|place| things.get_mut(place))
                .filter(|slot| slot.is_none() && place > 0)
                .ok_or_else(|| {
                    NotPlayed::Unplayable(format!(
                        "the plan puts two things or none at the place {place}, where each place from 1 to {} holds one",
                        self.plan.last
                    ))
                })?;
            *slot = Some((thing, at_ms));
            Ok(())
        };
        for (script, steps) in self.plan.scripts.iter().enumerate() {
            for (step, timed) in steps.steps.iter().enumerate() {
                put(timed.turn_of, Thing::Step(script, step), timed.at_ms)?;
            }
        }
        for (at, (place, _)) in self.plan.hive.iter().enumerate() {
            put(place.turn_of, Thing::Hive(at), place.at_ms)?;
        }
        for (at, (place, _)) in self.plan.drives.iter().enumerate() {
            put(place.turn_of, Thing::Drive(at), place.at_ms)?;
        }
        let mut all = vec![(Thing::Hive(usize::MAX), 0)];
        for (place, thing) in things.into_iter().enumerate().skip(1) {
            all.push(thing.ok_or_else(|| {
                NotPlayed::Unplayable(format!("the plan puts nothing at the place {place}"))
            })?);
        }
        Ok(all)
    }

    /// Plays the step of a script at its place, with what Hive does at it first: the launch of a
    /// session that Hive starts, and the rotation that a generation ends with.
    fn step(&mut self, script: usize, step: usize, place: u64) -> Result<(), NotPlayed> {
        if self.stopped[script] {
            // A stop that no wait took ended the session before this step.
            return Ok(());
        }
        let engine = &self.engines[script];
        if engine.turn_of() != Some(place) {
            let session = &self.plan.scripts[script].session;
            return Err(NotPlayed::Stuck(match engine.waits_for() {
                Some(awaited) => format!(
                    "the session {session} still waits for {awaited:?} at the place {place} of its next step, and nothing sent it"
                ),
                None => format!(
                    "the session {session} is not at the place {place} of its step, but at {:?}",
                    engine.turn_of()
                ),
            }));
        }
        match &self.plan.scripts[script].steps[step].step {
            Step::Start { .. } if step == 0 => self.log.launch(script, place)?,
            Step::End { .. } => self.log.rotate(script, place)?,
            Step::Permission { .. } => self.log.asked(script, Asking::Permission),
            Step::Question { .. } => self.log.asked(script, Asking::Question),
            Step::Await(awaited) => {
                let came = self.came(script, step, *awaited)?;
                self.engines[script].came(came);
            }
            _ => {}
        }
        self.stepped(script)
    }

    /// What a wait takes, as the plan pairs it: the steer of its drive, or the end of the
    /// workers, which the plan puts before the wait.
    fn came(&self, script: usize, step: usize, awaited: Awaited) -> Result<Came, NotPlayed> {
        if awaited == Awaited::Workers {
            return Ok(Came::WorkersEnded);
        }
        if awaited == Awaited::Answer {
            return Err(NotPlayed::Unplayable(format!(
                "the session {} waits for the answer to a permission, and a scenario gives none",
                self.plan.scripts[script].session
            )));
        }
        let drive = self
            .taken
            .get(&(script, step))
            .and_then(|at| self.plan.drives.get(*at))
            .map(|(_, drive)| drive)
            .ok_or_else(|| {
                NotPlayed::Unplayable(format!(
                    "the plan pairs no drive with the wait for {awaited:?} of the session {}",
                    self.plan.scripts[script].session
                ))
            })?;
        Ok(match awaited {
            Awaited::FollowUp => Came::FollowUp(drive.text.clone().unwrap_or_default()),
            Awaited::Interrupt => Came::Interrupt,
            Awaited::Stop | Awaited::Workers | Awaited::Answer => Came::Stop,
        })
    }

    /// Plays the place that the engine of a script is at, up to its end or a wait, through a
    /// carrier of the same process into the recorder.
    fn stepped(&mut self, script: usize) -> Result<(), NotPlayed> {
        self.log.current = script;
        let log = &mut self.log;
        let mut carry = Direct(|one: &Emitted| log.carried(one));
        stepped(&mut self.engines[script], &mut carry).map_err(|why| {
            NotPlayed::Unobserved(self.log.place, format!("the carrier failed: {why}"))
        })?;
        match self.log.failed.take() {
            Some(failed) => Err(failed),
            None => Ok(()),
        }
    }

    /// A drive at its place: a stop that no wait takes ends the script that the plan names, and
    /// nothing else changes on the bench. A steer that a wait takes goes to it at its place.
    fn drive(&mut self, at: usize) -> Result<(), NotPlayed> {
        let Some(Some(Steered::Ends { script })) = self.plan.steers.get(at).copied() else {
            return Ok(());
        };
        if self.engines[script].turn_of().is_some() && !self.stopped[script] {
            self.log.stopped(script)?;
            // The plan sends a stop that no wait takes only where the step that comes next waits
            // for none: so the session ends at once.
            self.engines[script].came(Came::Stop);
        }
        for ended in self.plan.ended_with(script).collect::<Vec<_>>() {
            self.stopped[ended] = true;
        }
        Ok(())
    }

    /// Fails the play where a session has a step left once the plan is played.
    fn stuck(&self) -> Result<(), NotPlayed> {
        for (script, engine) in self.engines.iter().enumerate() {
            let Some(at) = engine.turn_of().filter(|_| !self.stopped[script]) else {
                continue;
            };
            let session = &self.plan.scripts[script].session;
            return Err(NotPlayed::Stuck(match engine.waits_for() {
                Some(awaited) => format!(
                    "the session {session} waits for {awaited:?} at the place {at}, and the plan sends nothing more"
                ),
                None => format!(
                    "the session {session} has a step at the place {at}, which the play did not reach"
                ),
            }));
        }
        Ok(())
    }
}

/// Plays the place that an engine is at, up to its end or a wait, through one carrier: each thing
/// said is carried in its order, and the answer of each answered one goes back to the engine
/// before the next is carried, as [`crate::fake::carry::play`] does for a whole session.
fn stepped(engine: &mut Engine, carry: &mut dyn Carry) -> io::Result<()> {
    let Some(place) = engine.turn_of() else {
        return Ok(());
    };
    while engine.turn_of() == Some(place) {
        match engine.step() {
            Next::Say(emitted) => {
                for one in &emitted {
                    if let Some(answer) = carry.carry(one)?
                        && one.answered
                    {
                        engine.answered(one.surface, &answer);
                    }
                }
            }
            Next::Wait(_) | Next::Done(_) => break,
        }
    }
    Ok(())
}

/// What Hive knows of the sessions, as the daemon tells an adapter: those that it launched and
/// ended, and those whose start the log holds.
#[derive(Default)]
struct Launches {
    /// The tree of each session that Hive launched, by the harness's id of it.
    sessions: BTreeMap<ExternalId, Tree>,
    /// What Hive meant by each end that it caused.
    ended: BTreeMap<SessionId, EndCause>,
    /// Each session whose start the log holds.
    started: BTreeSet<SessionId>,
}

impl Known for Launches {
    fn session(&self, harness_id: &ExternalId) -> Option<Tree> {
        self.sessions.get(harness_id).copied()
    }

    fn ended(&self, session: SessionId) -> Option<EndCause> {
        self.ended.get(&session).copied()
    }

    fn started(&self, session: SessionId) -> bool {
        self.started.contains(&session)
    }
}

/// What a session asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Asking {
    Permission,
    Question,
}

/// One ask of a session: what it asked for, the event of its request where the adapter wrote
/// one, and whether an item was raised for it.
struct Asked {
    asking: Asking,
    request: Option<EventId>,
    raised: bool,
}

/// A needs-you item that Hive raised.
struct Item {
    id: NeedsYouId,
    /// The session of the file that it is about, where it is about one.
    entry: Option<String>,
    /// The run of the file that it is about, where it is about one.
    run: Option<String>,
    /// The envelope it was raised with.
    tree: Envelope,
    answered: bool,
}

/// The ids of the tree that an envelope of Hive names.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Envelope {
    run: Option<RunId>,
    agent: Option<AgentId>,
    session: Option<SessionId>,
}

impl Envelope {
    fn of(tree: Tree) -> Self {
        Self {
            run: Some(tree.run),
            agent: Some(tree.agent),
            session: Some(tree.session),
        }
    }

    /// The envelope one step shallower, or none at the installation.
    fn shallower(self) -> Option<Self> {
        if self.session.is_some() {
            Some(Self {
                session: None,
                ..self
            })
        } else if self.agent.is_some() {
            Some(Self {
                agent: None,
                ..self
            })
        } else if self.run.is_some() {
            Some(Self::default())
        } else {
            None
        }
    }
}

/// The ids of the world, made at the place 0.
struct World {
    node: NodeId,
    person: PersonId,
    nodes: BTreeMap<String, NodeId>,
    projects: BTreeMap<String, ProjectId>,
    /// The parent of each project, by name, as the tree stands after the moves so far.
    parents: Vec<(String, Option<String>)>,
    accounts: BTreeMap<String, AccountId>,
}

/// Everything but the engines: the log, the standing and what Hive knows.
struct Recorder<'p> {
    plan: &'p Plan,
    start: Timestamp,
    clock: SimulatedClock,
    entropy: SeededEntropy,
    adapters: BTreeMap<String, Arc<dyn Adapter>>,
    world: World,
    stated: Stated,
    standing: Standing,
    installation: InstallationFacts,
    /// The texts so far, and the place in them of the last text under each id.
    texts: Vec<String>,
    last_text: BTreeMap<EventId, usize>,
    /// The place of the last text that reads, which gets the field that no build knows.
    last_read: Option<usize>,
    checkpoints: Vec<Checkpoint>,
    /// The next checkpoint and the next move of the plan.
    next_checkpoint: usize,
    next_move: usize,
    /// The run of each run of the file that has an id.
    runs: BTreeMap<String, RunId>,
    /// The tree of the latest generation of each session of the file that Hive knows.
    trees: BTreeMap<String, Tree>,
    /// The tree of each script, once it is known.
    script_trees: Vec<Option<Tree>>,
    /// Whether Hive launched each script.
    launched: Vec<bool>,
    known: Launches,
    asks: BTreeMap<String, Vec<Asked>>,
    items: Vec<Item>,
    /// The id that each slot `${made:<name>}` stands for, made the first time that it is filled.
    made_ids: RefCell<BTreeMap<String, Value>>,
    /// The script whose step is played, and the place.
    current: usize,
    place: u64,
    /// The failure of a carried step, which the carrier cannot return.
    failed: Option<NotPlayed>,
}

impl<'p> Recorder<'p> {
    fn new(
        plan: &'p Plan,
        adapters: BTreeMap<String, Arc<dyn Adapter>>,
    ) -> Result<Self, NotPlayed> {
        let start = Timestamp::from_unix_millis(plan.start_ms).map_err(|why| {
            NotPlayed::Unplayable(format!("the start of the plan is no time: {why:?}"))
        })?;
        let clock = SimulatedClock::new(start);
        let entropy = SeededEntropy::new(plan.seed);
        let made = |what: &str| -> Result<_, NotPlayed> {
            draw(&clock, &entropy)
                .map_err(|why| NotPlayed::Unplayable(format!("no id was made for {what}: {why}")))
        };
        let world = &plan.world;
        let node = made("the home node")?.id(NodeId::new);
        let person = made("the person")?.id(PersonId::new);
        let mut nodes = BTreeMap::new();
        for name in &world.nodes {
            nodes.insert(name.clone(), made("a node")?.id(NodeId::new));
        }
        let mut projects = BTreeMap::new();
        for project in &world.projects {
            projects.insert(project.name.clone(), made("a project")?.id(ProjectId::new));
        }
        let mut accounts = BTreeMap::new();
        for name in &world.accounts {
            accounts.insert(name.clone(), made("an account")?.id(AccountId::new));
        }
        let parents = world
            .projects
            .iter()
            .map(|project| (project.name.clone(), project.parent.clone()))
            .collect();
        let world_ids = World {
            node,
            person,
            nodes,
            projects,
            parents,
            accounts,
        };
        let zone = if world.zone.is_empty() {
            "UTC".to_owned()
        } else {
            world.zone.clone()
        };
        let stated = stated(plan, &world_ids, &zone, start)?;
        let spawned: BTreeSet<&str> = plan
            .scripts
            .iter()
            .flat_map(|script| &script.steps)
            .filter_map(|timed| match &timed.step {
                Step::Spawn { session, .. } => Some(session.as_str()),
                _ => None,
            })
            .collect();
        let launched = plan
            .sessions
            .iter()
            .map(|planned| planned.run.is_some() && !spawned.contains(planned.entry.as_str()))
            .collect();
        Ok(Self {
            plan,
            start,
            clock,
            entropy,
            adapters,
            installation: InstallationFacts { node, person, zone },
            standing: Standing::new(stated.clone()),
            stated,
            world: world_ids,
            texts: Vec::new(),
            last_text: BTreeMap::new(),
            last_read: None,
            checkpoints: Vec::new(),
            next_checkpoint: 0,
            next_move: 0,
            runs: BTreeMap::new(),
            trees: BTreeMap::new(),
            script_trees: vec![None; plan.scripts.len()],
            launched,
            known: Launches::default(),
            asks: BTreeMap::new(),
            items: Vec::new(),
            made_ids: RefCell::new(BTreeMap::new()),
            current: 0,
            place: 0,
            failed: None,
        })
    }

    /// The time of a place, from its milliseconds after the start.
    fn time(&self, at_ms: u64) -> Timestamp {
        let ms = i64::try_from(at_ms).unwrap_or(i64::MAX);
        Timestamp::from_unix_millis(self.start.unix_millis().saturating_add(ms))
            .unwrap_or(Timestamp::MAX)
    }

    fn set_clock(&self, at_ms: u64) {
        self.clock.set(self.time(at_ms));
    }

    fn now(&self) -> Timestamp {
        use hive_core::clock::Clock as _;
        self.clock.now()
    }

    /// A made id, from the clock and the seeded entropy.
    fn made<T>(
        &self,
        make: fn(Timestamp, [u8; hive_core::id::RANDOM_BYTES]) -> T,
    ) -> Result<T, NotPlayed> {
        draw(&self.clock, &self.entropy)
            .map(|drawn| drawn.id(make))
            .map_err(|why| NotPlayed::Unplayable(format!("no id was made: {why}")))
    }

    /// An invented body: the text of a made id, twice, as the digest that a store would give.
    fn body(&self) -> Result<BodyRef, NotPlayed> {
        let made = draw(&self.clock, &self.entropy)
            .map_err(|why| NotPlayed::Unplayable(format!("no body was made: {why}")))?
            .uuid()
            .simple()
            .to_string();
        BodyRef::try_from(format!("sha256:{made}{made}")).map_err(|why| {
            NotPlayed::Unplayable(format!("an invented body is no reference: {why}"))
        })
    }

    /// The run of a run of the file, made the first time that it is needed.
    fn run(&mut self, name: &str) -> Result<RunId, NotPlayed> {
        if let Some(run) = self.runs.get(name) {
            return Ok(*run);
        }
        let run = self.made(RunId::new)?;
        self.runs.insert(name.to_owned(), run);
        Ok(run)
    }

    // ---- what the adapter observes ----

    /// Carries one thing that a session said to the adapter of its harness, writes its events,
    /// and gives the reply to its ask. A failure is kept for the bench, since a carrier gives none.
    fn carried(&mut self, one: &Emitted) -> Option<Vec<u8>> {
        if self.failed.is_some() {
            return None;
        }
        match self.observe(one) {
            Ok(reply) => reply,
            Err(failed) => {
                self.failed = Some(failed);
                None
            }
        }
    }

    fn observe(&mut self, one: &Emitted) -> Result<Option<Vec<u8>>, NotPlayed> {
        let script = self.current;
        let harness = &self.plan.scripts[script].harness;
        let adapter = Arc::clone(&self.adapters[harness]);
        let source = one.surface.source();
        let observed = {
            let cx = Cx::new(
                self.node_of(&self.plan.sessions[script].entry),
                &self.clock,
                &self.entropy,
                &self.known,
            );
            adapter
                .observe(Input::new(&source, &one.bytes), &cx)
                .map_err(|why| {
                    NotPlayed::Unobserved(
                        self.place,
                        format!(
                            "the adapter of {harness} did not observe what the session {} said on {:?}: {why:?}",
                            self.plan.scripts[script].session, one.surface
                        ),
                    )
                })?
        };
        let entry = self.plan.sessions[script].entry.clone();
        for event in &observed.events {
            if let Some(session) = event.session
                && self.script_trees[script].is_none()
                && let (Some(run), Some(agent)) = (event.run, event.agent)
            {
                let tree = Tree::new(run, agent, session);
                self.script_trees[script] = Some(tree);
                self.trees.insert(entry.clone(), tree);
            }
            if let Data::PermissionRequested(_) = event.data
                && let Some(asked) = self.asks.get_mut(&entry).and_then(|asks| asks.last_mut())
                && asked.asking == Asking::Permission
            {
                asked.request.get_or_insert(event.id);
            }
            self.push(event)?;
        }
        let held = self.plan.held.contains(&self.place);
        Ok(observed.ask.map(|ask| {
            let answer = if held && ask.point == Point::PromptSubmitted {
                hold()
            } else {
                Answer::go_on()
            };
            adapter.reply(ask.point, &answer, observed.tested.as_ref())
        }))
    }

    /// The node that a session of the file runs on: the node of the world that it names, else the
    /// home node.
    fn node_of(&self, entry: &str) -> NodeId {
        self.plan
            .sessions
            .iter()
            .find(|planned| planned.entry == entry)
            .and_then(|planned| planned.node.as_ref())
            .and_then(|name| self.world.nodes.get(name).copied())
            .unwrap_or(self.installation.node)
    }

    /// A session asked for something at the step that is played next.
    fn asked(&mut self, script: usize, asking: Asking) {
        let entry = self.plan.sessions[script].entry.clone();
        self.asks.entry(entry).or_default().push(Asked {
            asking,
            request: None,
            raised: false,
        });
    }

    // ---- the log ----

    /// Writes an event, unless its text is the last text under its id.
    fn push(&mut self, event: &Event) -> Result<(), NotPlayed> {
        let text = serde_json::to_string(event).map_err(|why| {
            NotPlayed::NotAnEvent(
                self.place,
                format!("the event is not written as JSON: {why}"),
            )
        })?;
        if self
            .last_text
            .get(&event.id)
            .is_some_and(|at| self.texts[*at] == text)
        {
            return Ok(());
        }
        let at = self.texts.len();
        self.last_text.insert(event.id, at);
        self.last_read = Some(at);
        self.take(text)?;
        if let (Data::SessionStarted(_), Some(session)) = (&event.data, event.session) {
            self.known.started.insert(session);
        }
        if at == 0 {
            let later = self.later(event)?;
            self.take(later)?;
        }
        Ok(())
    }

    /// Adds a text to the log and to the standing.
    fn take(&mut self, text: String) -> Result<(), NotPlayed> {
        self.standing.take(&text).map_err(|why| {
            NotPlayed::Log(LogError {
                file: PathBuf::from(VIEWS),
                place: format!("position {}", why.position),
                what: format!("the standing of the log cannot be given: {}", why.what),
            })
        })?;
        self.texts.push(text);
        Ok(())
    }

    /// The text of the event of a kind that no build knows, after the first event, at the
    /// installation.
    fn later(&self, first: &Event) -> Result<String, NotPlayed> {
        let id = self.made(EventId::new)?;
        Ok(format!(
            r#"{{"id":{},"at":{},"node":{},"source":"hive","run":null,"agent":null,"session":null,"turn":null,"actor":null,"kind":"{LATER_KIND}","version":1,"data":{{"weight":3}}}}"#,
            json_text(&id),
            json_text(&first.at),
            json_text(&first.node),
        ))
    }

    /// States the checkpoints of the plan at a place: the standing of the log so far, at the time
    /// of the checkpoint.
    fn checkpoints(&mut self, place: u64) -> Result<(), NotPlayed> {
        while let Some(point) = self.plan.checkpoints.get(self.next_checkpoint) {
            if point.turn_of != place {
                break;
            }
            self.next_checkpoint += 1;
            self.checkpoint(*point)?;
        }
        Ok(())
    }

    fn checkpoint(&mut self, point: Place) -> Result<(), NotPlayed> {
        let at = self.time(point.at_ms);
        let text = at.to_string();
        let today: Day = text
            .get(..10)
            .and_then(|day| day.parse().ok())
            .ok_or_else(|| NotPlayed::Unplayable(format!("the time {text} has no day")))?;
        let after = u32::try_from(self.texts.len())
            .map_err(|_| NotPlayed::Unplayable("a log holds at most 2^32 - 1 events".to_owned()))?;
        let checkpoint = Checkpoint {
            after,
            at,
            today,
            views: self.standing.views(at),
        };
        match self.checkpoints.last_mut() {
            Some(last) if last.after == after => *last = checkpoint,
            _ => self.checkpoints.push(checkpoint),
        }
        Ok(())
    }

    /// Moves the projects that the plan moves at a place, and states the standing again in the
    /// new tree.
    fn moved(&mut self, place: u64) -> Result<(), NotPlayed> {
        let mut moved = false;
        while let Some((at, what)) = self.plan.moves.get(self.next_move) {
            if at.turn_of != place {
                break;
            }
            self.next_move += 1;
            if let Some((_, parent)) = self
                .world
                .parents
                .iter_mut()
                .find(|(name, _)| *name == what.project)
            {
                parent.clone_from(&what.parent);
                moved = true;
            }
        }
        if moved {
            self.stated.projects = projects_of(&self.world);
            let mut standing = Standing::new(self.stated.clone());
            for text in &self.texts {
                // Each text was taken before, in the tree before the move, and no event names a
                // place in the tree: a text that is refused now says what the move broke.
                standing.take(text).map_err(|why| {
                    NotPlayed::Log(LogError {
                        file: PathBuf::from(VIEWS),
                        place: format!("position {}", why.position),
                        what: format!(
                            "the standing of the log cannot be given again after the move at the \
                             place {place}: {}",
                            why.what
                        ),
                    })
                })?;
            }
            self.standing = standing;
        }
        Ok(())
    }

    /// The log: the texts with the field that no build knows on the last event that reads, and
    /// the checkpoints.
    fn finish(mut self) -> Result<GoldenLog, NotPlayed> {
        if let Some(last) = self.last_read {
            let text = &self.texts[last];
            let body = text.strip_suffix('}').unwrap_or(text);
            self.texts[last] = format!(r#"{body},"region":"south"}}"#);
        }
        let mut builder = LogBuilder::new(self.installation);
        let mut checkpoints = self.checkpoints.into_iter().peekable();
        while let Some(checkpoint) = checkpoints.next_if(|checkpoint| checkpoint.after == 0) {
            builder.checkpoint(checkpoint);
        }
        for text in self.texts {
            builder.push_text(text).map_err(NotPlayed::Log)?;
            while let Some(checkpoint) =
                checkpoints.next_if(|checkpoint| checkpoint.after == builder.len())
            {
                builder.checkpoint(checkpoint);
            }
        }
        builder.finish().map_err(NotPlayed::Log)
    }

    // ---- what Hive writes around a session ----

    /// The agent of the parent session of a script, where Hive knows it.
    fn parent_agent(&self, script: usize) -> Option<AgentId> {
        let parent = self.plan.scripts[script].parent.as_deref()?;
        self.trees.get(parent).map(|tree| tree.agent)
    }

    /// The start of a session that Hive launched: its agent, for its first generation, and the
    /// launch.
    fn launch(&mut self, script: usize, place: u64) -> Result<(), NotPlayed> {
        self.place = place;
        let planned = &self.plan.sessions[script];
        if !self.launched[script] || planned.generation > 1 {
            return Ok(());
        }
        let run_name = planned.run.clone().unwrap_or_default();
        let run = self.run(&run_name)?;
        let agent = self.made(AgentId::new)?;
        let session = self.made(SessionId::new)?;
        let parent = self.parent_agent(script);
        let actor = parent.map(|agent| Actor::Agent { agent });
        let name: AgentName = planned.entry.parse().map_err(|_| {
            NotPlayed::NotAnEvent(
                place,
                format!(
                    "the session {} is no name of an agent: 1 to 64 of a to z, 0 to 9, - and _",
                    planned.entry
                ),
            )
        })?;
        let started = agent::Started {
            parent,
            step: None,
            template: None,
            name,
            role: None,
            hosting: Hosting::OwnSession,
            brief: None,
            worker: None,
        };
        let tree = Tree::new(run, agent, session);
        let agent_only = Envelope {
            session: None,
            ..Envelope::of(tree)
        };
        self.write(agent_only, actor.clone(), started.into())?;
        let launched = session::Launched {
            rotation: None,
            carry: None,
            continues: None,
        };
        self.write(Envelope::of(tree), actor, launched.into())?;
        self.know(script, tree)
    }

    /// The end of a generation that Hive rotates, and the launch of the next generation.
    fn rotate(&mut self, script: usize, place: u64) -> Result<(), NotPlayed> {
        self.place = place;
        let next = script + 1;
        let rotated = self.plan.sessions.get(next).filter(|planned| {
            planned.entry == self.plan.sessions[script].entry && planned.generation > 1
        });
        let (Some(planned), true) = (rotated, self.launched[script]) else {
            return Ok(());
        };
        let Some(rotation) = &planned.rotated else {
            return Ok(());
        };
        let Some(before) = self.script_trees[script] else {
            return Err(NotPlayed::Unplayable(format!(
                "the session {} rotates, and Hive knows no tree of it",
                self.plan.scripts[script].session
            )));
        };
        let actor = self.parent_agent(script).map_or(
            Actor::Person {
                person: self.world.person,
            },
            |agent| Actor::Agent { agent },
        );
        let cause = match rotation.why.as_str() {
            "context" => RotationCause::Context,
            "account_limit" => RotationCause::Account,
            _ => RotationCause::Cache,
        };
        let how = if rotation.from == "pack" {
            session::CarryHow::Pack
        } else {
            session::CarryHow::Handoff
        };
        let ended = session::Ended {
            cause: EndCause::Rotated {},
            harness_id: None,
        };
        self.write(Envelope::of(before), Some(actor.clone()), ended.into())?;
        self.known
            .ended
            .insert(before.session, EndCause::Rotated {});
        let session = self.made(SessionId::new)?;
        let tree = Tree::new(before.run, before.agent, session);
        let launched = session::Launched {
            rotation: Some(cause),
            carry: Some(session::Carry {
                how,
                body: self.body()?,
            }),
            continues: Some(before.session),
        };
        self.write(Envelope::of(tree), Some(actor), launched.into())?;
        self.know(next, tree)
    }

    /// The end of a session that a drive stopped, which Hive writes: the person asked for it.
    fn stopped(&mut self, script: usize) -> Result<(), NotPlayed> {
        let Some(tree) = self.script_trees[script] else {
            // A session that said nothing yet has no end to write.
            return Ok(());
        };
        let person = Actor::Person {
            person: self.world.person,
        };
        let ended = session::Ended {
            cause: EndCause::Stopped {},
            harness_id: None,
        };
        self.write(Envelope::of(tree), Some(person), ended.into())?;
        self.known.ended.insert(tree.session, EndCause::Stopped {});
        Ok(())
    }

    /// Hive knows the tree of a script that it launched.
    fn know(&mut self, script: usize, tree: Tree) -> Result<(), NotPlayed> {
        let session = &self.plan.scripts[script].session;
        let harness_id = ExternalId::from_reported(session).map_err(|why| {
            NotPlayed::NotAnEvent(
                self.place,
                format!("the session {session} has no id that a harness gives: {why:?}"),
            )
        })?;
        self.known.sessions.insert(harness_id, tree);
        self.script_trees[script] = Some(tree);
        self.trees
            .insert(self.plan.sessions[script].entry.clone(), tree);
        Ok(())
    }

    /// Writes an event of Hive with this envelope and data, at the time of the clock.
    fn write(
        &mut self,
        envelope: Envelope,
        actor: Option<Actor>,
        data: Data,
    ) -> Result<(), NotPlayed> {
        let fields = EventFields {
            id: self.made(EventId::new)?,
            at: self.now(),
            node: self.installation.node,
            source: Source::Hive,
            run: envelope.run,
            agent: envelope.agent,
            session: envelope.session,
            turn: None,
            actor,
            data,
        };
        let name = fields.data.name();
        let event = Event::new(fields).map_err(|why| {
            NotPlayed::NotAnEvent(
                self.place,
                format!(
                    "the event {name} that the bench writes breaks a rule of its kind: {why:?}"
                ),
            )
        })?;
        self.hive_wrote(&event);
        self.push(&event)
    }

    /// Keeps what an event of Hive says of the items of the inbox.
    fn hive_wrote(&mut self, event: &Event) {
        match &event.data {
            Data::NeedsYouAnswered(data) => self.answered(data.item),
            Data::NeedsYouExpired(data) => self.answered(data.item),
            Data::NeedsYouWithdrawn(data) => self.answered(data.item),
            _ => {}
        }
    }

    fn answered(&mut self, item: NeedsYouId) {
        for one in self.items.iter_mut().filter(|one| one.id == item) {
            one.answered = true;
        }
    }

    // ---- what the scenario states that Hive writes ----

    /// Writes an event that the scenario states that Hive writes.
    fn hive_says(&mut self, place: u64, says: &HiveSays) -> Result<(), NotPlayed> {
        self.place = place;
        let refuse = |why: String| {
            NotPlayed::NotAnEvent(place, format!("the event {} of Hive: {why}", says.kind))
        };
        let envelope = self.envelope(says).map_err(refuse)?;
        let composed = says.data.is_null();
        let data = if composed {
            match says.kind.as_str() {
                "run.started" => self.run_started(says).map_err(refuse)?,
                "needs_you.raised" => self.raised(says).map_err(refuse)?,
                "needs_you.answered" => self.answer(says).map_err(refuse)?,
                _ => {
                    return Err(refuse(
                        "it gives no data, and the bench composes the data of run.started, needs_you.raised and needs_you.answered alone: give its data, as the version of its kind that the entry names writes it".to_owned(),
                    ));
                }
            }
        } else {
            self.filled(&says.data, says).map_err(refuse)?
        };
        let actor = self.actor_of(says).map_err(refuse)?;
        let event = self
            .read(
                envelope,
                actor,
                &says.kind,
                says.version.unwrap_or(1),
                &data,
            )
            .map_err(refuse)?;
        if let Data::NeedsYouRaised(raised) = &event.data {
            self.items.push(Item {
                id: raised.id,
                entry: says.session.clone(),
                run: says.run.clone(),
                tree: Envelope {
                    run: event.run,
                    agent: event.agent,
                    session: event.session,
                },
                answered: false,
            });
            // A composed item is about the last ask of its session that had none.
            if composed
                && let Some(entry) = &says.session
                && let Some(asked) = self
                    .asks
                    .get_mut(entry)
                    .and_then(|asks| asks.iter_mut().rev().find(|asked| !asked.raised))
            {
                asked.raised = true;
            }
        }
        self.hive_wrote(&event);
        self.push(&event)
    }

    /// The tree that an entry names: its session's, its run's, or none.
    fn envelope(&mut self, says: &HiveSays) -> Result<Envelope, String> {
        if let Some(entry) = &says.session {
            let tree = self.tree_of(entry).ok_or_else(|| {
                format!(
                    "it is about the session {entry}, which Hive does not know at its place: name a step of it, after its start, or a session that the person started"
                )
            })?;
            return Ok(Envelope::of(tree));
        }
        let run = match (&says.run, says.kind.as_str()) {
            (Some(run), _) => Some(run.clone()),
            (None, "run.started") => match self.plan.runs.as_slice() {
                [one] => Some(one.id.clone()),
                _ => return Err("it names no run, and the scenario has more than one".to_owned()),
            },
            (None, _) => None,
        };
        match run {
            Some(run) => Ok(Envelope {
                run: Some(self.run(&run).map_err(|why| why.to_string())?),
                ..Envelope::default()
            }),
            None => Ok(Envelope::default()),
        }
    }

    /// The tree of a session of the file: the one that Hive knows at the place, else, for a session
    /// that the person started and whose first event has not come, the one that the adapter of its
    /// harness derives for it, as it will at that event (the module doc, An event that Hive writes
    /// itself). A session of a run, which Hive launched, and a worker have none before their first
    /// event.
    fn tree_of(&self, entry: &str) -> Option<Tree> {
        if let Some(tree) = self.trees.get(entry) {
            return Some(*tree);
        }
        let first = self
            .plan
            .sessions
            .iter()
            .position(|planned| planned.entry == entry)?;
        let script = &self.plan.scripts[first];
        if self.plan.sessions[first].run.is_some() || script.parent.is_some() {
            return None;
        }
        let declaration = self.adapters.get(&script.harness)?.declaration();
        let harness_id = ExternalId::from_reported(&script.session).ok()?;
        Some(Tree::by_hand(
            &declaration.harness,
            declaration.session_ids,
            self.node_of(entry),
            &harness_id,
        ))
    }

    /// The run of the file that an entry is about: its own, else its session's.
    fn run_named(&self, says: &HiveSays) -> Option<String> {
        says.run
            .clone()
            .or_else(|| {
                let entry = says.session.as_deref()?;
                self.plan
                    .sessions
                    .iter()
                    .find(|planned| planned.entry == entry)
                    .and_then(|planned| planned.run.clone())
            })
            .or_else(|| match self.plan.runs.as_slice() {
                [one] => Some(one.id.clone()),
                _ => None,
            })
    }

    /// The actor of an entry: the rule that it names, else the one that its kind needs, and none
    /// where the kind takes none.
    fn actor_of(&self, says: &HiveSays) -> Result<Option<Actor>, String> {
        if let Some(named) = &says.actor {
            let rule: RuleName = named
                .rule
                .parse()
                .map_err(|_| format!("its actor {} is no name of a rule", named.rule))?;
            let project = match &named.project {
                Some(name) => Some(
                    *self
                        .world
                        .projects
                        .get(name)
                        .ok_or_else(|| format!("the world has no project {name}"))?,
                ),
                None => None,
            };
            return Ok(Some(Actor::Rule { rule, project }));
        }
        let person = Actor::Person {
            person: self.world.person,
        };
        Ok(match says.kind.as_str() {
            // A run around a session that the person started is no run of the file, and the
            // person started it.
            "run.started" if says.session.is_some() && self.run_named(says).is_none() => {
                Some(person)
            }
            "run.started" => {
                let run = self.run_of(says)?;
                Some(match run.trigger.as_str() {
                    "schedule" => self.schedule(&run.id, &run.project)?,
                    _ => person,
                })
            }
            "schedule.fired" => {
                let run = self.run_of(says)?;
                Some(self.schedule(&run.id, &run.project)?)
            }
            _ => None,
        })
    }

    /// The schedule of a run's own name, declared by the run's project.
    fn schedule(&self, name: &str, project: &str) -> Result<Actor, String> {
        let schedule: ScheduleName = name
            .parse()
            .map_err(|_| format!("the run {name} is no name of a schedule"))?;
        Ok(Actor::Schedule {
            schedule,
            project: self.world.projects.get(project).copied(),
        })
    }

    fn run_of(&self, says: &HiveSays) -> Result<&'p crate::scenario::RunOf, String> {
        let plan = self.plan;
        let name = self
            .run_named(says)
            .ok_or_else(|| "it names no run, and the scenario has more than one".to_owned())?;
        plan.runs
            .iter()
            .find(|run| run.id == name)
            .ok_or_else(|| format!("the scenario has no run {name}"))
    }

    /// The data of `run.started`, from the run in `runs:`.
    fn run_started(&self, says: &HiveSays) -> Result<Value, String> {
        let run = self.run_of(says)?;
        let project = *self
            .world
            .projects
            .get(&run.project)
            .ok_or_else(|| format!("the world has no project {}", run.project))?;
        let name: RunName = run
            .id
            .parse()
            .map_err(|_| format!("the run {} is no name of a run", run.id))?;
        let trigger = match run.trigger.as_str() {
            "schedule" => Trigger::Schedule,
            "ticket" => Trigger::Ticket,
            _ => Trigger::Person,
        };
        let ticket = run
            .ticket
            .as_deref()
            .map(|ticket| {
                ExternalId::from_reported(ticket)
                    .map_err(|why| format!("the ticket {ticket} is no external id: {why:?}"))
            })
            .transpose()?;
        let started = run::Started {
            project,
            name,
            trigger,
            parent: None,
            step: None,
            r#loop: None,
            shape: run.shape.clone(),
            ticket,
            owner: self.world.person,
        };
        serde_json::to_value(&started).map_err(|why| why.to_string())
    }

    /// The data of `needs_you.raised` for the last ask of its session that has no item yet.
    fn raised(&self, says: &HiveSays) -> Result<Value, String> {
        let entry = says.session.as_deref().ok_or_else(|| {
            "it names no session, and the bench composes an item only for the ask of a session: give its data".to_owned()
        })?;
        let asked = self
            .asks
            .get(entry)
            .and_then(|asks| asks.iter().rev().find(|asked| !asked.raised))
            .ok_or_else(|| {
                format!(
                    "the session {entry} has no ask without an item at its place: give its data"
                )
            })?;
        let kind = match asked.asking {
            Asking::Question => NeedsYouKind::Question {},
            Asking::Permission => NeedsYouKind::Permission {
                request: asked.request.ok_or_else(|| {
                    format!(
                        "the adapter wrote no event of the request of the permission of the session {entry}: a permission asked outside a turn is skipped, so a prompt goes before it"
                    )
                })?,
            },
        };
        let option = || -> Result<NeedsYouOption, String> {
            Ok(NeedsYouOption {
                text: self.body().map_err(|why| why.to_string())?,
                then: self.body().map_err(|why| why.to_string())?,
            })
        };
        let item = RaisedItem::new(RaisedItemFields {
            id: self.made(NeedsYouId::new).map_err(|why| why.to_string())?,
            kind,
            question: self.body().map_err(|why| why.to_string())?,
            options: vec![option()?, option()?],
            recommended: None,
            deadline: None,
        })
        .map_err(|why| format!("{why:?}"))?;
        serde_json::to_value(&item).map_err(|why| why.to_string())
    }

    /// The last item that is not answered: of the entry's session, else of its run, else of the
    /// scenario.
    fn open_item(&self, says: &HiveSays) -> Option<&Item> {
        let open = self.items.iter().rev().filter(|item| !item.answered);
        if let Some(entry) = &says.session {
            return open
                .into_iter()
                .find(|item| item.entry.as_deref() == Some(entry));
        }
        if let Some(run) = &says.run {
            let run_id = self.runs.get(run).copied();
            return open.into_iter().find(|item| {
                item.run.as_deref() == Some(run) || item.tree.run == run_id && run_id.is_some()
            });
        }
        self.items.iter().rev().find(|item| !item.answered)
    }

    /// The data of `needs_you.answered`: the first option of the last open item, chosen.
    fn answer(&self, says: &HiveSays) -> Result<Value, String> {
        let item = self
            .open_item(says)
            .ok_or_else(|| "no item is open at its place".to_owned())?;
        let answered = needs::Answered {
            item: item.id,
            choice: Some(0),
            text: None,
        };
        serde_json::to_value(&answered).map_err(|why| why.to_string())
    }

    /// The data of an entry with each slot filled.
    fn filled(&self, value: &Value, says: &HiveSays) -> Result<Value, String> {
        Ok(match value {
            Value::String(text) => match text
                .strip_prefix("${")
                .and_then(|rest| rest.strip_suffix('}'))
            {
                Some(slot) => self.slot(slot, says)?,
                None if text.contains("${") => {
                    return Err(format!(
                        "the text `{text}` holds a slot inside it, where a slot is a whole text"
                    ));
                }
                None => value.clone(),
            },
            Value::Array(items) => Value::Array(
                items
                    .iter()
                    .map(|item| self.filled(item, says))
                    .collect::<Result<_, _>>()?,
            ),
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(key, item)| Ok((key.clone(), self.filled(item, says)?)))
                    .collect::<Result<_, String>>()?,
            ),
            _ => value.clone(),
        })
    }

    /// The id that a slot stands for.
    fn slot(&self, slot: &str, says: &HiveSays) -> Result<Value, String> {
        let tree_of = |entry: &str| {
            self.tree_of(entry).ok_or_else(|| {
                format!("the slot `${{{slot}}}` names the session {entry}, which Hive does not know at its place")
            })
        };
        let own = || {
            says.session.as_deref().ok_or_else(|| {
                format!(
                    "the slot `${{{slot}}}` stands for the session of the entry, and it names none"
                )
            })
        };
        let (what, name) = match slot.split_once(':') {
            Some((what, name)) => (what, Some(name)),
            None => (slot, None),
        };
        match (what, name) {
            ("session", name) => json(&tree_of(name.map_or_else(own, Ok)?)?.session),
            ("agent", name) => json(&tree_of(name.map_or_else(own, Ok)?)?.agent),
            ("run", Some(name)) => json(self.runs.get(name).ok_or_else(|| {
                format!("the slot `${{{slot}}}` names the run {name}, which has no id at its place")
            })?),
            ("run", None) => {
                let name = self
                    .run_named(says)
                    .ok_or_else(|| format!("the slot `${{{slot}}}` names no run"))?;
                json(self.runs.get(&name).ok_or_else(|| {
                    format!(
                        "the slot `${{{slot}}}` names the run {name}, which has no id at its place"
                    )
                })?)
            }
            ("workspace", None) => {
                let entry = own()?;
                json(&WorkspaceId::derived(self.node_of(entry), entry))
            }
            ("ask", None) => {
                let entry = own()?;
                let request = self
                    .asks
                    .get(entry)
                    .and_then(|asks| asks.iter().rev().find_map(|asked| asked.request))
                    .ok_or_else(|| {
                        format!("the session {entry} asked for no permission at its place")
                    })?;
                json(&request)
            }
            ("item", None) => json(
                &self
                    .open_item(says)
                    .ok_or_else(|| "no item is open at its place".to_owned())?
                    .id,
            ),
            ("person", None) => json(&self.world.person),
            ("body", None) => json(&self.body().map_err(|why| why.to_string())?),
            ("made", Some(name)) => {
                if let Some(id) = self.made_ids.borrow().get(name) {
                    return Ok(id.clone());
                }
                let id = json(&self.made(EventId::new).map_err(|why| why.to_string())?)?;
                self.made_ids
                    .borrow_mut()
                    .insert(name.to_owned(), id.clone());
                Ok(id)
            }
            ("node", None) => json(&self.installation.node),
            ("node", Some(name)) => json(
                self.world
                    .nodes
                    .get(name)
                    .ok_or_else(|| format!("the world has no node {name}"))?,
            ),
            ("project", Some(name)) => json(
                self.world
                    .projects
                    .get(name)
                    .ok_or_else(|| format!("the world has no project {name}"))?,
            ),
            ("account", Some(name)) => json(
                self.world
                    .accounts
                    .get(name)
                    .ok_or_else(|| format!("the world has no account {name}"))?,
            ),
            _ => Err(format!(
                "`${{{slot}}}` is no slot of the data of an event of Hive"
            )),
        }
    }

    /// Reads an entry as an event: its envelope as deep as the kind goes, the actor that the kind
    /// needs, and its data as the version of the kind that the entry names, which the reader of
    /// the core brings up to the latest, and makes it again with `Event::new` under the id that
    /// its kind gives.
    fn read(
        &self,
        envelope: Envelope,
        actor: Option<Actor>,
        kind: &str,
        version: u32,
        data: &Value,
    ) -> Result<Event, String> {
        let id = self.made(EventId::new).map_err(|why| why.to_string())?;
        let mut envelope = envelope;
        let mut actor = actor;
        loop {
            let text = serde_json::json!({
                "id": id,
                "at": self.now(),
                "node": self.installation.node,
                "source": "hive",
                "run": envelope.run,
                "agent": envelope.agent,
                "session": envelope.session,
                "turn": null,
                "actor": actor,
                "kind": kind,
                "version": version,
                "data": data,
            })
            .to_string();
            let raw = RawValue::from_string(text).map_err(|why| why.to_string())?;
            let unread = match ReadEvent::from_text(raw) {
                Ok(ReadEvent::Read(event)) => {
                    let mut fields = event.into_fields();
                    fields.id = id_of(&fields)?;
                    return Event::new(fields).map_err(|why| {
                        format!(
                            "it does not pass Event::new under the id that its kind gives: {why:?}"
                        )
                    });
                }
                Ok(ReadEvent::Unread(unread)) => unread,
                Err(why) => return Err(format!("it is no event: {why:?}")),
            };
            match (unread.why(), unread.error()) {
                (Why::Rule, EventError::TooDeep) if envelope.shallower().is_some() => {
                    envelope = envelope.shallower().unwrap_or_default();
                }
                (Why::Rule, EventError::NoActor) if actor.is_none() => {
                    actor = Some(Actor::Person {
                        person: self.world.person,
                    });
                }
                (why, error) => {
                    return Err(format!(
                        "it does not read in full as its kind ({why:?}: {error:?})"
                    ));
                }
            }
        }
    }
}

/// The id of an event of Hive: made, or derived where its kind keys it by an occurrence or by the
/// event that a report is about.
fn id_of(fields: &EventFields) -> Result<EventId, String> {
    let kind =
        KindName::try_from(fields.data.name().to_owned()).map_err(|why| format!("{why:?}"))?;
    Ok(match fields.data.keying() {
        Keying::Unkeyed => fields.id,
        Keying::Occurrence => fields.key().map_or(fields.id, |key| EventId::derived(&key)),
        Keying::Report => match fields.data.about() {
            Some(about) => EventId::reported(&ReportKey {
                about,
                kind,
                source: fields.source.clone(),
            }),
            None => fields.id,
        },
    })
}

/// The projects of a world, as the tree stands.
fn projects_of(world: &World) -> Vec<Project> {
    world
        .parents
        .iter()
        .map(|(name, parent)| {
            Project::new(ProjectFields {
                id: world.projects[name],
                name: name
                    .parse::<ProjectName>()
                    .expect("a name of a project of the world"),
                parent: parent.as_ref().map(|parent| world.projects[parent]),
                sealed: false,
            })
            .expect("a project of the world")
        })
        .collect()
}

/// What the bench states of the world of a plan.
fn stated(plan: &Plan, world: &World, zone: &str, start: Timestamp) -> Result<Stated, NotPlayed> {
    let refuse = |what: String| NotPlayed::Unplayable(format!("the world of the scenario: {what}"));
    for project in &plan.world.projects {
        project.name.parse::<ProjectName>().map_err(|_| {
            refuse(format!(
                "the project {} is no name of a project",
                project.name
            ))
        })?;
    }
    let provider: ProviderName = PROVIDER.parse().expect("the provider of the kit is a name");
    let mut accounts = Vec::new();
    for name in &plan.world.accounts {
        let account = Account::new(AccountFields {
            id: world.accounts[name],
            name: name
                .parse::<AccountName>()
                .map_err(|_| refuse(format!("the account {name} is no name of an account")))?,
            provider: provider.clone(),
            kind: AccountKind::Subscription,
            fingerprint: None,
            tags: Vec::new(),
        })
        .map_err(|why| refuse(format!("the account {name}: {why:?}")))?;
        accounts.push(account);
    }
    let landscape = |name: &str| -> Result<Option<LandscapeName>, NotPlayed> {
        if name.is_empty() {
            return Ok(None);
        }
        name.parse()
            .map(Some)
            .map_err(|_| refuse(format!("the node {name} is no name of a node")))
    };
    let mut nodes = vec![(world.node, landscape(&plan.world.node)?)];
    for name in &plan.world.nodes {
        nodes.push((world.nodes[name], landscape(name)?));
    }
    Ok(Stated {
        zone: zone.to_owned(),
        projects: projects_of(world),
        accounts,
        nodes,
        prices: prices(start),
        windows: MODELS
            .iter()
            .map(|model| {
                (
                    DialSetting::from_reported(model.name).expect("a model of the list"),
                    hive_core::cost::Count::new(model.window).expect("a window of the list"),
                )
            })
            .collect(),
        online_for: millis(ONLINE_MS),
    })
}

/// A value of an envelope, written as JSON.
fn json_text(value: &impl serde::Serialize) -> String {
    serde_json::to_string(value).expect("an id or a time is written as JSON")
}

/// An id as the value of a slot.
fn json(value: &impl serde::Serialize) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|why| why.to_string())
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration as Wall;

    use hive_api::contract::views::ProjectView;

    use std::sync::{Mutex, PoisonError};

    use hive_adapter::{Control, Declaration, ObserveError, Observed, Tested};
    use hive_rules::contract::Point;

    use super::*;
    use crate::fake::adapter::declaration;
    use crate::fake::claude::{self, Claude};
    use crate::golden::format::EVENTS;
    use crate::golden::{build, check, hold, logs};
    use crate::runner::live::{Bounds, moved_project};
    use crate::runner::server::{Grows, Mock};
    use crate::scenario::expand::expand;
    use crate::scenario::read::{read, read_file};

    const HEAD: &str = "scenario: 1\nname: a test\nclock: simulated\nseed: 3\nstart: 2030-01-07T08:00:00Z\nworld:\n  projects:\n    - name: shop\nruns:\n  - id: fix\n    project: shop\n    goal: Fix it.\n    trigger: prompt\n";

    /// The scenario file of this name, played on the bench.
    fn played(name: &str) -> (crate::scenario::Scenario, GoldenLog) {
        let scenario = read_file(&format!("{name}.yaml")).unwrap_or_else(|why| panic!("{why}"));
        let plan = expand(&scenario).unwrap_or_else(|why| panic!("{why}"));
        let log = play(&plan)
            .unwrap_or_else(|why| panic!("the scenario {name} plays on the bench: {why}"));
        (scenario, log)
    }

    /// A scenario of a test, played on the bench.
    fn plays(text: &str) -> Result<GoldenLog, NotPlayed> {
        let scenario = read(Path::new("test.yaml"), text).unwrap_or_else(|why| panic!("{why}"));
        let plan = expand(&scenario).unwrap_or_else(|why| panic!("{why}"));
        play(&plan)
    }

    /// Holds a log that the bench played to its two files under `logs/`.
    fn held(name: &str, log: &GoldenLog) {
        let folder = logs().join(name);
        let files = [
            (EVENTS, build::events_text(log)),
            (VIEWS, build::views_text(log)),
        ];
        for (file, text) in files {
            hold::golden(&folder.join(file), text.as_bytes()).unwrap_or_else(|why| panic!("{why}"));
        }
    }

    /// Holds a log to the rules of the kit and to the inbox that its scenario expects.
    fn kept(scenario: &crate::scenario::Scenario, log: &GoldenLog) {
        let findings = check::check(log);
        assert!(
            findings.is_empty(),
            "the log of {} breaks the rules of a golden log:\n{}",
            scenario.name,
            findings.join("\n")
        );
        let expected = match scenario.expect.inbox.as_deref() {
            None | Some("empty") => 0,
            Some(count) => count.parse().expect("an inbox is `empty` or a count"),
        };
        assert_eq!(
            inbox(log).len(),
            expected,
            "the inbox at the end of {}",
            scenario.name
        );
    }

    /// The head of a scenario of a test with no run: its sessions are started by the person.
    const BY_HAND: &str = "scenario: 1\nname: a test\nclock: simulated\nseed: 3\nstart: 2030-01-07T08:00:00Z\nworld:\n  projects:\n    - name: shop\n";

    /// The plan of a scenario of a test.
    fn plan_of(text: &str) -> Plan {
        let scenario = read(Path::new("test.yaml"), text).unwrap_or_else(|why| panic!("{why}"));
        expand(&scenario).unwrap_or_else(|why| panic!("{why}"))
    }

    /// The first event of a kind in a log.
    fn first<'l>(values: &'l [Value], kind: &str) -> &'l Value {
        values
            .iter()
            .find(|value| value["kind"] == kind)
            .unwrap_or_else(|| panic!("the log has no {kind}"))
    }

    /// The inputs that a [`Noting`] adapter was given, each with its harness, in their order.
    type Noted = Arc<Mutex<Vec<(String, Vec<u8>)>>>;

    /// An adapter that notes each input that it is given, with its harness, and reads none.
    struct Noting {
        declaration: Declaration,
        noted: Noted,
    }

    impl Adapter for Noting {
        fn declaration(&self) -> &Declaration {
            &self.declaration
        }

        fn observe(&self, input: Input<'_>, _: &Cx<'_>) -> Result<Observed, ObserveError> {
            self.noted
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((self.declaration.harness.to_string(), input.bytes.to_vec()));
            Ok(Observed::default())
        }

        fn reply(&self, _: Point, _: &Answer, _: Option<&Tested>) -> Vec<u8> {
            Vec::new()
        }

        fn control(&self) -> Option<&dyn Control> {
            None
        }
    }

    #[test]
    fn each_harness_speaks_the_dialect_that_the_bench_is_given_for_it() {
        let plan = plan_of(&format!(
            "{BY_HAND}sessions:\n  - id: talker\n    harness: claude-code\n    surfaces: [hook_command]\n    plays:\n      - prompt: Begin.\n      - stop\n      - end\n  - id: other\n    starts: 10s\n    surfaces: [hook_command]\n    plays:\n      - prompt: Begin.\n      - stop\n"
        ));
        let noted: Noted = Arc::new(Mutex::new(Vec::new()));
        let notes = Arc::clone(&noted);
        let adapter_of = move |harness: &str| -> Arc<dyn Adapter> {
            Arc::new(Noting {
                declaration: declaration(harness.parse().expect("a harness of the test")),
                noted: Arc::clone(&notes),
            })
        };
        let dialect_of = |harness: &str| -> Box<dyn Dialect> {
            if harness == claude::HARNESS {
                Box::new(Claude)
            } else {
                Box::new(Native)
            }
        };
        play_with(&plan, &adapter_of, &dialect_of)
            .unwrap_or_else(|why| panic!("the scenario plays on the bench: {why}"));
        let noted = std::mem::take(&mut *noted.lock().unwrap_or_else(PoisonError::into_inner));
        let points = |harness: &str| -> Vec<String> {
            noted
                .iter()
                .filter(|(of, _)| of == harness)
                .map(|(_, bytes)| {
                    let input: Value = serde_json::from_slice(bytes).unwrap_or_default();
                    input["hook_event_name"].as_str().unwrap_or("").to_owned()
                })
                .collect()
        };
        assert_eq!(
            points(claude::HARNESS),
            ["SessionStart", "SessionEnd"],
            "the session of Claude Code says its start and its end on its hooks, as its dialect does"
        );
        let native = points("hive-fake");
        assert!(
            !native.is_empty() && native.iter().all(String::is_empty),
            "the session of the fake harness speaks the native dialect, whose inputs name no point of Claude Code: {native:?}"
        );
    }

    /// An entry of version 2 that names its actor, a rule, has that actor, with the project of the
    /// world that declares it or none, and its data is read as the version of its kind that it
    /// names, or as version 1 where it names none, and written as the latest.
    #[test]
    fn an_entry_that_names_a_rule_has_it_as_its_actor_and_its_data_the_version_it_names() {
        let finding = |id: &str, version: &str, data: &str, actor: &str| {
            format!(
                "  - when: one.end\n    kind: analysis.finding_recorded\n    run: fix\n{actor}{version}    data: {{ id: \"${{made:{id}}}\", about: cost, class: null, step: null, role: null, agent: \"${{agent:one}}\", runs: []{data} }}\n"
            )
        };
        let numbers = ", numbers: [{ name: share, value: { kind: share, share: 420000 } }], events: [], rests_on: 0, subject: null, statement: null, evidence: null";
        let bodies = ", statement: \"${body}\", evidence: \"${body}\"";
        let text = format!(
            "{}sessions:\n  - id: one\n    run: fix\n    plays:\n      - prompt: Begin.\n      - stop\n      - end\nhive:\n  - {{ when: \"+0s\", kind: run.started, run: fix }}\n{}{}",
            HEAD.replacen("scenario: 1", "scenario: 2", 1),
            finding(
                "share",
                "    version: 2\n",
                numbers,
                "    actor: { rule: cost-share, project: shop }\n"
            ),
            finding("old", "", bodies, "    actor: { rule: cost-share }\n"),
        );
        let log = plays(&text).unwrap_or_else(|why| panic!("the scenario plays: {why}"));
        let values: Vec<Value> = log
            .texts
            .iter()
            .map(|text| serde_json::from_str(text).expect("JSON"))
            .collect();
        let found: Vec<&Value> = values
            .iter()
            .filter(|value| value["kind"] == "analysis.finding_recorded")
            .collect();
        let project = first(&values, "run.started")["data"]["project"].clone();
        assert!(
            found.len() == 2
                && found.iter().all(|value| value["actor"]["kind"] == "rule"
                    && value["actor"]["rule"] == "cost-share"
                    && value["agent"].is_null()
                    && value["version"] == 2)
                && found[0]["actor"]["project"] == project
                && found[1]["actor"]["project"].is_null(),
            "each finding has the rule that its entry names, of the project or of the installation, in the run and no deeper: {found:?}"
        );
        assert!(
            found[0]["data"]["numbers"][0]["name"] == "share"
                && found[1]["data"]["numbers"] == serde_json::json!([])
                && found[1]["data"]["rests_on"] == 0
                && found[1]["data"]["statement"].is_string(),
            "the data of version 2 as it is, and of version 1 brought up with no number: {found:?}"
        );
        // A rule that is no name of a rule is refused, and so is a project that the world lacks.
        let unnamed = plays(&text.replace("rule: cost-share }", "rule: Cost Share }"))
            .map(|_| ())
            .expect_err("a rule that is no name is refused");
        assert!(
            unnamed.to_string().contains("no name of a rule"),
            "{unnamed}"
        );
        let scenario = read(
            Path::new("test.yaml"),
            &text.replace("project: shop }", "project: barn }"),
        )
        .unwrap_or_else(|why| panic!("{why}"));
        let elsewhere = expand(&scenario)
            .map(|_| ())
            .expect_err("a project that the world lacks is refused");
        assert!(
            elsewhere
                .to_string()
                .contains("the world has no project barn"),
            "{elsewhere}"
        );
    }

    #[test]
    fn an_entry_about_a_session_that_the_person_started_may_come_before_its_start() {
        let log = play(&plan_of(&format!(
            "{BY_HAND}sessions:\n  - id: one\n    plays:\n      - prompt: Begin.\n      - stop\nhive:\n  - when: \"+0s\"\n    kind: run.started\n    session: one\n    data: {{ project: \"${{project:shop}}\", name: session-one, trigger: person, shape: {{ kind: one_agent }}, owner: \"${{person}}\" }}\n  - when: \"+0s\"\n    kind: agent.started\n    session: one\n    data: {{ name: coordinator, hosting: own_session }}\n"
        )))
        .unwrap_or_else(|why| panic!("the scenario plays on the bench: {why}"));
        let values = values(&log);
        let order: Vec<&str> = values
            .iter()
            .filter_map(|value| value["kind"].as_str())
            .filter(|kind| ["run.started", "agent.started", "session.started"].contains(kind))
            .collect();
        assert_eq!(
            order,
            ["run.started", "agent.started", "session.started"],
            "the start of the run and of its agent come before the start of the session"
        );
        let started = first(&values, "session.started");
        let run = first(&values, "run.started");
        let agent = first(&values, "agent.started");
        assert_eq!(
            (&run["run"], &agent["run"], &agent["agent"]),
            (&started["run"], &started["run"], &started["agent"]),
            "the entries have the tree that the adapter derives for the session at its start"
        );
        assert_eq!(
            (&run["actor"]["kind"], &run["actor"]["person"]),
            (&Value::from("person"), &run["data"]["owner"]),
            "the person started the run around a session that the person started"
        );
        let findings = check::check(&log);
        assert!(findings.is_empty(), "{}", findings.join("\n"));
    }

    #[test]
    fn an_entry_about_a_worker_before_its_start_is_refused() {
        let played = play(&plan_of(&format!(
            "{BY_HAND}sessions:\n  - id: lead\n    plays:\n      - prompt: Begin.\n      - spawn: helper\n      - wait: workers\n      - stop\n  - id: helper\n    parent: lead\n    plays:\n      - tool: {{ name: Read, input: notes.md }}\n      - stop\nhive:\n  - when: \"+0s\"\n    kind: agent.finished\n    session: helper\n    data: {{ outcome: done }}\n"
        )));
        match played {
            Err(NotPlayed::NotAnEvent(_, why)) => assert!(
                why.contains(
                    "it is about the session helper, which Hive does not know at its place"
                ),
                "{why}"
            ),
            other => panic!("an entry about a worker before its start played: {other:?}"),
        }
    }

    /// The kinds of a log, in its order.
    fn kinds(log: &GoldenLog) -> Vec<String> {
        log.texts
            .iter()
            .map(|text| {
                let value: Value = serde_json::from_str(text).expect("a text of the log is JSON");
                value["kind"].as_str().unwrap_or_default().to_owned()
            })
            .collect()
    }

    /// The path of a project in the views of a checkpoint.
    fn path_of<'v>(projects: &'v [ProjectView], name: &str) -> &'v str {
        projects
            .iter()
            .find(|view| view.project.name.as_str() == name)
            .map(|view| view.path.as_str())
            .unwrap_or_else(|| panic!("the views name the project {name}"))
    }

    #[test]
    fn the_permission_scenario_plays_to_its_log() {
        let (scenario, log) = played("permission");
        held("permission", &log);
        kept(&scenario, &log);
        let kinds = kinds(&log);
        let at = |kind: &str| {
            kinds
                .iter()
                .position(|one| one == kind)
                .unwrap_or_else(|| panic!("the log holds {kind}: {kinds:?}"))
        };
        assert!(
            at("run.started") < at("session.launched")
                && at("permission.requested") < at("needs_you.raised")
                && at("needs_you.raised") < at("needs_you.answered"),
            "Hive starts the run, launches the coordinator, and raises the item after the ask: {kinds:?}"
        );
        assert_eq!(
            kinds
                .iter()
                .filter(|kind| *kind == "session.launched")
                .count(),
            1,
            "Hive launches the coordinator, and the harness starts its worker: {kinds:?}"
        );
        assert_eq!(
            kinds[1], LATER_KIND,
            "the event that no build knows comes second"
        );
        assert!(
            log.texts
                .last()
                .is_some_and(|text| text.ends_with(r#","region":"south"}"#)),
            "the last event holds the field that no build knows"
        );
    }

    #[test]
    fn a_play_gives_the_same_log_every_time() {
        let (_, once) = played("permission");
        let (_, again) = played("permission");
        assert_eq!(
            build::events_text(&once),
            build::events_text(&again),
            "the events of two plays"
        );
        assert_eq!(build::views_text(&once), build::views_text(&again));
    }

    #[test]
    fn the_moved_project_scenario_plays_to_its_log() {
        let (scenario, log) = played("project-moved");
        held("project-moved", &log);
        kept(&scenario, &log);
        let paths: Vec<&str> = log
            .views
            .checkpoints
            .iter()
            .map(|checkpoint| path_of(&checkpoint.views.projects, "billing"))
            .collect();
        let before = paths
            .iter()
            .filter(|path| **path == "clients/billing")
            .count();
        let after = paths
            .iter()
            .filter(|path| **path == "internal/billing")
            .count();
        assert!(
            before >= 2 && after >= 2 && paths.len() == before + after,
            "the checkpoints show the project under its first parent, then under the other: {paths:?}"
        );
        assert!(
            log.texts.len() < 256,
            "the live case releases at most 256 events, one at a time: {} events",
            log.texts.len()
        );
    }

    #[test]
    fn a_narrowed_stream_follows_the_project_that_moves_in_its_log() {
        let folder = logs().join("project-moved");
        let mock = Mock::start(folder, |options| {
            options.hold = true;
            options.alive = Wall::from_millis(250);
            options.cut_off = Wall::from_millis(1000);
        })
        .unwrap_or_else(|why| panic!("the mock starts on the log project-moved: {why}"));
        let bounds = Bounds {
            read_ms: 1500,
            case_ms: 120_000,
        };
        let failures = moved_project(&mock, bounds);
        assert!(
            failures.is_empty(),
            "the case moved_project of runner/live.rs fails on the log project-moved:\n{}",
            failures.join("\n")
        );
        assert!(mock.released() > 0, "the case released events");
    }

    #[test]
    fn an_entry_without_data_is_refused_where_the_plan_holds_none() {
        let text = format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - prompt: \"Go.\"\n      - stop\nhive:\n  - when: one.stop\n    kind: run.ended\n    run: fix\n"
        );
        match plays(&text) {
            Err(NotPlayed::NotAnEvent(_, why)) => assert!(
                why.contains("run.ended") && why.contains("gives no data"),
                "the refusal names the kind and what it lacks: {why}"
            ),
            other => panic!("an entry of run.ended without data plays: {other:?}"),
        }
    }

    #[test]
    fn an_entry_whose_data_does_not_read_as_its_kind_is_refused() {
        let text = format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - prompt: \"Go.\"\n      - stop\nhive:\n  - when: one.stop\n    kind: run.ended\n    run: fix\n    data: {{ outcome: \"maybe\" }}\n"
        );
        match plays(&text) {
            Err(NotPlayed::NotAnEvent(_, why)) => assert!(
                why.contains("does not read in full"),
                "the refusal says that the entry does not read: {why}"
            ),
            other => panic!("an entry with data that does not read plays: {other:?}"),
        }
    }

    /// An item whose cause went away leaves the inbox, as an answered one does.
    #[test]
    fn a_withdrawn_item_leaves_the_inbox() {
        let raised = format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - prompt: \"Go.\"\n      - question: \"Which one?\"\n      - stop\nhive:\n  - when: \"+0s\"\n    kind: run.started\n  - when: one.question\n    kind: needs_you.raised\n    session: one\n"
        );
        let withdrawn = format!(
            "{raised}  - when: one.stop\n    kind: needs_you.withdrawn\n    session: one\n    data: {{ item: \"${{item}}\", cause: \"${{made:end}}\" }}\n"
        );
        for (text, open, what) in [
            (raised, 1, "an item raised and not withdrawn"),
            (withdrawn, 0, "an item withdrawn"),
        ] {
            let log = plays(&text).unwrap_or_else(|why| panic!("the scenario plays: {why}"));
            assert_eq!(
                inbox(&log).len(),
                open,
                "{what} is not counted as it stands: look at bench::inbox"
            );
        }
    }

    /// An item that was withdrawn is no longer open, so an answer with no data, which answers the
    /// item open at its place, is refused after it.
    #[test]
    fn an_answer_after_a_withdrawn_item_finds_no_item_open() {
        let text = format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - prompt: \"Go.\"\n      - question: \"Which one?\"\n      - stop\nhive:\n  - when: \"+0s\"\n    kind: run.started\n  - when: one.question\n    kind: needs_you.raised\n    session: one\n  - when: one.stop\n    kind: needs_you.withdrawn\n    session: one\n    data: {{ item: \"${{item}}\", cause: \"${{made:end}}\" }}\n  - when: one.stop\n    kind: needs_you.answered\n    session: one\n"
        );
        let why = plays(&text)
            .err()
            .unwrap_or_else(|| panic!("an answer after a withdrawn item was played"));
        assert!(
            format!("{why:?}").contains("no item is open"),
            "the answer after a withdrawn item is refused for another reason: {why:?}. Look at Bench::hive_wrote"
        );
    }

    /// A scenario gives no answer to a permission, so a session whose script waits for one is
    /// refused with the reason.
    #[test]
    fn a_wait_for_an_answer_is_refused_with_its_reason() {
        let text = format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - prompt: \"Go.\"\n      - stop\nhive:\n  - when: \"+0s\"\n    kind: run.started\n"
        );
        let scenario = read(Path::new("test.yaml"), &text).unwrap_or_else(|why| panic!("{why}"));
        let mut plan = expand(&scenario).unwrap_or_else(|why| panic!("{why}"));
        plan.scripts[0].steps[1].step = Step::Await(Awaited::Answer);
        let why = play(&plan)
            .err()
            .unwrap_or_else(|| panic!("a wait for an answer was played"));
        assert!(
            format!("{why:?}").contains("waits for the answer to a permission"),
            "the refusal does not say why: {why:?}. Look at Bench::came"
        );
    }

    #[test]
    fn a_slot_takes_the_id_that_the_play_gave() {
        let text = format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - prompt: \"Go.\"\n      - question: \"Which one?\"\n      - stop\nhive:\n  - when: \"+0s\"\n    kind: run.started\n  - when: one.question\n    kind: needs_you.raised\n    session: one\n  - when: one.question\n    kind: needs_you.answered\n    session: one\n    data: {{ item: \"${{item}}\", choice: 1, text: null }}\n"
        );
        let log = plays(&text).unwrap_or_else(|why| panic!("the scenario plays: {why}"));
        assert!(
            inbox(&log).is_empty(),
            "the answer names the item that was raised"
        );
        let answered: Vec<Value> = log
            .texts
            .iter()
            .map(|text| serde_json::from_str(text).expect("JSON"))
            .filter(|event: &Value| event["kind"] == "needs_you.answered")
            .collect();
        assert_eq!(answered.len(), 1);
        assert_eq!(
            answered[0]["data"]["choice"], 1,
            "the data as the entry gives it"
        );
        assert_eq!(answered[0]["actor"]["kind"], "person", "the person answers");
    }

    #[test]
    fn a_made_slot_gives_one_id_for_its_name_and_a_body_slot_a_new_body() {
        let text = format!(
            "{HEAD}sessions:
  - id: one
    plays:
      - prompt: \"Go.\"
      - usage: {{ input: 10, takes: 1m }}
      - stop
hive:
  - when: \"+0s\"
    kind: run.started
  - {{ when: \"+0s\", kind: task.created, run: fix, data: {{ id: \"${{made:first}}\", title: \"${{body}}\", description: null, owner: null, checklist: [], ticket: null }} }}
  - {{ when: \"+0s\", kind: task.created, run: fix, data: {{ id: \"${{made:second}}\", title: \"${{body}}\", description: null, owner: null, checklist: [], ticket: null }} }}
  - {{ when: one.stop, kind: task.updated, run: fix, data: {{ task: \"${{made:first}}\", status: done, owner: null, checklist: null }} }}
"
        );
        let log = plays(&text).unwrap_or_else(|why| panic!("the scenario plays: {why}"));
        let events = values(&log);
        let of = |kind: &str| -> Vec<&Value> {
            events
                .iter()
                .filter(|event| event["kind"] == kind)
                .collect()
        };
        let (created, updated) = (of("task.created"), of("task.updated"));
        assert!(
            created.len() == 2 && updated.len() == 1,
            "two tasks and one update"
        );
        assert!(
            created[0]["data"]["id"] != created[1]["data"]["id"]
                && created[0]["data"]["title"] != created[1]["data"]["title"],
            "each name has an id of its own, and each body is new: {created:?}"
        );
        assert_eq!(
            updated[0]["data"]["task"], created[0]["data"]["id"],
            "a later use of a name gives the id that its first use made"
        );
        let views = &log.views.checkpoints.last().expect("a checkpoint").views;
        let tasks = views.runs[0].tasks.as_ref().expect("the run records tasks");
        assert_eq!((tasks.done, tasks.of), (1, 2), "the update finds its task");
    }

    #[test]
    fn a_session_runs_on_the_node_that_its_file_names() {
        let text = format!(
            "{}sessions:
  - id: one
    node: w1
    plays:
      - prompt: \"Go.\"
      - usage: {{ input: 10, takes: 1m }}
      - stop
hive:
  - when: \"+0s\"
    kind: run.started
",
            HEAD.replace("world:\n", "world:\n  nodes: [w1]\n")
        );
        let log = plays(&text).unwrap_or_else(|why| panic!("the scenario plays: {why}"));
        let views = &log.views.checkpoints.last().expect("a checkpoint").views;
        let named = |name: &str| {
            views
                .nodes
                .iter()
                .find(|view| view.name.as_ref().is_some_and(|it| it.as_str() == name))
                .unwrap_or_else(|| panic!("the views name the node {name}"))
                .node
        };
        let w1 = named("w1").to_string();
        let reported: BTreeSet<String> = values(&log)
            .iter()
            .filter(|event| event["source"] != "hive")
            .map(|event| event["node"].as_str().unwrap_or_default().to_owned())
            .collect();
        assert_eq!(
            reported,
            BTreeSet::from([w1.clone()]),
            "what the session says is reported from its node"
        );
        assert_eq!(
            views.sessions[0].session.placement.node().to_string(),
            w1,
            "the session's placement names its node"
        );
    }

    /// The events of a log that read, as JSON values.
    fn values(log: &GoldenLog) -> Vec<Value> {
        log.texts
            .iter()
            .map(|text| serde_json::from_str(text).expect("a text of the log is JSON"))
            .collect()
    }

    #[test]
    fn a_rotation_ends_one_generation_and_launches_the_next() {
        let text = format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - prompt: \"Go.\"\n      - usage: {{ input: 1000, takes: 1m }}\n      - rotate: {{ why: context, from: handoff }}\n      - prompt: \"Go on.\"\n      - usage: {{ input: 2000, takes: 1m }}\n      - stop\nhive:\n  - when: \"+0s\"\n    kind: run.started\n"
        );
        let log = plays(&text).unwrap_or_else(|why| panic!("the scenario plays: {why}"));
        let findings = check::check(&log);
        assert!(findings.is_empty(), "{}", findings.join("\n"));
        let events = values(&log);
        let launched: Vec<&Value> = events
            .iter()
            .filter(|event| event["kind"] == "session.launched")
            .collect();
        let ended: Vec<&Value> = events
            .iter()
            .filter(|event| event["kind"] == "session.ended")
            .collect();
        assert_eq!(
            (launched.len(), ended.len()),
            (2, 1),
            "two generations, one rotated"
        );
        let (first, second) = (&launched[0]["session"], &launched[1]["session"]);
        assert_ne!(first, second, "each generation is a session of its own");
        assert_eq!(ended[0]["session"], *first);
        assert_eq!(ended[0]["data"]["cause"]["kind"], "rotated");
        assert_eq!(launched[1]["data"]["continues"], *first);
        assert_eq!(launched[1]["data"]["rotation"], "context");
        assert_eq!(launched[1]["data"]["carry"]["how"], "handoff");
        assert_eq!(
            (&ended[0]["actor"]["kind"], &launched[1]["actor"]["kind"]),
            (&Value::from("person"), &Value::from("person")),
            "the person rotates a session that no agent launched"
        );
        let last = events
            .iter()
            .rfind(|event| event["kind"] == "model_request.completed")
            .expect("a request");
        assert_eq!(last["session"], *second, "the second generation goes on");
    }

    /// What came to a wait is said at the time of the wait step (the module doc of
    /// `fake::engine`), and the plan gives a wait the time of the drive that it takes where the
    /// drive comes after the session starts to wait: so the turn that a follow-up begins starts at
    /// the time of the drive, and the steps after it run from then.
    #[test]
    fn a_follow_up_goes_to_the_session_that_waits_for_it() {
        let text = format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - prompt: \"Go.\"\n      - stop\n      - wait: follow_up\n      - usage: {{ input: 10, takes: 1m }}\n      - stop\nhive:\n  - when: \"+0s\"\n    kind: run.started\ndrive:\n  - when: \"+10m\"\n    steer: follow_up\n    session: one\n    text: \"And the rest.\"\n"
        );
        let log = plays(&text).unwrap_or_else(|why| panic!("the scenario plays: {why}"));
        let at = |kind: &str| -> Vec<String> {
            values(&log)
                .iter()
                .filter(|event| event["kind"] == kind && event["source"] == "hook")
                .map(|event| event["at"].as_str().unwrap_or_default().to_owned())
                .collect()
        };
        assert_eq!(
            at("turn.started"),
            ["2030-01-07T08:00:00.000Z", "2030-01-07T08:10:00.000Z"],
            "the turn that the follow-up begins starts at the time of the drive"
        );
        assert_eq!(
            at("model_request.completed"),
            ["2030-01-07T08:11:00.000Z"],
            "the request after the follow-up runs from the time of the drive, and completes where it ends, the minute that it takes later"
        );
    }

    /// A prompt that nobody typed is asked about before its turn, in a session of a version that
    /// its adapter was tested against. One that the plan holds is answered with a hold and begins
    /// no turn, and one that it lets in begins its turn.
    #[test]
    fn a_prompt_that_the_plan_holds_begins_no_turn() {
        let text = format!(
            "{HEAD}sessions:\n  - id: one\n    version: \"1.0\"\n    plays:\n      - prompt: \"Go.\"\n      - stop\n      - pause: 6m\n      - put: {{ text: \"Warm the cache.\", answer: held }}\n      - pause: 1m\n      - put: {{ text: \"Go on.\" }}\n      - usage: {{ input: 10, takes: 1m }}\n      - stop\n      - end\nhive:\n  - when: \"+0s\"\n    kind: run.started\n"
        );
        let plan = plan_of(&text);
        assert_eq!(plan.held.len(), 1, "the plan holds the one prompt held");
        let log = plays(&text).unwrap_or_else(|why| panic!("the scenario plays: {why}"));
        let turns: Vec<String> = values(&log)
            .iter()
            .filter(|event| event["kind"] == "turn.started" && event["source"] == "hook")
            .map(|event| event["at"].as_str().unwrap_or_default().to_owned())
            .collect();
        assert_eq!(
            turns,
            ["2030-01-07T08:00:00.000Z", "2030-01-07T08:07:00.000Z"],
            "the prompt that the plan holds began a turn, or the one that it lets in did not: look at the reply in Recorder::observe of crates/hive-testkit/src/runner/bench.rs"
        );
    }

    #[test]
    fn a_stop_that_a_session_does_not_wait_for_ends_it_in_hive_s_name() {
        let text = format!(
            "{HEAD}sessions:
  - id: one
    plays:
      - prompt: \"Go.\"
      - usage: {{ input: 10, takes: 10m }}
      - stop
hive:
  - when: \"+0s\"
    kind: run.started
drive:
  - when: \"+5m\"
    steer: stop
    session: one
"
        );
        let log = plays(&text).unwrap_or_else(|why| panic!("the scenario plays: {why}"));
        let findings = check::check(&log);
        assert!(
            findings.is_empty(),
            "{}",
            findings.join(
                "
"
            )
        );
        let events = values(&log);
        let ended: Vec<&Value> = events
            .iter()
            .filter(|event| event["kind"] == "session.ended")
            .collect();
        assert_eq!(ended.len(), 1, "one end: {ended:?}");
        assert_eq!(
            (
                &ended[0]["data"]["cause"]["kind"],
                &ended[0]["actor"]["kind"],
                &ended[0]["at"]
            ),
            (
                &Value::from("stopped"),
                &Value::from("person"),
                &Value::from("2030-01-07T08:05:00.000Z")
            ),
            "Hive stops the session at the person's word, at the time of the drive"
        );
        assert!(
            !events.iter().any(|event| event["kind"] == "turn.ended"),
            "no step of the session plays after the stop"
        );
    }

    /// A stop that the file pairs with the wait of a later generation, and that comes before that
    /// generation starts, ends the generation that runs, and the later one never starts: a
    /// generation that has not started holds no stop. The bench plays it to its end.
    #[test]
    fn a_stop_before_a_later_generation_starts_ends_the_generation_that_runs() {
        let text = format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - prompt: \"Go.\"\n      - usage: {{ input: 10 }}\n      - pause: 10m\n      - rotate: {{ why: context, from: handoff }}\n      - prompt: \"Go on.\"\n      - wait: stop\n      - end\nhive:\n  - when: \"+0s\"\n    kind: run.started\ndrive:\n  - when: \"+5m\"\n    steer: stop\n    session: one\n"
        );
        let log = plays(&text).unwrap_or_else(|why| panic!("the scenario plays: {why}"));
        let findings = check::check(&log);
        assert!(findings.is_empty(), "{}", findings.join("\n"));
        let events = values(&log);
        let of = |kind: &str| -> Vec<&Value> {
            events
                .iter()
                .filter(|event| event["kind"] == kind)
                .collect()
        };
        assert_eq!(
            of("session.launched").len(),
            1,
            "the second generation never starts: {events:?}"
        );
        let ended = of("session.ended");
        assert_eq!(
            ended
                .iter()
                .map(|event| (event["data"]["cause"]["kind"].clone(), event["at"].clone()))
                .collect::<Vec<_>>(),
            [(
                Value::from("stopped"),
                Value::from("2030-01-07T08:05:00.000Z")
            )],
            "the stop ends the first generation at the time of the drive"
        );
        assert_eq!(
            of("turn.started").len(),
            1,
            "the prompt of the second generation never plays"
        );
    }

    /// A run names its shape on `run.started` where its file names one, as the workflow that a
    /// schedule names, and none where its file names none.
    #[test]
    fn a_run_starts_with_the_shape_that_its_file_names() {
        let text = format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - prompt: \"Go.\"\n      - stop\nhive:\n  - when: \"+0s\"\n    kind: run.started\n"
        );
        let shaped = text.replace(
            "    trigger: prompt\n",
            "    trigger: schedule\n    shape: { kind: workflow, workflow: nightly-fix }\n",
        );
        assert_ne!(shaped, text, "the run of the test names a shape");
        let started = |text: &str| -> Value {
            let log = plays(text).unwrap_or_else(|why| panic!("the scenario plays: {why}"));
            values(&log)
                .into_iter()
                .find(|event| event["kind"] == "run.started")
                .unwrap_or_else(|| panic!("the log holds run.started"))
        };
        let shaped = started(&shaped);
        assert_eq!(
            (&shaped["data"]["trigger"], &shaped["data"]["shape"]),
            (
                &Value::from("schedule"),
                &serde_json::json!({ "kind": "workflow", "workflow": "nightly-fix" })
            ),
            "the start of a run that a schedule starts names the workflow of the schedule"
        );
        assert_eq!(
            started(&text)["data"]["shape"],
            Value::Null,
            "a run whose file names no shape starts with none"
        );
    }

    #[test]
    fn hive_launches_a_worker_that_no_spawn_starts_for_the_agent_of_its_parent() {
        let text = format!(
            "{HEAD}sessions:
  - id: lead
    plays:
      - prompt: \"Plan it.\"
      - wait: workers
      - stop
  - id: helper
    parent: lead
    starts: 1m
    plays:
      - prompt: \"Do it.\"
      - usage: {{ input: 10, takes: 1m }}
      - stop
      - end
hive:
  - when: \"+0s\"
    kind: run.started
"
        );
        let log = plays(&text).unwrap_or_else(|why| panic!("the scenario plays: {why}"));
        let findings = check::check(&log);
        assert!(
            findings.is_empty(),
            "{}",
            findings.join(
                "
"
            )
        );
        let events = values(&log);
        let hive = |kind: &str| -> Vec<&Value> {
            events
                .iter()
                .filter(|event| event["kind"] == kind && event["source"] == "hive")
                .collect()
        };
        let agents = hive("agent.started");
        let launched = hive("session.launched");
        assert_eq!((agents.len(), launched.len()), (2, 2), "Hive launches both");
        let lead = &agents[0]["agent"];
        assert_eq!(
            agents[1]["data"]["parent"], *lead,
            "the worker's agent works for the lead's"
        );
        assert_eq!(agents[1]["data"]["hosting"], "own_session");
        assert_eq!(
            (&agents[1]["actor"]["agent"], &launched[1]["actor"]["agent"]),
            (lead, lead),
            "the lead's agent starts its worker"
        );
        let stops: Vec<&str> = events
            .iter()
            .filter(|event| event["kind"] == "turn.ended")
            .map(|event| event["at"].as_str().unwrap_or_default())
            .collect();
        assert_eq!(
            stops.last().copied(),
            Some("2030-01-07T08:02:00.000Z"),
            "the lead stops once its worker ended: {stops:?}"
        );
    }
}
