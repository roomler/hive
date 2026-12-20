//! The ingest: the one way an event reaches the log.
//!
//! Whatever observed a session, a hook, the status line, telemetry or an importer, hands its
//! events here, and the ingest appends them as one batch through the one writer of the store. The
//! walking skeleton does two things. Block B09 adds the rest: the check at the door, the
//! normalising, the attribution of a session to a project, and the states.
//!
//! 1. **It opens a run around a session that was started by hand.** The start of a session that
//!    states the id its harness gave it, in a run that neither the tree nor the batch starts, is
//!    such a session. Before that start the ingest writes `run.started` and `agent.started`, both
//!    from the source `hive`, at the time of the session's start: the run with the shape
//!    `one_agent`, the trigger `person`, the person of the home as its actor and its owner, in the
//!    project that the home keeps for a folder that no project declares, under a name that it
//!    claims first; the agent as the root of the run, in a session of its own, with no role. An
//!    adapter writes neither, since it knows no project, person or name of a run, and so a session
//!    that only an importer saw has its run as well.
//! 2. **It keeps the name of an agent as the harness reported it.** A harness that names a worker
//!    by its type names two workers of one type alike, and the address of each, `<name>-<n>`, is
//!    the tree's to give, by the time of their starts and not by the order in which they arrive
//!    (`crate::projections::tree`, the address of an agent). So a start is one text, whichever
//!    source gives it and whenever it comes.
//! 3. **It appends.** Each event is written as `hive-core` serialises it, and the batch is
//!    appended whole or not at all: where an event that the ingest composes cannot be made, it
//!    appends nothing.
//!
//! The ingest writes each start once: it asks the tree, which is rebuilt from the log, and the
//! batch it is composing. So a second start of the same session, from another source or after a
//! restart, opens nothing.
//!
//! # What block B09 adds
//!
//! [`Ingest::take_given`] takes what an observation gives ([`Given`]): its events and the sessions
//! that its inputs came from ([`Seen`]), with the folder of each. [`Ingest::take`] stays, as
//! `take_given` with no session seen. Over the walking skeleton it does four things more, in this
//! order for each event of the batch:
//!
//! 4. **It opens the run of a session started by hand at its first event.** An event opens a run
//!    where it names a run that neither the tree nor the batch starts, and that run is the one
//!    derived from a session that the event names, in its envelope or as the session of its key
//!    (`Data::key_session`), that a [`Seen`] of the batch names, or that a `session.started` of
//!    the batch names (`RunId::derived`). The ingest writes the start of the run and of its root
//!    agent, `AgentId::derived` of that session, before the event: so the start of a run comes
//!    before every other event of it, as the contract of the API rests on (K9), and a session whose
//!    start Hive missed has its run all the same. The run starts at the time of the session's start
//!    where the batch holds it, and of the event otherwise; the tree shows a run that the ingest
//!    opened as started no later than the first session of its root agent. Its name comes from the
//!    harness's id of the session, from the start or from what was seen, as the walking skeleton
//!    names it, and from the run's own id where neither gives it: `session-` and its first eight
//!    hexadecimal digits.
//!
//!    Where neither the tree nor the batch holds a start of the session, as for a session that
//!    telemetry alone names, it writes the meeting of the session, `session.met`, right after the
//!    start of the root agent, from the source `hive`, with a made id, at the time of the run's
//!    start: the session is then a session of the log, under its root agent, and its requests count
//!    in it, in its run and in every total. It shows in the workspace of no folder of its node
//!    (`WorkspaceId::unplaced`) and as started at that time until its first start, which says its
//!    folder and its start: a source writes that start, since a meeting is no start
//!    (`Tree::started`), and the tree takes it over the meeting, as the same session. The harness of
//!    the meeting is the one that the caller gives ([`Ingest::take_given_of`]), the harness of the
//!    adapter that read the input, where it derives the session from the harness's id of it; where
//!    none is given, nothing is written and the session waits for its start, as before.
//! 5. **It files the run.** The project of the run is the project of the nearest folder at or
//!    above the folder of the session that declares one ([`attribute`]): the folder as its node
//!    resolved it, or as it was reported where it did not resolve. Where no folder declares one, or
//!    no input said the folder, the run is filed under the project that the home keeps,
//!    `unfiled`. A run is filed by the node of the event that opens it: the home asks its own file
//!    system and its own declarations about a folder of its own node alone, so a run of another
//!    node is filed under `unfiled`. A session is never kept out for its project. Where the
//!    declarations give the definitions that stood for a run of the project that the run is filed
//!    under ([`Declarations::defined`]), the ingest writes their record, `run.defined`, right after
//!    the start of the run, in the same batch, so that no run stands without it after a crash: from
//!    the source `hive`, with a made id, at the time of the run's start, in the run and with no
//!    actor. The kind of that record is a contract change in the name of B03 (#652). Declarations
//!    that know no definitions give none, and no record is written.
//! 6. **It records each workspace.** The first time that it meets a workspace of a [`Seen`] that
//!    the tree holds no record of, it resolves its folder on the node ([`places`]) and writes the
//!    record of the workspace before the event: the folder as reported, the folder as resolved, its
//!    source on a Linux node, the top of its checkout and the common folder of its repository. The
//!    kind of that record, `workspace.recorded`, is a contract change in the name of B03. The
//!    record goes before the first event of the batch that names the session of the [`Seen`], in
//!    its envelope or as the session of its key, at the time of that event, and where no event
//!    names it, at the end of the batch, at the time of the clock. It comes from the source `hive`,
//!    with a made id, outside any run and with no actor. A daemon resolves the folders of its own
//!    node alone, so a workspace that is not the one derived from its folder and the node of the
//!    home is not recorded.
//! 7. **It checks each text at the door `stored`** ([`door`]) before it appends it, and appends
//!    what the door gives, with what the door adds after it: the sanitizer of block B30 stands
//!    there. Until B30 the door is open. A name is claimed as the stored text holds it: the text of
//!    the start of a run that the ingest opens passes the door first, and the ingest claims the
//!    name of the run in the text that the door gave back, so that the claim, the stored start and
//!    the name that the run holds agree.
//!
//! It writes two ends that no harness reports ([`ends`]): the close of a run that it opened, and
//! the loss of a session whose process is gone.
//!
//! # Repeats
//!
//! An input that comes again, as a hook that the spool of the shim sends a second time, changes
//! nothing where it gives the events of the first time under the same ids: the store keeps one
//! event of an id, and the ingest writes each of its own events once, as it asks the tree and the
//! batch. The source of the input makes it so, and the ingest tells no repeat apart by what an
//! event says. An id that the harness gives derives the id of its event. An event that needs a
//! made id takes it, and its time where the input states none, from the stamp that the input got
//! where it was first seen: the shim stamps each hook with the time that it ran and a seed (block
//! B12), and the daemon observes the input with a clock of that time and an entropy of that seed
//! (block B14). An adapter reads time and randomness only through its context, so it makes the
//! same events again (`hive_adapter::suite`, `one_input_observed_twice_gives_the_same_events`).

