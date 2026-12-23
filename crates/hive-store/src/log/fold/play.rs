//! The play of the framework: the hold and the tick, and the fold and the bring-back over
//! stand-in projections, which the store on SQLite plays as well.

use std::collections::BTreeMap;

use hive_core::clock::{SeededEntropy, SimulatedClock, draw};

use super::tests::{at, harness, id, mark, run, session};
use super::*;
use crate::contract::{
    MemoryStore, Projection, Reader, Reads, Scope, Store, StoreId, Stored, Writer,
};
use crate::log::follow::{Folds, Followers};

/// The text of an event of a kind that this build does not know, so that it is kept unread with
/// what its envelope states.
pub(crate) fn event(
    n: u64,
    when: Timestamp,
    run: Option<RunId>,
    session: Option<SessionId>,
    kind: &str,
) -> String {
    event_with(n, when, run, session, kind, "{}")
}

/// [`event`], with the data of the event.
pub(crate) fn event_with(
    n: u64,
    when: Timestamp,
    run: Option<RunId>,
    session: Option<SessionId>,
    kind: &str,
    data: &str,
) -> String {
    let id: Uuid = id(3, n);
    let mut text = format!(
        r#"{{"id":"{id}","at":"{when}","node":"019af81b-6c00-7707-8707-070707070700","source":"hive""#
    );
    if let Some(run) = run {
        text.push_str(&format!(r#","run":"{run}""#));
    }
    if let Some(session) = session {
        text.push_str(&format!(r#","session":"{session}""#));
    }
    text.push_str(&format!(r#","kind":"{kind}","version":1,"data":{data}}}"#));
    text
}

/// One hour of the hub's clock, in milliseconds.
const HOUR: u64 = 3_600_000;

/// The hold and the step of the daemon: a day, and an hour.
pub(crate) fn folding() -> Folding {
    Folding::new(
        Duration::from_millis(24 * HOUR).expect("a duration"),
        Duration::from_millis(EVERY_MS).expect("a duration"),
    )
}

/// [`event`], stated again at a later version of its kind, so that it comes again in place of
/// the event of its id.
pub(crate) fn again(
    n: u64,
    when: Timestamp,
    run: Option<RunId>,
    session: Option<SessionId>,
) -> String {
    event(n, when, run, session, "toy.step").replace(r#""version":1"#, r#""version":2"#)
}

#[test]
fn the_hold_and_the_tick_are_read_from_the_hubs_clock() {
    let clock = SimulatedClock::new(at(1, 12));
    let mut folding = folding();
    assert_eq!(folding.before(&clock), at(0, 12), "the hold is one day");
    assert!(folding.due(&clock), "a batch folds before any fold");
    folding.folded(clock.now());
    let minute = Duration::from_millis(60_000).expect("a duration");
    clock.advance(Duration::from_millis(HOUR - 60_000).expect("a duration"));
    assert!(
        !folding.due(&clock),
        "a batch within the hour does not fold"
    );
    clock.advance(minute);
    assert!(
        folding.due(&clock),
        "a batch an hour after the last fold folds"
    );
    let short = Folding::new(Duration::from_millis(HOUR).expect("a duration"), minute);
    assert_eq!(short.before(&clock), at(1, 12));
    assert_eq!(
        self::folding().before(&SimulatedClock::new(Timestamp::MIN)),
        Timestamp::MIN
    );
}

/// What a stand-in projection holds of one run.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct RunTrack {
    events: BTreeSet<Uuid>,
    last: Option<Timestamp>,
    ended: bool,
    sessions: BTreeSet<SessionId>,
}

/// A stand-in for the tree: it holds each run and session by the events that name them, and names
/// a group for each run, with the sessions that its events name. An event that names a session
/// alone counts for the session. The data of an event gives the harness id of its session
/// (`harness`), the harness id of a session that it continues (`continues`), and the event that
/// it reports on (`about`), which the event names. Its harness is `toy`.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Toy {
    runs: BTreeMap<RunId, RunTrack>,
    sessions: BTreeMap<SessionId, (BTreeSet<Uuid>, Option<Timestamp>)>,
    harness: BTreeMap<(HarnessName, ExternalId), SessionId>,
}

/// The harness id of the stand-in's harness that a field of the data of an event gives.
fn toy_harness(event: &Stored, field: &str) -> Option<(HarnessName, ExternalId)> {
    data_of(event, field).map(|id| harness("toy", &id))
}

/// The text of a field of the data of an event, where it holds one.
fn data_of(event: &Stored, field: &str) -> Option<String> {
    let text: serde_json::Value = serde_json::from_str(event.text.get()).ok()?;
    text.get("data")?.get(field)?.as_str().map(str::to_owned)
}

impl Projection for Toy {
    fn name(&self) -> &'static str {
        "toy"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, event: &Stored) {
        let (id, when) = (event.event.id(), event.stated.at);
        if let Some(run) = event.stated.run {
            let track = self.runs.entry(run).or_default();
            track.events.insert(id);
            track.last = track.last.max(when);
            track.ended |= event
                .stated
                .kind
                .as_ref()
                .is_some_and(|kind| kind.as_str() == "toy.ended");
            track.sessions.extend(event.stated.session);
        }
        if let Some(session) = event.stated.session {
            let (events, last) = self.sessions.entry(session).or_default();
            events.insert(id);
            *last = (*last).max(when);
            if let Some(harness) = toy_harness(event, "harness") {
                self.harness.insert(harness, session);
            }
        }
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

std::thread_local! {
    /// How many runs [`Toy`] looked at on this thread to say which ended.
    pub(crate) static LOOKED: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

impl Toy {
    /// The groups of the runs given that ended before `before`.
    fn ended_of<'t>(
        &'t self,
        runs: impl Iterator<Item = (&'t RunId, &'t RunTrack)>,
        before: Timestamp,
    ) -> Vec<Group> {
        runs.inspect(|_| LOOKED.set(LOOKED.get() + 1))
            .filter(|(_, track)| {
                track.ended
                    && track.last.is_some_and(|last| last < before)
                    && track.sessions.iter().all(|session| {
                        self.sessions
                            .get(session)
                            .is_some_and(|(_, last)| last.is_some_and(|last| last < before))
                    })
            })
            .map(|(run, track)| {
                let mut group = Group::of(*run);
                group.sessions.clone_from(&track.sessions);
                group.harness = self
                    .harness
                    .iter()
                    .filter(|(_, session)| track.sessions.contains(session))
                    .map(|(harness, _)| harness.clone())
                    .collect();
                group
            })
            .collect()
    }
}

impl Parted for Toy {
    fn ended(&self, before: Timestamp) -> Vec<Group> {
        self.ended_of(self.runs.iter(), before)
    }

    fn ended_among(&self, keys: &BTreeSet<Key>, before: Timestamp) -> Vec<Group> {
        let of_run = |key: &Key| match key {
            Key::Run(run) => self.runs.get_key_value(run),
            _ => None,
        };
        let of_session = |(_, track): &(&RunId, &RunTrack)| {
            let mut sessions = track.sessions.iter();
            sessions.any(|session| keys.contains(&Key::Session(*session)))
        };
        let mut held: BTreeMap<&RunId, &RunTrack> = keys.iter().filter_map(of_run).collect();
        held.extend(self.runs.iter().filter(of_session));
        self.ended_of(held.into_iter(), before)
    }

    fn forget(&mut self, group: &Group) {
        self.runs.retain(|run, _| !group.runs.contains(run));
        self.sessions
            .retain(|session, _| !group.sessions.contains(session));
        self.harness
            .retain(|_, session| !group.sessions.contains(session));
    }

    fn holds(&self, key: &Key) -> bool {
        match key {
            Key::Run(run) => self.runs.contains_key(run),
            Key::Session(session) => self.sessions.contains_key(session),
            Key::Harness(harness, id) => self.harness.contains_key(&(harness.clone(), id.clone())),
            _ => false,
        }
    }

    /// The runs and the sessions that the events link to a run or a session, through as many
    /// events as it takes.
    fn standing(&self, key: &Key) -> Option<Group> {
        if !self.holds(key) {
            return None;
        }
        let mut group = Group::of(self.runs.keys().next().copied()?);
        group.runs.clear();
        group.add(key.clone());
        loop {
            let held = group.clone();
            for (run, track) in &self.runs {
                if group.runs.contains(run) || !track.sessions.is_disjoint(&group.sessions) {
                    group.runs.insert(*run);
                    group.sessions.extend(&track.sessions);
                }
            }
            if group == held {
                break;
            }
        }
        group.run = group.runs.first().copied().unwrap_or(group.run);
        Some(group)
    }

    fn names(&self, event: &Stored) -> Vec<Key> {
        let continues =
            toy_harness(event, "continues").map(|(harness, id)| Key::Harness(harness, id));
        let about = data_of(event, "about")
            .and_then(|id| Uuid::try_parse(&id).ok())
            .map(Key::Event);
        continues.into_iter().chain(about).collect()
    }

    fn step_back(&mut self, group: &Group, _: &BTreeSet<Uuid>) -> bool {
        self.forget(group);
        true
    }
}

/// A stand-in for the tree that takes an event that comes again in place: the stand-in of the play,
/// made again from the events that it holds whenever one comes again, so that the net of the
/// catch-up, and no rebuild, meets an event that moved.
#[derive(Clone, Debug, Default)]
pub(crate) struct Moving {
    events: BTreeMap<Uuid, Stored>,
    toy: Toy,
}

impl PartialEq for Moving {
    fn eq(&self, other: &Self) -> bool {
        self.toy == other.toy && self.events.keys().eq(other.events.keys())
    }
}

impl Projection for Moving {
    fn name(&self) -> &'static str {
        "moving"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, event: &Stored) {
        self.events.insert(event.event.id(), event.clone());
        self.toy.apply(event);
    }

    fn replace(&mut self, event: &Stored) -> bool {
        self.events.insert(event.event.id(), event.clone());
        self.toy = Toy::default();
        for held in self.events.values() {
            self.toy.apply(held);
        }
        true
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

impl Parted for Moving {
    fn ended(&self, before: Timestamp) -> Vec<Group> {
        self.toy.ended(before)
    }

    fn forget(&mut self, group: &Group) {
        self.toy.forget(group);
        self.events.retain(|_, event| {
            !event
                .stated
                .run
                .is_some_and(|run| group.runs.contains(&run))
                && !event
                    .stated
                    .session
                    .is_some_and(|session| group.sessions.contains(&session))
        });
    }

    fn holds(&self, key: &Key) -> bool {
        self.toy.holds(key)
    }

    fn names(&self, event: &Stored) -> Vec<Key> {
        self.toy.names(event)
    }
}

/// The projections of the play that take an event that comes again in place: [`Moving`] and
/// [`Seen`], both parted.
pub(crate) fn followers_in_place() -> Followers {
    let mut followers = Followers::new();
    followers.add_parted(Moving::default()).expect("one name");
    followers.add_parted(Seen::default()).expect("one name");
    followers
}

/// [`answers`] of [`Moving`].
pub(crate) fn moving_answers(followers: &Followers, group: &Group) -> Result<Vec<Row>, StoreError> {
    let moving = followers.get::<Moving>().expect("the stand-in is followed");
    Ok(answers_of(&moving.toy, group))
}

/// A stand-in for a projection that forgets by the groups that another names: the events of each
/// session.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Seen(BTreeMap<SessionId, BTreeSet<Uuid>>);

impl Projection for Seen {
    fn name(&self) -> &'static str {
        "seen"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, event: &Stored) {
        if let Some(session) = event.stated.session {
            self.0.entry(session).or_default().insert(event.event.id());
        }
    }

    fn replace(&mut self, event: &Stored) -> bool {
        let id = event.event.id();
        for ids in self.0.values_mut() {
            ids.remove(&id);
        }
        self.0.retain(|_, ids| !ids.is_empty());
        self.apply(event);
        true
    }

    fn reset(&mut self) {
        self.0.clear();
    }
}

impl Parted for Seen {
    fn forget(&mut self, group: &Group) {
        self.0
            .retain(|session, _| !group.sessions.contains(session));
    }

    fn holds(&self, key: &Key) -> bool {
        matches!(key, Key::Session(session) if self.0.contains_key(session))
    }

    fn step_back(&mut self, group: &Group, _: &BTreeSet<Uuid>) -> bool {
        self.forget(group);
        true
    }
}

/// A parted stand-in that counts what it is given for each session, so that an event given twice
/// shows. It cannot take an event that comes again in place.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Tally(pub(crate) BTreeMap<SessionId, u64>);

impl Projection for Tally {
    fn name(&self) -> &'static str {
        "tally"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, event: &Stored) {
        if let Some(session) = event.stated.session {
            *self.0.entry(session).or_default() += 1;
        }
    }

    fn reset(&mut self) {
        self.0.clear();
    }
}

impl Parted for Tally {
    fn forget(&mut self, group: &Group) {
        self.0
            .retain(|session, _| !group.sessions.contains(session));
    }

    fn holds(&self, key: &Key) -> bool {
        matches!(key, Key::Session(session) if self.0.contains_key(session))
    }

    fn step_back(&mut self, group: &Group, _: &BTreeSet<Uuid>) -> bool {
        self.forget(group);
        true
    }
}

/// A parted stand-in that reads one kind: how many steps each session took. It cannot take an
/// event that comes again in place.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Steps(BTreeMap<SessionId, u64>);

impl Projection for Steps {
    fn name(&self) -> &'static str {
        "steps"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(&["toy.step"])
    }

    fn apply(&mut self, event: &Stored) {
        if let Some(session) = event.stated.session {
            *self.0.entry(session).or_default() += 1;
        }
    }

    fn reset(&mut self) {
        self.0.clear();
    }
}

impl Parted for Steps {
    fn forget(&mut self, group: &Group) {
        self.0
            .retain(|session, _| !group.sessions.contains(session));
    }

    fn holds(&self, key: &Key) -> bool {
        matches!(key, Key::Session(session) if self.0.contains_key(session))
    }

    fn step_back(&mut self, group: &Group, _: &BTreeSet<Uuid>) -> bool {
        self.forget(group);
        true
    }
}

/// A projection that never forgets: how many events the log holds.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Count(u64);

impl Projection for Count {
    fn name(&self) -> &'static str {
        "count"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, _: &Stored) {
        self.0 += 1;
    }

    fn reset(&mut self) {
        self.0 = 0;
    }
}

/// A parted stand-in that notes, at each end of a fold that it is given (`Parted::folded`), how
/// many groups it was told to forget since the end before, so that both the number of the ends
/// and their place after the forgets show. It holds nothing of a group, and a reset keeps what it
/// noted, so that a rebuild loses none.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Ends {
    /// The groups forgotten since the last end.
    pub(crate) forgot: u64,
    /// For each end, the groups forgotten since the end before.
    pub(crate) ends: Vec<u64>,
}

impl Projection for Ends {
    fn name(&self) -> &'static str {
        "ends"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, _: &Stored) {}

    fn reset(&mut self) {}
}

impl Parted for Ends {
    fn forget(&mut self, _: &Group) {
        self.forgot += 1;
    }

    fn holds(&self, _: &Key) -> bool {
        false
    }

    fn folded(&mut self) {
        self.ends.push(self.forgot);
        self.forgot = 0;
    }
}

/// A stand-in that notes, in order, each event that it takes and each end of a bring-back that it
/// hears.
#[derive(Default, PartialEq, Eq, Debug)]
pub(crate) struct Heard {
    pub(crate) said: Vec<&'static str>,
}

impl Projection for Heard {
    fn name(&self) -> &'static str {
        "heard"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, _: &Stored) {
        self.said.push("event");
    }

    fn reset(&mut self) {
        self.said.clear();
    }
}

