//! What an event that comes again leaves in the projections of the daemon, and what it costs. The
//! hook and the stream of a launch, the telemetry and the transcript of a session give the same
//! events, so the store puts one text of an id in place of another at each call of a tool. Every
//! projection that the daemon follows is then what a rebuild from the start gives, and so are the
//! five that the writer keeps for itself. Those that take such an event in place or by its group
//! read no more of the log for it than that group: nothing but the event, for what a session does
//! many times a day.

use core::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroUsize;

use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::event::{Event, EventId, Keying, ReadEvent, ReportKey};
use hive_core::id::{
    AgentId, ExternalId, NodeId, ProjectId, RANDOM_BYTES, RunId, SessionId, TurnId,
};
use hive_core::name::RunName;
use hive_core::time::Timestamp;
use hive_store::contract::{
    Counts, Difference, Earlier, Entry, MemoryStore, Page, Position, Projection as _, ReadError,
    Reader, Scope, Store as _, StoreError, StoreId, Stored, Writer as _,
};
use hive_store::log::follow::Followers;
use hive_testkit::mock_api::golden::GoldenLog;
use proptest::prelude::*;
use serde_json::{Value, json};
use uuid::Uuid;

use super::{
    Activity, Cost, Decisions, Inbox, Limits, Outstanding, Recorded, ShadowLedger, Tasks, Time,
    Tree, Unended, Zone, follow_five, followed, no_prices, settled,
};
use crate::daemon::placing::accepted::AcceptedLosses;
use crate::daemon::placing::budgets::Told;
use crate::daemon::placing::kept::Moved;

/// Where an event that comes again is taken.
const AGAIN: &str = "crates/hive-store/src/log/follow/again.rs, and takes_again and step_back of the projection that differs";

/// A text as JSON.
fn value(text: &str) -> Value {
    serde_json::from_str(text).expect("a text of the log is JSON")
}

/// The time that a text states, moved by some milliseconds.
fn moved(at: &Value, millis: i64) -> Value {
    let at: Timestamp = (at.as_str().and_then(|at| at.parse().ok())).expect("a text states a time");
    let at = Timestamp::from_unix_millis(at.unix_millis() + millis).expect("a time");
    json!(at.to_string())
}

/// Gives a text what another says of some of its parts.
fn with(text: &Value, other: &Value, parts: &[&str]) -> Value {
    let mut text = text.clone();
    for part in parts {
        text[*part] = other[*part].clone();
    }
    text
}

/// What the kind of an event says.
const SAID: [&str; 3] = ["kind", "version", "data"];

/// Where an event is.
const TREE: [&str; 4] = ["run", "agent", "session", "turn"];

/// The forms of a second text of the event at `of`: the same, a few milliseconds earlier; from
/// another source; of another node; with the data of another event of its kind; of another kind;
/// of another session; of a run alone; of no run; as at first; and in a version that this build
/// does not read. Each states an earlier time than the one before, or a source or a version that
/// comes first, so that it takes the place of the text before it.
fn forms(texts: &[Value], of: usize) -> Vec<(&'static str, Value)> {
    let own = &texts[of];
    let next = |found: &dyn Fn(&Value) -> bool| {
        let after = texts.iter().skip(of + 1).chain(texts.iter().take(of));
        after.clone().find(|text| found(text))
    };
    let mut forms = vec![("a few milliseconds earlier", own.clone())];
    if own["source"] != "hive" {
        let mut text = own.clone();
        text["source"] = json!("hive");
        forms.push(("from Hive", text));
    }
    let mut node = own.clone();
    node["node"] = json!(NodeId::new(Timestamp::MIN, [77; RANDOM_BYTES]).to_string());
    forms.push(("of another node", node));
    if let Some(other) = next(&|text| text["kind"] == own["kind"] && text["data"] != own["data"]) {
        forms.push((
            "with the data of another event",
            with(own, other, &["version", "data"]),
        ));
    }
    if let Some(other) = next(&|text| text["kind"] != own["kind"]) {
        forms.push(("of another kind", with(own, other, &SAID)));
    }
    if let Some(other) = next(&|text| {
        text["session"] != own["session"] && !text["session"].is_null() && text["turn"].is_null()
    }) {
        forms.push(("of another session", with(own, other, &TREE)));
    }
    let mut alone = own.clone();
    (TREE[1..].iter()).for_each(|part| alone[*part] = Value::Null);
    forms.push(("of a run alone", alone.clone()));
    alone["run"] = Value::Null;
    forms.push(("of no run", alone));
    forms.push(("as at first", own.clone()));
    let mut unread = own.clone();
    unread["version"] = json!(1_000);
    forms.push(("in a later version", unread));
    let source = if own["source"] == "hive" { 0 } else { 1 };
    for (step, (_, text)) in forms.iter_mut().enumerate() {
        text["at"] = moved(&text["at"], -1 - i64::try_from(step).expect("few forms"));
        if step > source {
            text["source"] = json!("hive");
        }
    }
    forms
}