pub mod attribute;
pub mod door;
pub mod ends;
pub mod places;

use std::collections::{BTreeMap, BTreeSet};

use hive_core::actor::Actor;
use hive_core::clock::{Clock, Entropy, NoEntropy, draw};
use hive_core::event::{
    Data, Event, EventError, EventFields, EventId, ReadEvent, Source, agent, run, session,
};
use hive_core::id::{
    AgentId, ExternalId, NodeId, PersonId, ProjectId, RunId, SessionId, WorkspaceId,
};
use hive_core::name::{AgentName, HarnessName, RunName};
use hive_core::place::Folder;
use hive_core::spine::{Hosting, Shape, Trigger};
use hive_core::time::Timestamp;

use self::attribute::{Declarations, NoDeclarations};
use self::door::{Door, Open, Passed};
pub use self::ends::CLOSE_AFTER_MS;
use self::places::{Resolve, Unresolved};
use crate::contract::{Appended, Claim, StoreError, Writer};
use crate::projections::tree::Tree;

/// What one observation hands the ingest.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Given {
    /// The events, in the order they happened. The progress of an import is one of them, as the
    /// event of the kind that block B13 adds, so that the two are appended in one batch.
    pub events: Vec<Event>,
    /// The sessions that the inputs came from, each once.
    pub seen: Vec<Seen>,
}

impl From<Vec<Event>> for Given {
    fn from(events: Vec<Event>) -> Self {
        Self {
            events,
            seen: Vec::new(),
        }
    }
}

/// A session that an input came from, as its adapter read the input: the adapter's list of them
/// is `Observed::seen`, a contract change in the name of B04, and the daemon hands it on.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Seen {
    /// The session, as the adapter derived it.
    pub session: SessionId,
    /// The harness's own id of the session.
    pub harness_id: ExternalId,
    /// The folder that the input said the session works in, as it said it, with the workspace that
    /// the adapter derived from that text. `None` where the input said no folder.
    pub folder: Option<(Folder, WorkspaceId)>,
}

impl Seen {
    /// The folder that the input said, where it is a folder of this node: where the workspace that
    /// the adapter derived from it is the one derived from the folder and the node. The filing of a
    /// run and the record of a workspace both ask it, so that a daemon resolves, spells and records
    /// the folders of its own node alone.
    pub(crate) fn folder_on(&self, node: NodeId) -> Option<(&Folder, WorkspaceId)> {
        let (folder, workspace) = self.folder.as_ref()?;
        (*workspace == folder.workspace(node)).then_some((folder, *workspace))
    }
}

/// What the ingest reads from outside the log: the clock and the entropy of made ids, the door
/// that each text passes, the file system of the node, and the folders that declare a project.
#[derive(Clone, Copy)]
pub struct Around<'a> {
    /// The clock: the time of each made id, and of the loss of a session.
    pub clock: &'a dyn Clock,
    /// The entropy of each made id.
    pub entropy: &'a dyn Entropy,
    /// The door `stored`.
    pub door: &'a dyn Door,
    /// The file system of the node, which resolves a folder.
    pub places: &'a dyn Resolve,
    /// The folders that declare a project.
    pub declarations: &'a dyn Declarations,
}

impl<'a> Around<'a> {
    /// The clock and the entropy, with the door open, no file system and no folder that declares a
    /// project: what the walking skeleton read.
    pub fn bare(clock: &'a dyn Clock, entropy: &'a dyn Entropy) -> Self {
        Self {
            clock,
            entropy,
            door: &Open,
            places: &Unresolved,
            declarations: &NoDeclarations,
        }
    }
}

// The name of the root agent of a run that the ingest opens.
pub const ROOT: &str = "coordinator";

/// What the home states of itself, which no event of a harness says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Home {
    /// The node of the home.
    pub node: NodeId,
    /// The person of the home.
    pub person: PersonId,
    /// The project that the home keeps for a folder that no project declares.
    pub unfiled: ProjectId,
}

/// Why a batch was not taken. Nothing of it was appended.
#[derive(Debug)]
pub enum NotTaken {
    /// The store cannot be written.
    Store(StoreError),
    /// The system gave no randomness for a made id.
    NoEntropy(NoEntropy),
    /// An event that the ingest composed breaks a rule of its kind.
    Event(EventError),
    /// Other runs of the project hold every name that the ingest gives the run it opens.
    NoName(RunId),
}