impl Parted for Heard {
    fn forget(&mut self, _: &Group) {}

    fn holds(&self, _: &Key) -> bool {
        false
    }

    fn back_ended(&mut self) {
        self.said.push("end");
    }
}

/// The projections of the tests: three that part their state, one of which counts, and one that
/// does not.
pub(crate) fn followers(parted: bool) -> Followers {
    let mut followers = Followers::new();
    if parted {
        followers.add_parted(Toy::default()).expect("one name");
        followers.add_parted(Seen::default()).expect("one name");
        followers.add_parted(Tally::default()).expect("one name");
    } else {
        followers.add(Toy::default()).expect("one name");
        followers.add(Seen::default()).expect("one name");
        followers.add(Tally::default()).expect("one name");
    }
    followers.add(Count::default()).expect("one name");
    followers
}

/// A log and the folded rows beside it: the stores in memory, or the store on SQLite for both.
pub(crate) trait Bench {
    /// Appends texts to the log.
    fn push(&mut self, texts: Vec<String>);
    /// A reader of the log.
    fn log(&self) -> Box<dyn Reader>;
    /// The folded rows.
    fn folds(&mut self) -> &mut dyn FoldedWrite;
}

impl Bench for (MemoryStore, MemoryFolds) {
    fn push(&mut self, texts: Vec<String>) {
        self.0.append(texts).expect("the store in memory appends");
    }

    fn log(&self) -> Box<dyn Reader> {
        Box::new(self.0.reader())
    }

    fn folds(&mut self) -> &mut dyn FoldedWrite {
        &mut self.1
    }
}

/// The log of the play: run 1 ends on day 0, run 2 on day 1, and run 3 never ends. The second
/// event of run 1 names its session alone.
pub(crate) fn play() -> Vec<String> {
    let (r1, r2, r3) = (Some(run(1)), Some(run(2)), Some(run(3)));
    let (s1, s2, s3) = (Some(session(1)), Some(session(2)), Some(session(3)));
    vec![
        event(1, at(0, 10), r1, s1, "toy.step"),
        event(2, at(0, 10), None, s1, "toy.step"),
        event(3, at(0, 11), r1, None, "toy.ended"),
        event(4, at(0, 9), r3, s3, "toy.step"),
        event(5, at(1, 9), r2, s2, "toy.step"),
        event(6, at(1, 9), r2, None, "toy.ended"),
    ]
}

/// The answers of a group: one row of the family `runs` for each of its runs, with what the
/// stand-in holds of it.
pub(crate) fn answers(followers: &Followers, group: &Group) -> Result<Vec<Row>, StoreError> {
    let toy = followers.get::<Toy>().expect("the stand-in is followed");
    Ok(answers_of(toy, group))
}

/// The answers of a group as a stand-in of the play holds it.
fn answers_of(toy: &Toy, group: &Group) -> Vec<Row> {
    group
        .runs
        .iter()
        .map(|run| {
            let track = toy.runs.get(run);
            let place = Place {
                at: track.and_then(|track| track.last),
                id: Uuid::from_bytes(*run.as_bytes()),
            };
            let mut row = Row::new("runs", Key::Run(*run).text(), place);
            row.data = Some(format!("{track:?}"));
            row
        })
        .collect()
}

