//! The count beside the answers, over a log in memory whose reader a test can hold back.

use std::io;
use std::sync::Barrier;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Sender, channel};

use hive_analyse::optimizer::sets::Held as HeldThings;
use hive_analyse::optimizer::unused::SESSIONS_AT_LEAST;
use hive_core::clock::{Clock, Draw, SeededEntropy, SimulatedClock};
use hive_core::event::{EventId, KindName, ReportKey, Source};

use hive_core::id::{ExternalId, NodeId};
use hive_core::spine::AgentRole;
use hive_core::time::Duration;
use hive_store::blobs::clean::Clean;
use hive_store::contract::{MemoryStore, Reader, Store as _, StoreId, Writer as _};
use serde_json::{Value, json};

use super::*;
use crate::daemon::diagnostics::Diagnostics;
use crate::daemon::hub::NotWritten;
use crate::daemon::live::{Growth, Watch};
use crate::daemon::parts::{self, Part as _, With};
use crate::daemon::proposals::desk::{Machine, Tools};
use crate::daemon::proposals::serve::{ProposalsPart, desk_of};
use crate::daemon::proposals::testing::{Desk as Folders, of_the_contract};
use crate::daemon::served::{Flight, Handing, PartJob, Write};
use crate::sanitizer::HomeSanitizer;

const START: i64 = 1_900_000_000_000;

fn at(second: i64) -> Timestamp {
    Timestamp::from_unix_millis(START + second * 1_000).expect("a time")
}

fn made(n: usize) -> String {
    format!("01b90620-0000-7000-8000-{n:012x}")
}

/// The opening of a reader, before which a test does what it likes.
type Opening = Arc<dyn Fn() -> io::Result<()> + Send + Sync>;

/// A store that is read alone.
struct Log {
    store: Mutex<MemoryStore>,
    opened: AtomicUsize,
    opening: Mutex<Option<Opening>>,
}

impl Write for Log {
    fn write(&self, _: PartJob) -> Result<(), NotWritten> {
        Err(NotWritten::Lost)
    }

    fn hand(&self, _: Handing) -> Result<hive_adapter::Observed, NotWritten> {
        Err(NotWritten::Lost)
    }

    fn reader(&self) -> io::Result<Box<dyn Reader>> {
        self.opened.fetch_add(1, Ordering::SeqCst);
        let opening = self.opening.lock().expect("no test panicked").clone();
        if let Some(opening) = opening {
            opening()?;
        }
        let store = self.store.lock().expect("no job panicked");
        Ok(Box::new(store.reader()))
    }

    fn ask_shadow(&self) {}

    fn flight(&self) -> Arc<Flight> {
        Arc::default()
    }
}

impl parts::Log for Log {
    fn reader(&self) -> io::Result<Box<dyn Reader>> {
        Write::reader(self)
    }

    fn watch(&self) -> Watch {
        Growth::new(None).watch()
    }

    fn known(&self) -> parts::Known {
        unreachable!("the part asks nothing of the installation")
    }
}

struct Bench {
    log: Arc<Log>,
    desk: Arc<Desk>,
    clock: Arc<SimulatedClock>,
    said: Arc<Mutex<Vec<String>>>,
}

impl Bench {
    /// The daemon of a log in which the sessions of a role started in the second 0, with 20 of them in each of two
    /// projects.
    fn new() -> Self {
        let mut store = MemoryStore::new(StoreId::new(Draw::given(at(0), [250; 10])));
        let texts = (1..=2).flat_map(|project| of_a_project(project, at(0)));
        store.append(texts.collect()).expect("it appends");
        let log = Arc::new(Log {
            store: Mutex::new(store),
            opened: AtomicUsize::new(0),
            opening: Mutex::new(None),
        });
        let clock = Arc::new(SimulatedClock::new(at(60)));
        let said: Arc<Mutex<Vec<String>>> = Arc::default();
        let hears = Arc::clone(&said);
        let machine = Machine {
            home: "home".into(),
            harness: None,
            sanitizer: Arc::new(Clean),
            git: Box::new(|_| unreachable!("a count asks git nothing")),
            checkouts: Box::new(Vec::new),
            prices: Box::new(|| None),
        };
        let tools = Tools {
            writer: Arc::clone(&log) as Arc<dyn Write>,
            clock: Arc::clone(&clock) as Arc<dyn Clock>,
            entropy: Arc::new(SeededEntropy::new(37)),
            node: Draw::given(at(0), [251; 10]).id(NodeId::new),
            says: Box::new(move |line| hears.lock().expect("no test panicked").push(line)),
        };
        let desk = Arc::new(Desk::new(machine, tools));
        Self {
            log,
            desk,
            clock,
            said,
        }
    }

