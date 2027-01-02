//! An event that comes again with another text, over the inbox: what it then holds is what a
//! rebuild from the start gives, in place for what a session does many times a day, and by the
//! events of its group for the rest, whether the group stood or was folded, and never by a read of
//! the whole log where the group is known.

use core::cell::Cell;
use core::num::NonZeroUsize;
use std::collections::{BTreeMap, BTreeSet};

use hive_core::clock::SimulatedClock;
use hive_core::id::ProjectId;
use hive_core::name::RunName;
use hive_core::time::Duration;
use hive_store::contract::{
    Counts, Difference, Earlier, Page, Position, Projection, ReadError, Reader, Reads, Scope,
    StoreError, Stored,
};
use hive_store::log::fold::{Before, Folding, Group, Key, Mark, MemoryFolds, Parted};
use hive_store::log::follow::Followers;
use hive_store::projections::tree::Tree;
use proptest::prelude::*;
use uuid::Uuid;

use super::confirmed::{confirmed, elsewhere, lapsed, own, taken_out};
use super::ends::{finished, of_worker, resumed};
use super::exposed::{HANDLE, caught, handle, in_a_result, passed, raised_for};
use super::fold::{answered_at, ended, started};
use super::gone_on::goes_on;
use super::streamed::by_stream;
use super::*;
use crate::inbox::confirm::given;
use crate::inbox::record::READS;

/// The kinds of a confirmation of the standing rules and of a lapse, which stand at the installation.
const OF_RULES: [&str; 2] = ["needs_you.rules_confirmed", "needs_you.rules_lapsed"];

/// Where an event that comes again is taken.
const AGAIN: &str = "takes_again and step_back in crates/hive-orch/src/inbox/record.rs";

/// The run `n` of the log.
fn run(n: u8) -> RunId {
    RunId::new(at(0), random(2, n))
}

/// What the envelope of an event names.
type Named = (Option<RunId>, Option<AgentId>, Option<SessionId>);

/// A projection that names the groups by the envelopes of the events alone and takes every event
/// that comes again in place, as the tree is to. It keeps a record of a run that a session folded
/// from as a part.
#[derive(Clone, Default, PartialEq, Debug)]
struct Links {
    events: BTreeMap<Uuid, Named>,
    left: BTreeSet<RunId>,
}

impl Projection for Links {
    fn name(&self) -> &'static str {
        "links"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, event: &Stored) {
        let of = &event.stated;
        (self.events).insert(event.event.id(), (of.run, of.agent, of.session));
    }

    fn replace(&mut self, event: &Stored) -> bool {
        self.apply(event);
        true
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

impl Parted for Links {
    fn forget(&mut self, group: &Group) {
        let left = &mut self.left;
        self.events.retain(|_, (run, _, session)| {
            let of_session = session.is_some_and(|session| group.sessions.contains(&session));
            let of_run = run.is_some_and(|run| group.runs.contains(&run));
            if of_session && !of_run {
                left.extend(*run);
            }
            !of_session && !of_run
        });
        self.left.retain(|run| !group.runs.contains(run));
    }

    fn holds(&self, key: &Key) -> bool {
        (self.events.values()).any(|(run, _, session)| match key {
            Key::Run(key) => *run == Some(*key),
            Key::Session(key) => *session == Some(*key),
            _ => false,
        })
    }

    fn record(&self, group: &Group) -> Option<String> {
        (!self.left.is_disjoint(&group.runs)).then(|| "a session of it folded".to_owned())
    }

    fn standing(&self, key: &Key) -> Option<Group> {
        let mut group = Group::of(run(1));
        group.runs.clear();
        match key {
            Key::Run(run) => group.runs.insert(*run),
            Key::Session(session) => group.sessions.insert(*session),
            _ => return None,
        };
        loop {
            let before = group.clone();
            for (run, agent, session) in self.events.values() {
                if run.is_some_and(|run| group.runs.contains(&run))
                    || agent.is_some_and(|agent| group.agents.contains(&agent))
                    || session.is_some_and(|session| group.sessions.contains(&session))
                {
                    group.runs.extend(*run);
                    group.agents.extend(*agent);
                    group.sessions.extend(*session);
                }
            }
            if group == before {
                break;
            }
        }
        group.run = *group.runs.first()?;
        Some(group)
    }
}

/// What a reader gave: the reads from the start of the whole log, the pages and the events.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
struct Gave {
    passes: usize,
    pages: usize,
    events: usize,
}

/// A reader that counts what it gives.
struct Counted<'a, R> {
    reader: &'a R,
    gave: Cell<Gave>,
}

impl<R: Reader + Sync> Reader for Counted<'_, R> {
    fn store(&self) -> StoreId {
        self.reader.store()
    }

    fn read(
        &self,
        scope: &Scope,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        let page = self.reader.read(scope, after, limit)?;
        let Gave {
            passes,
            pages,
            events,
        } = self.gave.get();
        self.gave.set(Gave {
            passes: passes + usize::from(*scope == Scope::All && after.is_none()),
            pages: pages + 1,
            events: events + page.entries.len(),
        });
        Ok(page)
    }

    fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError> {
        self.reader.get(id)
    }

    fn earlier(&self, id: Uuid, before: u64) -> Result<Vec<Earlier>, StoreError> {
        self.reader.earlier(id, before)
    }

    fn difference(&self, id: Uuid) -> Result<Option<Difference>, StoreError> {
        self.reader.difference(id)
    }

    fn counts(&self) -> Result<Counts, StoreError> {
        self.reader.counts()
    }

    fn run_named(&self, project: ProjectId, name: &RunName) -> Result<Option<RunId>, StoreError> {
        self.reader.run_named(project, name)
    }
}