/// What a reader gave: the reads from the start of the whole log, those of a run or a session, and
/// the pages of all of them.
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
struct Read {
    passes: usize,
    of_a_group: usize,
    pages: usize,
    events: usize,
}

/// A reader that counts what it gives.
struct Counted<'a, R: Reader + Sync> {
    reader: &'a R,
    read: Cell<Read>,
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
        let mut read = self.read.get();
        read.passes += usize::from(*scope == Scope::All && after.is_none());
        read.of_a_group += usize::from(*scope != Scope::All && after.is_none());
        read.pages += 1;
        read.events += page.entries.len();
        self.read.set(read);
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

/// The golden logs, the short ones first, and how many of them are short: a long one gives the kinds
/// that no log before it holds.
const LOGS: [&str; 9] = [
    "permission",
    "cache",
    "ep-8-plan",
    "findings",
    "nightly-import",
    "project-moved",
    "forty",
    "export-214",
    "ep-7",
];
const SHORT: usize = 6;

/// A new store in memory.
fn store() -> MemoryStore {
    let clock = SimulatedClock::new(Timestamp::MIN);
    let made = draw(&clock, &SeededEntropy::new(7)).expect("a seeded source never fails");
    MemoryStore::new(StoreId::new(made))
}

/// The projections of the daemon.
fn projections() -> Followers {
    followed("UTC", None, &AcceptedLosses::default())
}

/// Those of them that take an event that comes again in place or by its group in every form of the
/// tests here. The ledger of shadow mode and the inbox leave a few forms that no adapter writes to
/// a pass over the log, and the timers and the runs analysed read kinds that come once.
fn frugal() -> Followers {
    let mut followers = Followers::new();
    (followers.add_parted(Tree::default()))
        .and_then(|()| followers.add_parted(Activity::default()))
        .and_then(|()| followers.add_parted(Decisions::default()))
        .and_then(|()| followers.add_parted(Cost::new(no_prices(), Zone::utc())))
        .and_then(|()| followers.add_parted(Time::default()))
        .and_then(|()| followers.add_parted(Limits::default()))
        .and_then(|()| followers.add(Tasks::default()))
        .and_then(|()| followers.add(Recorded::default()))
        .and_then(|()| followers.add_parted(Outstanding::default()))
        .and_then(|()| followers.add_parted(Unended::default()))
        .expect("each projection is added once");
    followers
}

/// Holds the projections equal to a rebuild from the start of the log, each settled as the hub
/// settles them.
fn as_rebuilt(
    kept: &Followers,
    make: fn() -> Followers,
    reader: &dyn Reader,
    when: &dyn Fn() -> String,
) {
    let mut rebuilt = make();
    rebuilt.rebuild(reader).expect("the store in memory reads");
    settled(&rebuilt);
    let mut differs = kept.differs(&rebuilt);
    // The marks of the sums say what came since these were brought up, and a rebuild marks all.
    differs.retain(|one| one.name != Moved::default().name());
    assert!(
        differs.is_empty(),
        "{}: an event that comes again left what a rebuild does not give: look at {AGAIN}: {:?}",
        when(),
        differs
            .iter()
            .map(|differs| differs.name)
            .collect::<Vec<_>>()
    );
}