/// [`answers`], and one row of the family `sessions` for each session of the group, so that an
/// event that names a session alone is in an answer too.
pub(crate) fn answers_with_sessions(
    followers: &Followers,
    group: &Group,
) -> Result<Vec<Row>, StoreError> {
    let toy = followers.get::<Toy>().expect("the stand-in is followed");
    let mut rows = answers_of(toy, group);
    rows.extend(group.sessions.iter().map(|session| {
        let held = toy.sessions.get(session);
        let place = Place {
            at: held.and_then(|(_, last)| *last),
            id: Uuid::from_bytes(*session.as_bytes()),
        };
        let mut row = Row::new("sessions", Key::Session(*session).text(), place);
        row.data = Some(format!("{held:?}"));
        row
    }));
    Ok(rows)
}

/// Folds at a time of the hub's clock, and gives the runs that folded.
pub(crate) fn fold_at(
    followers: &mut Followers,
    bench: &mut dyn Bench,
    folding: &mut Folding,
    when: Timestamp,
) -> Vec<RunId> {
    let (clock, log) = (SimulatedClock::new(when), bench.log());
    let folds = followers
        .fold(
            &clock,
            folding,
            &mark("build-1"),
            log.as_ref(),
            bench.folds(),
            answers,
        )
        .expect("the fold writes");
    assert!(folds.failed.is_empty(), "{:?}", folds.failed);
    folds.folded
}

/// Whether the stand-ins hold a run.
fn holds(followers: &Followers, n: u64) -> bool {
    followers.holds(&Key::Run(run(n))) || followers.holds(&Key::Session(session(n)))
}

/// The projections kept up and those of a twin that never folds differ in nothing.
fn same_as_never_folded(followers: &Followers, bench: &dyn Bench, note: &str) {
    let mut twin = followers_never_folding();
    twin.catch_up(bench.log().as_ref())
        .expect("the twin catches up");
    let differs = followers.differs(&twin);
    assert!(
        differs.is_empty(),
        "{note}: {}",
        crate::log::follow::Unequal::Projections(differs)
    );
}

/// The projections of a twin that never folds.
fn followers_never_folding() -> Followers {
    followers(true)
}

/// The play of the framework: a group that ended past the hold folds and leaves memory, one that
/// ended within it and one that has not ended stay, a late event that names the folded group by
/// its session alone brings it back through the net, the group folds again a day after its last
/// event, and a key brings a group back for the hub. After each bring-back, the projections equal
/// those of a twin that never folds.
pub(crate) fn fold_and_bring_back(bench: &mut dyn Bench) {
    let mut followers = followers(true);
    let mut folding = folding();
    bench.push(play());
    let reader = bench.log();
    let caught = followers
        .catch_up_folded(reader.as_ref(), bench.folds())
        .expect("the projections catch up");
    assert_eq!(caught.back, []);

    let folded = fold_at(&mut followers, bench, &mut folding, at(1, 12));
    assert_eq!(
        folded,
        [run(1)],
        "the group that ended past the hold folds, and no other"
    );
    assert!(!holds(&followers, 1), "a folded group leaves memory");
    assert!(holds(&followers, 2), "a group within the hold stands");
    assert!(holds(&followers, 3), "a group that has not ended stands");
    assert_eq!(
        followers.get::<Count>(),
        Some(&Count(6)),
        "a projection that is not parted keeps all"
    );
    let row = bench
        .folds()
        .row(&mark("build-1"), "runs", &Key::Run(run(1)).text())
        .expect("the row reads")
        .expect("the folded group has its row");
    assert!(
        row.data
            .as_deref()
            .is_some_and(|data| data.contains("ended: true")),
        "the row holds the answer as the projections held it: {row:?}"
    );
    assert_eq!(folding.last(), Some(at(1, 12)));

    // A late event names the folded group by its session alone.
    bench.push(vec![event(
        7,
        at(1, 13),
        None,
        Some(session(1)),
        "toy.step",
    )]);
    let caught = followers
        .catch_up_folded(reader.as_ref(), bench.folds())
        .expect("the projections catch up");
    assert_eq!(caught.back, [run(1)], "the net brings the group back");
    bench.folds().unfold(&caught.back).expect("the rows go");
    same_as_never_folded(&followers, bench, "after the net brought a group back");

    let folded = fold_at(&mut followers, bench, &mut folding, at(2, 12));
    assert_eq!(
        folded,
        [run(2)],
        "a group brought back stands for a day after its last event"
    );
    let folded = fold_at(&mut followers, bench, &mut folding, at(2, 14));
    assert_eq!(folded, [run(1)], "and then folds again");

    let back = followers
        .back(
            reader.as_ref(),
            bench.folds(),
            &[Key::Session(session(2)), Key::Run(run(3))],
        )
        .expect("the keys bring their groups back");
    assert_eq!(
        back,
        [run(2)],
        "a key brings its group back, and a key that stands nothing"
    );
    let back = followers
        .back(reader.as_ref(), bench.folds(), &[Key::Run(run(1))])
        .expect("the keys bring their groups back");
    assert_eq!(back, [run(1)]);
    same_as_never_folded(&followers, bench, "after the keys brought every group back");
}

#[test]
fn a_group_folds_past_the_hold_and_comes_back_for_a_late_event() {
    let clock = SimulatedClock::new(Timestamp::MIN);
    let store = MemoryStore::new(StoreId::new(
        draw(&clock, &SeededEntropy::new(1)).expect("a seeded draw"),
    ));
    fold_and_bring_back(&mut (store, MemoryFolds::default()));
}

/// The folded rows of a store that refuses the write of its call `fails`, counted from 0, or
/// every write where none is named, and notes how many groups each write holds.
struct Writes {
    rows: MemoryFolds,
    fails: Option<usize>,
    groups: Vec<usize>,
}

impl FoldedRead for Writes {
    fn page(
        &self,
        mark: &Mark,
        family: &str,
        order: Order,
        after: Option<Place>,
        narrow: &Narrow,
        limit: NonZeroUsize,
    ) -> Result<Vec<Row>, StoreError> {
        self.rows.page(mark, family, order, after, narrow, limit)
    }

    fn row(&self, mark: &Mark, family: &str, key: &str) -> Result<Option<Row>, StoreError> {
        self.rows.row(mark, family, key)
    }

    fn found(&self, key: &Key) -> Result<Vec<FoldedAt>, StoreError> {
        self.rows.found(key)
    }

    fn group(&self, run: RunId) -> Result<Option<Group>, StoreError> {
        self.rows.group(run)
    }

    fn group_under(&self, mark: &Mark, run: RunId) -> Result<Option<Group>, StoreError> {
        self.rows.group_under(mark, run)
    }

    fn folded(&self) -> Result<Vec<FoldedAt>, StoreError> {
        self.rows.folded()
    }
}

impl FoldedWrite for Writes {
    fn fold(&mut self, folded: &[Folded]) -> Result<(), StoreError> {
        let call = self.groups.len();
        self.groups.push(folded.len());
        if self.fails.is_none_or(|fails| fails == call) {
            return Err(StoreError::new(
                "the folded row was not written: it is held already",
            ));
        }
        self.rows.fold(folded)
    }

    fn unfold(&mut self, groups: &[RunId]) -> Result<(), StoreError> {
        self.rows.unfold(groups)
    }

    fn unfold_under(&mut self, mark: &Mark, groups: &[RunId]) -> Result<(), StoreError> {
        self.rows.unfold_under(mark, groups)
    }

    fn drop_mark(&mut self, mark: &Mark) -> Result<(), StoreError> {
        self.rows.drop_mark(mark)
    }
}

/// The play with a third group that ended on day 0: run 4 and its session.
fn play_of_three() -> Vec<String> {
    let mut texts = play();
    texts.push(event(
        8,
        at(0, 12),
        Some(run(4)),
        Some(session(4)),
        "toy.step",
    ));
    texts.push(event(9, at(0, 13), Some(run(4)), None, "toy.ended"));
    texts
}

/// T90: the fold goes group by group, each in a write of its own, and a group whose write the
/// store refuses stands and blocks no other: with the write of each group refused in turn, the
/// other groups fold whole, and the next fold folds the one refused. A store that refuses every
/// write folds nothing and forgets nothing.
#[test]
fn a_fold_writes_group_by_group_and_a_refused_write_blocks_no_other() {
    let clock = SimulatedClock::new(Timestamp::MIN);
    let mut store = MemoryStore::new(StoreId::new(
        draw(&clock, &SeededEntropy::new(2)).expect("a seeded draw"),
    ));
    store
        .append(play_of_three())
        .expect("the store in memory appends");
    let all = [run(1), run(2), run(4)];
    for fails in [None, Some(0), Some(1), Some(2)] {
        let mut followers = followers(true);
        followers
            .catch_up(&store.reader())
            .expect("the projections catch up");
        let (mut writes, mut folding) = (
            Writes {
                rows: MemoryFolds::default(),
                fails,
                groups: Vec::new(),
            },
            folding(),
        );
        let fold = |followers: &mut Followers, writes: &mut Writes, folding: &mut Folding, hour| {
            followers
                .fold(
                    &SimulatedClock::new(at(2, hour)),
                    folding,
                    &mark("build-1"),
                    &store.reader(),
                    writes,
                    answers,
                )
                .expect("a refused write is no error of the fold")
        };
        let Folds { folded, failed } = fold(&mut followers, &mut writes, &mut folding, 12);
        assert_eq!(writes.groups, [1, 1, 1], "{fails:?}: one group to a write");
        let refused: Vec<RunId> = failed.iter().map(|(run, _)| *run).collect();
        let expected: Vec<RunId> = match fails {
            None => all.to_vec(),
            Some(nth) => vec![all[nth]],
        };
        assert_eq!(refused, expected, "{fails:?}");
        assert_eq!(
            folded.len() + refused.len(),
            all.len(),
            "{fails:?}: every other group folds"
        );
        for (n, group) in [(1, run(1)), (2, run(2)), (4, run(4))] {
            let stands = refused.contains(&group);
            assert_eq!(holds(&followers, n), stands, "{fails:?}: {group}");
        }
        assert_eq!(folding.last(), Some(at(2, 12)));
        if fails.is_some() {
            writes.fails = Some(usize::MAX);
            let again = fold(&mut followers, &mut writes, &mut folding, 13);
            assert_eq!(
                again.folded, expected,
                "{fails:?}: the next fold tries it again"
            );
            let held: Vec<RunId> = writes
                .rows
                .folded()
                .expect("reads")
                .iter()
                .map(|at| at.group)
                .collect();
            assert_eq!(held, all, "{fails:?}: every group is folded whole");
        }
    }
}