/// The inbox beside the tree or beside the stand-in that names whole groups.
fn followers(named: bool) -> Followers {
    let mut followers = Followers::new();
    if named {
        followers.add_parted(Links::default()).expect("one name");
    } else {
        followers.add_parted(Tree::default()).expect("one name");
    }
    followers.add_parted(Inbox::new()).expect("one name");
    followers
}

/// The log of the tests: the life of two runs, with the log of the order of arrival over their sessions, an item that
/// both sessions raise, answered in one of them, in the other and at the installation, and an item of the
/// installation about a request of the first session. In the second session its own agent and a worker each ask what
/// nobody decides, before the worker ends and the session goes on and ends. Hive goes on with the first session once
/// more, its process asks, and an end is taken back. At the end the person confirms the standing rules twice on this
/// node, with a lapse from the first time, and once on another one.
fn events() -> Vec<Value> {
    let mut texts = started(0, 1);
    texts.extend(started(0, 2));
    texts.extend(a_log());
    let done = || json!({"kind": "done"});
    texts.push(raised(7, 7, At::Session(1), done(), None));
    texts.push(raised(8, 7, At::Session(2), done(), None));
    texts.push(answered_at(9, 7, At::Session(2)));
    texts.push(answered_at(10, 7, At::Installation));
    texts.push(requested(9, 9, (1, 1), Some("call-9"), "Bash"));
    let request = request_id(9, 9, 1, Some("call-9"));
    let about = json!({"kind": "permission", "request": request});
    texts.push(raised(10, 8, At::Installation, about, None));
    texts.push(requested(10, 10, (2, 3), Some("call-10"), "Bash"));
    let of_the_worker = requested(10, 11, (2, 3), Some("call-11"), "Bash");
    texts.push(of_worker(&of_the_worker, 2, "a1"));
    texts.push(finished(11, 2, "a1"));
    // A secret that has its item in the one session, and has none in the other.
    let secret = handle(HANDLE);
    texts.push(in_a_result(10, 70, 1, &secret));
    texts.push(raised_for(10, 71, 1, &secret));
    let typed = passed(10, 72, At::Turn(2, 3), "typed_prompt", Some(&secret));
    texts.push(typed);
    let ran = json!({"kind": "stored"});
    texts.push(caught((10, 73), (2, 3), &ran, "replaced", &secret));
    texts.push(turn_ended(11, (2, 3)));
    texts.push(resumed(11, 2));
    // Hive goes on with the first session, so the request in it that nobody decided has ended.
    texts.push(goes_on(12, 90, &person()));
    // Its process asks, and its end is taken back.
    let asks = requested(13, 12, (1, 6), Some("call-12"), "Bash");
    texts.push(by_stream(&asks));
    texts.push(session_ended(14, 1));
    texts.push(goes_on(15, 91, &Value::Null));
    texts.extend(ended(11, 2));
    texts.extend([
        confirmed(12, 60),
        lapsed(13, 61, event_id(12, 60), &["tests"], taken_out()),
        confirmed(14, 62),
        elsewhere(&confirmed(15, 63)),
    ]);
    texts
        .iter()
        .map(|text| serde_json::from_str(text).expect("JSON"))
        .collect()
}

/// A text of an event of the log with a time and a source, so that it takes the place of a text at
/// a later time or from a source that comes after.
fn at_time(event: &Value, millis: i64, source: &str) -> Value {
    let mut event = event.clone();
    let at = Timestamp::from_unix_millis(at(30).unix_millis() + millis).expect("a time");
    event["at"] = json!(at);
    event["source"] = json!(source);
    event
}

/// The text at a run alone: at no agent, no session and no turn of it.
fn alone(event: &Value, run: &Value) -> Value {
    let mut event = event.clone();
    event["run"] = run.clone();
    for part in ["agent", "session", "turn"] {
        event[part] = Value::Null;
    }
    event
}

/// The runs of the two sessions of the log.
fn runs(events: &[Value]) -> [Value; 2] {
    let mut runs: Vec<Value> = Vec::new();
    for run in events.iter().map(|event| &event["run"]) {
        if !run.is_null() && !runs.contains(run) {
            runs.push(run.clone());
        }
    }
    runs.try_into().expect("the log holds two runs")
}

/// Holds what is kept up equal to a rebuild from the start that then forgot the folded groups.
fn as_rebuilt(kept: &Followers, away: &[&Group], store: &MemoryStore, when: &str) {
    let mut rebuilt = followers(true);
    rebuilt
        .rebuild(&store.reader())
        .expect("the store in memory reads");
    for group in away {
        rebuilt.forget_group(group);
    }
    assert_eq!(
        kept.get::<Inbox>(),
        rebuilt.get::<Inbox>(),
        "{when}: an event that comes again left what a rebuild does not give: look at {AGAIN}"
    );
}

