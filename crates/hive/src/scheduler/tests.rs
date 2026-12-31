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

    fn propose(&self) -> Answer {
        self.note("propose".to_owned())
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
        Ask::Propose,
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
            "propose".to_owned(),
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

/// A daemon of a home over a store in memory, whose looks a test makes by hand.
struct Daemon {
    home: Home,
    scheduler: Scheduler,
    store: MemoryStore,
    seams: Seen,
    /// The seed of the ids of the next look, another for each.
    looks: u64,
}

impl Daemon {
    fn new(word: &str, jobs: &str) -> Self {
        let home = home(word, Some(jobs));
        let id = StoreId::new(Draw::given(Timestamp::MIN, [5; RANDOM_BYTES]));
        Self {
            scheduler: Self::opened(&home),
            home,
            store: MemoryStore::new(id),
            seams: Seen::default(),
            looks: 0,
        }
    }

    fn opened(home: &Home) -> Scheduler {
        let node = NodeId::new(Timestamp::MIN, [1; RANDOM_BYTES]);
        Scheduler::with(home.folder(), after(0), node, &["limits", "proposals"])
    }

    fn followed(&self) -> Followers {
        let mut seen = Followers::new();
        follow(&mut seen).expect("the projections of the scheduler");
        seen.rebuild(&self.store.reader()).expect("it reads");
        seen
    }

    fn append(&mut self, pending: Pending) {
        let appended = self.store.append(pending.batch.texts);
        self.scheduler.written(appended).expect("a commit");
    }

    /// One look at the minute, whose asks nobody answers yet.
    fn asks(&mut self, minute: i64) -> Vec<Outside> {
        self.looks += 1;
        let (now, seen) = (after(minute), self.followed());
        let book = seen.get::<Book>().expect("the book is followed");
        let (clock, entropy) = (SimulatedClock::new(now), SeededEntropy::new(self.looks));
        let looked = self.scheduler.look(book, &seen, now, (&clock, &entropy));
        let looked = looked.expect("the scheduler looks");
        for pending in looked.batches {
            self.append(pending);
        }
        looked.outside
    }

    /// One look at the minute, with the answers of the seams, and how often each job asked so far.
    fn look(&mut self, minute: i64) -> usize {
        for outside in self.asks(minute) {
            let (now, seen) = (after(minute), self.followed());
            let said = answer(&outside.ask, &self.seams);
            let done = self.scheduler.finish(outside, said, &seen, now);
            self.append(done.expect("the firing ends"));
        }
        self.seams.0.lock().expect("the notes").len()
    }

    fn mark(&self, name: &str) {
        started::leave(self.home.folder(), &name.parse().expect("a name")).expect("a mark");
    }

    fn is_marked(&self) -> bool {
        self.home.folder().join(started::FOLDER).exists()
    }
}

/// The time so many minutes after the opening of a [`Daemon`].
fn after(minute: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_765_000_000_000 + minute * 60_000).expect("a time")
}

#[test]
fn a_mark_starts_its_job_once_and_the_next_firing_follows_by_the_interval() {
    let mut daemon = Daemon::new("sched-mark", "[limits]\non = true\nevery = \"60m\"\n");
    assert_eq!((daemon.look(0), daemon.look(1)), (0, 0), "nothing is due");
    daemon.mark("limits");
    daemon.mark("limits");
    assert_eq!(daemon.look(2), 0, "the timer is set");
    assert!(
        daemon.is_marked(),
        "the mark stands until the book shows it"
    );
    assert_eq!(daemon.look(3), 1, "and it fires");
    assert!(!daemon.is_marked(), "the mark and its folder are gone");
    assert_eq!((daemon.look(4), daemon.look(62)), (1, 1), "once");
    assert_eq!(daemon.look(63), 2, "an hour after the start by hand");
}

#[test]
fn a_mark_outlives_a_stop_of_the_daemon_and_starts_its_job_once() {
    let mut daemon = Daemon::new("sched-stop", "[limits]\non = true\nevery = \"60m\"\n");
    daemon.mark("limits");
    daemon.scheduler = Daemon::opened(&daemon.home);
    assert_eq!(daemon.look(1), 0);
    // It stops after the timer was set and before the mark went.
    daemon.scheduler = Daemon::opened(&daemon.home);
    assert_eq!((daemon.look(2), daemon.look(3)), (1, 1));
    assert!(!daemon.is_marked());
}

#[test]
fn a_mark_of_a_job_that_cannot_be_started_goes_and_starts_nothing() {
    let mut daemon = Daemon::new("sched-off", "[analysis]\non = true\n");
    daemon.mark("limits");
    daemon.mark("analysis");
    assert_eq!((daemon.look(1), daemon.look(2)), (0, 0));
    assert!(!daemon.is_marked());
}