/// A fold of the groups that the caller gives (`Followers::fold_given`) folds those alone, in
/// their order, each in a write of its own, and leaves every other group that ended standing for a
/// later call; a call that gives no group folds nothing and is still the end of a fold, as a fold
/// where nothing ended is; a group given again once it folded is refused, and its rows stay those
/// first written; and the groups that `Followers::fold` folds are those that it finds
/// ended, as given.
#[test]
fn a_fold_of_given_groups_folds_those_alone() {
    let clock = SimulatedClock::new(Timestamp::MIN);
    let mut store = MemoryStore::new(StoreId::new(
        draw(&clock, &SeededEntropy::new(2)).expect("a seeded draw"),
    ));
    store
        .append(play_of_three())
        .expect("the store in memory appends");
    let mut followers = followers(true);
    followers
        .catch_up(&store.reader())
        .expect("the projections catch up");
    let mut folding = folding();
    let ended = followers.ended(folding.before_at(at(2, 12)));
    let runs: Vec<RunId> = ended.iter().map(|group| group.run).collect();
    assert_eq!(runs, [run(1), run(2), run(4)], "three groups ended");
    let mut writes = Writes {
        rows: MemoryFolds::default(),
        fails: Some(usize::MAX),
        groups: Vec::new(),
    };
    let mut given = |followers: &mut Followers, folding: &mut Folding, hour, groups| {
        followers
            .fold_given(
                &SimulatedClock::new(at(2, hour)),
                folding,
                (&mark("build-1"), &store.reader()),
                &mut writes,
                groups,
                answers,
            )
            .expect("the fold of given groups")
    };
    let folds = given(
        &mut followers,
        &mut folding,
        12,
        vec![ended[2].clone(), ended[0].clone()],
    );
    assert_eq!(
        folds.folded,
        [run(4), run(1)],
        "the groups given fold, in their order"
    );
    assert!(folds.failed.is_empty(), "none fails");
    for (n, stands) in [(1, false), (2, true), (4, false)] {
        assert_eq!(holds(&followers, n), stands, "run {n}");
    }
    assert_eq!(folding.last(), Some(at(2, 12)), "the call is a fold");
    let none = given(&mut followers, &mut folding, 13, Vec::new());
    assert!(
        none.folded.is_empty() && none.failed.is_empty(),
        "no group given, none folds"
    );
    assert!(holds(&followers, 2), "the group not given stands");
    assert_eq!(
        folding.last(),
        Some(at(2, 13)),
        "a call with no group is a fold too"
    );
    // A group given again once it folded stands in no projection: it is refused, and its rows
    // stay those first written.
    let again = given(&mut followers, &mut folding, 13, vec![ended[0].clone()]);
    assert!(
        again.folded.is_empty(),
        "a group that folded does not fold again"
    );
    assert_eq!(
        (again.failed.iter())
            .map(|(run, _)| *run)
            .collect::<Vec<_>>(),
        [run(1)],
        "it is refused"
    );
    drop(given);
    let row = (writes.rows)
        .row(&mark("build-1"), "runs", &Key::Run(run(1)).text())
        .expect("the row reads")
        .expect("the folded group has its row");
    assert!(
        row.data
            .as_deref()
            .is_some_and(|data| data.starts_with("Some(")),
        "the row of the group is the one first written: {row:?}"
    );
    let rest = followers
        .fold(
            &SimulatedClock::new(at(2, 14)),
            &mut folding,
            &mark("build-1"),
            &store.reader(),
            &mut writes,
            answers,
        )
        .expect("the fold of the rest");
    assert_eq!(
        rest.folded,
        [run(2)],
        "the fold finds the group left, as given"
    );
    assert_eq!(writes.groups, [1, 1, 1], "one group to a write");
}

#[test]
fn projections_that_part_nothing_fold_nothing() {
    let clock = SimulatedClock::new(Timestamp::MIN);
    let mut store = MemoryStore::new(StoreId::new(
        draw(&clock, &SeededEntropy::new(3)).expect("a seeded draw"),
    ));
    store.append(play()).expect("the store in memory appends");
    let mut followers = followers(false);
    followers
        .catch_up(&store.reader())
        .expect("the projections catch up");
    let mut folds = MemoryFolds::default();
    let folded = followers
        .fold(
            &SimulatedClock::new(at(9, 0)),
            &mut folding(),
            &mark("build-1"),
            &store.reader(),
            &mut folds,
            answers,
        )
        .expect("the fold writes");
    assert_eq!(folded.folded, []);
    assert_eq!(folds, MemoryFolds::default());
}

/// Every catch up through the net gives each parted projection the end of a bring-back once, at
/// its end: after the events that it takes, after every group that its net brings back and after
/// what its caller brings back with them, and never between. A catch up that brings nothing back
/// ends as well, and so does each page of a rebuild that folds as it goes.
#[test]
fn every_catch_up_ends_its_bring_back_once_after_all_that_comes_back() {
    let clock = SimulatedClock::new(Timestamp::MIN);
    let mut store = MemoryStore::new(StoreId::new(
        draw(&clock, &SeededEntropy::new(5)).expect("a seeded draw"),
    ));
    store.append(play()).expect("the store in memory appends");
    let mut followers = followers(true);
    followers.add_parted(Heard::default()).expect("one name");
    let mut folds = MemoryFolds::default();
    let heard = |followers: &Followers| followers.get::<Heard>().expect("followed").said.clone();
    let ends = |said: &[&str]| said.iter().filter(|said| **said == "end").count();
    followers
        .catch_up_folded(&store.reader(), &folds)
        .expect("the projections catch up");
    let said = heard(&followers);
    assert_eq!(said.last(), Some(&"end"), "the catch up ends: {said:?}");
    assert_eq!(ends(&said), 1, "once: {said:?}");
    let folded = followers
        .fold(
            &SimulatedClock::new(at(9, 0)),
            &mut folding(),
            &mark("build-1"),
            &store.reader(),
            &mut folds,
            answers,
        )
        .expect("the fold writes")
        .folded;
    assert_eq!(folded, [run(1), run(2)]);
    store
        .append(vec![
            event(900, at(9, 2), Some(run(1)), None, "test.late"),
            event(901, at(9, 3), Some(run(2)), None, "test.late"),
        ])
        .expect("the store in memory appends");
    let before = heard(&followers).len();
    let mut then = None;
    let caught = followers
        .catch_up_folded_then(&store.reader(), &folds, |followers, back| {
            then = Some((heard(followers), back.clone()));
            Ok(back)
        })
        .expect("the projections catch up");
    let (at_then, back) = then.expect("the caller brings back after the net");
    assert_eq!(back, caught.back);
    assert!(!back.is_empty(), "the late events bring their groups back");
    let said = heard(&followers);
    assert_eq!(
        ends(&at_then[before..]),
        0,
        "no end before the caller: {said:?}"
    );
    assert!(
        at_then.len() > before + 2,
        "the groups came back before the caller: {said:?}"
    );
    assert_eq!(&said[..at_then.len()], &at_then[..], "{said:?}");
    assert_eq!(&said[at_then.len()..], ["end"], "one end, last: {said:?}");
    followers
        .catch_up_folded(&store.reader(), &folds)
        .expect("the projections catch up");
    assert_eq!(
        &heard(&followers)[said.len()..],
        ["end"],
        "a catch up that brings nothing back ends as well"
    );
    let mut rebuilt = followers_with_heard();
    rebuilt
        .rebuild_folded(
            &store.reader(),
            &SimulatedClock::new(at(9, 4)),
            &mut folding(),
            &mark("build-1"),
            &mut MemoryFolds::default(),
            answers,
        )
        .expect("the rebuild reads");
    let said = heard(&rebuilt);
    assert_eq!(
        said.last(),
        Some(&"end"),
        "the page of the rebuild ends: {said:?}"
    );
    assert_eq!(ends(&said), 1, "one page, one end: {said:?}");
}

/// [`followers`] that fold, with [`Heard`].
fn followers_with_heard() -> Followers {
    let mut followers = followers(true);
    followers.add_parted(Heard::default()).expect("one name");
    followers
}

