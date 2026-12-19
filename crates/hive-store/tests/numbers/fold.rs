//! The fold of the projections of block B10: time, cost and limits forget a group of runs that
//! folded and take it back from the log (`docs/concepts/storage.md`, retention), against the golden
//! logs of the kit and a play of days. A stand-in names the groups, as the tree does (B09): a group
//! is every run, agent and session that the envelopes name together.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::account::{LimitReading, LimitWindow, Share};
use hive_core::actor::Actor;
use hive_core::clock::SimulatedClock;
use hive_core::cost::{Billing, TokenCounts};
use hive_core::event::{
    Data, Event, EventFields, EventId, KindName, ReadEvent, ReportKey, Source, agent,
    model_request, run, session,
};
use hive_core::id::{
    AccountFingerprint, AgentId, NodeId, PersonId, ProfileKey, ProjectId, RANDOM_BYTES, RunId,
    SessionId, WorkspaceId,
};
use hive_core::placement::{AccountRef, DialSetting};
use hive_core::spine::{Hosting, Shape, Trigger};
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::{Projection, Reader, Reads, Store, Stored, Writer};
use hive_store::log::fold::{Folding, Group, Key, Mark, MemoryFolds, Parted};
use hive_store::log::follow::Followers;
use hive_store::projections::cost::day::Zone;
use hive_store::projections::cost::{Cost, Kept};
use hive_store::projections::limits::{Known, Limits, span};
use hive_store::projections::time::Time;
use hive_testkit::golden::format::GoldenLog;
use uuid::Uuid;

use super::world::{self, World};

/// A day, the hold of the fold.
const DAY: u64 = 86_400_000;

/// A part of a group that an envelope names.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Part {
    Run(RunId),
    Agent(AgentId),
    Session(SessionId),
}

/// The stand-in for the tree's naming of the groups: the parts that each event names and its
/// time, by its id.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Groups {
    events: BTreeMap<Uuid, (Vec<Part>, Timestamp)>,
}

impl Groups {
    /// Each group, by the parts that the events name together, with the time of its last event.
    fn all(&self) -> Vec<(Group, Timestamp)> {
        let mut of: BTreeMap<Part, usize> = BTreeMap::new();
        let mut sets: Vec<(BTreeSet<Part>, Timestamp)> = Vec::new();
        for (parts, at) in self.events.values() {
            let mut joined: BTreeSet<usize> =
                parts.iter().filter_map(|p| of.get(p)).copied().collect();
            let into = joined.pop_first().unwrap_or_else(|| {
                sets.push((BTreeSet::new(), *at));
                sets.len() - 1
            });
            for other in joined {
                let moved = std::mem::take(&mut sets[other].0);
                let last = sets[other].1;
                for part in &moved {
                    of.insert(*part, into);
                }
                sets[into].0.extend(moved);
                sets[into].1 = sets[into].1.max(last);
            }
            for part in parts {
                of.insert(*part, into);
                sets[into].0.insert(*part);
            }
            sets[into].1 = sets[into].1.max(*at);
        }
        sets.into_iter()
            .filter_map(|(parts, last)| {
                let run = parts.iter().find_map(|part| match part {
                    Part::Run(run) => Some(*run),
                    _ => None,
                })?;
                let mut group = Group::of(run);
                for part in parts {
                    match part {
                        Part::Run(run) => group.runs.insert(run),
                        Part::Agent(agent) => group.agents.insert(agent),
                        Part::Session(session) => group.sessions.insert(session),
                    };
                }
                Some((group, last))
            })
            .collect()
    }

    /// Whether the stand-in holds the event of an id.
    fn has(&self, id: Uuid) -> bool {
        self.events.contains_key(&id)
    }
}

impl Projection for Groups {
    fn name(&self) -> &'static str {
        "groups"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, stored: &Stored) {
        let stated = &stored.stated;
        let parts: Vec<Part> = [
            stated.run.map(Part::Run),
            stated.agent.map(Part::Agent),
            stated.session.map(Part::Session),
        ]
        .into_iter()
        .flatten()
        .collect();
        if let (false, Some(at)) = (parts.is_empty(), stated.at) {
            self.events.insert(stored.event.id(), (parts, at));
        }
    }

    fn reset(&mut self) {
        self.events.clear();
    }
}