/// The ingest of one home.
#[derive(Clone, Copy, Debug)]
pub struct Ingest {
    home: Home,
}

impl Ingest {
    /// The ingest of this home.
    pub fn new(home: Home) -> Self {
        Self { home }
    }

    /// The home that it writes for.
    pub fn home(&self) -> Home {
        self.home
    }

    /// Takes the events of one observation that says no session that its inputs came from:
    /// [`Ingest::take_given`] with the door open, no file system and no folder that declares a
    /// project ([`Around::bare`]). It gives what became of each text, in the order of the batch:
    /// the starts that it opened come right before the first event of their run.
    pub fn take<W: Writer>(
        &self,
        events: Vec<Event>,
        tree: &Tree,
        writer: &mut W,
        clock: &dyn Clock,
        entropy: &dyn Entropy,
    ) -> Result<Vec<Appended>, NotTaken> {
        self.take_given(events.into(), tree, writer, &Around::bare(clock, entropy))
    }

    /// Takes what one observation gives, as the points of the module doc say, and appends it as
    /// one batch: for each event in its order, the start of its run and of the run's root agent
    /// where it opens one, the record of each workspace that the batch meets first, and the event
    /// itself, each text as the door gave it, with what the door adds after it. The tree is the
    /// one that the daemon keeps beside the store and catches up after each batch. Where an event
    /// that the ingest composes cannot be made, it appends nothing.
    pub fn take_given<W: Writer>(
        &self,
        given: Given,
        tree: &Tree,
        writer: &mut W,
        around: &Around<'_>,
    ) -> Result<Vec<Appended>, NotTaken> {
        self.take_given_of(None, given, tree, writer, around)
    }

    /// [`Ingest::take_given`] for an observation of the harness given: the harness of each session
    /// that the batch opens and does not start, which the meeting of the session (`session.met`)
    /// names. Without the harness, as from [`Ingest::take_given`], the ingest writes no meeting,
    /// and such a session waits for its start.
    pub fn take_given_of<W: Writer>(
        &self,
        harness: Option<&HarnessName>,
        given: Given,
        tree: &Tree,
        writer: &mut W,
        around: &Around<'_>,
    ) -> Result<Vec<Appended>, NotTaken> {
        // The batch resolves each folder once: the filing of a run and the record of a workspace
        // read the same resolution.
        let places = attribute::Remembered::new(around.places);
        let around = &Around {
            places: &places,
            ..*around
        };
        let Given { events, seen } = given;
        let mut batch = Batch::new(&events, seen);
        for event in events {
            if let Some(opened) = batch.opens(&event, tree) {
                let seen = batch.seen.get(&opened.session);
                let project = attribute::filed(seen, opened.node, around, self.home);
                let (run_start, defined, agent_start) =
                    self.open(&opened, project, writer, around)?;
                batch.keep(run_start);
                if let Some(defined) = defined {
                    batch.pass(around.door, &defined);
                }
                batch.pass(around.door, &agent_start);
                let started =
                    batch.starts.contains_key(&opened.session) || tree.started(opened.session);
                if let Some(met) = self.met(&opened, harness, started, around)? {
                    batch.pass(around.door, &met);
                }
            }
            let met = batch.met(&event, tree, self.home.node);
            for record in self.records(&met, event.at, around)? {
                batch.pass(around.door, &record);
            }
            batch.pass(around.door, &event);
        }
        let unmet = batch.unmet(tree, self.home.node);
        for record in self.records(&unmet, around.clock.now(), around)? {
            batch.pass(around.door, &record);
        }
        writer.append(batch.texts).map_err(NotTaken::Store)
    }

    /// The records of the workspaces of these sessions, at this time: the folder of each as its
    /// input said it, with what the file system of this node says of it ([`places::recorded`]),
    /// from the source `hive`, with a made id, outside any run and with no actor.
    fn records(
        &self,
        seen: &[Seen],
        at: Timestamp,
        around: &Around<'_>,
    ) -> Result<Vec<Event>, NotTaken> {
        seen.iter()
            .filter_map(|seen| places::recorded(seen, around.places))
            .map(|recorded| {
                let id = draw(around.clock, around.entropy)
                    .map_err(NotTaken::NoEntropy)?
                    .id(EventId::new);
                Event::new(EventFields {
                    id,
                    at,
                    node: self.home.node,
                    source: Source::Hive,
                    run: None,
                    agent: None,
                    session: None,
                    turn: None,
                    actor: None,
                    data: recorded.into(),
                })
                .map_err(NotTaken::Event)
            })
            .collect()
    }