/// T137: every fold gives each parted projection its end once, after the groups that it forgot,
/// whether or not a group folds: a fold before the projections took any event, folds within the
/// hold that fold no group, a fold of two groups at once, and a fold after it that folds none. So
/// a projection that forgets at the end of a fold what it holds of no group forgets it where
/// nothing runs and no group ever folds, and after the groups of the fold have gone.
#[test]
fn every_fold_ends_once_whether_or_not_a_group_folds() {
    let clock = SimulatedClock::new(Timestamp::MIN);
    let mut store = MemoryStore::new(StoreId::new(
        draw(&clock, &SeededEntropy::new(4)).expect("a seeded draw"),
    ));
    store.append(play()).expect("the store in memory appends");
    let mut followers = followers(true);
    followers.add_parted(Ends::default()).expect("one name");
    let (mut folds, mut folding) = (MemoryFolds::default(), folding());
    let mut fold = |followers: &mut Followers, folding: &mut Folding, when| {
        followers
            .fold(
                &SimulatedClock::new(when),
                folding,
                &mark("build-1"),
                &store.reader(),
                &mut folds,
                answers,
            )
            .expect("the fold writes")
            .folded
    };
    assert_eq!(fold(&mut followers, &mut folding, at(0, 0)), []);
    followers
        .catch_up(&store.reader())
        .expect("the projections catch up");
    for hour in [12, 13, 23] {
        assert_eq!(
            fold(&mut followers, &mut folding, at(0, hour)),
            [],
            "within the hold"
        );
    }
    assert_eq!(
        fold(&mut followers, &mut folding, at(9, 0)),
        [run(1), run(2)]
    );
    assert_eq!(fold(&mut followers, &mut folding, at(9, 1)), []);
    assert_eq!(
        followers.get::<Ends>().expect("the stand-in is followed"),
        &Ends {
            forgot: 0,
            ends: vec![0, 0, 0, 0, 2, 0],
        },
        "an end for each fold, the fold of two groups after its forgets"
    );
}