    fn asked_of(&self, set: Option<BTreeSet<ProjectId>>) -> UnusedSets {
        let answer = told(&self.desk, set, cursor());
        assert_eq!(answer.status, 200);
        of_the_contract("proposals.sets", &answer);
        serde_json::from_slice(&answer.body).expect("the sets")
    }

    fn asked(&self) -> UnusedSets {
        self.asked_of(None)
    }

    /// Waits for the count under way.
    fn ends(&self) {
        let thread = self.desk.counts.held().thread.take();
        let _ = thread.expect("a count was begun").join();
    }

    fn opened(&self) -> usize {
        self.log.opened.load(Ordering::SeqCst)
    }

    fn opens_by(&self, opening: Opening) {
        *self.log.opening.lock().expect("no test panicked") = Some(opening);
    }

    /// Holds each reader back until the sender is told to go on, or is gone.
    fn holds(&self) -> Sender<()> {
        let (goes, held) = channel();
        let held = Mutex::new(held);
        self.opens_by(Arc::new(move || {
            let _ = held.lock().expect("no test panicked").recv();
            Ok(())
        }));
        goes
    }

    fn said(&self) -> Vec<String> {
        self.said.lock().expect("no test panicked").clone()
    }
}

/// The events of a project with as many sessions of a role as are enough, each with a request, all given two
/// servers, a skill and two tools. One of them called a tool of the harness, and one a tool that no list names.
fn of_a_project(project: usize, at: Timestamp) -> Vec<String> {
    let mut count = project * 0x1_0000;
    let run = made(project * 0x100);
    let mut event = |kind: &str, id: Option<String>, of: Option<usize>, data: Value| {
        count += 1;
        let id = id.unwrap_or_else(|| made(count));
        let is_turn = ["tool.", "model_request."]
            .iter()
            .any(|of| kind.starts_with(of));
        let is_start = kind == "run.started" || kind == "agent.started";
        let of_session = of.filter(|_| kind != "agent.started");
        let text = json!({
            "id": id, "at": at, "node": made(8), "source": "hive", "run": run,
            "agent": of.map(|n| made(0x2_0000_0000 + n)),
            "session": of_session.map(|n| made(0x3_0000_0000 + n)),
            "turn": is_turn.then(|| made(7)),
            "actor": is_start.then(|| json!({"kind": "person", "person": made(9)})),
            "kind": kind, "version": if kind == "model_request.completed" { 2 } else { 1 }, "data": data,
        });
        (id, text.to_string())
    };
    let names = |names: &[&str]| -> Value {
        let names = names.iter().map(|name| ExternalId::from_reported(name));
        json!(names.collect::<Result<Vec<_>, _>>().expect("names"))
    };
    let mut texts = vec![
        event(
            "run.started",
            None,
            None,
            json!({
                "project": made(project), "name": "one", "trigger": "person", "parent": null, "step": null,
                "loop": null, "shape": null, "ticket": null, "owner": made(9),
            }),
        )
        .1,
    ];
    for n in 0..SESSIONS_AT_LEAST as usize {
        let of = Some(project * 0x100 + n);
        let agent = json!({
            "parent": null, "step": null, "template": null, "name": format!("worker-{n}"),
            "role": {"kind": "role", "role": "reviewer"}, "hosting": "own_session", "brief": null, "worker": null,
        });
        texts.push(event("agent.started", None, of, agent).1);
        let session = json!({"harness": "claude-code", "workspace": made(6), "harness_id": null});
        let (start, text) = event("session.started", None, of, session);
        texts.push(text);
        let about: EventId = start.parse().expect("an id");
        let key = ReportKey {
            about,
            kind: KindName::try_from("session.given".to_owned()).expect("a kind"),
            source: serde_json::from_value::<Source>(json!("hive")).expect("a source"),
        };
        let given = json!({
            "about": about,
            "on": {
                "kind": "started", "tools": names(&["Bash", "Edit", "mcp__shop-press__print", "mcp__tracker__find"]),
                "servers": names(&["shop-press", "tracker"]), "skills": names(&["deploy"]),
                "permission_mode": null,
            },
        });
        let id = EventId::reported(&key).to_string();
        texts.push(event("session.given", Some(id), of, given).1);
        let request = json!({
            "harness_id": null, "model": "deep-model",
            "tokens": {"input": 1, "output": 1, "cache_read": 0, "cache_write": []},
            "billing": {"conditions": [], "uses": [], "uses_unreported": true},
        });
        texts.push(event("model_request.completed", None, of, request).1);
        for tool in ["Bash", "mcp__notes__find"]
            .iter()
            .take(2 * usize::from(n == 0))
        {
            let call = json!({
                "harness_id": null, "tool": ExternalId::from_reported(tool).expect("a name"), "class": null,
            });
            texts.push(event("tool.called", None, of, call).1);
        }
    }
    texts
}

