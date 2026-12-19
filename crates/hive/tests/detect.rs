//! The analyser end to end: a run that the daemon ends, the pass at its end, the events that the
//! pass writes into the store of the home, and the findings that the API then gives and that
//! `hive detect` lists.
//!
//! The tick of the daemon runs the pass once a change in the name of block B14 wires it: the
//! projections `Analysed` and `Kept` among those that the daemon follows, and the pass after the
//! close of runs. Until then each test runs the pass as that tick will ([`tick`]): the runs that
//! are due, the pass over each (`pass::analyse`), its events (`write::events`), and the texts of
//! them all appended in one batch, as one job of the keeper writes them.
//!
//! The binary ends `hive detect` with the code of each way out against a daemon of this build in
//! the process of the test, and without one ([`hive_detect_ends_with_the_code_of_each_way_out`]).

use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

use hive::cli::detect::Listing;
use hive::daemon::diagnostics::Diagnostics;
use hive::daemon::hub::{Given, Hub, Parts, Request};
use hive::daemon::ids::write_ids;
use hive::daemon::listen::{Config, serve, start_given};
use hive_analyse::findings::analysed::{Analysed, marks};
use hive_analyse::findings::pass::{self, Followed};
use hive_analyse::findings::rated::FILE;
use hive_analyse::findings::{Found, words, write};
use hive_analyse::norms::Measured;
use hive_api::contract::door::{Door, Token};
use hive_api::contract::live::EventPage;
use hive_api::server::InstallationFacts;
use hive_core::actor::Actor;
use hive_core::clock::{Clock, Draw, Entropy, SeededEntropy, SimulatedClock, draw};
use hive_core::event::run::Ended;
use hive_core::event::{Data, Event, EventFields, EventId, ReadEvent, Source};
use hive_core::id::{NodeId, PersonId, ProjectId, RunId};
use hive_core::spine::RunOutcome;
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::{
    MemoryStore, Projection, Reader, Scope, Store, StoreId, Writer, rebuild,
};
use hive_store::ingest::{Around, CLOSE_AFTER_MS, Home, Ingest};
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::day::Zone;
use hive_store::projections::time::Time;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::Activity;
use hive_store::projections::tree::decisions::Decisions;
use hive_store::sqlite::SqliteStore;
use hive_store::sqlite::local::Roots;
use hive_store::sqlite::moving::Pause;
use hive_testkit::golden::samples::Sample;
use hive_testkit::runner::bench;
use hive_testkit::runner::home::Home as TestHome;
use hive_testkit::runner::play::HOME_VAR;

/// The port that the door of the hub of a test is told it listens on, which the `Host` of each
/// request names: the hub holds no socket.
const PORT: u16 = 4317;

/// The texts of the golden log of a case of the analyser, `quiet` among them: one event a line.
fn case(name: &str) -> Vec<String> {
    let file: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("hive-analyse")
        .join("fixtures")
        .join("detect")
        .join(name)
        .join("events.jsonl");
    let text = std::fs::read_to_string(&file)
        .unwrap_or_else(|why| panic!("{} does not read: {why}", file.display()));
    text.lines().map(str::to_owned).collect()
}

/// A projection rebuilt from every event of a store.
fn rebuilt<P: Projection>(mut projection: P, reader: &dyn Reader) -> P {
    rebuild(&mut projection, reader).expect("the store reads");
    projection
}

/// What one tick of the daemon wrote: each run that it analysed, with the findings of its pass.
type Wrote = Vec<(RunId, Vec<Found>)>;