/// The event with what the next event of another kind of the log says, at the place of that one.
fn of_another_kind(events: &[Value], of: usize) -> Value {
    let mut text = events[of].clone();
    let mut others = events.iter().skip(of + 1).chain(&events[..of]);
    let other = (others.find(|other| other["kind"] != text["kind"])).expect("the log holds kinds");
    for part in [
        "kind", "version", "data", "actor", "run", "agent", "session", "turn",
    ] {
        text[part] = other[part].clone();
    }
    text
}

/// The log of these tests holds each kind that the inbox reads, and an inbox that steps back from
/// every group of it holds nothing any more, so a table that a new kind fills is taken back too.
#[test]
fn nothing_is_left_of_the_groups_that_the_inbox_steps_back_from() {
    let events = events();
    for kind in READS {
        let held = events.iter().any(|event| event["kind"] == *kind);
        assert!(held, "no event of the log of these tests is a {kind}");
    }
    // An event at no run is of no group.
    let of_runs = events.iter().filter(|event| !event["run"].is_null());
    let mut store = store();
    store
        .append(of_runs.map(Value::to_string).collect())
        .expect("the log is appended");
    let mut kept = followers(true);
    kept.catch_up(&store.reader())
        .expect("the store in memory reads");
    let mut inbox = kept.get::<Inbox>().expect("the inbox").clone();
    let (mut both, second) = (group(1), group(2));
    both.runs.extend(second.runs);
    both.agents.extend(second.agents);
    both.sessions.extend(second.sessions);
    assert_ne!(inbox, Inbox::new());
    assert!(inbox.step_back(&both, &BTreeSet::new()), "look at {AGAIN}");
    assert_eq!(inbox, Inbox::new(), "look at {AGAIN}");
}

/// An item raised at a run alone is taken back with the run, and with it each way that it was put off
/// or closed at the run: a deferral, a withdrawal, an expiry and an answer.
#[test]
fn what_closed_an_item_at_a_run_alone_is_taken_back_with_the_run() {
    let at_run = |text: String| {
        alone(&serde_json::from_str(&text).expect("JSON"), &json!(run(1))).to_string()
    };
    let raise = at_run(raised(1, 1, At::Session(1), question(), None));
    let after = [
        ("a deferral", deferred(2, 1, 90, 77)),
        ("a withdrawal", withdrawn(2, 1, event_id(1, 1))),
        ("an expiry", expired(2, 1)),
        ("an answer", answered(2, 1, person(), 0)),
    ];
    for (what, text) in after {
        let mut inbox = inbox_of(&[raise.clone(), at_run(text)]);
        assert_ne!(inbox, Inbox::new());
        assert!(
            inbox.step_back(&group(1), &BTreeSet::new()),
            "{what}: look at {AGAIN}"
        );
        assert_eq!(inbox, Inbox::new(), "{what} stays: look at {AGAIN}");
    }
}

/// Each event of the log comes again earlier, from another source, with the data of another event
/// of its kind, at the place of another event and at each run alone, one after the other, and leaves
/// what a rebuild gives each time. What a session does many times a day is taken in place, and so are the
/// confirmations of the rules and their lapses.
#[test]
fn each_event_that_comes_again_leaves_what_a_rebuild_gives() {
    for named in [true, false] {
        each_event_comes_again(named);
    }
}

fn each_event_comes_again(named: bool) {
    let events = events();
    let mut store = store();
    store
        .append(events.iter().map(Value::to_string).collect())
        .expect("the log is appended");
    let mut kept = followers(named);
    kept.catch_up(&store.reader())
        .expect("the store in memory reads");
    let daily = [
        "tool.called",
        "turn.started",
        "turn.ended",
        "permission.requested",
        "permission.decided",
        "permission.reported",
        "session.ended",
        "session.launched",
        OF_RULES[0],
        OF_RULES[1],
        "session.resumed",
        "agent.finished",
    ];
    let [first, second] = runs(&events);
    let mut taken = BTreeSet::new();
    for (of, event) in events.iter().enumerate() {
        let kind = event["kind"].as_str().expect("a kind");
        let like = |same: &dyn Fn(&Value) -> bool| {
            events
                .iter()
                .skip(of + 1)
                .chain(&events[..of])
                .find(|other| same(other))
                .cloned()
        };
        let mut data = event.clone();
        if let Some(other) = like(&|other| other["kind"] == event["kind"]) {
            data["data"] = other["data"].clone();
        }
        let mut place = event.clone();
        if let Some(other) =
            like(&|other| other["kind"] == event["kind"] && other["session"] != event["session"])
        {
            for part in ["run", "agent", "session", "turn"] {
                place[part] = other[part].clone();
            }
        }
        let mut unread = event.clone();
        unread["data"]["later"] = json!(1);
        let forms = [
            event.clone(),
            data.clone(),
            place,
            alone(event, &first),
            alone(event, &second),
            alone(&data, &second),
            of_another_kind(&events, of),
            unread,
            event.clone(),
        ];
        for (step, form) in forms.iter().enumerate() {
            let step = i64::try_from(step).expect("few forms");
            let text = at_time(form, -40 * 60_000 - step, "hive");
            store
                .append(vec![text.to_string()])
                .expect("the text is appended");
            if step == 0 && daily.contains(&kind) {
                let event = store
                    .reader()
                    .get(text["id"].as_str().expect("an id").parse().expect("an id"))
                    .expect("the store in memory reads")
                    .expect("the event is held");
                let mut alone = kept.get::<Inbox>().expect("the inbox is followed").clone();
                let same = Before::new(BTreeSet::new(), None);
                let known = kind != "permission.decided" || !text["data"]["harness_id"].is_null();
                assert_eq!(
                    alone.takes_again(&event, &same),
                    known,
                    "{text}: look at {AGAIN}"
                );
                taken.insert(kind.to_owned());
            }
            kept.catch_up(&store.reader())
                .expect("the store in memory reads");
            as_rebuilt(&kept, &[], &store, &format!("the form {step} of {event}"));
        }
    }
    assert_eq!(
        taken.len(),
        daily.len(),
        "the log holds each kind of a day: {taken:?}"
    );
}