fn millis(n: u64) -> Duration {
    Duration::from_millis(n).expect("a time")
}

fn seconds(n: u64) -> Duration {
    millis(n * 1_000)
}

fn cursor() -> Cursor {
    Cursor::try_from("test.1".to_owned()).expect("a cursor")
}

fn project(n: usize) -> ProjectId {
    made(n).parse().expect("an id")
}

fn number(n: u64) -> Count {
    Count::new(n).expect("a count")
}

#[test]
fn the_first_ask_is_told_that_a_count_is_made_and_a_later_one_what_it_gave() {
    let bench = Bench::new();
    let first = bench.asked();
    assert_eq!((first.count, first.counting), (None, true));
    assert_eq!((first.roles, first.left_out), (vec![], Count::ZERO));
    bench.ends();
    bench.clock.advance(seconds(1));
    let then = bench.asked();
    assert_eq!((then.at, then.counting), (at(61), false));
    let count = then.count.expect("a count");
    assert_eq!(count.at, at(60), "the time at which it was begun");
    assert_eq!(count.since, at(60 - 30 * 24 * 60 * 60));
    let of: Vec<ProjectId> = then.roles.iter().map(|role| role.project).collect();
    assert_eq!(of, [project(1), project(2)]);
    let thing = |sort, name: &str| UnusedThing {
        sort,
        name: name.to_owned(),
        tools: Count::ZERO,
        sessions: number(SESSIONS_AT_LEAST),
        requests: number(SESSIONS_AT_LEAST),
        elsewhere: false,
    };
    let role = &then.roles[0];
    let name = serde_json::from_value::<AgentRole>(json!({"kind": "role", "role": "reviewer"}));
    assert_eq!(role.role, Some(name.expect("a role")));
    assert_eq!(role.sessions, number(SESSIONS_AT_LEAST));
    // The call of a tool of a server that no list names may have been one of either server.
    let unused = [
        thing(ThingSort::Skill, "deploy"),
        thing(ThingSort::Tool, "Edit"),
    ];
    assert_eq!(role.unused, unused);
    let doubt = Doubt {
        use_of: DoubtfulUse::Tool,
        name: Some("mcp__notes__find".to_owned()),
    };
    assert_eq!(role.held.things, number(2));
    assert_eq!(role.held.by, [doubt]);
    assert_eq!(bench.said(), [""; 0]);
}