/// The five projections that the writer keeps, which follow the log apart from those of the hub.
#[derive(Default, PartialEq)]
struct Five {
    tree: Tree,
    open: Outstanding,
    ledger: ShadowLedger,
    inbox: Inbox,
    told: Told,
    at: Option<Position>,
}

impl Five {
    /// Follows the log as the view of the writer does, and says whether the five were built from
    /// the whole of it.
    fn follow(&mut self, reader: &dyn Reader) -> bool {
        let (tree, open) = (&mut self.tree, &mut self.open);
        let five = (
            tree,
            open,
            &mut self.ledger,
            &mut self.inbox,
            &mut self.told,
        );
        let reached = follow_five(five, reader, self.at.as_ref()).expect("the store reads");
        self.at = reached.at;
        reached.rebuilt
    }

    /// Whether the five are what the projections of the hub hold.
    fn is_that_of(&self, kept: &Followers) -> bool {
        Some(&self.tree) == kept.get::<Tree>()
            && Some(&self.open) == kept.get::<Outstanding>()
            && Some(&self.ledger) == kept.get::<ShadowLedger>()
            && Some(&self.inbox) == kept.get::<Inbox>()
            && Some(&self.told) == kept.get::<Told>()
    }
}

/// What a session does many times a day, which costs no read of its group.
const DAILY: [&str; 6] = [
    "tool.called",
    "tool.finished",
    "turn.started",
    "permission.decided",
    "permission.requested",
    "model_request.completed",
];

/// Events of every kind of the golden logs come again in every form, one after the other, and leave
/// every projection of the daemon as a rebuild does, those of the view of the writer among them.
/// For those of [`frugal`] no form reads the whole log but one after which a text of the event
/// named neither a run nor a session, and an event of a day that comes again from another source
/// reads nothing but itself. The others share one pass at most.
#[test]
fn an_event_of_a_golden_log_that_comes_again_leaves_what_a_rebuild_gives() {
    let mut came = 0;
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for (number, name) in LOGS.into_iter().enumerate() {
        let log = GoldenLog::read(&hive_testkit::golden::logs().join(name)).expect("a golden log");
        let mut store = store();
        store
            .append(log.texts.clone())
            .expect("the store in memory appends");
        let reader = store.reader();
        // The log holds some events twice, as a hook and the telemetry gave them: the text that the
        // store holds of each is the one that comes again.
        let texts: Vec<Value> = (reader.read(&Scope::All, None, NonZeroUsize::MAX))
            .expect("the store in memory reads")
            .entries
            .iter()
            .filter_map(Entry::event)
            .map(|event| value(event.text.get()))
            .collect();
        let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
        for (at, text) in texts.iter().enumerate() {
            kinds.insert(text["kind"].as_str().expect("a kind"), at);
        }
        let short = number < SHORT;
        kinds.retain(|kind, _| seen.insert((*kind).to_owned()) || short);
        let counted = Counted {
            reader: &reader,
            read: Cell::default(),
        };
        let (mut kept, mut near) = (projections(), frugal());
        for followers in [&mut kept, &mut near] {
            (followers.catch_up(&counted)).expect("the store in memory reads");
            settled(followers);
        }
        let mut five = Five::default();
        five.follow(&counted);
        for (kind, of) in kinds {
            let mut placed = !texts[of]["run"].is_null() || !texts[of]["session"].is_null();
            let forms = forms(&texts, of);
            let last = forms.len() - 1;
            for (step, (form, text)) in forms.into_iter().enumerate() {
                let when = || format!("{name}: the event {of} of the kind {kind}, {form}");
                placed &= !text["run"].is_null() || !text["session"].is_null();
                counted.read.take();
                store
                    .append(vec![text.to_string()])
                    .expect("the store in memory appends");
                kept.catch_up(&counted).expect("the store in memory reads");
                settled(&kept);
                let read = counted.read.take();
                assert!(read.passes <= 1, "{}: {read:?}: look at {AGAIN}", when());
                let rebuilt = five.follow(&counted);
                let read_of_five = counted.read.take();
                assert_eq!(rebuilt, read_of_five.passes > 0, "{}", when());
                near.catch_up(&counted).expect("the store in memory reads");
                settled(&near);
                let read = counted.read.take();
                assert!(
                    read.passes == 0 || !placed,
                    "{}: the whole log is read: look at {AGAIN}",
                    when()
                );
                if step < 2 && DAILY.contains(&kind) {
                    let one = Read {
                        passes: 0,
                        of_a_group: 0,
                        pages: 1,
                        events: 1,
                    };
                    assert_eq!(read, one, "{}: look at {AGAIN}", when());
                }
                assert!(
                    five.is_that_of(&kept),
                    "{}: the view of the writer is not what the hub holds: look at {AGAIN}",
                    when()
                );
                came += 1;
                if short || step == last {
                    as_rebuilt(&kept, projections, &reader, &when);
                    as_rebuilt(&near, frugal, &reader, &when);
                }
            }
        }
    }
    assert!(came > 500, "the golden logs give {came} such texts");
}