/// T72: a later event that names a folded group only by a key that a parted projection says it
/// names, here the harness id of a session that it continues, brings the group back through the
/// net of the catch-up, with no hub that passes the key, and the projections then equal those of a
/// twin that never folds.
#[test]
fn a_later_event_that_names_a_harness_id_brings_its_group_back_through_the_net() {
    let clock = SimulatedClock::new(Timestamp::MIN);
    let store = MemoryStore::new(StoreId::new(
        draw(&clock, &SeededEntropy::new(4)).expect("a seeded draw"),
    ));
    let mut bench = (store, MemoryFolds::default());
    let (r1, s1) = (Some(run(1)), Some(session(1)));
    bench.push(vec![
        event_with(1, at(0, 10), r1, s1, "toy.step", r#"{"harness":"h-1"}"#),
        event(2, at(0, 11), r1, None, "toy.ended"),
    ]);
    let reader = bench.log();
    let mut followers = followers(true);
    followers
        .catch_up_folded(reader.as_ref(), bench.folds())
        .expect("the projections catch up");
    let folded = fold_at(&mut followers, &mut bench, &mut folding(), at(1, 12));
    assert_eq!(folded, [run(1)]);
    let (toy, id) = harness("toy", "h-1");
    assert!(!followers.holds(&Key::Harness(toy, id)));

    // A session of another run continues the folded one: only the harness id names the group.
    bench.push(vec![event_with(
        3,
        at(1, 13),
        Some(run(9)),
        Some(session(9)),
        "toy.step",
        r#"{"continues":"h-1"}"#,
    )]);
    let caught = followers
        .catch_up_folded(reader.as_ref(), bench.folds())
        .expect("the projections catch up");
    assert_eq!(
        caught.back,
        [run(1)],
        "the key that a projection names brings the group back"
    );
    assert!(holds(&followers, 1), "the group stands again");
    same_as_never_folded(&followers, &bench, "after a named key brought a group back");
}

/// A bench in memory, with the play in its log and the projections caught up, and the group of
/// run 1 folded at noon of day 1.
fn folded_play(seed: u64) -> ((MemoryStore, MemoryFolds), Followers) {
    let clock = SimulatedClock::new(Timestamp::MIN);
    let store = MemoryStore::new(StoreId::new(
        draw(&clock, &SeededEntropy::new(seed)).expect("a seeded draw"),
    ));
    let mut bench = (store, MemoryFolds::default());
    bench.push(play());
    let mut followers = followers(true);
    let reader = bench.log();
    followers
        .catch_up_folded(reader.as_ref(), bench.folds())
        .expect("the projections catch up");
    let folded = fold_at(&mut followers, &mut bench, &mut folding(), at(1, 12));
    assert_eq!(folded, [run(1)]);
    (bench, followers)
}

/// A parted projection that can take an event that comes again neither in place nor by its group is
/// rebuilt with every other parted one on the plain catch-up, which has no rows to say what folded,
/// and a rebuild of one parted projection by its name rebuilds them all. On the catch-up with the
/// net it is rebuilt without the others and forgets the folded group again. So none holds a group
/// that another forgot, and none is given an event twice.
#[test]
fn a_parted_projection_is_never_rebuilt_alone() {
    for way in ["catch_up", "catch_up_folded", "rebuild_one"] {
        let (mut bench, mut followers) = folded_play(5);
        let reader = bench.log();
        if way == "rebuild_one" {
            followers
                .rebuild_one("seen", reader.as_ref())
                .expect("the projection rebuilds");
        } else {
            // An event of run 3, which stands, comes again at no run and no session, so that no
            // group can be taken again for it, and the tally cannot take it in place.
            bench.push(vec![again(4, at(0, 9), None, None)]);
            if way == "catch_up" {
                followers
                    .catch_up(reader.as_ref())
                    .expect("the projections catch up");
            } else {
                let caught = followers
                    .catch_up_folded(reader.as_ref(), bench.folds())
                    .expect("the projections catch up");
                assert_eq!(caught.back, [], "the event names no folded group");
                assert!(!holds(&followers, 1), "the folded group stays folded");
                followers
                    .back(reader.as_ref(), bench.folds(), &[Key::Run(run(1))])
                    .expect("the group comes back");
            }
        }
        same_as_never_folded(&followers, &bench, way);
    }
}

/// T90: an event of a folded group that comes again with a text that names another run and
/// another session brings the group back, so that no row keeps the event that the log no longer
/// holds, whether the event named the run and the session, the session alone or the run alone.
/// The fold writes no key of an event. Here the tally cannot take the event in place, so the
/// parted projections are rebuilt and the rows of the group differ from what the log now holds;
/// the key of an event finds the group by its earlier places in
/// `the_key_of_an_event_finds_its_group_through_its_earlier_places`.
#[test]
fn an_event_of_a_folded_group_that_comes_again_elsewhere_brings_the_group_back() {
    // Event 1 names the run and the session, event 2 the session alone, and event 3 the run alone.
    for n in [1, 2, 3] {
        let (mut bench, mut followers) = folded_play(6);
        let folded = bench.folds().folded().expect("the groups read");
        assert_eq!(folded.len(), 1, "one group is folded");
        let keys = (bench.folds().group(folded[0].group))
            .expect("the group reads")
            .map(|group| group.keys())
            .unwrap_or_default();
        assert!(
            keys.iter().all(|key| !matches!(key, Key::Event(_))) && !keys.is_empty(),
            "the fold writes the keys of the group and no key of an event: {keys:?}"
        );
        bench.push(vec![again(n, at(0, 10), Some(run(9)), Some(session(9)))]);
        let reader = bench.log();
        let caught = followers
            .catch_up_folded(reader.as_ref(), bench.folds())
            .expect("the projections catch up");
        assert_eq!(caught.back, [run(1)], "event {n}: the group comes back");
        bench.folds().unfold(&caught.back).expect("the rows go");
        same_as_never_folded(
            &followers,
            &bench,
            &format!("after event {n} of a folded group came again"),
        );
    }
}

/// An event of a folded group that comes again elsewhere, where every parted projection takes it in
/// place, so that the catch-up rebuilds none: the net meets it and brings its group back by the
/// run or the session at which the log held it before (`Reader::earlier`), whether it named the run
/// and the session, the session alone or the run alone, and the projections equal those that never
/// folded.
#[test]
fn an_event_that_comes_again_elsewhere_in_place_brings_its_group_back_through_its_earlier_place() {
    for n in [1, 2, 3] {
        let clock = SimulatedClock::new(Timestamp::MIN);
        let store = MemoryStore::new(StoreId::new(
            draw(&clock, &SeededEntropy::new(14)).expect("a seeded draw"),
        ));
        let mut bench = (store, MemoryFolds::default());
        bench.push(play());
        let mut followers = followers_in_place();
        let reader = bench.log();
        followers
            .catch_up_folded(reader.as_ref(), bench.folds())
            .expect("the projections catch up");
        let folds = followers
            .fold(
                &SimulatedClock::new(at(1, 12)),
                &mut folding(),
                &mark("build-1"),
                reader.as_ref(),
                bench.folds(),
                moving_answers,
            )
            .expect("the fold writes");
        assert_eq!(folds.folded, [run(1)], "the group of run 1 folds");
        bench.push(vec![again(n, at(0, 10), Some(run(9)), Some(session(9)))]);
        let reader = bench.log();
        let caught = followers
            .catch_up_folded(reader.as_ref(), bench.folds())
            .expect("the projections catch up");
        assert_eq!(
            caught.back,
            [run(1)],
            "event {n}: the place at which the log held it before brings its group back"
        );
        bench.folds().unfold(&caught.back).expect("the rows go");
        let mut twin = followers_in_place();
        twin.catch_up(reader.as_ref()).expect("the twin catches up");
        let differs = followers.differs(&twin);
        assert!(
            differs.is_empty(),
            "event {n}: {}",
            crate::log::follow::Unequal::Projections(differs)
        );
    }
}

/// Design 2.2: a report whose envelope names no run, agent or session of a folded group, and only
/// the event that it is about, brings the group back through the event that the log holds of that
/// id, where no row holds the key of the event, as in rows that an older build wrote.
#[test]
fn a_report_about_an_event_of_a_folded_session_brings_its_group_back() {
    let (mut bench, mut followers) = folded_play(7);
    let reader = bench.log();
    let held = bench
        .folds()
        .found(&Key::Run(run(1)))
        .expect("the key reads");
    let group = bench
        .folds()
        .group(run(1))
        .expect("the group reads")
        .expect("the group is folded");
    let rewritten = Folded {
        group,
        mark: mark("build-1"),
        at: Position::new(reader.store(), held[0].change, held[0].check),
        rows: Vec::new(),
    };
    bench
        .folds()
        .fold(&[rewritten])
        .expect("the group is written again");
    assert_eq!(
        bench.folds().found(&Key::Event(id(3, 1))).expect("reads"),
        [],
        "no row holds the key of the event"
    );
    let about: Uuid = id(3, 1);
    bench.push(vec![event_with(
        8,
        at(1, 13),
        None,
        None,
        "toy.report",
        &format!(r#"{{"about":"{about}"}}"#),
    )]);
    let caught = followers
        .catch_up_folded(reader.as_ref(), bench.folds())
        .expect("the projections catch up");
    assert_eq!(
        caught.back,
        [run(1)],
        "the event that it is about names the group"
    );
    bench.folds().unfold(&caught.back).expect("the rows go");
    same_as_never_folded(&followers, &bench, "after a report brought a group back");
}

/// T90: the fold goes group by group, and a group whose answers fail stands and blocks no other.
/// The next fold tries it again.
#[test]
fn a_group_whose_answers_fail_blocks_no_other() {
    let clock = SimulatedClock::new(Timestamp::MIN);
    let mut store = MemoryStore::new(StoreId::new(
        draw(&clock, &SeededEntropy::new(8)).expect("a seeded draw"),
    ));
    store.append(play()).expect("the store in memory appends");
    let mut followers = followers(true);
    followers
        .catch_up(&store.reader())
        .expect("the projections catch up");
    let (mut folds, mut folding) = (MemoryFolds::default(), folding());
    let failing_one = |followers: &Followers, group: &Group| {
        if group.run == run(1) {
            Err(StoreError::new("the answers of run 1 fail"))
        } else {
            answers(followers, group)
        }
    };
    let Folds { folded, failed } = followers
        .fold(
            &SimulatedClock::new(at(2, 12)),
            &mut folding,
            &mark("build-1"),
            &store.reader(),
            &mut folds,
            failing_one,
        )
        .expect("the fold writes");
    assert_eq!(folded, [run(2)], "the other group folds");
    assert_eq!(
        failed.iter().map(|(run, _)| *run).collect::<Vec<_>>(),
        [run(1)]
    );
    assert!(
        holds(&followers, 1),
        "the group whose answers failed stands"
    );
    assert!(!holds(&followers, 2));
    let again = followers
        .fold(
            &SimulatedClock::new(at(2, 13)),
            &mut folding,
            &mark("build-1"),
            &store.reader(),
            &mut folds,
            answers,
        )
        .expect("the fold writes");
    assert_eq!(again.folded, [run(1)], "the next fold tries it again");
}

/// A group of which a parted projection holds a run or a session stands, and a bring-back of it
/// gives no projection its events again.
#[test]
fn a_group_that_stands_is_not_brought_back_again() {
    let (bench, mut followers) = folded_play(9);
    let reader = bench.log();
    let mut group = Group::of(run(3));
    group.sessions.insert(session(3));
    let before = followers.get::<Tally>().cloned();
    followers
        .bring_back(reader.as_ref(), &group)
        .expect("the call reads");
    assert_eq!(
        followers.get::<Tally>().cloned(),
        before,
        "no event is given twice"
    );
}

/// A report about the event `about`, whose envelope names nothing.
fn report(n: u64, when: Timestamp, about: Uuid) -> String {
    event_with(
        n,
        when,
        None,
        None,
        "toy.report",
        &format!(r#"{{"about":"{about}"}}"#),
    )
}

/// A group in memory whose rows stayed is never brought back again, whatever brings it into
/// memory and whatever key then finds its rows: a restart, which rebuilds every projection and
/// lists every folded group, then a report about one of its events or the key of that event given
/// to `back`; and a rebuild of one parted projection, which rebuilds them all, then the report.
/// Each lists the group, for its rows to go, and gives no projection an event twice.
#[test]
fn a_group_in_memory_whose_rows_stayed_takes_none_of_its_events_again() {
    for way in [
        "restart, then a report",
        "rebuild_one, then a report",
        "restart, then back",
    ] {
        let (mut bench, mut followers) = folded_play(10);
        let reader = bench.log();
        if way.starts_with("restart") {
            followers = self::followers(true);
            let caught = followers
                .catch_up_folded(reader.as_ref(), bench.folds())
                .expect("the projections catch up");
            assert_eq!(
                caught.back,
                [run(1)],
                "{way}: a rebuild from the whole log lists every folded group"
            );
        } else {
            followers
                .rebuild_one("seen", reader.as_ref())
                .expect("the projections rebuild");
        }
        assert!(holds(&followers, 1), "{way}: the group is in memory");
        let back = if way.ends_with("back") {
            followers
                .back(reader.as_ref(), bench.folds(), &[Key::Event(id(3, 1))])
                .expect("the key reads")
        } else {
            bench.push(vec![report(8, at(1, 13), id(3, 1))]);
            followers
                .catch_up_folded(reader.as_ref(), bench.folds())
                .expect("the projections catch up")
                .back
        };
        assert_eq!(
            back,
            [run(1)],
            "{way}: the group is listed for its rows to go"
        );
        same_as_never_folded(&followers, &bench, way);
    }
}

/// What the stand-in of the golden logs holds of a session.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Track {
    pub(crate) events: BTreeSet<Uuid>,
    last: Option<Timestamp>,
    ended: bool,
    runs: BTreeSet<RunId>,
    agents: BTreeSet<AgentId>,
}

/// A parted stand-in for the golden logs, whose runs seldom end: it holds each session by the
/// events that name it, and names a group for each session that ended, named by the run of the
/// session's id and holding the agents that its events name, so two sessions of one agent share a
/// key. While it holds a session, it holds the runs and the agents that its events name.
/// A report names the event that it is about (`about`).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Sessions(pub(crate) BTreeMap<SessionId, Track>);

/// The run that names the group of a session.
fn named(session: SessionId) -> RunId {
    session
        .to_string()
        .parse()
        .expect("the id of a session reads as the id of a run")
}

impl Projection for Sessions {
    fn name(&self) -> &'static str {
        "sessions"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, event: &Stored) {
        let stated = &event.stated;
        let Some(session) = stated.session else {
            return;
        };
        let track = self.0.entry(session).or_default();
        track.events.insert(event.event.id());
        track.last = track.last.max(stated.at);
        track.ended |= stated
            .kind
            .as_ref()
            .is_some_and(|kind| kind.as_str() == "session.ended");
        track.runs.extend(stated.run);
        track.agents.extend(stated.agent);
    }

    fn reset(&mut self) {
        self.0.clear();
    }
}

impl Parted for Sessions {
    fn ended(&self, before: Timestamp) -> Vec<Group> {
        self.0
            .iter()
            .filter(|(_, track)| track.ended && track.last.is_some_and(|last| last < before))
            .map(|(session, track)| {
                let mut group = Group::of(named(*session));
                group.sessions.insert(*session);
                group.agents.clone_from(&track.agents);
                group
            })
            .collect()
    }

    /// The groups of the sessions given, and of no other.
    fn ended_among(&self, keys: &BTreeSet<Key>, before: Timestamp) -> Vec<Group> {
        let mut groups = self.ended(before);
        groups.retain(|group| {
            let mut of = group.sessions.iter().map(|session| Key::Session(*session));
            keys.contains(&Key::Run(group.run)) || of.any(|key| keys.contains(&key))
        });
        groups
    }

    fn forget(&mut self, group: &Group) {
        self.0
            .retain(|session, _| !group.sessions.contains(session));
    }

    fn holds(&self, key: &Key) -> bool {
        match key {
            Key::Session(session) => self.0.contains_key(session),
            Key::Run(run) => self
                .0
                .iter()
                .any(|(session, track)| named(*session) == *run || track.runs.contains(run)),
            Key::Agent(agent) => self.0.values().any(|track| track.agents.contains(agent)),
            _ => false,
        }
    }

    fn names(&self, event: &Stored) -> Vec<Key> {
        data_of(event, "about")
            .and_then(|id| Uuid::try_parse(&id).ok())
            .map(Key::Event)
            .into_iter()
            .collect()
    }
}

/// The stand-ins of the golden logs: two parted, one of which counts, and one that is not.
pub(crate) fn sessions_followers() -> Followers {
    let mut followers = Followers::new();
    followers.add_parted(Sessions::default()).expect("one name");
    followers.add_parted(Tally::default()).expect("one name");
    followers.add(Count::default()).expect("one name");
    followers
}

/// The answers of a group of the golden logs: a row of the family `sessions` for each session,
/// with what both parted stand-ins hold of it.
pub(crate) fn session_answers(
    followers: &Followers,
    group: &Group,
) -> Result<Vec<Row>, StoreError> {
    let sessions = followers
        .get::<Sessions>()
        .expect("the stand-in is followed");
    let tally = followers.get::<Tally>().expect("the tally is followed");
    Ok(group
        .sessions
        .iter()
        .map(|session| {
            let track = sessions.0.get(session);
            let place = Place {
                at: track.and_then(|track| track.last),
                id: Uuid::from_bytes(*session.as_bytes()),
            };
            let mut row = Row::new("sessions", Key::Session(*session).text(), place);
            row.session = Some(*session);
            row.data = Some(format!("{track:?} {:?}", tally.0.get(session)));
            row
        })
        .collect())
}

/// Every golden log of the repository, by the name of its folder: the kit's, and the mock's.
pub(crate) fn golden_logs() -> Vec<(String, Vec<String>)> {
    let mut logs = Vec::new();
    for place in [hive_testkit::golden::logs(), hive_testkit::mock_api::logs()] {
        let mut folders: Vec<std::path::PathBuf> = std::fs::read_dir(&place)
            .unwrap_or_else(|why| panic!("the folder {} reads: {why}", place.display()))
            .map(|entry| entry.expect("an entry of the folder").path())
            .collect();
        folders.sort();
        for folder in folders {
            let log = hive_testkit::golden::format::GoldenLog::read(&folder)
                .unwrap_or_else(|why| panic!("the log {} reads: {why}", folder.display()));
            let name = folder
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
            logs.push((name, log.texts));
        }
    }
    logs
}

/// The hold of the tests on the golden logs, ten minutes: their sessions are of minutes and hours.
pub(crate) fn short_hold() -> Folding {
    Folding::new(
        Duration::from_millis(600_000).expect("a duration"),
        Duration::from_millis(EVERY_MS).expect("a duration"),
    )
}

/// The latest time that a text of a log states.
pub(crate) fn latest(texts: &[String]) -> Timestamp {
    texts
        .iter()
        .filter_map(|text| {
            let text: serde_json::Value = serde_json::from_str(text).ok()?;
            serde_json::from_value(text.get("at")?.clone()).ok()
        })
        .max()
        .expect("a log states its times")
}

/// FIX A of the re-check, over every golden log: the sessions that ended fold, the daemon
/// restarts and rebuilds every projection while their rows stay, and a report about an event of
/// each folded group comes. No projection takes an event twice, each group is listed for its rows
/// to go, and the projections equal those that never folded.
#[test]
fn every_golden_log_restarted_takes_a_report_about_each_folded_group_once() {
    let mut reported = 0;
    for (n, (name, texts)) in golden_logs().into_iter().enumerate() {
        let clock = SimulatedClock::new(Timestamp::MIN);
        let store = MemoryStore::new(StoreId::new(
            draw(&clock, &SeededEntropy::new(200 + n as u64)).expect("a seeded draw"),
        ));
        let mut bench = (store, MemoryFolds::default());
        bench.push(texts.clone());
        let reader = bench.log();
        let mut followers = sessions_followers();
        followers
            .catch_up_folded(reader.as_ref(), bench.folds())
            .expect("the projections catch up");
        let now = latest(&texts);
        let folds = followers
            .fold(
                &SimulatedClock::new(now),
                &mut short_hold(),
                &mark("build-1"),
                reader.as_ref(),
                bench.folds(),
                session_answers,
            )
            .expect("the fold writes");
        assert_eq!(folds.failed.len(), 0, "{name}");
        let mut followers = sessions_followers();
        followers
            .catch_up_folded(reader.as_ref(), bench.folds())
            .expect("the projections catch up");
        let mut reports = Vec::new();
        for (nth, run) in folds.folded.iter().enumerate() {
            let group = bench
                .folds()
                .group(*run)
                .expect("the rows read")
                .expect("a folded group holds its keys");
            let session = *group.sessions.first().expect("a group of a session");
            let page = reader
                .read(&Scope::Session(session), None, NonZeroUsize::MIN)
                .expect("the log reads");
            let about = page.entries[0].event().expect("an event").event.id();
            reports.push(report(1_000 + nth as u64, now, about));
        }
        reported += reports.len();
        bench.push(reports);
        let caught = followers
            .catch_up_folded(reader.as_ref(), bench.folds())
            .expect("the projections catch up");
        // The run, the agent and the session of the event that a report is about find its group,
        // and may find with it the group of a later report that holds one of them, so the order of
        // the list need not be that of the fold.
        let (mut listed, mut folded) = (caught.back.clone(), folds.folded.clone());
        listed.sort();
        folded.sort();
        assert_eq!(listed, folded, "{name}: each group is listed once");
        let mut twin = sessions_followers();
        twin.catch_up(reader.as_ref()).expect("the twin catches up");
        let differs = followers.differs(&twin);
        assert!(
            differs.is_empty(),
            "{name}: {}",
            crate::log::follow::Unequal::Projections(differs)
        );
    }
    assert!(
        reported >= 60,
        "the golden logs fold their sessions: {reported}"
    );
}

/// What the stand-in of a lineage holds of a session.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Line {
    events: BTreeSet<Uuid>,
    after: Option<Uuid>,
    joined: BTreeSet<SessionId>,
}