    /// The start of the run, as the door passed it, the record of the definitions that stood for a
    /// run of the project given where the declarations give them, and the start of its root agent
    /// around a session started by hand, in the project given, under a name that it claims there: for each name that the
    /// run may take ([`Ingest::names`]), the start of the run under that name passes the door, and
    /// the ingest claims the name that the text the door gave back holds, the name given where that
    /// text holds no start of a run. The first name that the run holds stands.
    fn open<W: Writer>(
        &self,
        opened: &Opened,
        project: ProjectId,
        writer: &mut W,
        around: &Around<'_>,
    ) -> Result<(Passed, Option<Event>, Event), NotTaken> {
        let id = || -> Result<EventId, NotTaken> {
            Ok(draw(around.clock, around.entropy)
                .map_err(NotTaken::NoEntropy)?
                .id(EventId::new))
        };
        let (run_id, agent_id) = (id()?, id()?);
        let envelope = |id: EventId, data: Data| EventFields {
            id,
            at: opened.at,
            node: self.home.node,
            source: Source::Hive,
            run: Some(opened.run),
            agent: None,
            session: None,
            turn: None,
            actor: None,
            data,
        };
        let run_started = |name: RunName| run::Started {
            project,
            name,
            trigger: Trigger::Person,
            parent: None,
            step: None,
            r#loop: None,
            shape: Some(Shape::OneAgent {}),
            ticket: None,
            owner: self.home.person,
        };
        // Hive made the agent up, and no harness names it: its start has a made id.
        let agent_started = agent::Started {
            parent: None,
            step: None,
            template: None,
            name: root(),
            role: None,
            hosting: Hosting::OwnSession,
            brief: None,
            worker: None,
        };
        let agent_event = Event::new(EventFields {
            agent: Some(AgentId::derived(opened.session)),
            ..envelope(agent_id, agent_started.into())
        })
        .map_err(NotTaken::Event)?;
        // What defined the run: the definitions of the files that filed it, in the run, by nobody.
        let defined = around
            .declarations
            .defined(project)
            .map(|defined| Event::new(envelope(id()?, defined.into())).map_err(NotTaken::Event))
            .transpose()?;
        for name in Self::names(opened) {
            let run_event = Event::new(EventFields {
                actor: Some(Actor::Person {
                    person: self.home.person,
                }),
                ..envelope(run_id, run_started(name.clone()).into())
            })
            .map_err(NotTaken::Event)?;
            let passed = around.door.stored(text_of(&run_event));
            let stored = match passed.text.parse::<ReadEvent>() {
                Ok(ReadEvent::Read(read)) => match &read.data {
                    Data::RunStarted(started) => Some(started.name.clone()),
                    _ => None,
                },
                _ => None,
            };
            let claimed = stored.unwrap_or(name);
            let claim = writer
                .claim(project, &claimed, opened.run)
                .map_err(NotTaken::Store)?;
            if claim == Claim::Held {
                return Ok((passed, defined, agent_event));
            }
        }
        Err(NotTaken::NoName(opened.run))
    }

    /// The meeting of the session of a run that the ingest opens (`session.met`), where neither the
    /// tree nor the batch holds a start of it and the harness's id of it is known: from the source
    /// `hive`, with a made id, at the time of the run's start, in the run, under its root agent and
    /// with no actor. Its harness is the one given, where it derives the session from that id, on
    /// the node of the home or on none, as a start of it would be derived. Where no harness is given
    /// or it does not derive the session, nothing is written, and the session waits for its start.
    /// The harness is never guessed from the harnesses that the tree holds, which would make what
    /// is written depend on the order in which the batches came.
    fn met(
        &self,
        opened: &Opened,
        harness: Option<&HarnessName>,
        started: bool,
        around: &Around<'_>,
    ) -> Result<Option<Event>, NotTaken> {
        let Some(harness_id) = opened.harness_id.as_ref().filter(|_| !started) else {
            return Ok(None);
        };
        let derives = |harness: &&HarnessName| {
            [None, Some(self.home.node)]
                .into_iter()
                .any(|node| SessionId::derived(harness, node, harness_id) == opened.session)
        };
        let Some(harness) = harness.filter(derives) else {
            return Ok(None);
        };
        let id = draw(around.clock, around.entropy)
            .map_err(NotTaken::NoEntropy)?
            .id(EventId::new);
        let data = session::Met {
            harness: harness.clone(),
            harness_id: harness_id.clone(),
        };
        Event::new(EventFields {
            id,
            at: opened.at,
            node: self.home.node,
            source: Source::Hive,
            run: Some(opened.run),
            agent: Some(AgentId::derived(opened.session)),
            session: Some(opened.session),
            turn: None,
            actor: None,
            data: data.into(),
        })
        .map(Some)
        .map_err(NotTaken::Event)
    }

    /// The names that a run that the ingest opens may take, in the order in which it tries them:
    /// `session-` and the first eight letters and digits of the id that the harness gave the
    /// session, in lower case, and then the same with `-` and the first eight hexadecimal digits of
    /// the run's own id. Where the batch gives no id of the harness, or one with no letter or digit,
    /// it is `session-` and those eight digits of the run's id alone.
    fn names(opened: &Opened) -> Vec<RunName> {
        let short: String = opened
            .harness_id
            .iter()
            .flat_map(|harness_id| harness_id.as_str().chars())
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .take(8)
            .collect();
        let own: String = opened
            .run
            .to_string()
            .chars()
            .filter(char::is_ascii_hexdigit)
            .take(8)
            .collect();
        let texts = if short.is_empty() {
            vec![format!("session-{own}")]
        } else {
            vec![format!("session-{short}"), format!("session-{short}-{own}")]
        };
        texts
            .iter()
            .filter_map(|text| text.parse::<RunName>().ok())
            .collect()
    }
}

/// What one batch says of the sessions whose runs it may open, and the texts that it composes.
struct Batch {
    /// What the inputs said of each session that they came from: the first [`Seen`] of it.
    seen: BTreeMap<SessionId, Seen>,
    /// Each session that a `session.started` of the batch starts: the time of its earliest start
    /// in the batch, and the harness's id of the session where a start of it states one.
    starts: BTreeMap<SessionId, (Timestamp, Option<ExternalId>)>,
    /// The sessions that the batch names as seen or started, by the run derived from each.
    derived: BTreeMap<RunId, SessionId>,
    /// The runs that the batch starts itself, and then the runs that it opens.
    started: BTreeSet<RunId>,
    /// The texts to append, each as the door gave it, with what the door adds after it.
    texts: Vec<String>,
    /// The workspaces that the batch records.
    recorded: BTreeSet<WorkspaceId>,
}