/// A small world in which calls, requests, their ends and their decisions stand open: the events of
/// the log of a permission, each once, with what that log lacks, an end of each of its sessions, an
/// end of a call that names none, and a request, a call and an end of a turn more.
fn world() -> Vec<Value> {
    let log = GoldenLog::read(&hive_testkit::golden::logs().join("permission")).expect("a log");
    let mut seen = BTreeSet::new();
    let mut world: Vec<Value> = (log.texts.iter().map(|text| value(text)))
        .filter(|event| seen.insert(event["id"].to_string()))
        .collect();
    let of = |kind: &str| -> Vec<Value> {
        (world.iter().filter(|event| event["kind"] == kind))
            .cloned()
            .collect()
    };
    let mut more = of("session.started");
    for ends in &mut more {
        ends["kind"] = json!("session.ended");
        ends["data"] = json!({"cause": {"kind": "closed"}, "harness_id": null});
    }
    let mut unnamed = of("tool.finished").swap_remove(0);
    unnamed["data"]["harness_id"] = Value::Null;
    more.push(unnamed);
    for kind in ["permission.requested", "tool.called", "turn.ended"] {
        more.push(of(kind).swap_remove(0));
    }
    for (number, event) in more.iter_mut().enumerate() {
        event["id"] = json!(format!("01b90000-0000-7000-8fff-{number:012}"));
    }
    world.extend(more);
    world.retain(|event| OPEN.contains(&event["kind"].as_str().expect("a kind")));
    world
}

/// The start of an agent comes again as an event of another kind, and then as the start that it was,
/// and in another log as a start that this build does not read, twice, and as one that it reads,
/// twice too, while the sessions of the agent stand without an end: each leaves what nothing sees
/// with the start and comes in again with it, though no text of the start names a session.
#[test]
fn the_sessions_of_an_agent_go_and_come_with_its_start() {
    let mut events = world();
    events.retain(|event| event["kind"] != "session.ended");
    let of = |kind: &str| {
        let of_kind = events.iter().filter(|event| event["kind"] == kind);
        of_kind.collect::<Vec<_>>()
    };
    let other = of("tool.called")[0];
    for (number, start) in of("agent.started").into_iter().enumerate() {
        let mut unread = start.clone();
        unread["data"]["later"] = json!(1);
        let as_another = [
            (with(start, other, &SAID), "as another kind"),
            (start.clone(), "as a start again"),
        ];
        let as_unread = [
            (unread.clone(), "as a start that is not read"),
            (unread, "as a start that is not read once more"),
            (start.clone(), "as a start that is read"),
            (start.clone(), "as a start that is read once more"),
        ];
        for forms in [&as_another[..], &as_unread] {
            let mut store = store();
            let reader = store.reader();
            let mut near = frugal();
            let texts = events.iter().map(Value::to_string).collect();
            store.append(texts).expect("the store in memory appends");
            near.catch_up(&reader).expect("the store in memory reads");
            settled(&near);
            for (step, (text, what)) in (1..).zip(forms) {
                let mut text = text.clone();
                text["at"] = moved(&start["at"], -step);
                (store.append(vec![text.to_string()])).expect("the store in memory appends");
                near.catch_up(&reader).expect("the store in memory reads");
                settled(&near);
                let when = || format!("the start of the agent {number} comes {what}");
                as_rebuilt(&near, frugal, &reader, &when);
            }
        }
    }
}