/// The person switches a job on and starts it, under a daemon that read the file before.
#[test]
fn a_mark_starts_a_job_that_was_switched_on_since_the_file_was_read() {
    for before in ["", "[limits]\non = yes\n"] {
        let mut daemon = Daemon::new("sched-since", before);
        assert_eq!(daemon.look(0), 0);
        daemon.mark("limits");
        let write = |daemon: &Daemon, text: &str| {
            std::fs::write(daemon.home.folder().join(FILE), text).expect("the file");
        };
        // While the file does not read, nobody can say, and the mark waits.
        write(&daemon, "[limits]\non = 3\n");
        assert_eq!((daemon.look(1), daemon.look(2)), (0, 0));
        assert!(daemon.is_marked());
        write(&daemon, "[limits]\non = true\nevery = \"60m\"\n");
        assert_eq!((daemon.look(3), daemon.look(4)), (0, 1), "{before}");
        assert!(!daemon.is_marked());
        assert_eq!(daemon.scheduler.unread(), None);
        assert_eq!((daemon.look(63), daemon.look(64)), (1, 2), "and by itself");
    }
}

/// A person saves the file right after the command, and it is empty or away for a moment. The jobs that
/// are on keep their timers.
#[test]
fn a_file_that_is_empty_or_away_for_a_moment_switches_no_job_off() {
    let limits = "[limits]\non = true\nevery = \"60m\"\n";
    for is_away in [false, true] {
        let mut daemon = Daemon::new("sched-saved", limits);
        let file = daemon.home.folder().join(FILE);
        let goes = || {
            if is_away {
                std::fs::remove_file(&file).expect("the file goes");
            } else {
                std::fs::write(&file, "").expect("the file is emptied");
            }
        };
        assert_eq!(daemon.look(0), 0);
        daemon.mark("proposals");
        goes();
        assert_eq!(daemon.look(1), 0);
        assert!(daemon.is_marked(), "it waits for one look more");
        std::fs::write(&file, format!("{limits}[proposals]\non = true\n")).expect("the file");
        assert_eq!((daemon.look(2), daemon.look(3)), (0, 1), "it starts");
        assert_eq!(daemon.scheduler.news(), Vec::<String>::new());
        assert_eq!((daemon.look(59), daemon.look(60)), (1, 2), "as before");
        // It stays so: the mark goes, the person is told, and what was on stays on.
        std::fs::write(&file, limits).expect("the file");
        daemon.scheduler = Daemon::opened(&daemon.home);
        daemon.mark("proposals");
        goes();
        assert_eq!((daemon.look(61), daemon.look(62)), (2, 2));
        assert!(!daemon.is_marked());
        let news = daemon.scheduler.news();
        assert!(
            matches!(&news[..], [one] if one.contains("proposals was not started")),
            "{news:?}"
        );
        assert_eq!((daemon.look(119), daemon.look(120)), (2, 3), "as before");
    }
}

/// The folder cannot be searched at the one look at which the timer fires.
#[cfg(unix)]
#[test]
fn a_mark_that_nobody_can_look_at_while_its_job_begins_starts_it_once() {
    use std::os::unix::fs::PermissionsExt as _;

    // The minutes of the looks, and which of these looks finds the folder shut. At the last row the clock
    // is set back between the look that sets the timer and the one at which it fires.
    for (minutes, shut) in [
        ([1, 2, 3, 4, 5], &[1][..]),
        ([1, 2, 3, 4, 5], &[1, 2]),
        ([5, 3, 6, 7, 8], &[1, 2]),
    ] {
        let mut daemon = Daemon::new("sched-hidden", "[limits]\non = true\nevery = \"60m\"\n");
        daemon.mark("limits");
        let folder = daemon.home.folder().join(started::FOLDER);
        for (at, minute) in minutes.into_iter().enumerate() {
            if folder.exists() {
                let mode = if shut.contains(&at) { 0o000 } else { 0o755 };
                let mode = std::fs::Permissions::from_mode(mode);
                std::fs::set_permissions(&folder, mode).expect("the rights");
            }
            daemon.look(minute);
        }
        assert_eq!(daemon.look(9), 1, "{minutes:?} {shut:?}");
        assert!(!daemon.is_marked(), "{minutes:?} {shut:?}");
    }
}

/// A job that runs is not started beside itself, by a second mark or by a clock that is set back.
#[test]
fn a_job_that_runs_is_started_once_wherever_the_clock_is_set() {
    for (name, jobs) in [
        ("limits", "[limits]\non = true\nevery = \"60m\"\n"),
        ("proposals", "[proposals]\non = true\n"),
    ] {
        let mut daemon = Daemon::new("sched-back", jobs);
        daemon.mark(name);
        assert_eq!(daemon.asks(100).len(), 0);
        assert_eq!(daemon.asks(101).len(), 1, "{name} runs");
        daemon.mark(name);
        assert_eq!(daemon.asks(102).len(), 0);
        assert!(!daemon.is_marked(), "taken while it runs");
        for minute in [70, 71, 72] {
            assert_eq!(daemon.asks(minute).len(), 0, "{name} at {minute}");
        }
    }
}