#[test]
fn a_count_is_given_for_ten_minutes_and_stays_while_the_next_is_made() {
    let bench = Bench::new();
    bench.asked();
    bench.ends();
    bench.clock.advance(millis(599_999));
    assert!(!bench.asked().counting);
    assert_eq!(bench.opened(), 1);
    bench.clock.advance(millis(1));
    let goes = bench.holds();
    let old = bench.asked();
    assert_eq!(
        (old.count.map(|count| count.at), old.counting),
        (Some(at(60)), true)
    );
    assert_eq!(old.roles.len(), 2);
    drop(goes);
    bench.ends();
    let new = bench.asked();
    assert_eq!(
        (new.count.map(|count| count.at), new.counting),
        (Some(at(660)), false)
    );
    // A clock that was set back makes no count of the future stand.
    bench.clock.set(at(0));
    assert!(bench.asked().counting);
    bench.ends();
}

#[test]
fn a_session_that_started_before_the_last_thirty_days_is_not_counted() {
    let bench = Bench::new();
    bench.clock.set(at(30 * 24 * 60 * 60));
    bench.asked();
    bench.ends();
    assert_eq!(bench.asked().roles.len(), 2);
    bench.clock.set(at(30 * 24 * 60 * 60 + 600));
    bench.asked();
    bench.ends();
    let none = bench.asked();
    assert!(none.count.is_some());
    assert_eq!(none.roles, []);
}

#[test]
fn one_count_is_made_at_a_time_and_nobody_waits_for_it() {
    let bench = Bench::new();
    assert_eq!(bench.opened(), 0, "nothing is counted before anyone asks");
    let goes = bench.holds();
    for _ in 0..8 {
        let asked = bench.asked();
        assert_eq!((asked.count, asked.counting), (None, true));
        bench.clock.advance(seconds(3_600));
    }
    drop(goes);
    bench.ends();
    assert_eq!(bench.opened(), 1);
}

#[test]
fn a_narrowed_ask_is_told_the_roles_of_its_projects() {
    let bench = Bench::new();
    bench.asked();
    bench.ends();
    let set = BTreeSet::from([project(2), project(3)]);
    let told = bench.asked_of(Some(set));
    assert_eq!(told.narrowed, Some(vec![project(2), project(3)]));
    let of: Vec<ProjectId> = told.roles.iter().map(|role| role.project).collect();
    assert_eq!(of, [project(2)]);
}

/// The thread is waited for, since it holds a reader of the store, which the daemon closes behind its parts.
#[test]
fn the_end_of_the_daemon_ends_the_count_and_none_is_begun_after_it() {
    let bench = Bench::new();
    let goes = bench.holds();
    assert!(bench.asked().counting);
    let desk = Arc::clone(&bench.desk);
    let end = std::thread::spawn(move || {
        desk.counts.end();
        desk.counts.held().is_counting
    });
    while !bench.desk.counts.held().is_over {
        yield_now();
    }
    assert!(!end.is_finished(), "the count holds its reader still");
    drop(goes);
    assert!(!end.join().expect("it ends"), "the count is over by then");
    let after = bench.asked();
    assert_eq!((after.count, after.counting), (None, false));
    assert_eq!(bench.opened(), 1);
}