/// A report comes again as one on a request, with a body and with none, as one on a decision and as
/// one on another request, after each other: what waits is what a rebuild gives, and a text that is
/// on what the text before it was on reads nothing but itself.
#[test]
fn a_report_that_comes_again_is_taken_in_place_where_it_is_on_the_same() {
    let request = |n: u8| request_id(1, n, 1, Some(&format!("call-{n}")));
    let mut log = started(0, 1);
    log.push(turn_started(1, (1, 1)));
    for n in [1, 2] {
        let call = format!("call-{n}");
        log.push(called(1, n, (1, 1), Some(&call), "Bash"));
        log.push(requested(1, n, (1, 1), Some(&call), "Bash"));
    }
    log.push(reported(1, request(1), (1, 1)));
    let report: Value = serde_json::from_str(log.last().expect("a report")).expect("JSON");
    let on = |about: EventId, on: Value| json!({"about": about, "on": on});
    let body = || json!({"kind": "requested", "asked": BODY});
    let none = || json!({"kind": "requested", "asked": null});
    let decided = || json!({"kind": "decided", "scope": null});
    let forms = [
        (on(request(1), body()), true),
        (on(request(1), none()), true),
        (on(request(1), decided()), false),
        (on(request(1), decided()), true),
        (on(request(1), body()), true),
        (on(request(2), body()), false),
        (on(request(2), none()), true),
    ];
    let mut store = store();
    store.append(log).expect("the log is appended");
    let reader = store.reader();
    let mut kept = followers(true);
    kept.catch_up(&reader).expect("the store in memory reads");
    for (step, (data, in_place)) in (0_i64..).zip(forms) {
        let mut text = report.clone();
        text["data"] = data;
        store
            .append(vec![
                at_time(&text, -40 * 60_000 - step, "hive").to_string(),
            ])
            .expect("the text is appended");
        let counted = Counted {
            reader: &reader,
            gave: Cell::default(),
        };
        kept.catch_up(&counted).expect("the store in memory reads");
        as_rebuilt(
            &kept,
            &[],
            &store,
            &format!("the form {step} of the report"),
        );
        assert_eq!(
            counted.gave.get().events == 1,
            in_place,
            "{text}: look at {AGAIN}"
        );
    }
}

/// The run `n` with its agent and its session.
fn group(n: u8) -> Group {
    let mut group = Group::of(run(n));
    (group.agents).insert(AgentId::new(at(0), random(7, n)));
    group.sessions.insert(session(n));
    group
}

/// Folds groups that the test names, and gives the rows of their keys.
fn fold(kept: &mut Followers, rows: &mut MemoryFolds, reader: &dyn Reader, groups: &[Group]) {
    let hour = Duration::from_millis(3_600_000).expect("an hour");
    let folds = kept
        .fold_given(
            &SimulatedClock::new(at(10_000)),
            &mut Folding::new(hour, hour),
            (&Mark::of("build-1", "prices", "utc", &[], &[0; 32]), reader),
            rows,
            groups.to_vec(),
            |_, _| Ok(Vec::new()),
        )
        .expect("the fold writes");
    assert_eq!(folds.folded.len(), groups.len());
}

/// Holds the inbox equal to one of a rebuild that folded the same groups, after the end of a fold
/// of each, at which what was kept apart and no longer waits goes.
fn as_refolded(kept: &mut Followers, away: &[Group], store: &MemoryStore, when: &str) {
    let reader = store.reader();
    let mut rebuilt = followers(true);
    rebuilt.rebuild(&reader).expect("the store in memory reads");
    fold(&mut rebuilt, &mut MemoryFolds::default(), &reader, away);
    fold(kept, &mut MemoryFolds::default(), &reader, &[]);
    assert_eq!(
        kept.get::<Inbox>(),
        rebuilt.get::<Inbox>(),
        "{when}: an event that comes again left what a rebuild that folds does not give: look at \
         {AGAIN}"
    );
}

/// The second texts of an event of the log for the tests of the fold: itself, at the place of the
/// next event of its kind in another session, at each run alone, of another kind and unread.
fn second_texts(events: &[Value], of: usize) -> Vec<Value> {
    let event = &events[of];
    let mut place = event.clone();
    let mut others = events.iter().skip(of + 1).chain(&events[..of]);
    if let Some(other) =
        others.find(|other| other["kind"] == event["kind"] && other["session"] != event["session"])
    {
        for part in ["run", "agent", "session", "turn"] {
            place[part] = other[part].clone();
        }
    }
    let mut unread = event.clone();
    unread["data"]["later"] = json!(1);
    let [first, second] = runs(events);
    vec![
        event.clone(),
        place,
        alone(event, &first),
        alone(event, &second),
        of_another_kind(events, of),
        unread,
    ]
}