/// One tick of the pass, as the daemon will run it: every run that has ended and that no marker
/// names, analysed over the projections of the store, and the events of every pass appended in
/// one batch, on the node of the home, at the time of the facts of each run.
fn tick<S: Store>(store: &mut S, node: NodeId, made: &mut dyn FnMut() -> Option<Draw>) -> Wrote
where
    S::Reader: Reader,
{
    let reader = store.reader();
    let tree = rebuilt(Tree::default(), &reader);
    let activity = rebuilt(Activity::default(), &reader);
    let decisions = rebuilt(Decisions::default(), &reader);
    let cost = rebuilt(
        Cost::new(bench::prices(Timestamp::MIN), Zone::utc()),
        &reader,
    );
    let time = rebuilt(Time::default(), &reader);
    let analysed = rebuilt(Analysed::default(), &reader);
    let followed = Followed {
        tree: &tree,
        activity: &activity,
        decisions: &decisions,
        cost: &cost,
        time: &time,
        accounts: &[],
        shadow: None,
        given: None,
    };
    // The measures of the runs passed, kept for the norms of the runs after them: a daemon keeps
    // them from tick to tick, and the test, which folds the store again at each tick, at one.
    let mut measured = Measured::default();
    let mut texts = Vec::new();
    let mut wrote = Vec::new();
    for run in pass::due(&tree, &analysed) {
        let shown = tree.run(run).expect("a due run is in the tree");
        let (passed, at) = pass::analyse(shown, &followed, &mut measured, &reader)
            .expect("the store reads")
            .expect("the norms stand on every run before");
        assert!(passed.broken.is_empty(), "{run}: {:?}", passed.broken);
        let events = write::events(run, &passed.found, at, node, made, Duration::ZERO)
            .unwrap_or_else(|why| panic!("the pass over {run} is not written: {why:?}"));
        texts.extend(
            events
                .all()
                .map(|event| serde_json::to_string(event).expect("an event is JSON")),
        );
        wrote.push((run, passed.found));
    }
    if !texts.is_empty() {
        store.append(texts).expect("the store appends");
    }
    wrote
}

/// The markers of the analyser that a store holds for a run.
fn markers(reader: &dyn Reader, run: RunId) -> usize {
    let page = reader
        .read(&Scope::Run(run), None, NonZeroUsize::MAX)
        .expect("the store reads");
    page.entries
        .iter()
        .filter_map(|entry| entry.event())
        .filter(|stored| matches!(&stored.event, ReadEvent::Read(event) if marks(&event.data)))
        .count()
}

/// The draws of a test, from a seeded source at a fixed time.
fn draws(seed: u64) -> impl FnMut() -> Option<Draw> {
    let clock =
        SimulatedClock::new(Timestamp::from_unix_millis(1_900_000_000_000).expect("a time"));
    let entropy = SeededEntropy::new(seed);
    move || draw(&clock, &entropy).ok()
}

/// The store of a home, opened as a test opens it.
fn opened(home: &Path, seed: u64) -> SqliteStore {
    let made = draw(
        &SimulatedClock::new(Timestamp::MIN),
        &SeededEntropy::new(seed),
    )
    .expect("a seeded source never fails");
    SqliteStore::open(home, made, &Roots::default(), Pause::none())
        .unwrap_or_else(|why| panic!("the store of {} opens: {why}", home.display()))
        .store
}

/// The pass writes one marker for a run, and a run with a marker is not analysed again: neither
/// on the next tick nor after the store of the home is opened again, as a daemon that stopped and
/// started opens it.
#[test]
fn a_run_is_analysed_once_across_a_restart() {
    let home = TestHome::new("detect-restart").expect("a home of the test");
    let node = Draw::given(Timestamp::MIN, [8; 10]).id(NodeId::new);
    let mut made = draws(11);
    let run = {
        let mut store = opened(home.folder(), 1);
        store.append(case("quiet")).expect("the store appends");
        let wrote = tick(&mut store, node, &mut made);
        assert_eq!(wrote.len(), 1, "the one run of the case is due");
        let (run, found) = &wrote[0];
        assert!(
            found.is_empty(),
            "quiet is a case in which nothing is found"
        );
        assert_eq!(markers(&store.reader(), *run), 1);
        assert!(
            tick(&mut store, node, &mut made).is_empty(),
            "the next tick"
        );
        *run
    };
    // The daemon stopped, and starts again on the same home.
    let mut store = opened(home.folder(), 2);
    assert!(
        tick(&mut store, node, &mut made).is_empty(),
        "the first tick after the start"
    );
    assert_eq!(
        markers(&store.reader(), run),
        1,
        "one marker, whatever the restarts"
    );
}