/// The kinds of the small world: those that what stands open reads, and the starts.
const OPEN: [&str; 10] = [
    "run.started",
    "agent.started",
    "session.started",
    "turn.started",
    "tool.called",
    "tool.finished",
    "permission.requested",
    "permission.decided",
    "turn.ended",
    "session.ended",
];

/// The starts among them.
const STARTS: [&str; 3] = ["run.started", "agent.started", "session.started"];

/// Whether an event is a start.
fn starts(event: &Value) -> bool {
    STARTS.contains(&event["kind"].as_str().expect("a kind"))
}

/// A drawn text of the small world: the event whose id it has, the event that says what it says and
/// the one that says where, each itself where `None`, its second, whether Hive is its source, and
/// whether this build reads it not, by its version, which no text of an earlier one takes the
/// place of, or by its data.
type Drawn = (usize, Option<usize>, Option<usize>, i64, bool, Option<bool>);

/// The drawn texts, of a few ids each time so that most come again and again.
fn drawn() -> impl Strategy<Value = Vec<Drawn>> {
    let other = 0..100_usize;
    (0..100_usize).prop_flat_map(move |from| {
        let text = (
            (from..from + 9),
            proptest::option::weighted(0.1, other.clone()),
            proptest::option::weighted(0.2, other.clone()),
            0..60_i64,
            any::<bool>(),
            proptest::option::weighted(0.08, proptest::bool::weighted(0.25)),
        );
        proptest::collection::vec(text, 1..50)
    })
}

/// An event of the small world in a line: its id, its kind, its second, its source and its place.
fn short_of(text: &str) -> String {
    let event = value(text);
    let end = |field: &str| {
        let id = event[field].as_str().unwrap_or("none");
        id[id.len().saturating_sub(4)..].to_owned()
    };
    let place = TREE.map(&end).join(" ");
    let (at, kind) = (event["at"].to_string(), event["kind"].to_string());
    format!("{} {kind} {at} {} at {place}", end("id"), event["source"])
}