/// Each event of the log comes again over an inbox of which a run is folded, with an item that
/// waits kept apart: what is then held is what a rebuild that folded the same gives, whether the
/// event brought the group back or left it folded.
#[test]
fn an_event_that_comes_again_beside_a_folded_group_leaves_what_a_rebuild_gives() {
    // An event that joins the two sessions, as an item that both raise, would fold them as one.
    let events: Vec<Value> = (events().into_iter())
        .filter(|event| {
            event["data"]["item"] != json!(item(7)) && event["data"]["id"] != json!(item(7))
        })
        .collect();
    let log: Vec<String> = events.iter().map(Value::to_string).collect();
    let (mut came_back, mut stayed) = (0, 0);
    for folded in [1, 2] {
        for of in 0..events.len() {
            for (form, text) in second_texts(&events, of).iter().enumerate() {
                let mut store = store();
                store.append(log.clone()).expect("the log is appended");
                let reader = store.reader();
                let (mut kept, mut rows) = (followers(true), MemoryFolds::default());
                kept.catch_up(&reader).expect("the store in memory reads");
                let away = [group(folded)];
                fold(&mut kept, &mut rows, &reader, &away);
                store
                    .append(vec![at_time(text, -40 * 60_000, "hive").to_string()])
                    .expect("the text is appended");
                let caught = kept
                    .catch_up_folded(&reader, &rows)
                    .expect("the store in memory reads");
                let back = caught.back.contains(&run(folded));
                let when = format!(
                    "the form {form} of {}, run {folded}, back: {back}",
                    events[of]
                );
                as_refolded(&mut kept, if back { &[] } else { &away }, &store, &when);
                came_back += usize::from(back);
                stayed += usize::from(!back);
            }
        }
    }
    assert!(came_back > 0 && stayed > 0, "both ways are walked");
}

/// An event at the session `s` of the run 1, as a durable agent has more than one.
fn in_run_1(text: &str, s: u8) -> String {
    let mut text: Value = serde_json::from_str(text).expect("JSON");
    text["session"] = json!(session(s));
    text["run"] = json!(run(1));
    text["agent"] = json!(AgentId::new(at(0), random(7, 1)));
    text.to_string()
}

/// The session 3 of a durable agent folded as a part and left an item that waits, and one that an
/// answer at the run alone closed; the session 1 of the same run stands. An event of what stands
/// comes again: the group of what stands is taken again, the item of the part waits as before, and
/// what is held is what a rebuild that folded the part gives. Where the answer itself comes again,
/// the item that it closed may wait again, so the whole log is read.
#[test]
fn an_item_of_a_folded_part_waits_on_where_the_rest_is_taken_again() {
    let mut texts = started(0, 1);
    texts.push(in_run_1(&raised(1, 1, At::Session(3), question(), None), 3));
    texts.push(in_run_1(&raised(2, 2, At::Session(3), question(), None), 3));
    let mut answer: Value = serde_json::from_str(&answered(3, 2, person(), 0)).expect("JSON");
    answer["run"] = json!(run(1));
    texts.push(answer.to_string());
    texts.push(in_run_1(&session_ended(4, 3), 3));
    texts.push(raised(5, 4, At::Session(1), question(), None));
    texts.push(turn_started(6, (1, 1)));
    let mut part = Group::of(RunId::derived(session(3)));
    part.runs.clear();
    part.sessions.insert(session(3));
    let count = texts.len();
    let mut unread = answer.clone();
    unread["data"]["later"] = json!(1);
    let of = |at: usize| serde_json::from_str::<Value>(&texts[at]).expect("JSON");
    let mut raise = of(count - 2);
    let forms = [
        (raise.clone(), 0),
        (
            {
                raise["data"]["later"] = json!(1);
                raise
            },
            0,
        ),
        (answer, 1),
        (unread, 1),
    ];
    for (form, (text, passes)) in forms.into_iter().enumerate() {
        let mut store = store();
        store.append(texts.clone()).expect("the log is appended");
        let reader = store.reader();
        let (mut kept, mut rows) = (followers(true), MemoryFolds::default());
        kept.catch_up(&reader).expect("the store in memory reads");
        fold(&mut kept, &mut rows, &reader, core::slice::from_ref(&part));
        store
            .append(vec![at_time(&text, -40 * 60_000, "hive").to_string()])
            .expect("the text is appended");
        let counted = Counted {
            reader: &reader,
            gave: Cell::default(),
        };
        let caught = kept
            .catch_up_folded(&counted, &rows)
            .expect("the store in memory reads");
        assert_eq!(caught.back, [], "the form {form}: the part stays folded");
        assert_eq!(
            counted.gave.get().passes,
            passes,
            "the form {form}: look at {AGAIN}"
        );
        let inbox = kept.get::<Inbox>().expect("the inbox is followed");
        let waiting: Vec<NeedsYouId> = (inbox.waiting().iter())
            .map(|entry| entry.raised.id)
            .collect();
        assert!(
            waiting.contains(&item(1)),
            "the form {form}: look at {AGAIN}"
        );
        let when = format!("the form {form} beside a folded part");
        as_refolded(&mut kept, core::slice::from_ref(&part), &store, &when);
    }
}