/// The stop of the part itself waits so, after the look at the log that is under way, and nobody finds its desk any
/// more.
#[test]
fn the_stop_of_the_part_ends_its_look_and_its_count_and_lets_go_of_its_desk() {
    let bench = Bench::new();
    let folders = Folders::new();
    let node = folders.ids().node;
    let (goes, held) = channel::<()>();
    let held = Mutex::new(held);
    // The look begins at the first wait, and goes on at the second.
    let look = Arc::new(Barrier::new(2));
    let looks = Arc::clone(&look);
    bench.opens_by(Arc::new(move || {
        match std::thread::current().name() {
            Some("hive-sets") => {
                let _ = held.lock().expect("no test panicked").recv();
            }
            Some("hive-instructed") => {
                looks.wait();
                looks.wait();
            }
            _ => {}
        }
        Ok(())
    }));
    let home = folders.at("home");
    let clock = Arc::clone(&bench.clock) as Arc<dyn Clock>;
    let writer = Arc::clone(&bench.log) as Arc<dyn Write>;
    let (diagnostics, _queue) = Diagnostics::new();
    let mut part = ProposalsPart::default();
    part.masks_by(&HomeSanitizer::of(&home, Arc::clone(&clock)));
    let started = part.start(&With {
        home: &home,
        diagnostics: &diagnostics,
        writer: &writer,
        clock: &clock,
        port: 1,
        log: &*bench.log,
        // Longer than any look of this test.
        grace: std::time::Duration::from_secs(600),
    });
    started.expect("it starts");
    let desk = desk_of(node).expect("the part holds its desk");
    assert!(desk.counts().1, "a count is begun");
    look.wait();
    let stop = std::thread::spawn(move || part.stop());
    for _ in 0..10_000 {
        assert!(!desk.counts.held().is_over, "the look is under way still");
        yield_now();
    }
    look.wait();
    while !desk.counts.held().is_over {
        assert!(!stop.is_finished(), "the stop does not end the count");
        yield_now();
    }
    assert!(!stop.is_finished(), "the count holds its reader still");
    drop(goes);
    stop.join().expect("it stops");
    assert!(!desk.counts.held().is_counting, "the count is over by then");
    assert!(desk_of(node).is_none());
}

#[test]
fn a_count_that_fails_is_told_to_the_diagnostics_and_made_again_when_asked_for() {
    let bench = Bench::new();
    bench.opens_by(Arc::new(|| Err(io::Error::other("the store is away"))));
    bench.asked();
    bench.ends();
    let said =
        "hive daemon: what the roles were given and never used was not counted: the store is away";
    assert_eq!(bench.said(), [said]);
    // A count that panics is none under way either.
    bench.opens_by(Arc::new(|| panic!("a break of this test")));
    assert!(bench.asked().counting);
    bench.ends();
    bench.opens_by(Arc::new(|| Ok(())));
    let asked = bench.asked();
    assert_eq!((asked.count, asked.counting), (None, true));
    bench.ends();
    assert_eq!(bench.asked().roles.len(), 2);
}

#[test]
fn what_is_past_the_bounds_is_counted_and_each_sort_has_its_name() {
    let needless = |gift| Needless {
        gift,
        sessions: 21,
        requests: 40,
        tools: 3,
        elsewhere: true,
    };
    let mut unused = vec![needless(Gift::Server("tracker".to_owned()))];
    unused.extend((0..THINGS_MOST + 4).map(|n| needless(Gift::Tool(format!("tool-{n}")))));
    let mut by: BTreeSet<sets::Doubt> = (0..DOUBTS_MOST)
        .map(|n| sets::Doubt::Skill(format!("skill-{n:02}")))
        .collect();
    by.extend([
        sets::Doubt::Unread,
        sets::Doubt::Wanted,
        sets::Doubt::Resources,
    ]);
    let shown = role(&RoleSet {
        project: project(1),
        role: None,
        sessions: 22,
        unused,
        held: HeldThings { things: 6, by },
    });
    assert_eq!(
        (shown.unused.len(), shown.left_out),
        (THINGS_MOST, number(5))
    );
    let server = UnusedThing {
        sort: ThingSort::Server,
        name: "tracker".to_owned(),
        tools: number(3),
        sessions: number(21),
        requests: number(40),
        elsewhere: true,
    };
    assert_eq!(shown.unused[0], server);
    assert_eq!(
        (shown.held.by.len(), shown.held.left_out),
        (DOUBTS_MOST, number(3))
    );
    let of: Vec<(DoubtfulUse, Option<&str>)> = (shown.held.by.iter().take(4))
        .map(|doubt| (doubt.use_of, doubt.name.as_deref()))
        .collect();
    let named = [
        (DoubtfulUse::Unread, None),
        (DoubtfulUse::SkillCall, None),
        (DoubtfulUse::Resources, None),
        (DoubtfulUse::Skill, Some("skill-00")),
    ];
    assert_eq!(of, named);
}
