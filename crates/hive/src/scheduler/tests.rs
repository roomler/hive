use std::sync::Mutex;

use hive_core::clock::{Draw, SeededEntropy, SimulatedClock};
use hive_core::id::{RANDOM_BYTES, RunId};
use hive_store::contract::{MemoryStore, Store as _, StoreId, Writer as _};
use hive_store::log::fold::Key;
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::day::Zone;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::Activity;
use hive_testkit::golden::samples::Sample;
use hive_testkit::runner::bench;
use hive_testkit::runner::home::Home;

use super::*;

/// What a daemon follows of the sample `nightly-import`, the projections of the scheduler among
/// them, and the time its run ended.
fn seen() -> (Followers, Timestamp) {
    let texts = Sample::NightlyImport
        .read()
        .expect("the sample reads")
        .texts;
    let mut store = MemoryStore::new(StoreId::new(Draw::given(Timestamp::MIN, [5; RANDOM_BYTES])));
    store.append(texts).expect("the store in memory appends");
    let mut seen = Followers::new();
    seen.add(Tree::default()).expect("one tree");
    seen.add(Activity::default()).expect("one activity");
    seen.add(Cost::new(bench::prices(Timestamp::MIN), Zone::utc()))
        .expect("one cost");
    follow(&mut seen).expect("the projections of the scheduler");
    follow(&mut seen).expect("following again adds nothing twice");
    seen.rebuild(&store.reader())
        .expect("the store in memory reads");
    let end = seen
        .get::<Tree>()
        .and_then(|tree| tree.runs().first().and_then(|run| run.end.as_ref()))
        .map(|end| end.at)
        .expect("the run of the sample ends");
    (seen, end)
}

/// A home of the kit with a `jobs.toml` of this text, or none.
fn home(word: &str, jobs: Option<&str>) -> Home {
    let home = Home::new(word).unwrap_or_else(|error| panic!("{error}"));
    if let Some(text) = jobs {
        std::fs::write(home.folder().join(FILE), text).expect("the file of the jobs is written");
    }
    home
}

/// The look of a scheduler of a home at `now`, with sources of the tests.
fn look_of(scheduler: &mut Scheduler, seen: &Followers, now: Timestamp) -> Looked {
    let book = seen.get::<Book>().expect("the book is followed");
    let (clock, entropy) = (SimulatedClock::new(now), SeededEntropy::new(3));
    scheduler
        .look(book, seen, now, (&clock, &entropy))
        .expect("the scheduler looks")
}

#[test]
fn the_scheduler_of_a_home_without_jobs_writes_nothing() {
    let (seen, end) = seen();
    let node = NodeId::new(end, [1; RANDOM_BYTES]);
    let without = home("sched-none", None);
    let mut scheduler = Scheduler::open(without.folder(), end, node);
    assert!(scheduler.unread().is_none());
    assert!(scheduler.jobs().names().is_empty());
    assert_eq!(look_of(&mut scheduler, &seen, end), Looked::default());
    // Nor does one whose file does not read, which says why.
    let unread = home("sched-unread", Some("[limits]\non = yes\n"));
    let mut scheduler = Scheduler::open(unread.folder(), end, node);
    let why = scheduler
        .unread()
        .expect("the file does not read")
        .to_string();
    assert!(why.contains(FILE), "{why}");
    assert!(scheduler.jobs().names().is_empty());
    assert_eq!(look_of(&mut scheduler, &seen, end), Looked::default());
    // Nor does one whose file cannot be read at all, here a folder under its name.
    let folder = home("sched-folder", None);
    std::fs::create_dir(folder.folder().join(FILE)).expect("a folder under the name of the file");
    let mut scheduler = Scheduler::open(folder.folder(), end, node);
    let why = scheduler
        .unread()
        .expect("a folder does not read as the file")
        .to_string();
    assert!(why.contains(FILE), "{why}");
    assert!(scheduler.jobs().names().is_empty());
    assert_eq!(look_of(&mut scheduler, &seen, end), Looked::default());
    // A home that switches a job on gets its timers: the run of the sample, analysed by no pass.
    let on = home("sched-on", Some("[analysis]\non = true\n"));
    let mut scheduler = Scheduler::open(on.folder(), end, node);
    assert_eq!(scheduler.unread(), None);
    let looked = look_of(&mut scheduler, &seen, end);
    assert_eq!(looked.batches.len(), 1, "{looked:?}");
    assert!(!scheduler.stopped());
}

/// Seams that write down each ask they get, and answer that they did one thing.
#[derive(Default)]
struct Seen(Mutex<Vec<String>>);

impl Seen {
    fn note(&self, what: String) -> Answer {
        self.0.lock().expect("the notes").push(what);
        Answer::Done(1)
    }
}

impl Seams for Seen {
    fn limits(&self) -> Answer {
        self.note("limits".to_owned())
    }

    fn keep_warm(&self, session: SessionId) -> Answer {
        self.note(format!("keep_warm {session}"))
    }

    fn handoff(&self, session: SessionId) -> Answer {
        self.note(format!("handoff {session}"))
    }

    fn analyse(&self) -> Answer {
        self.note("analyse".to_owned())
    }

    fn roll_up(&self, turns: &[TurnId]) -> Answer {
        self.note(format!("roll_up {}", turns.len()))
    }
}