impl Parted for Groups {
    fn ended(&self, before: Timestamp) -> Vec<Group> {
        self.all()
            .into_iter()
            .filter(|(_, last)| *last < before)
            .map(|(group, _)| group)
            .collect()
    }

    fn forget(&mut self, group: &Group) {
        self.events.retain(|_, (parts, _)| {
            !parts.iter().any(|part| match part {
                Part::Run(run) => group.runs.contains(run),
                Part::Agent(agent) => group.agents.contains(agent),
                Part::Session(session) => group.sessions.contains(session),
            })
        });
    }

    fn holds(&self, key: &Key) -> bool {
        let part = match key {
            Key::Run(run) => Part::Run(*run),
            Key::Agent(agent) => Part::Agent(*agent),
            Key::Session(session) => Part::Session(*session),
            Key::Harness(..) | Key::Event(_) => return false,
        };
        self.events.values().any(|(parts, _)| parts.contains(&part))
    }
}

/// The followers of a daemon that folds: the stand-in, then time, cost and limits.
fn followers(world: &World) -> Followers {
    let mut followers = Followers::new();
    followers
        .add_parted(Groups::default())
        .expect("one stand-in");
    followers.add_parted(Time::default()).expect("one time");
    followers
        .add_parted(Cost::new(world.prices.clone(), world.zone.clone()))
        .expect("one cost");
    followers.add_parted(Limits::default()).expect("one limits");
    followers
}

/// A time a number of days after another.
fn days_after(time: Timestamp, days: u64) -> Timestamp {
    time.checked_add(Duration::from_millis(days * DAY).expect("days"))
        .expect("a time")
}

/// What a text states of its envelope.
fn stated(text: &str) -> hive_core::event::Stated {
    let raw = serde_json::value::RawValue::from_string(text.to_owned()).expect("JSON");
    hive_core::event::Stated::of(&raw).expect("an event")
}

/// Folds every group that ended a day before `now`, writing its keys, and gives the groups.
fn fold(
    followers: &mut Followers,
    reader: &dyn Reader,
    folds: &mut MemoryFolds,
    now: Timestamp,
) -> Vec<Group> {
    let clock = SimulatedClock::new(now);
    let mut folding = Folding::new(
        Duration::from_millis(DAY).expect("a day"),
        Duration::from_millis(DAY / 24).expect("an hour"),
    );
    let before = folding.before(&clock);
    let groups = followers.ended(before);
    let mark = Mark::of("b10", "prices", "zone", &followers.versions(), &[0; 32]);
    let folded = followers
        .fold(&clock, &mut folding, &mark, reader, folds, |_, _| {
            Ok(Vec::new())
        })
        .expect("the fold in memory writes");
    assert!(folded.failed.is_empty(), "every group folds");
    assert_eq!(folded.folded.len(), groups.len());
    groups
}

/// The time of the last event of some texts.
fn last_at(texts: &[String]) -> Timestamp {
    texts
        .iter()
        .filter_map(|text| stated(text).at)
        .max()
        .expect("a log with a time")
}

/// The kept state of every projection of B10 that a daemon follows.
fn kept(followers: &Followers) -> [Kept; 3] {
    [
        followers.get::<Time>().expect("time").kept(),
        followers.get::<Cost>().expect("cost").kept(),
        followers.get::<Limits>().expect("limits").kept(),
    ]
}