/// A mark that does not go starts its job once for each start of the daemon, and the person is told.
/// Once it goes, the next one counts.
#[cfg(unix)]
#[test]
fn a_mark_that_does_not_go_is_told_and_starts_its_job_once() {
    use std::os::unix::fs::PermissionsExt as _;

    let mut daemon = Daemon::new("sched-stuck", "[limits]\non = true\nevery = \"60m\"\n");
    daemon.mark("limits");
    let folder = daemon.home.folder().join(started::FOLDER);
    let rights = |mode| {
        let mode = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(&folder, mode).expect("the rights");
    };
    rights(0o555);
    assert_eq!((daemon.look(1), daemon.look(2)), (0, 1));
    let news = daemon.scheduler.news();
    assert!(
        matches!(&news[..], [one] if one.contains("jobs-started/limits")),
        "{news:?}"
    );
    assert_eq!((daemon.look(3), daemon.look(4)), (1, 1));
    // For one look nobody can say whether it stands.
    rights(0o000);
    assert_eq!(daemon.look(5), 1);
    rights(0o555);
    assert_eq!((daemon.look(6), daemon.look(7)), (1, 1));
    assert_eq!(daemon.scheduler.news(), Vec::<String>::new(), "told once");
    rights(0o755);
    assert_eq!(daemon.look(8), 1);
    assert!(!daemon.is_marked());
    daemon.mark("limits");
    assert_eq!(
        (daemon.look(9), daemon.look(10)),
        (1, 2),
        "a new one counts"
    );
}

/// What a link leads to is not Hive's: it is not read as a mark, made or taken away.
#[cfg(unix)]
#[test]
fn a_link_in_the_place_of_a_mark_or_of_the_folder_is_left_alone() {
    use std::os::unix::fs::symlink;

    let mut daemon = Daemon::new("sched-links", "[limits]\non = true\nevery = \"60m\"\n");
    let away = home("sched-away", None);
    let folder = daemon.home.folder().join(started::FOLDER);
    let limits = "limits".parse().expect("a name");
    let theirs = away.folder().join("limits");
    std::fs::write(&theirs, "of the person").expect("a file");
    symlink(away.folder(), &folder).expect("a link");
    assert!(started::leave(daemon.home.folder(), &limits).is_err());
    assert_eq!((daemon.look(1), daemon.look(2)), (0, 0));
    assert!(theirs.exists());
    std::fs::remove_file(&folder).expect("the link goes");
    std::fs::create_dir(&folder).expect("the folder");
    let made = away.folder().join("made");
    symlink(&made, folder.join("limits")).expect("a link");
    assert!(started::leave(daemon.home.folder(), &limits).is_err());
    assert!(!made.exists(), "nothing is made behind it");
    assert_eq!((daemon.look(3), daemon.look(4)), (0, 0));
}

/// An idle firing would be the first, and the first true pass would come a week later.
#[test]
fn the_proposals_are_off_in_a_build_that_did_not_join_their_seam() {
    let on = home("sched-joined", Some("[proposals]\non = true\n"));
    let node = NodeId::new(Timestamp::MIN, [1; RANDOM_BYTES]);
    let is_on = |scheduler: &Scheduler| {
        let names = scheduler.jobs().names();
        names.iter().any(|name| name.as_str() == proposals::NAME)
    };
    assert!(is_on(&Scheduler::open(on.folder(), after(0), node)));
    assert!(!is_on(&Scheduler::with(on.folder(), after(0), node, &[])));
}

/// The pass reads the instruction files of a person, so nobody has it who did not ask for it.
#[test]
fn a_home_that_did_not_switch_the_proposals_on_has_no_pass() {
    let node = NodeId::new(Timestamp::MIN, [1; RANDOM_BYTES]);
    for jobs in [
        None,
        Some(""),
        Some("[proposals]\non = false\n"),
        Some("[limits]\non = true\n"),
    ] {
        let mut daemon = Daemon::new("sched-not-asked", jobs.unwrap_or_default());
        if jobs.is_none() {
            std::fs::remove_file(daemon.home.folder().join(FILE)).expect("the file goes");
        }
        // As the daemon opens it, with every job that has joined.
        daemon.scheduler = Scheduler::open(daemon.home.folder(), after(0), node);
        daemon.mark(proposals::NAME);
        let week = 7 * 24 * 60;
        for minute in [0, 1, week, week + 1, 3 * week] {
            daemon.look(minute);
        }
        let notes = daemon.seams.0.into_inner().expect("the notes");
        let passes = notes.iter().filter(|note| *note == "propose").count();
        assert_eq!(passes, 0, "{jobs:?}: {notes:?}");
    }
}

#[test]
fn the_proposals_fire_at_once_and_once_for_the_weeks_that_nothing_looked() {
    let mut daemon = Daemon::new("sched-week", "[proposals]\non = true\n");
    let week = 7 * 24 * 60;
    assert_eq!((daemon.look(0), daemon.look(1)), (0, 1), "set, then fired");
    assert_eq!(daemon.look(week), 1);
    daemon.scheduler = Daemon::opened(&daemon.home);
    assert_eq!(daemon.look(3 * week), 2, "one firing for two weeks");
    assert_eq!(daemon.look(3 * week + 1), 2);
    let notes = daemon.seams.0.into_inner().expect("the notes");
    assert_eq!(notes, ["propose", "propose"]);
}