#[test]
fn an_ask_goes_to_its_seam_and_not_joined_answers_not_built() {
    let session = SessionId::new(Timestamp::MIN, [4; RANDOM_BYTES]);
    let turn = TurnId::new(Timestamp::MIN, [6; RANDOM_BYTES]);
    let asks = [
        Ask::Limits,
        Ask::KeepWarm(session),
        Ask::Handoff(session),
        Ask::Analyse,
        Ask::RollUp(vec![turn, turn]),
    ];
    let seams = Seen::default();
    for ask in &asks {
        assert_eq!(answer(ask, &seams), Answer::Done(1));
        assert_eq!(answer(ask, &NotJoined), Answer::NotBuilt);
    }
    assert_eq!(
        seams.0.into_inner().expect("the notes"),
        [
            "limits".to_owned(),
            format!("keep_warm {session}"),
            format!("handoff {session}"),
            "analyse".to_owned(),
            "roll_up 2".to_owned(),
        ]
    );
}

#[test]
fn the_scheduler_follows_the_book_and_the_runs_analysed_and_the_turns_only_once_retention_may_run()
{
    let mut seen = Followers::new();
    follow(&mut seen).expect("the projections of the scheduler");
    assert!(seen.get::<Book>().is_some());
    assert!(seen.get::<Analysed>().is_some());
    assert_eq!(seen.get::<Turns>().is_some(), retention::may_run());
}

#[test]
fn the_book_that_the_scheduler_follows_keeps_what_stands_and_folds_with_the_group_of_its_place() {
    use hive_orch::timers::plan::Wish;
    use hive_orch::timers::record::Place;
    use hive_orch::timers::write::{self, Writing};
    use hive_store::log::fold::{Group, Key};

    let (sample, end) = seen();
    let run = sample
        .get::<Tree>()
        .and_then(|tree| tree.runs().first().map(|run| run.id))
        .expect("the run of the sample");
    // A timer at the run of the sample, set at its end.
    let place = Place {
        run: Some(run),
        ..Place::default()
    };
    let wish = Wish {
        place,
        key: None,
        due: end,
    };
    let writing = Writing {
        node: NodeId::new(end, [6; RANDOM_BYTES]),
        at: end,
    };
    let (clock, entropy) = (SimulatedClock::new(end), SeededEntropy::new(7));
    let name = "analysis".parse().expect("the name of a job");
    let (_, text) = write::set(writing, &name, &wish, &clock, &entropy).expect("a set");
    let mut store = MemoryStore::new(StoreId::new(Draw::given(Timestamp::MIN, [5; RANDOM_BYTES])));
    store
        .append(vec![text])
        .expect("the store in memory appends");
    let mut seen = Followers::new();
    follow(&mut seen).expect("the projections of the scheduler");
    assert_eq!(
        seen.get::<Book>(),
        Some(&Book::bounded()),
        "the bounded book"
    );
    seen.rebuild(&store.reader())
        .expect("the store in memory reads");
    // The framework sees the timer at the run through the book, and the fold of its group lets
    // it go.
    assert!(seen.holds(&Key::Run(run)));
    seen.forget_group(&Group::of(run));
    assert!(!seen.holds(&Key::Run(run)));
    let book = seen.get::<Book>().expect("the book is followed");
    assert!(
        book.live().is_empty() && book.timers().is_empty(),
        "{book:?}"
    );
}

/// The runs analysed that the scheduler follows fold with the group of their run, and a scheduler
/// whose analysis is on names, in what it says of a group as it folds, the run of the group that
/// has no pass; with analysis off it says nothing.
#[test]
fn the_runs_analysed_fold_with_their_group_and_the_fold_names_a_run_given_up() {
    let run = RunId::new(Timestamp::MIN, [8; RANDOM_BYTES]);
    let node = NodeId::new(Timestamp::MIN, [9; RANDOM_BYTES]);
    let took = hive_core::time::Duration::from_millis(250).expect("a length");
    let made = Draw::given(Timestamp::MIN, [10; RANDOM_BYTES]);
    let marker = hive_analyse::findings::write::marker(run, Timestamp::MIN, node, made, took)
        .expect("the marker is an event");
    let mut store = MemoryStore::new(StoreId::new(Draw::given(Timestamp::MIN, [5; RANDOM_BYTES])));
    store
        .append(vec![
            serde_json::to_string(&marker).expect("an event is JSON"),
        ])
        .expect("the store in memory appends");
    let mut marked = Followers::new();
    follow(&mut marked).expect("the projections of the scheduler");
    marked
        .rebuild(&store.reader())
        .expect("the store in memory reads");
    assert!(marked.holds(&Key::Run(run)));
    marked.forget_group(&Group::of(run));
    assert!(!marked.holds(&Key::Run(run)));
    let analysed = marked
        .get::<Analysed>()
        .expect("the runs analysed are followed");
    assert!(!analysed.has(run));
    // The run of the sample has no pass: a scheduler whose analysis is on gives it up by name.
    let (seen, end) = seen();
    let ended = seen.get::<Tree>().expect("the tree is followed").runs()[0].id;
    let book = seen.get::<Book>().expect("the book is followed");
    let on = home("analysis-folds", Some("[analysis]\non = true\n"));
    let scheduler = Scheduler::open(on.folder(), end, node);
    let said = scheduler.folding(&Group::of(ended), book, &seen);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains(&ended.to_string()), "{said:?}");
    let off = home("analysis-off", None);
    let quiet = Scheduler::open(off.folder(), end, node);
    assert_eq!(
        quiet.folding(&Group::of(ended), book, &seen),
        Vec::<String>::new()
    );
}