/// The replay layer with the fold: at every checkpoint of every golden log, a daemon that folds
/// every group of the first half of the events, takes the second half, in which a late event
/// brings its group back through the net, and brings back what stays folded, holds the time,
/// the cost and the limits of a daemon that never folded.
#[test]
fn a_late_event_brings_its_group_back_and_the_views_equal_those_of_a_daemon_that_never_folded() {
    let mut came_back = 0;
    for folder in world::folders() {
        let log = GoldenLog::read(&folder).expect("a golden log of the kit reads");
        for checkpoint in &log.views.checkpoints {
            let name = format!("{} after {}", folder.display(), checkpoint.after);
            let world = World::of(&log, checkpoint);
            let texts = &log.texts[..checkpoint.after as usize];
            let cut = texts.len() / 2;
            if cut == 0 {
                continue;
            }
            let mut store = world::stored(&texts[..cut]);
            let mut folding = followers(&world);
            folding.catch_up(&store.reader()).expect("the store reads");
            let mut folds = MemoryFolds::default();
            let groups = fold(
                &mut folding,
                &store.reader(),
                &mut folds,
                days_after(last_at(texts), 2),
            );
            assert!(
                kept(&folding).iter().all(|kept| *kept == Kept::default()),
                "{name}: every group folded and left memory"
            );
            store
                .append(texts[cut..].to_vec())
                .expect("the store in memory appends");
            let caught = folding
                .catch_up_folded(&store.reader(), &folds)
                .expect("the store reads");
            came_back += caught.back.len();
            for group in groups
                .iter()
                .filter(|group| !caught.back.contains(&group.run))
            {
                folding
                    .bring_back(&store.reader(), group)
                    .expect("the store reads");
            }
            let never = world::store(&log, checkpoint.after);
            assert_eq!(
                folding.get::<Time>(),
                Some(&world::rebuilt(Time::default(), &never)),
                "{name}: time, Time::forget_sessions in crates/hive-store/src/projections/time/mod.rs"
            );
            assert_eq!(
                folding.get::<Cost>(),
                Some(&world::rebuilt(
                    Cost::new(world.prices.clone(), world.zone.clone()),
                    &never
                )),
                "{name}: cost, Cost::forget_sessions in crates/hive-store/src/projections/cost/mod.rs"
            );
            assert_eq!(
                folding.get::<Limits>(),
                Some(&world::rebuilt(Limits::default(), &never)),
                "{name}: limits, Limits::forget_sessions in crates/hive-store/src/projections/limits/mod.rs"
            );
        }
    }
    assert!(came_back > 0, "some late event brought its group back");
}

/// A fold leaves in memory only what stands: at the end of each golden log, folded at the time of
/// its middle event less the hold, time and cost equal the projections of the events of the
/// groups that stand alone, a group within the hold stays whole, and limits keep as many sessions
/// and events as those groups give them, and the accounts and the windows of a daemon that never
/// folded.
#[test]
fn a_fold_past_the_hold_leaves_memory_and_a_group_within_the_hold_stays() {
    let (mut folded_some, mut stood_some, mut left) = (false, false, false);
    for folder in world::folders() {
        let log = GoldenLog::read(&folder).expect("a golden log of the kit reads");
        let Some(checkpoint) = log.views.checkpoints.last() else {
            continue;
        };
        let name = folder.display().to_string();
        let world = World::of(&log, checkpoint);
        let store = world::store(&log, checkpoint.after);
        let mut folding = followers(&world);
        folding.catch_up(&store.reader()).expect("the store reads");
        let before = kept(&folding);
        let texts = &log.texts[..checkpoint.after as usize];
        // The groups whose last event is among the earlier half of the last times fold.
        let mut lasts: Vec<Timestamp> = folding
            .get::<Groups>()
            .expect("the stand-in")
            .all()
            .into_iter()
            .map(|(_, last)| last)
            .collect();
        lasts.sort();
        let Some(earlier) = lasts.get((lasts.len() / 2).saturating_sub(1)) else {
            continue;
        };
        let past = earlier
            .checked_add(Duration::from_millis(1).expect("a millisecond"))
            .expect("a time");
        let groups = fold(
            &mut folding,
            &store.reader(),
            &mut MemoryFolds::default(),
            days_after(past, 1),
        );
        let groups_left = folding.get::<Groups>().expect("the stand-in");
        let standing: Vec<String> = texts
            .iter()
            .filter(|text| {
                let stated = stated(text);
                let named = stated.run.is_some() || stated.session.is_some();
                !named || groups_left.has(stated.id)
            })
            .cloned()
            .collect();
        let stands = world::stored(&standing);
        folded_some |= !groups.is_empty();
        stood_some |= !groups_left.events.is_empty();
        assert_eq!(
            folding.get::<Time>(),
            Some(&world::rebuilt(Time::default(), &stands)),
            "{name}: time holds what stands and nothing else"
        );
        assert_eq!(
            folding.get::<Cost>(),
            Some(&world::rebuilt(
                Cost::new(world.prices.clone(), world.zone.clone()),
                &stands
            )),
            "{name}: cost holds what stands and nothing else"
        );
        assert_eq!(
            kept(&folding)[2],
            world::rebuilt(Limits::default(), &stands).kept(),
            "{name}: limits hold the sessions that stand"
        );
        let never = world::rebuilt(Limits::default(), &store);
        let limits = folding.get::<Limits>().expect("limits");
        let known = Known::listed(&world.accounts);
        let accounts = never.accounts_known(known);
        assert_eq!(
            limits.accounts_known(known),
            accounts,
            "{name}: limits keep the accounts of the world"
        );
        for account in &accounts {
            for at in [past, last_at(texts)] {
                assert_eq!(
                    limits.of_known(account, known, at),
                    never.of_known(account, known, at),
                    "{name}: limits keep the windows of the world: Limits::forget_sessions"
                );
            }
        }
        let after = kept(&folding);
        for (after, before) in after.iter().zip(&before) {
            assert!(after.events <= before.events, "{name}: a fold only lets go");
        }
        left |= after[0].events < before[0].events && after[1].events < before[1].events;
    }
    assert!(
        folded_some && stood_some,
        "the logs fold some groups and keep others"
    );
    assert!(
        left,
        "the events of the folded groups left the memory of time and cost"
    );
}