/// A parted stand-in whose keys lean on what memory holds, as the lineage of the tree's sessions
/// does. An event of a session may state the event that the lineage of the session continues
/// (`after`), as the report of a session that comes before its start states the session that it
/// resumes. The start of a session (`toy.started`) joins it to each session up its lineage that
/// memory holds, and names the event of each step of that lineage that memory knows: so a start
/// whose own group folded names nothing of its lineage until that group is back. It names no
/// group, and holds each session by the events that name it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Lineage(BTreeMap<SessionId, Line>);

impl Lineage {
    /// The steps up the lineage of a session that memory knows: the event of each step, and the
    /// session that holds it where memory holds one. A lineage that comes round to a session met
    /// before ends there.
    fn up(&self, session: SessionId) -> Vec<(Uuid, Option<SessionId>)> {
        let (mut steps, mut met) = (Vec::new(), BTreeSet::from([session]));
        let mut next = self.0.get(&session).and_then(|line| line.after);
        while let Some(event) = next {
            let holder = self
                .0
                .iter()
                .find(|(_, line)| line.events.contains(&event))
                .map(|(held, _)| *held);
            steps.push((event, holder));
            next = holder
                .filter(|held| met.insert(*held))
                .and_then(|held| self.0.get(&held))
                .and_then(|line| line.after);
        }
        steps
    }
}

/// Whether an event is the start of a session of the stand-ins.
fn starts(event: &Stored) -> bool {
    event
        .stated
        .kind
        .as_ref()
        .is_some_and(|kind| kind.as_str() == "toy.started")
}

impl Projection for Lineage {
    fn name(&self) -> &'static str {
        "lineage"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, event: &Stored) {
        let Some(session) = event.stated.session else {
            return;
        };
        let line = self.0.entry(session).or_default();
        line.events.insert(event.event.id());
        if let Some(after) = data_of(event, "after").and_then(|id| Uuid::try_parse(&id).ok()) {
            line.after = Some(after);
        }
        if starts(event) {
            for (_, holder) in self.up(session) {
                if let Some(holder) = holder.filter(|holder| *holder != session)
                    && let Some(line) = self.0.get_mut(&holder)
                {
                    line.joined.insert(session);
                }
            }
        }
    }

    fn reset(&mut self) {
        self.0.clear();
    }
}

impl Parted for Lineage {
    fn forget(&mut self, group: &Group) {
        self.0
            .retain(|session, _| !group.sessions.contains(session));
    }

    fn holds(&self, key: &Key) -> bool {
        matches!(key, Key::Session(session) if self.0.contains_key(session))
    }

    fn names(&self, event: &Stored) -> Vec<Key> {
        match event.stated.session {
            Some(session) if starts(event) => self
                .up(session)
                .into_iter()
                .map(|(event, _)| Key::Event(event))
                .collect(),
            _ => Vec::new(),
        }
    }
}

/// The projections of [`followers`], parted, with the stand-in of a lineage.
pub(crate) fn lineage_followers() -> Followers {
    let mut followers = followers(true);
    followers.add_parted(Lineage::default()).expect("one name");
    followers
}

/// The answers of [`answers`], with a row of the family `lineage` for each session of the group,
/// with what the stand-in of a lineage holds of it.
pub(crate) fn lineage_answers(
    followers: &Followers,
    group: &Group,
) -> Result<Vec<Row>, StoreError> {
    let lineage = followers
        .get::<Lineage>()
        .expect("the stand-in is followed");
    let mut rows = answers(followers, group)?;
    rows.extend(group.sessions.iter().map(|session| {
        let place = Place {
            at: None,
            id: Uuid::from_bytes(*session.as_bytes()),
        };
        let mut row = Row::new("lineage", Key::Session(*session).text(), place);
        row.session = Some(*session);
        row.data = Some(format!("{:?}", lineage.0.get(session)));
        row
    }));
    Ok(rows)
}

/// A bench in memory, with a store of its own for each seed.
fn bench_of(seed: u64) -> (MemoryStore, MemoryFolds) {
    let clock = SimulatedClock::new(Timestamp::MIN);
    let store = MemoryStore::new(StoreId::new(
        draw(&clock, &SeededEntropy::new(seed)).expect("a seeded draw"),
    ));
    (store, MemoryFolds::default())
}