/// A daemon ends the run of the sample ep-7, whose last session never said its end: the session
/// is lost, the run closes an hour after it, and the pass at its end writes its findings. The API
/// then gives each finding of the pass and its marker, and `hive detect` lists the findings in
/// the order of the pass, each in the words that its detector makes of the finding itself.
#[test]
fn a_daemon_ends_a_run_and_its_findings_are_on_the_api() {
    let log = Sample::Ep7.read().expect("the kit holds ep-7");
    let facts = log.views.installation.clone();
    let entropy = Arc::new(SeededEntropy::new(21));
    let made = draw(&SimulatedClock::new(Timestamp::MIN), entropy.as_ref())
        .expect("a seeded source never fails");
    let mut store = MemoryStore::new(StoreId::new(made));
    store.append(log.texts.clone()).expect("the store appends");

    // The session that never said its end is lost a minute after the last event, and the run
    // closes an hour after that, on the tick of the daemon.
    let tree = rebuilt(Tree::default(), &store.reader());
    let (run, project) = (tree.runs()[0].id, tree.runs()[0].project);
    // The ingest of the home, which adopts no run here: its project for unfiled work is the one
    // of the run.
    let ingest = Ingest::new(Home {
        node: facts.node,
        person: facts.person,
        unfiled: tree.runs()[0].project,
    });
    let last = tree
        .agents(run)
        .iter()
        .flat_map(|agent| tree.sessions(agent.agent.id))
        .find(|session| session.end.is_none())
        .map(|session| session.id)
        .expect("a session of ep-7 never said its end");
    let at_last = log
        .texts
        .iter()
        .filter_map(|text| text.parse::<ReadEvent>().ok())
        .filter_map(|event| match event {
            ReadEvent::Read(event) => Some(event.at),
            ReadEvent::Unread(unread) => unread.at(),
        })
        .max()
        .expect("the log has events");
    let clock = Arc::new(SimulatedClock::new(at_last));
    clock.advance(Duration::from_millis(60_000).expect("a minute"));
    ingest
        .lost(
            last,
            &tree,
            &mut store,
            &Around::bare(clock.as_ref(), entropy.as_ref()),
        )
        .expect("the session is lost");
    // The run of ep-7 is no run that Hive opened around a session started by hand, which the
    // ingest closes an hour after its last session: Hive closes it here an hour after the loss.
    clock.advance(Duration::from_millis(CLOSE_AFTER_MS).expect("an hour"));
    let closed = Event::new(EventFields {
        id: draw(clock.as_ref(), entropy.as_ref())
            .expect("a seeded source never fails")
            .id(EventId::new),
        at: clock.now(),
        node: facts.node,
        source: Source::Hive,
        run: Some(run),
        agent: None,
        session: None,
        turn: None,
        actor: None,
        data: Data::RunEnded(Ended {
            outcome: RunOutcome::Closed,
        }),
    })
    .expect("the close of a run is an event");
    store
        .append(vec![
            serde_json::to_string(&closed).expect("an event is JSON"),
        ])
        .expect("the store appends");

    let mut draws = move || draw(clock.as_ref(), entropy.as_ref()).ok();
    let wrote = tick(&mut store, facts.node, &mut draws);
    assert_eq!(
        wrote.iter().map(|(run, _)| *run).collect::<Vec<_>>(),
        [run],
        "the run of ep-7 is due once it closed"
    );
    assert!(
        tick(&mut store, facts.node, &mut draws).is_empty(),
        "and analysed once"
    );
    let found = &wrote[0].1;
    assert!(!found.is_empty(), "the pass finds something in ep-7");

    let clock: Arc<dyn Clock> = Arc::new(SimulatedClock::new(at_last));
    let entropy: Arc<dyn Entropy> = Arc::new(SeededEntropy::new(22));
    let token = Token::from_bytes([7; 32]);
    let bearer = format!("Bearer {}", token.as_str());
    let mut hub = Hub::new(Parts {
        store,
        ingest,
        adapters: Vec::new(),
        door: Door::new(
            PORT,
            token,
            Actor::Person {
                person: facts.person,
            },
            Vec::new(),
        ),
        installation: InstallationFacts {
            node: facts.node,
            person: facts.person,
            zone: facts.zone.clone(),
        },
        clock,
        entropy,
        // The hub of this test says nothing: it has no adapter, and so no skip.
        diagnostics: Diagnostics::new().0,
    });
    let host = format!("127.0.0.1:{PORT}");
    let headers = [("Host", host.as_str()), ("Authorization", bearer.as_str())];
    let query = format!("run={run}&kind=analysis.finding_recorded,template.ran&limit=1000");
    let answer = hub.handle(&Request {
        method: "GET",
        path: "/v1/events",
        query: &query,
        headers: &headers,
        body: b"",
    });
    assert_eq!(
        answer.status,
        200,
        "GET /v1/events?{query}: {}",
        String::from_utf8_lossy(&answer.body)
    );
    let page: EventPage = serde_json::from_slice(&answer.body).expect("a page of events");
    assert_eq!(page.next, None, "one page holds the pass");
    let listing = Listing::of(run, project, &page.items, &[]);
    assert!(listing.analysed, "the API gives the marker");
    assert_eq!(listing.unread, 0);
    let detectors: Vec<&str> = listing
        .rows
        .iter()
        .map(|row| row.detector.as_str())
        .collect();
    let passed: Vec<&str> = found.iter().map(|found| found.detector).collect();
    assert_eq!(detectors, passed, "the findings of the pass, in its order");
    let listed = listing.text(&run.to_string(), true);
    for (at, (row, found)) in listing.rows.iter().zip(found).enumerate() {
        assert_eq!(
            row.statement,
            words::statement(found),
            "the words of the record are the words of the finding"
        );
        assert_eq!(
            (row.agent, row.subject.as_ref()),
            (found.agent, found.subject.as_ref())
        );
        let numbers: Vec<_> = found
            .numbers
            .iter()
            .map(|number| number.recorded().expect("a number of the record"))
            .collect();
        assert_eq!(
            (&row.numbers, row.rests_on.get()),
            (&numbers, found.rests_on)
        );
        assert_eq!((row.run, row.project), (run, project));
        let agent = row
            .agent
            .map(|agent| format!(" · agent {agent}"))
            .unwrap_or_default();
        let entry = format!("{}. {}\n   {}{agent}\n", at + 1, row.statement, row.event);
        assert!(listed.contains(&entry), "{entry} in\n{listed}");
    }
}