/// The open point of B10 in the fold: every kind of report names the session of the event it is
/// about. Each kind sits at the depth of a session or of a turn, so one that names no session is
/// not read and no projection takes it in full; and in every golden log, each report that names an
/// event of the log names that event's session, so a report forgets and comes back with its event.
#[test]
fn every_kind_of_report_names_the_session_of_its_event() {
    let envelope = |kind: &str, actor: &str, data: &str| {
        format!(
            r#"{{"id":"322ad65c-e607-8c3e-872d-8d6ff931cd04","at":"2030-01-09T10:00:20.000Z","node":"01b9061d-e500-7303-bb0c-a389c35ac097","source":"telemetry","run":"01b9061d-e500-7c4d-a41f-1bcc1b2182d7","agent":"01b9061d-e500-7fce-a31d-84578afb73e4","session":"01b9061d-e500-7465-943b-49216a17f060","turn":"0d96ab8d-776c-8291-910d-6e1ae5a35ce5","actor":{actor},"kind":"{kind}","version":1,"data":{{"about":"0e0f1007-3d02-89d8-8c99-021f12475473","on":{data}}}}}"#
        )
    };
    let other = r#"{"kind":"agent","agent":"01b9061d-e500-7fce-a31d-84578afb73e5"}"#;
    let kinds = [
        (
            "model_request.reported",
            "null",
            r#"{"kind":"completed","asked":null,"effort":null,"first_token":null,"duration":20000,"thinking":null,"harness_cost":null}"#,
        ),
        (
            "tool.reported",
            "null",
            r#"{"kind":"finished","result_size":15,"duration":30000}"#,
        ),
        (
            "session.reported",
            "null",
            r#"{"kind":"started","model":null,"effort":null,"account":null,"derived_from":[]}"#,
        ),
        ("turn.reported", other, r#"{"kind":"started"}"#),
        (
            "permission.reported",
            "null",
            r#"{"kind":"decided","scope":null}"#,
        ),
    ];
    let read = |text: String| {
        ReadEvent::from_text(serde_json::value::RawValue::from_string(text).expect("JSON"))
            .expect("an event")
    };
    for (kind, actor, data) in kinds {
        let mut text = envelope(kind, actor, data);
        if kind == "session.reported" {
            text = text.replace(
                r#""turn":"0d96ab8d-776c-8291-910d-6e1ae5a35ce5""#,
                r#""turn":null"#,
            );
        }
        let ReadEvent::Read(event) = read(text.clone()) else {
            panic!("{kind}: a report of the kind in its session reads");
        };
        assert!(event.data.about().is_some(), "{kind} is a report");
        let alone = text
            .replace(
                r#""session":"01b9061d-e500-7465-943b-49216a17f060""#,
                r#""session":null"#,
            )
            .replace(
                r#""turn":"0d96ab8d-776c-8291-910d-6e1ae5a35ce5""#,
                r#""turn":null"#,
            );
        assert!(
            matches!(read(alone), ReadEvent::Unread(_)),
            "{kind}: a report that names no session is not read"
        );
    }
    let mut seen = BTreeSet::new();
    for folder in world::folders() {
        let log = GoldenLog::read(&folder).expect("a golden log of the kit reads");
        let events: Vec<_> = log
            .texts
            .iter()
            .filter_map(|text| match read(text.clone()) {
                ReadEvent::Read(event) => Some(event),
                ReadEvent::Unread(_) => None,
            })
            .collect();
        let sessions: BTreeMap<Uuid, Option<SessionId>> = events
            .iter()
            .map(|event| (Uuid::from_bytes(*event.id.as_bytes()), event.session))
            .collect();
        for event in &events {
            let Some(about) = event.data.about() else {
                continue;
            };
            if let Some(session) = sessions.get(&Uuid::from_bytes(*about.as_bytes())) {
                seen.insert(event.data.name());
                assert_eq!(
                    event.session,
                    *session,
                    "{}: a {} names the session of its event",
                    folder.display(),
                    event.data.name()
                );
            }
        }
    }
    assert!(
        seen.len() >= 3,
        "the logs hold reports of several kinds: {seen:?}"
    );
}

/// The listed account of the play of days, by its fingerprint.
fn on_account() -> AccountRef {
    AccountRef::Fingerprint {
        fingerprint: AccountFingerprint::try_from("a".repeat(16)).expect("a fingerprint"),
    }
}

/// The key of the profile under which a session of the play waits for an account.
fn waits_under() -> ProfileKey {
    ProfileKey::try_from("01".repeat(8)).expect("a key")
}

/// A play of days, each of one shape, as `hive-core` writes its events: a run started by hand at
/// eight with an agent and two sessions, one on the listed account by its report and one that
/// waits for an account under a profile; each hour to four, a request of the first, a reading of
/// the status of each with the five-hour and the weekly window, and the telemetry's reading of
/// the five-hour window of the account.
struct Play {
    node: NodeId,
    person: PersonId,
    made: u32,
    texts: Vec<String>,
}

impl Play {
    fn new() -> Self {
        Self {
            node: NodeId::new(Self::start(), Self::random(1, 0)),
            person: PersonId::new(Self::start(), Self::random(2, 0)),
            made: 0,
            texts: Vec::new(),
        }
    }

    /// The start of the play: midnight of its first day.
    fn start() -> Timestamp {
        "2030-01-07T00:00:00.000Z".parse().expect("a time")
    }

    /// A time some hours into a day of the play.
    fn time(day: u64, hours: u64) -> Timestamp {
        days_after(Self::start(), day)
            .checked_add(Duration::from_millis(hours * DAY / 24).expect("hours"))
            .expect("a time")
    }

    /// Ten bytes for a made id: a byte for the type, and the number of the thing.
    fn random(of: u8, number: u32) -> [u8; RANDOM_BYTES] {
        let mut random = [0; RANDOM_BYTES];
        random[0] = of;
        random[1..5].copy_from_slice(&number.to_be_bytes());
        random
    }

    /// Writes an event of a day's run at a time, with a made id or the id given, and gives its id.
    fn write(&mut self, at: Timestamp, tree: Tree, id: Option<EventId>, data: Data) -> EventId {
        self.made += 1;
        let (run, agent, session, source, actor) = tree;
        let event = Event::new(EventFields {
            id: id.unwrap_or_else(|| EventId::new(at, Self::random(9, self.made))),
            at,
            node: self.node,
            source,
            run,
            agent,
            session,
            turn: None,
            actor,
            data,
        })
        .expect("an event of the play keeps the rules of its kind");
        self.texts
            .push(serde_json::to_string(&event).expect("an event is written as JSON"));
        event.id
    }

    /// The readings of the windows of a status at an hour of a day, with the share used.
    fn windows(day: u64, hour: u64, used: u32) -> Vec<LimitReading> {
        let share = Share::per_million(used).expect("a share");
        let five = Self::time(day, (hour / 5 + 1) * 5);
        let week = days_after(Self::start(), (day / 7 + 1) * 7);
        vec![
            LimitReading {
                window: LimitWindow::FiveHour {},
                used: share,
                resets_at: Some(five),
            },
            LimitReading {
                window: LimitWindow::Weekly {},
                used: share,
                resets_at: Some(week),
            },
        ]
    }

    /// The events of a day.
    fn day(&mut self, day: u64) {
        let number = u32::try_from(day).expect("a day");
        let morning = Self::time(day, 8);
        let run = RunId::new(morning, Self::random(3, number));
        let agent = AgentId::new(morning, Self::random(4, number));
        let person = Some(Actor::Person {
            person: self.person,
        });
        let started = run::Started {
            project: ProjectId::new(Self::start(), Self::random(5, 0)),
            name: "play".parse().expect("a name"),
            trigger: Trigger::Person,
            parent: None,
            step: None,
            r#loop: None,
            shape: Some(Shape::OneAgent {}),
            ticket: None,
            owner: self.person,
        };
        let of_run = (Some(run), None, None, Source::Hive, person);
        self.write(morning, of_run, None, started.into());
        let begun = agent::Started {
            parent: None,
            step: None,
            template: None,
            name: "coordinator".parse().expect("a name"),
            role: None,
            hosting: Hosting::OwnSession,
            brief: None,
            worker: None,
        };
        let of_agent = (Some(run), Some(agent), None, Source::Hive, None);
        self.write(morning, of_agent, None, begun.into());
        let sessions = [1, 2].map(|of| SessionId::new(morning, Self::random(6 + of, number)));
        for session in sessions {
            let opened = session::Started {
                harness: "claude-code".parse().expect("a name"),
                workspace: WorkspaceId::new(Self::start(), Self::random(8, 0)),
                harness_id: None,
            };
            let tree = (Some(run), Some(agent), Some(session), Source::Hive, None);
            let start = self.write(morning, tree, None, opened.into());
            if session == sessions[0] {
                let reported = session::Reported {
                    about: start,
                    on: session::ReportOn::Started {
                        model: None,
                        effort: None,
                        account: Some(on_account()),
                        derived_from: None,
                    },
                };
                let id = EventId::reported(&ReportKey {
                    about: start,
                    kind: KindName::of::<session::Reported>(),
                    source: Source::Hook,
                });
                let tree = (Some(run), Some(agent), Some(session), Source::Hook, None);
                self.write(morning, tree, Some(id), reported.into());
            }
        }
        for hour in 8..=16 {
            let at = Self::time(day, hour);
            let used = u32::try_from(hour * 10_000).expect("a share");
            let completed = model_request::Completed {
                harness_id: None,
                model: DialSetting::from_reported("sonnet-5.5").expect("a model"),
                tokens: serde_json::from_str::<TokenCounts>(
                    r#"{"input":1000,"output":100,"cache_read":0,"cache_write":[]}"#,
                )
                .expect("tokens"),
                billing: serde_json::from_str::<Billing>(r#"{"conditions":[],"uses":[]}"#)
                    .expect("a billing"),
            };
            let hook = (
                Some(run),
                Some(agent),
                Some(sessions[0]),
                Source::Hook,
                None,
            );
            self.write(at, hook, None, completed.into());
            for (session, profile) in [(sessions[0], None), (sessions[1], Some(waits_under()))] {
                let read = session::StatusRead {
                    harness_version: None,
                    model: None,
                    effort: None,
                    harness_cost: None,
                    context: None,
                    context_window: None,
                    limits: Self::windows(day, hour, used),
                    cache: None,
                    profile,
                };
                let line = (
                    Some(run),
                    Some(agent),
                    Some(session),
                    Source::StatusLine,
                    None,
                );
                self.write(at, line, None, Data::SessionStatusRead(read));
            }
            let five = Self::windows(day, hour, used)[0].of(on_account());
            let telemetry = (None, None, None, Source::Telemetry, None);
            self.write(at, telemetry, None, Data::AccountLimitObserved(five));
        }
    }
}

/// The run, the agent, the session, the source and the actor of an event of the play.
type Tree = (
    Option<RunId>,
    Option<AgentId>,
    Option<SessionId>,
    Source,
    Option<Actor>,
);

/// What the windows of limits hold, by window: the sum of the readings, and the most that one
/// holds behind the newest reading of its window, in milliseconds.
type Windows = BTreeMap<LimitWindow, (usize, u64)>;

/// What the windows of limits hold, measured from the newest reading of each window, of any
/// account: none holds a reading past its span.
fn held(limits: &Limits) -> Windows {
    let held = limits.held();
    let mut newest: BTreeMap<&LimitWindow, Timestamp> = BTreeMap::new();
    for window in &held {
        let at = newest.entry(&window.window).or_insert(window.newest);
        *at = (*at).max(window.newest);
    }
    let mut by_window: Windows = BTreeMap::new();
    for window in &held {
        let behind = newest[&window.window]
            .since(window.earliest)
            .expect("in order")
            .as_millis();
        assert!(
            behind <= span(&window.window).as_millis(),
            "no window keeps a reading past its span: Limits::reach and Limits::wait in crates/hive-store/src/projections/limits/mod.rs"
        );
        let entry = by_window.entry(window.window.clone()).or_default();
        entry.0 += window.readings;
        entry.1 = entry.1.max(behind);
    }
    by_window
}

/// N days at a hold of a day, the fold at each midnight: time, cost and limits hold no more on day
/// N than on day 2, for N of 7, 14 and 28, and no window keeps a reading past its span. The
/// five-hour window holds the same from day 2 on, and the weekly window, whose span is two weeks,
/// the same from day 15 on.
#[test]
fn time_cost_and_limits_hold_no_more_on_day_n_than_on_day_2() {
    let world = World {
        prices: hive_testkit::runner::bench::prices(Timestamp::MIN),
        zone: Zone::utc(),
        accounts: Vec::new(),
    };
    let mut store = world::stored(&[]);
    let mut followers = followers(&world);
    let mut folds = MemoryFolds::default();
    let mut play = Play::new();
    let mut days: Vec<([Kept; 3], Windows)> = Vec::new();
    for day in 0..=28 {
        let from = play.texts.len();
        play.day(day);
        store
            .append(play.texts[from..].to_vec())
            .expect("the store in memory appends");
        followers
            .catch_up(&store.reader())
            .expect("the store reads");
        let groups = fold(
            &mut followers,
            &store.reader(),
            &mut folds,
            Play::time(day + 1, 0),
        );
        assert_eq!(
            groups.len(),
            usize::from(day > 0),
            "day {day}: one group folds"
        );
        let limits = followers.get::<Limits>().expect("limits");
        days.push((kept(&followers), held(limits)));
    }
    let five = LimitWindow::FiveHour {};
    let week = LimitWindow::Weekly {};
    let (second, _) = &days[2];
    assert!(second.iter().all(|kept| kept.events > 0), "a day stands");
    for n in [7, 14, 28] {
        let (kept, windows) = &days[n];
        assert_eq!(kept, second, "day {n}: time, cost and limits hold one day");
        assert_eq!(
            windows[&five], days[2].1[&five],
            "day {n}: the five-hour window"
        );
        assert!(
            windows[&week].0 <= days[15].1[&week].0,
            "day {n}: the weekly window"
        );
    }
    for (day, (_, windows)) in days.iter().enumerate().skip(15) {
        assert_eq!(
            windows, &days[15].1,
            "day {day}: the windows hold their span"
        );
    }
    assert!(
        days[15].1[&week].0 > days[2].1[&week].0,
        "the weekly window grows to its span"
    );
}