/// The projections kept up and those of a twin that `make` gives, which never folds, differ in
/// nothing.
fn same_as_twin(followers: &Followers, bench: &dyn Bench, make: fn() -> Followers, note: &str) {
    let mut twin = make();
    twin.catch_up(bench.log().as_ref())
        .expect("the twin catches up");
    let differs = followers.differs(&twin);
    assert!(
        differs.is_empty(),
        "{note}: {}",
        crate::log::follow::Unequal::Projections(differs)
    );
}

/// The text of the data of an event that continues the lineage of the event `after`.
fn after(event: Uuid) -> String {
    format!(r#"{{"after":"{event}"}}"#)
}

/// The log of a lineage across two groups: session 1 of run 1, and session 2 of run 2, whose
/// report states that its lineage continues the first event of session 1, and both runs end on
/// day 0. Where `round`, the report of session 1 states that its lineage continues the first
/// event of session 2 as well, so that the two groups name each other.
pub(crate) fn lineage_log(round: bool) -> Vec<String> {
    let (r1, r2, s1, s2) = (
        Some(run(1)),
        Some(run(2)),
        Some(session(1)),
        Some(session(2)),
    );
    let mut texts = vec![
        event(1, at(0, 10), r1, s1, "toy.step"),
        event(2, at(0, 11), r1, None, "toy.ended"),
        event(3, at(0, 12), r2, s2, "toy.step"),
        event_with(4, at(0, 12), r2, s2, "toy.report", &after(id(3, 1))),
        event(5, at(0, 13), r2, None, "toy.ended"),
    ];
    if round {
        texts.push(event_with(
            6,
            at(0, 10),
            r1,
            s1,
            "toy.report",
            &after(id(3, 3)),
        ));
    }
    texts
}

/// The bench of [`lineage_log`], with the projections of a lineage caught up and both groups
/// folded at the change past day 0.
fn lineage_folded(seed: u64, round: bool) -> ((MemoryStore, MemoryFolds), Followers) {
    let mut bench = bench_of(seed);
    bench.push(lineage_log(round));
    let reader = bench.log();
    let mut followers = lineage_followers();
    followers
        .catch_up_folded(reader.as_ref(), bench.folds())
        .expect("the projections catch up");
    let folded = fold_at(&mut followers, &mut bench, &mut folding(), at(1, 14));
    assert_eq!(folded, [run(1), run(2)], "both groups fold");
    (bench, followers)
}

/// The open case of #602, on the stand-ins: the report of a session states its lineage and folds
/// together with its run, and the start of the session comes late, with no hub that passes a key.
/// Memory knows the lineage only once the start's own group is back, so the net reads the keys of
/// the start again and brings back the group that the lineage waits on, before the start is
/// applied: the start joins the session of its lineage as in a twin that never folds.
#[test]
fn a_late_start_whose_report_folded_brings_back_the_group_that_its_lineage_waits_on() {
    let (mut bench, mut followers) = lineage_folded(11, false);
    let reader = bench.log();
    bench.push(vec![event(
        7,
        at(1, 15),
        None,
        Some(session(2)),
        "toy.started",
    )]);
    let caught = followers
        .catch_up_folded(reader.as_ref(), bench.folds())
        .expect("the projections catch up");
    assert_eq!(
        caught.back,
        [run(2), run(1)],
        "the start brings back its own group, and then the group of its lineage"
    );
    let joined = followers
        .get::<Lineage>()
        .and_then(|lineage| lineage.0.get(&session(1)))
        .map(|line| line.joined.clone());
    assert_eq!(joined, Some(BTreeSet::from([session(2)])));
    same_as_twin(&followers, &bench, lineage_followers, "after a late start");
}

/// Two groups whose lineages name each other: the rounds of the net end once no group comes
/// back, with each group brought back once, and the projections equal a twin that never folds.
#[test]
fn the_rounds_of_the_net_end_on_two_groups_that_name_each_other() {
    let (mut bench, mut followers) = lineage_folded(12, true);
    let reader = bench.log();
    bench.push(vec![event(
        7,
        at(1, 15),
        None,
        Some(session(1)),
        "toy.started",
    )]);
    let caught = followers
        .catch_up_folded(reader.as_ref(), bench.folds())
        .expect("the projections catch up");
    assert_eq!(caught.back, [run(1), run(2)], "each group comes back once");
    same_as_twin(
        &followers,
        &bench,
        lineage_followers,
        "after a round of two",
    );
}

/// A group in memory whose rows stayed, which a later round of the net finds through a key that
/// only memory knows, is never brought back again: the first late event brings the group of
/// session 1 back and its rows stay, then a start of session 2 brings its own group back and, in
/// the next round, finds the group of session 1 by its lineage. The group is listed for its rows
/// to go, and no projection is given its events twice.
#[test]
fn a_round_of_the_net_never_brings_a_group_back_twice() {
    let (mut bench, mut followers) = lineage_folded(13, false);
    let reader = bench.log();
    bench.push(vec![event(
        7,
        at(1, 15),
        None,
        Some(session(1)),
        "toy.step",
    )]);
    let caught = followers
        .catch_up_folded(reader.as_ref(), bench.folds())
        .expect("the projections catch up");
    assert_eq!(caught.back, [run(1)], "the rows of the group stay");
    bench.push(vec![event(
        8,
        at(1, 16),
        None,
        Some(session(2)),
        "toy.started",
    )]);
    let caught = followers
        .catch_up_folded(reader.as_ref(), bench.folds())
        .expect("the projections catch up");
    assert_eq!(
        caught.back,
        [run(2), run(1)],
        "the group in memory is listed, for its rows to go"
    );
    same_as_twin(
        &followers,
        &bench,
        lineage_followers,
        "after the second round",
    );
}

/// The stand-ins of the golden logs, with the stand-in of a lineage.
fn golden_lineage_followers() -> Followers {
    let mut followers = sessions_followers();
    followers.add_parted(Lineage::default()).expect("one name");
    followers
}

/// Over every golden log: a report of each session states that its lineage continues the first
/// event of the next session of the log, round to the first, so the lineages make one ring. The
/// sessions that ended fold, and a late start of the session of the first folded group comes with
/// no hub. Each round of the net learns the next step of the ring from the group that came back,
/// every folded group comes back once, and the projections equal a twin that never folds.
#[test]
fn every_golden_log_with_its_lineages_in_a_ring_comes_back_whole_for_one_late_start() {
    let (mut folded_at_all, mut logs, mut rings) = (0, 0, 0);
    for (n, (name, texts)) in golden_logs().into_iter().enumerate() {
        let mut bench = bench_of(300 + n as u64);
        bench.push(texts.clone());
        let reader = bench.log();
        let mut firsts: Vec<(SessionId, Uuid, Timestamp)> = Vec::new();
        let mut after_at: Option<crate::contract::Position> = None;
        loop {
            let page = reader
                .read(&Scope::All, after_at.as_ref(), NonZeroUsize::MIN)
                .expect("the log reads");
            for event in page
                .entries
                .iter()
                .filter_map(crate::contract::Entry::event)
            {
                if let (Some(session), Some(when)) = (event.stated.session, event.stated.at)
                    && !firsts.iter().any(|(held, _, _)| *held == session)
                {
                    firsts.push((session, event.event.id(), when));
                }
            }
            after_at = page.until.or(after_at);
            if !page.more {
                break;
            }
        }
        if firsts.len() < 2 {
            continue;
        }
        logs += 1;
        let reports = firsts
            .iter()
            .enumerate()
            .map(|(nth, (session, _, when))| {
                let (_, next, _) = firsts[(nth + 1) % firsts.len()];
                event_with(
                    10_000 + nth as u64,
                    *when,
                    None,
                    Some(*session),
                    "toy.report",
                    &after(next),
                )
            })
            .collect();
        bench.push(reports);
        let mut followers = golden_lineage_followers();
        followers
            .catch_up_folded(reader.as_ref(), bench.folds())
            .expect("the projections catch up");
        let now = latest(&texts);
        let folds = followers
            .fold(
                &SimulatedClock::new(now),
                &mut short_hold(),
                &mark("build-1"),
                reader.as_ref(),
                bench.folds(),
                session_answers,
            )
            .expect("the fold writes");
        assert_eq!(folds.failed.len(), 0, "{name}");
        let Some(first) = folds.folded.first() else {
            continue;
        };
        folded_at_all += folds.folded.len();
        let group = bench
            .folds()
            .group(*first)
            .expect("the rows read")
            .expect("a folded group holds its keys");
        let session = *group.sessions.first().expect("a group of a session");
        bench.push(vec![event(20_000, now, None, Some(session), "toy.started")]);
        let caught = followers
            .catch_up_folded(reader.as_ref(), bench.folds())
            .expect("the projections catch up");
        let mut back = caught.back.clone();
        back.sort();
        back.dedup();
        assert_eq!(
            back.len(),
            caught.back.len(),
            "{name}: no group comes back twice"
        );
        let mut expected = folds.folded.clone();
        expected.sort();
        assert_eq!(back, expected, "{name}: every folded group comes back");
        rings += usize::from(back.len() > 1);
        same_as_twin(&followers, &bench, golden_lineage_followers, &name);
    }
    assert!(
        logs >= 6 && rings >= 3 && folded_at_all >= 60,
        "the golden logs hold rings: {logs} logs, {rings} brought back in more than one group, \
         {folded_at_all} groups folded"
    );
}