/// What the binary did for `hive detect <words>` in the home `home`, its output in a pipe: its
/// code, its standard output and its standard error.
fn detect(home: &Path, words: &[&str]) -> (Option<i32>, String, String) {
    let ran = Command::new(env!("CARGO_BIN_EXE_hive"))
        .arg("detect")
        .args(words)
        .env(HOME_VAR, home)
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|why| panic!("hive detect {} starts: {why}", words.join(" ")));
    (
        ran.status.code(),
        String::from_utf8_lossy(&ran.stdout).into_owned(),
        String::from_utf8_lossy(&ran.stderr).into_owned(),
    )
}

/// Holds that `hive detect <words>` in `home` ends with `code`, and prints `said` where it ends
/// with 0 or says it on one line of its standard error where it does not.
fn holds(home: &Path, words: &[&str], code: i32, said: &str) {
    let (ended, output, errors) = detect(home, words);
    let line = words.join(" ");
    assert_eq!(ended, Some(code), "hive detect {line}: {output}{errors}");
    if code == 0 {
        assert!(errors.is_empty(), "hive detect {line}: {errors}");
        assert!(output.contains(said), "hive detect {line}: {output}");
    } else {
        assert!(output.is_empty(), "hive detect {line}: {output}");
        assert!(errors.contains(said), "hive detect {line}: {errors}");
    }
}