/// What two groups say of one request or one turn is held by both, so a group that would take away
/// what the other said is left to the whole log: where a session reports on the request of another,
/// where two sessions name one turn, where the end of a worker names a session of another run, and where
/// an item raised at a run alone is about the request of a session of another run. An item raised at a
/// run alone about a request that nobody holds goes with its run, and so does what it was about.
#[test]
fn a_request_of_two_groups_is_left_to_the_whole_log() {
    let request = request_id(1, 1, 1, Some("call-1"));
    let asks = json!({"kind": "permission", "request": request});
    let at_a_run = |n: u8| -> Value {
        let raise = raised(2, 1, At::Session(n), asks.clone(), None);
        alone(&serde_json::from_str(&raise).expect("JSON"), &json!(run(n)))
    };
    let read = |text: String| -> Value { serde_json::from_str(&text).expect("JSON") };
    let asked = read(requested(1, 1, (1, 1), Some("call-1"), "Bash"));
    let call = |s: u8, call: &str| read(called(1, s, (s, 1), Some(call), "Bash"));
    let asked_in_the_other = read(requested(1, 2, (2, 1), Some("call-2"), "Bash"));
    let mut of_another_run = read(finished(2, 2, "w2"));
    of_another_run["run"] = json!(run(1));
    let cases = [
        (
            "a report",
            vec![asked.clone(), read(reported(2, request, (2, 2)))],
            1,
        ),
        ("a turn", vec![call(1, "call-1"), call(2, "call-2")], 1),
        ("the end of a worker", vec![of_another_run.clone()], 1),
        (
            "a session of such a worker",
            vec![asked_in_the_other, of_another_run],
            1,
        ),
        ("a raise", vec![at_a_run(2), asked], 1),
        ("a raise of no request", vec![at_a_run(1)], 0),
    ];
    for (case, texts, passes) in cases {
        let mut store = store();
        let mut log = [started(0, 1), started(0, 2)].concat();
        log.extend(texts.iter().map(Value::to_string));
        store.append(log).expect("the log is appended");
        let reader = store.reader();
        let mut kept = followers(true);
        kept.catch_up(&reader).expect("the store in memory reads");
        let mut unread = texts[0].clone();
        unread["data"]["later"] = json!(1);
        store
            .append(vec![at_time(&unread, -40 * 60_000, "hive").to_string()])
            .expect("the text is appended");
        let counted = Counted {
            reader: &reader,
            gave: Cell::default(),
        };
        kept.catch_up(&counted).expect("the store in memory reads");
        assert_eq!(counted.gave.get().passes, passes, "{case}: look at {AGAIN}");
        as_rebuilt(&kept, &[], &store, case);
    }
}

/// The end of a turn, of a worker or of a session that comes again at a time before a request ends it no more,
/// and the inbox takes it in place: the request waits as in a rebuild. One that an item is about needs no
/// second item.
#[test]
fn an_end_that_comes_again_before_a_request_ends_it_no_more() {
    let own = requested(2, 1, (1, 1), Some("call-1"), "Bash");
    let of_the_worker = of_worker(&own, 1, "w1");
    let request = request_id(2, 1, 1, Some("call-1"));
    let about = json!({"kind": "permission", "request": request});
    let given = [
        raised(2, 1, At::Turn(1, 1), about, None),
        answered(2, 1, person(), 0),
    ];
    let ends = [
        ("a turn", &own, turn_ended(3, (1, 1))),
        ("a worker", &of_the_worker, finished(3, 1, "w1")),
        ("a session", &own, session_ended(3, 1)),
    ];
    // With no item about it, with an item, and with an item that was answered.
    let with_and_without =
        |(case, asked, end)| [0, 1, 2].map(|of| (case, asked, end, &given[..of]));
    let ends = ends.iter().map(|(case, asked, end)| (*case, *asked, end));
    for (case, asked, end, of) in ends.flat_map(with_and_without) {
        let mut store = store();
        let mut log = started(0, 1);
        log.push(asked.clone());
        log.extend(of.iter().cloned());
        log.push(end.clone());
        store.append(log).expect("the log is appended");
        let reader = store.reader();
        let mut kept = followers(true);
        kept.catch_up(&reader).expect("the store in memory reads");
        let waits = |kept: &Followers| {
            let inbox = kept.get::<Inbox>().expect("the inbox is followed");
            (inbox.unasked().len(), inbox.answered().len())
        };
        assert_eq!(waits(&kept), (0, 0), "the premise: {case} ended");
        let mut end: Value = serde_json::from_str(end).expect("JSON");
        end["at"] = json!(at(1));
        store
            .append(vec![end.to_string()])
            .expect("the text is appended");
        let counted = Counted {
            reader: &reader,
            gave: Cell::default(),
        };
        kept.catch_up(&counted).expect("the store in memory reads");
        assert_eq!(counted.gave.get().passes, 0, "{case}: look at {AGAIN}");
        let stands = (usize::from(of.is_empty()), usize::from(of.len() == 2));
        assert_eq!(waits(&kept), stands, "Inbox::reopen: {case}, with {of:?}");
        as_rebuilt(&kept, &[], &store, case);
    }
}