proptest! {
    /// Drawn texts of the small world come in drawn batches, the later ones most often at an
    /// earlier time, so that they take the place of those before them: after each batch, what is
    /// kept up is what a rebuild gives, and so are the five of the view of the writer. A call or a
    /// request stands open in between, which it does at the end of no golden log. Every start is in
    /// the log before them, as a writer has it, so one is lost or comes back only with an event
    /// that comes again, and no other event says a start.
    #[test]
    fn drawn_texts_leave_what_stands_open_as_a_rebuild_does(
        drawn in drawn(),
        batches in proptest::collection::vec(1..5_usize, 1..8),
        whole in any::<bool>(),
    ) {
        let events = world();
        let first = events[0]["at"].clone();
        let mut store = store();
        let reader = store.reader();
        let (mut near, mut five) = (frugal(), Five::default());
        // Later than every drawn text, so that each of those takes the place of the one of its id.
        let there = events.iter().filter(|event| whole || starts(event)).map(|event| {
            let mut event = event.clone();
            event["at"] = moved(&event["at"], 1_000_000);
            event.to_string()
        });
        store.append(there.collect()).expect("the store in memory appends");
        let get = |at: usize| &events[at % events.len()];
        let texts: Vec<String> = (drawn.iter().enumerate())
            .map(|(step, (of, says, place, second, hive, unread))| {
                let mut text = get(*of).clone();
                if let Some(says) = says.map(get).filter(|says| !starts(says)) {
                    text = with(&text, says, &SAID);
                }
                if let Some(place) = place {
                    text = with(&text, get(*place), &TREE);
                }
                let step = i64::try_from(step).expect("few texts");
                text["at"] = moved(&first, (100 + second - 2 * step) * 1_000);
                text["source"] = json!(if *hive { "hive" } else { "hook" });
                match unread {
                    Some(true) => text["version"] = json!(1_000),
                    Some(false) => text["data"]["later"] = json!(1),
                    None => {}
                }
                text.to_string()
            })
            .collect();
        let mut from = 0;
        for size in batches.into_iter().cycle() {
            let batch = &texts[from..texts.len().min(from + size)];
            if batch.is_empty() {
                break;
            }
            from += batch.len();
            store.append(batch.to_vec()).expect("the store in memory appends");
            near.catch_up(&reader).expect("the store in memory reads");
            settled(&near);
            let when = || {
                let said: Vec<String> = texts[..from].iter().map(|text| short_of(text)).collect();
                format!("batches of {size}, whole {whole}, up to {}", said.join("\n"))
            };
            as_rebuilt(&near, frugal, &reader, &when);
            five.follow(&reader);
            let mut anew = Five::default();
            anew.follow(&reader);
            prop_assert!(five == anew, "{}: the view of the writer differs", when());
        }
    }
}

/// The event of a text that this build reads.
fn event_of(text: &Value) -> Event {
    let raw = serde_json::value::RawValue::from_string(text.to_string()).expect("JSON");
    match ReadEvent::from_text(raw).expect("an event") {
        ReadEvent::Read(event) => *event,
        ReadEvent::Unread(_) => panic!("this build reads {text}"),
    }
}

/// One event of every kind whose id is made from what a harness reports, in the session that an
/// event starts, which is the first of them, and the others as the transcript gives them, all in
/// one second, but for those that Hive alone writes for a call. A kind that is new comes in by itself, by its
/// [`Keying`].
fn given(start: &Value) -> Vec<Value> {
    let of = |part: &str| {
        start[part]
            .as_str()
            .expect("the start of a session names it")
    };
    let session: SessionId = of("session").parse().expect("a session");
    let examples = hive_core::strategy::examples();
    let of_keying = |keying: Keying| {
        let of_it = move |event: &&Event| event.data.keying() == keying;
        examples.iter().filter(of_it)
    };
    let started: EventId = of("id").parse().expect("an id");
    let mut made = BTreeMap::from([("session.started".to_owned(), started)]);
    let mut texts = vec![start.clone()];
    let kinds = of_keying(Keying::Occurrence).chain(of_keying(Keying::Report));
    for example in kinds.filter(|event| event.data.name() != "session.started") {
        let kind = example.data.name();
        let (family, _) = kind.split_once('.').expect("a name of two words");
        let mut text = serde_json::to_value(example).expect("an event is written as JSON");
        text["at"] = moved(&start["at"], 20 * i64::try_from(texts.len()).expect("few"));
        let by_hive = hive_core::strategy::ONLY_HIVE.contains(&kind);
        text["source"] = json!(if by_hive { "hive" } else { "transcript_import" });
        let (mut agent, mut in_session) = (start["agent"].clone(), start["session"].clone());
        let data = &mut text["data"];
        if example.data.keying() == Keying::Report {
            let about = format!("{family}.{}", data["on"]["kind"].as_str().expect("a kind"));
            data["about"] = json!(made[&about].to_string());
        } else if family == "agent" && !by_hive {
            let id = ExternalId::from_reported("a-worker").expect("an id");
            data["worker"] = json!({"session": session, "harness_id": id});
            if kind == "agent.started" {
                (data["parent"], data["hosting"]) = (agent, json!("in_session"));
                (data["step"], data["template"]) = (Value::Null, Value::Null);
            } else {
                data["outcome"] = json!("done");
            }
            (agent, in_session) = (json!(AgentId::worker(session, &id)), Value::Null);
            text["actor"] = Value::Null;
        } else {
            data["harness_id"] = json!(format!("again-{kind}"));
        }
        if !text["turn"].is_null() {
            let id = ExternalId::from_reported("a-turn").expect("an id");
            text["turn"] = json!(TurnId::derived(session, &id));
        }
        if in_session.is_null() {
            text["turn"] = Value::Null;
        }
        (text["run"], text["agent"], text["session"]) = (start["run"].clone(), agent, in_session);
        let mut fields = event_of(&text).into_fields();
        fields.id = match (fields.key(), fields.data.about()) {
            (Some(key), _) => EventId::derived(&key),
            (None, Some(about)) => EventId::reported(&ReportKey {
                about,
                kind: serde_json::from_value(json!(kind)).expect("the name of a kind"),
                source: fields.source.clone(),
            }),
            (None, None) => unreachable!("{kind} is of an occurrence or a report"),
        };
        made.insert(kind.to_owned(), fields.id);
        let event = Event::new(fields).unwrap_or_else(|why| panic!("{kind}: {why}"));
        texts.push(serde_json::to_value(&event).expect("an event is written as JSON"));
    }
    texts
}