/// The binary ends `hive detect` with the code that `docs/architecture.md`, section 7, names for
/// each way out: 2 for words that it does not know, 3 where no daemon of the home answers, 1 where
/// the file of ratings does not read, and against a daemon of this build whose store holds the
/// case `cost-unpriced` after the pass: 0 for the findings of its run, by its id and by its name,
/// and for a rating of one, 4 for a run that the daemon does not have, by its id or by its name,
/// and 2 for a word that is no name of a run and for a number that names no finding. Once the
/// daemon stopped, the command ends with 3 again.
#[test]
fn hive_detect_ends_with_the_code_of_each_way_out() {
    let home = TestHome::new("detect-codes").expect("a home of the test");
    let folder = home.folder();
    let missing = Draw::given(Timestamp::MIN, [9; 10])
        .id(RunId::new)
        .to_string();

    holds(folder, &[], 2, "usage: hive detect ");
    holds(folder, &["rate", &missing], 2, "usage: hive detect ");
    holds(
        folder,
        &[&missing],
        3,
        "hive detect: No daemon runs in the home ",
    );
    holds(folder, &["ratings"], 0, "A detector is on where");

    let node = Draw::given(Timestamp::MIN, [8; 10]).id(NodeId::new);
    let run = {
        let made = draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(3))
            .expect("a seeded source never fails");
        let mut store = SqliteStore::open(folder, made, &Roots::of_this_process(), Pause::none())
            .unwrap_or_else(|why| panic!("the store of {} opens: {why}", folder.display()))
            .store;
        store
            .append(case("cost-unpriced"))
            .expect("the store appends");
        let wrote = tick(&mut store, node, &mut draws(13));
        assert_eq!(wrote.len(), 1, "the one run of the case is due");
        assert_eq!(wrote[0].1.len(), 2, "the pass finds two unpriced models");
        store.close().expect("the store closes");
        wrote[0].0
    };
    write_ids(
        folder,
        &Home {
            node,
            person: Draw::given(Timestamp::MIN, [10; 10]).id(PersonId::new),
            unfiled: Draw::given(Timestamp::MIN, [11; 10]).id(ProjectId::new),
        },
    )
    .expect("the ids of the home are written");
    let started = start_given(
        &Config {
            home: folder.to_owned(),
            until_stdin_ends: false,
            detached: false,
            dev: None,
        },
        Arc::new(SimulatedClock::new(Timestamp::MIN)),
        Arc::new(SeededEntropy::new(7)),
        Diagnostics::new().0,
        Given::default(),
    )
    .unwrap_or_else(|why| panic!("the daemon of the test starts: {why}"));
    let (stop, stops) = tokio::sync::oneshot::channel::<()>();
    let serving = std::thread::spawn(move || {
        serve(started, async move {
            let _ = stops.await;
        })
    });

    let id = run.to_string();
    holds(folder, &[&id, "--all"], 0, "1. unpriced (");
    holds(folder, &["unpriced", "--all"], 0, "2. unpriced (");
    holds(folder, &[&missing], 4, "hive detect: No run has this id.");
    holds(
        folder,
        &["rate", &missing, "1", "right"],
        4,
        "hive detect: No run has this id.",
    );
    holds(
        folder,
        &["export-9"],
        4,
        "hive detect: No run is named export-9.",
    );
    holds(folder, &["Export 9"], 2, "is no id and no name of a run.");
    holds(
        folder,
        &["rate", &id, "3", "right"],
        2,
        "The run has 2 findings, and no number 3",
    );
    holds(
        folder,
        &["rate", &id, "1", "right"],
        0,
        "Rated finding 1 of unpriced right.\n",
    );
    holds(folder, &["ratings"], 0, "unpriced");

    let _ = stop.send(());
    serving
        .join()
        .expect("the serving thread ends")
        .unwrap_or_else(|why| panic!("the serving ended badly: {why}"));
    holds(
        folder,
        &[&id],
        3,
        "hive detect: No daemon runs in the home ",
    );

    std::fs::remove_file(folder.join(FILE)).expect("the ratings are removed");
    std::fs::create_dir(folder.join(FILE)).expect("a folder in the place of the ratings");
    holds(
        folder,
        &["ratings"],
        1,
        "hive detect: ratings.jsonl does not read: ",
    );
    holds(
        folder,
        &[&id],
        1,
        "hive detect: ratings.jsonl does not read: ",
    );
}