/// An event that comes again costs a session's own events at most, the same to the page and the
/// event over a short log and over one of five hundred events more, and never a read from the start
/// of the log. What a session does many times a day costs the page of the catch-up alone.
#[test]
fn the_reads_of_an_event_that_comes_again_do_not_grow_with_the_log() {
    // The log of one life, where no session names what another holds.
    let request = request_id(1, 1, 1, Some("call-1"));
    let asks = json!({"kind": "permission", "request": request});
    let mut log = started(0, 1);
    log.extend([
        launched(0, 1),
        turn_started(1, (1, 1)),
        called(1, 1, (1, 1), Some("call-1"), "Bash"),
        requested(1, 1, (1, 1), Some("call-1"), "Bash"),
        reported(1, request, (1, 1)),
        raised(1, 1, At::Turn(1, 1), asks, Some(9)),
        answered_at(2, 1, At::Session(1)),
        decided(2, 1, (1, 1), Some("call-1"), "allow"),
        turn_ended(4, (1, 1)),
        confirmed(5, 60),
        lapsed(6, 61, event_id(5, 60), &["tests"], taken_out()),
    ]);
    log.extend(ended(8, 1));
    let events: Vec<Value> = (log.iter())
        .map(|text| serde_json::from_str(text).expect("JSON"))
        .collect();
    let gave = |text: &Value, more: usize| {
        let mut store = store();
        let mut texts = log.clone();
        texts.extend(started(0, 9));
        texts.extend((0..more).map(|n| called(3, 9, (9, 9), Some(&format!("filler-{n}")), "Bash")));
        store.append(texts).expect("the log is appended");
        let reader = store.reader();
        let mut kept = followers(true);
        kept.catch_up(&reader).expect("the store in memory reads");
        store
            .append(vec![at_time(text, -40 * 60_000, "hive").to_string()])
            .expect("the text is appended");
        let counted = Counted {
            reader: &reader,
            gave: Cell::default(),
        };
        kept.catch_up(&counted).expect("the store in memory reads");
        as_rebuilt(&kept, &[], &store, &text.to_string());
        counted.gave.get()
    };
    let by_the_group = ["needs_you.raised", "needs_you.answered"];
    for event in &events {
        let mut unread = event.clone();
        unread["data"]["later"] = json!(1);
        for (form, text) in [event, &unread].into_iter().enumerate() {
            let (short, long) = (gave(text, 0), gave(text, 500));
            assert_eq!((short, long.passes), (long, 0), "{text}: look at {AGAIN}");
            let kind = event["kind"].as_str().expect("a kind");
            if OF_RULES.contains(&kind) || form == 0 && !by_the_group.contains(&kind) {
                assert_eq!((long.pages, long.events), (1, 1), "{text}: look at {AGAIN}");
            }
        }
    }
}

/// A confirmation of the standing rules that comes again counts as its last text says it: at another time, on
/// another node, or not at all where this build does not read it, as one of a later version or one at a run,
/// which then holds back every confirmation before it. So does a lapse. What the person confirmed after it
/// stands as before.
#[test]
fn a_confirmation_that_comes_again_counts_as_its_last_text_says() {
    let (first, second) = (event_id(12, 60), event_id(14, 62));
    let log = [
        confirmed(12, 60),
        lapsed(13, 61, first, &["tests"], taken_out()),
        confirmed(14, 62),
        lapsed(15, 63, second, &["later"], taken_out()),
    ];
    let with = |of: usize, minute: i64, part: &str, value: Value| {
        let mut text: Value = serde_json::from_str(&log[of]).expect("JSON");
        text["at"] = json!(at(minute));
        text[part] = value;
        text
    };
    let moved = |minute: i64| with(2, minute, "at", json!(at(minute)));
    let other = NodeId::new(at(0), random(1, 2));
    let another = json!({"confirmation": second, "project": null, "rules": ["tests"],
        "because": taken_out()});
    // Each with the confirmation that then stands on this node, the rule that lapsed from it, and the time
    // after which a new one counts there.
    let (of_first, of_second) = (Some((first, "tests")), Some((second, "later")));
    let cases = [
        ("before the first", moved(11), of_first, 12),
        ("earlier, and still the last", moved(13), of_second, 13),
        (
            "on another node",
            with(2, 13, "node", json!(other)),
            of_first,
            12,
        ),
        (
            "in a later version",
            with(2, 13, "version", json!(2)),
            None,
            13,
        ),
        (
            "the first one in a later version",
            with(0, 11, "version", json!(2)),
            of_second,
            14,
        ),
        ("at a run", with(2, 13, "run", json!(run(1))), None, 13),
        (
            "a lapse of another rule",
            with(3, 14, "data", another),
            Some((second, "tests")),
            14,
        ),
    ];
    for (what, text, stands, counts) in cases {
        let mut store = store();
        store.append(log.to_vec()).expect("the log is appended");
        let mut kept = followers(true);
        kept.catch_up(&store.reader())
            .expect("the store in memory reads");
        store
            .append(vec![text.to_string()])
            .expect("the text is appended");
        let reader = store.reader();
        let counted = Counted {
            reader: &reader,
            gave: Cell::default(),
        };
        kept.catch_up(&counted).expect("the store in memory reads");
        assert_eq!(counted.gave.get().events, 1, "{what}: look at {AGAIN}");
        as_rebuilt(&kept, &[], &store, what);
        let inbox = kept.get::<Inbox>().expect("the inbox is followed");
        let last = inbox.confirmed(own()).map(|last| {
            let lapsed: Vec<String> = (last.lapsed.keys()).map(ToString::to_string).collect();
            (last.event, lapsed.join(" "))
        });
        let stands = stands.map(|(event, rule)| (event, rule.to_owned()));
        assert_eq!(last, stands, "{what}");
        let after = given::Counts::After(at(counts));
        assert_eq!(inbox.confirmation_counts(own()), after, "{what}");
    }
}