/// A run that an event opens around a session started by hand, and what its start says.
struct Opened {
    /// The run: `RunId::derived` of the session.
    run: RunId,
    /// The session.
    session: SessionId,
    /// The time of the start of the run and of its root agent.
    at: Timestamp,
    /// The harness's id of the session, from a start of it in the batch or from what was seen.
    harness_id: Option<ExternalId>,
    /// The node of the event that opens the run, by which the run is filed.
    node: NodeId,
}

impl Batch {
    fn new(events: &[Event], seen: Vec<Seen>) -> Self {
        let mut starts: BTreeMap<SessionId, (Timestamp, Option<ExternalId>)> = BTreeMap::new();
        for event in events {
            if let (Data::SessionStarted(start), Some(session)) = (&event.data, event.session) {
                let (at, harness_id) = starts.entry(session).or_insert((event.at, None));
                *at = (*at).min(event.at);
                if harness_id.is_none() {
                    harness_id.clone_from(&start.harness_id);
                }
            }
        }
        let mut by_session = BTreeMap::new();
        for seen in seen {
            by_session.entry(seen.session).or_insert(seen);
        }
        let derived = by_session
            .keys()
            .chain(starts.keys())
            .map(|session| (RunId::derived(*session), *session))
            .collect();
        let started = events
            .iter()
            .filter(|event| matches!(event.data, Data::RunStarted(_)))
            .filter_map(|event| event.run)
            .collect();
        Self {
            seen: by_session,
            starts,
            derived,
            started,
            texts: Vec::with_capacity(events.len() + 2),
            recorded: BTreeSet::new(),
        }
    }

    /// The run that an event opens, where it opens one, and keeps it as opened: the run that the
    /// event names, where neither the tree nor the batch starts it, and it is the run derived from
    /// a session that the event names, in its envelope or as the session of its key, or that the
    /// batch names as seen or started. The tree holds a run that a session it joins is absorbed
    /// into as started, since its lookups follow the joins.
    fn opens(&mut self, event: &Event, tree: &Tree) -> Option<Opened> {
        let run = event.run?;
        if self.started.contains(&run) || tree.run(run).is_some() {
            return None;
        }
        let session = [event.session, event.data.key_session()]
            .into_iter()
            .flatten()
            .find(|session| RunId::derived(*session) == run)
            .or_else(|| self.derived.get(&run).copied())?;
        self.started.insert(run);
        let start = self.starts.get(&session);
        let harness_id = start
            .and_then(|(_, harness_id)| harness_id.clone())
            .or_else(|| self.seen.get(&session).map(|seen| seen.harness_id.clone()));
        Some(Opened {
            run,
            session,
            at: start.map_or(event.at, |(at, _)| *at),
            harness_id,
            node: event.node,
        })
    }

    /// Passes the text of an event through the door, and keeps the text that the door gives, with
    /// the texts of the events that the door adds right after it.
    fn pass(&mut self, door: &dyn Door, event: &Event) {
        self.keep(door.stored(text_of(event)));
    }

    /// Keeps the text that the door gave, with the texts of the events that the door adds right
    /// after it.
    fn keep(&mut self, passed: Passed) {
        self.texts.push(passed.text);
        self.texts.extend(passed.also.iter().map(text_of));
    }

    /// What was seen of each session that an event names, in its envelope or as the session of its
    /// key, whose workspace the batch records right before the event ([`Batch::unrecorded`]).
    fn met(&mut self, event: &Event, tree: &Tree, node: NodeId) -> Vec<Seen> {
        let named = [event.session, event.data.key_session()];
        self.unrecorded(named.into_iter().flatten(), tree, node)
    }

    /// What was seen of each session whose workspace the batch records at its end: every session
    /// seen whose workspace no event of the batch had it record before.
    fn unmet(&mut self, tree: &Tree, node: NodeId) -> Vec<Seen> {
        let seen: Vec<SessionId> = self.seen.keys().copied().collect();
        self.unrecorded(seen, tree, node)
    }

    /// What was seen of each of these sessions that said a folder, where its workspace is one of
    /// this node, the one derived from that folder and the node, and neither the tree nor the batch
    /// has recorded it. The batch keeps each as recorded. A daemon resolves the folders of its own
    /// node alone.
    fn unrecorded(
        &mut self,
        sessions: impl IntoIterator<Item = SessionId>,
        tree: &Tree,
        node: NodeId,
    ) -> Vec<Seen> {
        let mut unrecorded = Vec::new();
        for session in sessions {
            let Some(seen) = self.seen.get(&session) else {
                continue;
            };
            let Some((_, workspace)) = seen.folder_on(node) else {
                continue;
            };
            if !tree.recorded(workspace) && self.recorded.insert(workspace) {
                unrecorded.push(seen.clone());
            }
        }
        unrecorded
    }
}

/// The name of the root agent, [`ROOT`].
fn root() -> AgentName {
    ROOT.parse()
        .unwrap_or_else(|_| unreachable!("{ROOT} is a name"))
}