/// Every event that a second source gives reads that event and nothing else, of whatever kind it
/// is, in the projections of the hub as in those of the view of the writer: so what the hub does
/// for it, while others wait for its projections, does not grow with the length of the run.
#[test]
fn an_event_that_a_second_source_gives_reads_nothing_but_itself() {
    let log = GoldenLog::read(&hive_testkit::golden::logs().join("permission")).expect("a log");
    let mut store = store();
    let reader = store.reader();
    let texts: Vec<Value> = log.texts.iter().map(|text| value(text)).collect();
    let start = texts.iter().find(|text| text["kind"] == "session.started");
    let given = given(start.expect("a session starts"));
    let more = given.iter().skip(1).map(Value::to_string);
    store
        .append(log.texts.iter().cloned().chain(more).collect())
        .expect("the store in memory appends");
    let counted = Counted {
        reader: &reader,
        read: Cell::default(),
    };
    let mut kept = projections();
    (kept.catch_up(&counted)).expect("the store in memory reads");
    settled(&kept);
    let mut five = Five::default();
    five.follow(&counted);
    let one = Read {
        passes: 0,
        of_a_group: 0,
        pages: 1,
        events: 1,
    };
    let mut wrong = Vec::new();
    for text in &given {
        let (mut again, mut forms) = (text.clone(), Vec::new());
        let of_one = !text["data"]["about"].is_null() || text["source"] == "hive";
        if !of_one && text["source"] != "hook" {
            again["source"] = json!("hook");
            again["at"] = moved(&text["at"], 7);
            forms.push(again.clone());
        }
        for earlier in [5, 9] {
            again["at"] = moved(&text["at"], -earlier);
            forms.push(again.clone());
        }
        for again in forms {
            store
                .append(vec![again.to_string()])
                .expect("the store in memory appends");
            counted.read.take();
            kept.catch_up(&counted).expect("the store in memory reads");
            let of_the_hub = counted.read.take();
            settled(&kept);
            five.follow(&counted);
            let of_the_view = counted.read.take();
            for (whose, read) in [
                ("the hub", of_the_hub),
                ("the view of the writer", of_the_view),
            ] {
                if read != one {
                    wrong.push(format!(
                        "{} from {} in {whose}: {read:?}",
                        text["kind"], again["source"]
                    ));
                }
            }
        }
        let when = || format!("{} that a second source gives", text["kind"]);
        assert!(five.is_that_of(&kept), "{}", when());
        as_rebuilt(&kept, projections, &reader, &when);
    }
    assert!(
        wrong.is_empty(),
        "more than the event is read: look at {AGAIN}: {wrong:#?}"
    );
}