proptest! {
    /// Drawn texts of a few confirmations and lapses, over two nodes and beside a session whose events come
    /// again as well: each with what another one of them says, at another time, on another node, in a later
    /// version, from another source, at a run or of another kind. After each batch what is kept up is what a
    /// rebuild gives.
    #[test]
    fn drawn_texts_of_the_confirmations_leave_what_a_rebuild_gives(
        drawn in proptest::collection::vec(
            (0..7_usize, 0..7_usize, 0..90_i64, any::<bool>(), 0..12_u8),
            1..60,
        ),
        size in 1..5_usize,
        named in any::<bool>(),
    ) {
        let texts = [
            confirmed(12, 60),
            confirmed(12, 62),
            confirmed(12, 64),
            lapsed(13, 61, event_id(12, 60), &["tests"], taken_out()),
            lapsed(13, 63, event_id(12, 62), &["tests", "later"], taken_out()),
            raised(7, 7, At::Session(1), json!({"kind": "done"}), None),
            called(3, 9, (1, 1), Some("call-9"), "Bash"),
        ];
        let of = |at: usize| serde_json::from_str::<Value>(&texts[at]).expect("JSON");
        let mut store = store();
        let mut kept = followers(named);
        store.append(started(0, 1)).expect("the log is appended");
        let texts: Vec<String> = (drawn.iter().enumerate())
            .map(|(step, (id, says, second, there, form))| {
                let mut text = of(*id);
                let other = of(*says);
                let of_rules = |text: &Value| OF_RULES.contains(&text["kind"].as_str().expect("a kind"));
                if other["kind"] == text["kind"] || *form == 0 {
                    let parts = ["kind", "data", "actor", "run", "agent", "session", "turn"];
                    for part in parts {
                        text[part] = other[part].clone();
                    }
                }
                if *there && of_rules(&text) {
                    text["node"] = json!(NodeId::new(at(0), random(1, 2)));
                }
                match form {
                    1 => text["version"] = json!(2),
                    2 => text = alone(&text, &json!(run(1))),
                    _ => {}
                }
                let step = i64::try_from(step).expect("few texts");
                let source = if *form == 3 { "hook" } else { "hive" };
                at_time(&text, (second - 3 * step) * 1_000, source).to_string()
            })
            .collect();
        for (batch, texts) in texts.chunks(size).enumerate() {
            store.append(texts.to_vec()).expect("the texts are appended");
            kept.catch_up(&store.reader()).expect("the store in memory reads");
            as_rebuilt(&kept, &[], &store, &format!("after the batch {batch}"));
        }
    }

    /// Drawn texts of the events of the log, most of them of a few ids, come in drawn batches, and
    /// after each batch what is kept up is what a rebuild gives.
    #[test]
    fn drawn_texts_leave_what_a_rebuild_gives(
        from in 0..64_usize,
        drawn in proptest::collection::vec(
            (0..8_usize, proptest::option::weighted(0.15, 0..64_usize), proptest::option::weighted(0.15, 0..64_usize), 0..60_i64, any::<bool>(), proptest::bool::weighted(0.15)),
            1..50,
        ),
        size in 1..5_usize,
        whole in any::<bool>(),
        named in any::<bool>(),
    ) {
        let events = events();
        let get = |at: usize| &events[at % events.len()];
        let runs = runs(&events);
        let mut store = store();
        let mut kept = followers(named);
        if whole {
            store.append(events.iter().map(Value::to_string).collect()).expect("the log is appended");
            kept.catch_up(&store.reader()).expect("the store in memory reads");
        }
        let texts: Vec<String> = drawn
            .iter()
            .enumerate()
            .map(|(step, (of, says, place, second, hook, at_a_run))| {
                let mut text = get(from + of).clone();
                for (other, parts) in [(says, &["kind", "version", "data"][..]), (place, &["run", "agent", "session", "turn"][..])] {
                    for part in parts {
                        if let Some(other) = other {
                            text[*part] = get(*other)[*part].clone();
                        }
                    }
                }
                if *at_a_run {
                    let run = &runs[of % 2];
                    text = alone(&text, run);
                }
                let millis = (second - 2 * i64::try_from(step).expect("few texts")) * 1_000;
                at_time(&text, millis, if *hook { "hook" } else { "hive" }).to_string()
            })
            .collect();
        for (batch, texts) in texts.chunks(size).enumerate() {
            store.append(texts.to_vec()).expect("the texts are appended");
            kept.catch_up(&store.reader()).expect("the store in memory reads");
            as_rebuilt(&kept, &[], &store, &format!("after the batch {batch}"));
        }
    }
}