/// The text of an event, as `hive-core` serialises it. Every event serialises: its fields are
/// text, numbers and maps keyed by text. A text that came out empty would be refused by the store
/// and counted, as every text that is no event is.
fn text_of(event: &Event) -> String {
    serde_json::to_string(event).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use hive_core::clock::{SeededEntropy, SimulatedClock};
    use hive_core::event::{EventKey, KindName, ReadEvent, session};
    use hive_core::id::{AgentId, SessionId, WorkspaceId};
    use hive_core::name::HarnessName;
    use hive_core::spine::Hosting;
    use hive_core::time::{Duration, Timestamp};

    use super::*;
    use crate::contract::{
        Entry, MemoryStore, Reader, Scope, Store, StoreId, Stored, catch_up, rebuild,
    };

    /// Where a failure of the ingest is mended.
    const INGEST: &str = "Ingest::take in crates/hive-store/src/ingest/mod.rs";

    /// A home, its store, and the tree that follows the store, as the daemon holds them.
    struct Daemon {
        home: Home,
        ingest: Ingest,
        store: MemoryStore,
        tree: Tree,
        reached: Option<crate::contract::Position>,
        clock: SimulatedClock,
        entropy: SeededEntropy,
    }

    impl Daemon {
        fn new() -> Self {
            let clock = SimulatedClock::new(time(0));
            let entropy = SeededEntropy::new(7);
            let made = || draw(&clock, &entropy).expect("seeded entropy draws");
            let home = Home {
                node: made().id(NodeId::new),
                person: made().id(PersonId::new),
                unfiled: made().id(ProjectId::new),
            };
            let store = MemoryStore::new(StoreId::new(made()));
            Self {
                home,
                ingest: Ingest::new(home),
                store,
                tree: Tree::default(),
                reached: None,
                clock,
                entropy,
            }
        }

        /// Takes a batch and catches the tree up, as the daemon does before it answers a hook.
        fn take(&mut self, events: Vec<Event>) -> Vec<Appended> {
            let appended = self
                .ingest
                .take(
                    events,
                    &self.tree,
                    &mut self.store,
                    &self.clock,
                    &self.entropy,
                )
                .unwrap_or_else(|why| panic!("the ingest took no batch: {why:?}"));
            self.reached = catch_up(&mut self.tree, &self.store.reader(), self.reached.as_ref())
                .expect("the store in memory reads");
            appended
        }

        /// The start of a session by hand, as an adapter writes it, at a second after the start of
        /// the test.
        fn started(&self, harness_id: &str, second: u64) -> Event {
            let harness: HarnessName = "claude-code".parse().expect("a name");
            let harness_id = ExternalId::from_reported(harness_id).expect("an id");
            let session = SessionId::derived(&harness, None, &harness_id);
            Event::new(EventFields {
                id: EventId::derived(&EventKey {
                    session,
                    kind: KindName::of::<session::Started>(),
                    harness_id: harness_id.clone(),
                }),
                at: time(second),
                node: self.home.node,
                source: Source::Hook,
                run: Some(RunId::derived(session)),
                agent: Some(AgentId::derived(session)),
                session: Some(session),
                turn: None,
                actor: None,
                data: session::Started {
                    harness,
                    workspace: WorkspaceId::derived(self.home.node, "/work/shop"),
                    harness_id: Some(harness_id),
                }
                .into(),
            })
            .expect("the start of a session keeps the rules of its kind")
        }

        /// Every event that the store holds, in the order of the log.
        fn held(&self) -> Vec<Stored> {
            let reader = self.store.reader();
            let page = reader
                .read(&Scope::All, None, core::num::NonZeroUsize::MAX)
                .expect("the store in memory reads");
            page.entries
                .into_iter()
                .filter_map(|entry| match entry {
                    Entry::Event(stored) => Some(*stored),
                    Entry::Left { .. } => None,
                })
                .collect()
        }
    }

    fn time(second: u64) -> Timestamp {
        let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
        let since = Duration::from_millis(second * 1000).expect("a duration");
        start.checked_add(since).expect("a time")
    }

    /// The event of a stored text.
    fn event(stored: &Stored) -> &Event {
        match &stored.event {
            ReadEvent::Read(event) => event,
            ReadEvent::Unread(unread) => {
                panic!("the store keeps unread an event that the ingest wrote: {unread:?}")
            }
        }
    }

    /// The kinds of the events, by their names.
    fn kinds(held: &[Stored]) -> Vec<&'static str> {
        held.iter()
            .map(|stored| event(stored).data.name())
            .collect()
    }

    #[test]
    fn a_session_by_hand_opens_its_run_and_its_root_agent_before_its_start() {
        let mut daemon = Daemon::new();
        let start = daemon.started("Coordinator-0042", 5);
        let (run, agent, session) = (start.run, start.agent, start.session);
        daemon.take(vec![start.clone()]);
        let held = daemon.held();
        assert_eq!(
            kinds(&held),
            ["run.started", "agent.started", "session.started"],
            "a session by hand is preceded in the batch by the start of its run and of its root agent: {INGEST}"
        );
        let (opened_run, opened_agent) = (event(&held[0]), event(&held[1]));
        for opened in [opened_run, opened_agent] {
            assert_eq!(
                opened.source,
                Source::Hive,
                "the ingest writes from the source hive"
            );
            assert_eq!(opened.at, start.at, "at the time of the session's start");
            assert_eq!(opened.node, daemon.home.node, "on the node of the home");
            assert_eq!(opened.run, run, "in the run of the session");
        }
        let Data::RunStarted(data) = &opened_run.data else {
            unreachable!("the kinds were checked")
        };
        assert_eq!(
            *data,
            run::Started {
                project: daemon.home.unfiled,
                name: "session-coordina".parse().expect("a name"),
                trigger: Trigger::Person,
                parent: None,
                step: None,
                r#loop: None,
                shape: Some(Shape::OneAgent {}),
                ticket: None,
                owner: daemon.home.person,
            }
        );
        assert_eq!(
            opened_run.actor,
            Some(Actor::Person {
                person: daemon.home.person
            })
        );
        let Data::AgentStarted(data) = &opened_agent.data else {
            unreachable!("the kinds were checked")
        };
        assert_eq!(opened_agent.agent, agent, "the agent of the session");
        assert_eq!(opened_agent.actor, None);
        assert_eq!(
            *data,
            agent::Started {
                parent: None,
                step: None,
                template: None,
                name: ROOT.parse().expect("a name"),
                role: None,
                hosting: Hosting::OwnSession,
                brief: None,
                worker: None,
            }
        );
        let run = run.expect("a run");
        let tree = &daemon.tree;
        assert_eq!(
            tree.run(run).map(|run| run.name.as_str()),
            Some("session-coordina")
        );
        let agents: Vec<AgentId> = tree.agents(run).iter().map(|node| node.agent.id).collect();
        assert_eq!(agents, [agent.expect("an agent")]);
        let sessions: Vec<SessionId> = tree
            .sessions(agents[0])
            .iter()
            .map(|session| session.id)
            .collect();
        assert_eq!(sessions, [session.expect("a session")]);
    }

    #[test]
    fn a_second_start_of_the_session_opens_nothing() {
        let mut daemon = Daemon::new();
        let start = daemon.started("coordinator", 0);
        let both = daemon.take(vec![start.clone(), start.clone()]);
        assert_eq!(
            both.len(),
            4,
            "two starts of one session in one batch open its run once: {INGEST} asks the batch it composes"
        );
        let again = daemon.take(vec![start.clone()]);
        assert_eq!(
            again.len(),
            1,
            "a start of a session whose run the tree holds opens nothing: {INGEST} asks the tree"
        );
        let mut by_another = start.into_fields();
        by_another.source = Source::TranscriptImport;
        let by_another = Event::new(by_another).expect("the same start from another source");
        assert_eq!(daemon.take(vec![by_another]).len(), 1);
        let runs = kinds(&daemon.held())
            .iter()
            .filter(|kind| **kind == "run.started")
            .count();
        assert_eq!(runs, 1, "the log holds one start of the run");
    }

    #[test]
    fn a_start_after_a_rebuild_opens_nothing() {
        let mut daemon = Daemon::new();
        let start = daemon.started("coordinator", 0);
        daemon.take(vec![start.clone()]);
        // A daemon that starts again rebuilds its tree from the log.
        let mut rebuilt = Tree::default();
        daemon.reached =
            rebuild(&mut rebuilt, &daemon.store.reader()).expect("the store in memory reads");
        daemon.tree = rebuilt;
        assert_eq!(
            daemon.take(vec![start]).len(),
            1,
            "a start of a session whose run the rebuilt tree holds opens nothing: {INGEST} asks the tree"
        );
    }

    #[test]
    fn a_name_that_is_taken_gets_the_digits_of_the_run() {
        let mut daemon = Daemon::new();
        let other = draw(&daemon.clock, &daemon.entropy)
            .expect("seeded entropy draws")
            .id(RunId::new);
        let taken: RunName = "session-coordina".parse().expect("a name");
        assert_eq!(
            daemon
                .store
                .claim(daemon.home.unfiled, &taken, other)
                .expect("the store in memory claims"),
            Claim::Held
        );
        let start = daemon.started("coordinator", 0);
        let run = start.run.expect("a run");
        daemon.take(vec![start]);
        let own: String = run.to_string().chars().take(8).collect();
        assert_eq!(
            daemon.tree.run(run).map(|run| run.name.to_string()),
            Some(format!("session-coordina-{own}")),
            "where another run holds the name, the ingest appends the first eight digits of the run's id: Ingest::name in {INGEST}"
        );
        // Both names held: the ingest appends nothing.
        let mut crowded = Daemon::new();
        let start = crowded.started("coordinator", 0);
        let run = start.run.expect("a run");
        let own: String = run.to_string().chars().take(8).collect();
        for name in [
            "session-coordina".to_owned(),
            format!("session-coordina-{own}"),
        ] {
            let name: RunName = name.parse().expect("a name");
            crowded
                .store
                .claim(crowded.home.unfiled, &name, other)
                .expect("the store in memory claims");
        }
        let taken = crowded.ingest.take(
            vec![start],
            &crowded.tree,
            &mut crowded.store,
            &crowded.clock,
            &crowded.entropy,
        );
        assert!(matches!(taken, Err(NotTaken::NoName(named)) if named == run));
        assert!(crowded.held().is_empty());
    }

    #[test]
    fn a_session_that_states_no_harness_id_opens_nothing() {
        let mut daemon = Daemon::new();
        let mut start = daemon.started("coordinator", 0).into_fields();
        let session = draw(&daemon.clock, &daemon.entropy)
            .expect("seeded entropy draws")
            .id(SessionId::new);
        start.id = draw(&daemon.clock, &daemon.entropy)
            .expect("seeded entropy draws")
            .id(EventId::new);
        start.session = Some(session);
        if let Data::SessionStarted(data) = &mut start.data {
            data.harness_id = None;
        }
        let start = Event::new(start).expect("a start of a session that Hive named");
        assert_eq!(daemon.take(vec![start]).len(), 1);
        assert_eq!(
            kinds(&daemon.held()),
            ["session.started"],
            "a session without an id of its harness is no session by hand, so nothing opens: {INGEST}"
        );
    }

    /// The start of a worker of the session `harness_id`, named `name`, at a second of the test,
    /// as an adapter writes it: keyed by the session and the harness's id of the worker.
    fn worker(daemon: &Daemon, harness_id: &str, worker: &str, name: &str, second: u64) -> Event {
        let session = daemon.started(harness_id, 0);
        let host = session.session.expect("a session");
        let worker = ExternalId::from_reported(worker).expect("an id");
        let id = EventId::derived(&EventKey {
            session: host,
            kind: KindName::of::<agent::Started>(),
            harness_id: worker.clone(),
        });
        Event::new(EventFields {
            id,
            at: time(second),
            node: daemon.home.node,
            source: Source::Hook,
            run: session.run,
            agent: Some(AgentId::worker(host, &worker)),
            session: None,
            turn: None,
            actor: None,
            data: agent::Started {
                parent: session.agent,
                step: None,
                template: None,
                name: name.parse().expect("a name"),
                role: None,
                hosting: Hosting::InSession,
                brief: None,
                worker: Some(agent::Worker {
                    session: host,
                    harness_id: worker,
                }),
            }
            .into(),
        })
        .expect("the start of a worker keeps the rules of its kind")
    }

    /// The name that the tree holds for the worker `worker` of the session `coordinator`.
    fn name_of(daemon: &Daemon, worker: &str) -> String {
        let session = daemon.started("coordinator", 0).session.expect("a session");
        let worker = ExternalId::from_reported(worker).expect("an id");
        daemon
            .tree
            .agent(AgentId::worker(session, &worker))
            .map(|node| node.agent.name.as_str().to_owned())
            .unwrap_or_default()
    }

    /// The ingest appends the start of an agent with the name as the harness reported it, and the
    /// tree gives the agent its address: the agents of the run that share a name stand by the
    /// time of their starts, the first keeps the name, and each after it takes the first free
    /// `<name>-<n>` from 2 on.
    #[test]
    fn a_start_keeps_its_name_and_the_tree_gives_the_address() {
        let mut daemon = Daemon::new();
        let start = daemon.started("coordinator", 0);
        // In the batch of the start, a worker and a worker named as the root agent that the
        // ingest opens there; in a later batch, two workers named as one of the tree.
        daemon.take(vec![
            start,
            worker(&daemon, "coordinator", "a1", "explore", 1),
            worker(&daemon, "coordinator", "a2", ROOT, 2),
        ]);
        daemon.take(vec![
            worker(&daemon, "coordinator", "a3", "explore", 3),
            worker(&daemon, "coordinator", "a4", "explore", 4),
        ]);
        assert_eq!(
            ["a1", "a2", "a3", "a4"].map(|worker| name_of(&daemon, worker)),
            ["explore", "coordinator-2", "explore-2", "explore-3"],
            "the tree gives an agent whose name another agent of the run holds <name>-<n>: Tree::address in crates/hive-store/src/projections/tree/mod.rs"
        );
        let stored: Vec<String> = daemon
            .held()
            .iter()
            .filter_map(|stored| match &event(stored).data {
                Data::AgentStarted(started) => Some(started.name.as_str().to_owned()),
                _ => None,
            })
            .collect();
        assert_eq!(
            stored,
            [ROOT, "explore", ROOT, "explore", "explore"],
            "the log keeps each start with the name that the harness reported: {INGEST}"
        );
        // A name at the longest is cut to make room for its number.
        let longest = "w".repeat(hive_core::name::MAX_LEN);
        daemon.take(vec![
            worker(&daemon, "coordinator", "a5", &longest, 5),
            worker(&daemon, "coordinator", "a6", &longest, 6),
        ]);
        assert_eq!(
            ["a5", "a6"].map(|worker| name_of(&daemon, worker)),
            [
                longest.clone(),
                format!("{}-2", "w".repeat(hive_core::name::MAX_LEN - 2))
            ]
        );
    }

    /// A writer that counts the batches that reach the store.
    struct Counted {
        store: MemoryStore,
        batches: Vec<usize>,
    }

    impl Writer for Counted {
        fn store(&self) -> StoreId {
            Writer::store(&self.store)
        }

        fn append(&mut self, batch: Vec<String>) -> Result<Vec<Appended>, StoreError> {
            self.batches.push(batch.len());
            self.store.append(batch)
        }

        fn claim(
            &mut self,
            project: ProjectId,
            name: &RunName,
            run: RunId,
        ) -> Result<Claim, StoreError> {
            self.store.claim(project, name, run)
        }
    }

    /// A source of randomness that gives bytes a given number of times, and then none.
    struct Runs(AtomicU32);

    impl Entropy for Runs {
        fn draw(&self) -> Result<[u8; hive_core::id::RANDOM_BYTES], NoEntropy> {
            let left = self.0.load(Ordering::SeqCst);
            if left == 0 {
                return Err(NoEntropy);
            }
            self.0.store(left - 1, Ordering::SeqCst);
            Ok([u8::try_from(left).unwrap_or(0); hive_core::id::RANDOM_BYTES])
        }
    }

    #[test]
    fn a_batch_is_appended_whole() {
        let daemon = Daemon::new();
        let first = daemon.started("coordinator", 0);
        let second = daemon.started("reviewer", 1);
        let mut counted = Counted {
            store: MemoryStore::new(StoreId::new(
                draw(&daemon.clock, &daemon.entropy).expect("seeded entropy draws"),
            )),
            batches: Vec::new(),
        };
        let appended = daemon
            .ingest
            .take(
                vec![first.clone(), second.clone()],
                &Tree::default(),
                &mut counted,
                &daemon.clock,
                &daemon.entropy,
            )
            .expect("the ingest takes the batch");
        assert_eq!(
            counted.batches,
            [6],
            "the events of one observation and the starts that it opens are one append: {INGEST}"
        );
        assert!(
            appended
                .iter()
                .all(|appended| matches!(appended, Appended::New(_))),
            "{appended:?}"
        );
        // The second run cannot be opened, since the source gives the bytes of three ids alone:
        // nothing of the batch is appended, the first session's start included.
        let mut store = MemoryStore::new(StoreId::new(
            draw(&daemon.clock, &daemon.entropy).expect("seeded entropy draws"),
        ));
        let taken = daemon.ingest.take(
            vec![first, second],
            &Tree::default(),
            &mut store,
            &daemon.clock,
            &Runs(AtomicU32::new(3)),
        );
        assert!(matches!(taken, Err(NotTaken::NoEntropy(_))), "{taken:?}");
        assert_eq!(
            store
                .reader()
                .counts()
                .expect("the store in memory counts")
                .held,
            0,
            "a batch whose events cannot all be made appends nothing: {INGEST}"
        );
    }
}
