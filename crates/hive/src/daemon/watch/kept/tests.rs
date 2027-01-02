//! The tests of the watch over a restart: the file of the home and the start over processes that
//! the tests tell of, and a daemon that starts, stops and ends in the middle of a write over the
//! system's own processes.

use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::spine::{EndCause, SessionEnd};
use hive_core::time::Duration;
use hive_testkit::runner::home::Home;

use super::super::tests::{Told, draw_session, ends, hook, hub, minute, post, record, tick, ticks};
use super::*;
use crate::daemon::diagnostics::Queue;
use crate::daemon::harness::testing::Claude;
use crate::daemon::holder::{self, Holder, Holders, Whose, climbed};
use crate::daemon::hub::testing::Hubbed;
use crate::daemon::hub::{Request, Served};
use crate::daemon::listen::{self, Config, Started};
use crate::daemon::spool::Note;
use crate::daemon::watch::keepers::tests::{record_of, write_record};
use crate::daemon::watch::{HARNESS_PROCESS, Looked, Start};

/// The boot of the system of a test that tells what runs.
const BOOT: Uuid = Uuid::from_u128(0x5a);

/// A home of a test.
fn home() -> Home {
    Home::new("watch").expect("a home of the test")
}

/// The watch that a daemon of `home` starts with where `processes` says what runs, in the boot
/// `boot` and on the clock `clock`, with what it says.
fn start_on(
    home: &Home,
    processes: Arc<dyn Processes>,
    boot: Option<Uuid>,
    clock: &SimulatedClock,
) -> (Watched, Queue) {
    let (said, lines) = Diagnostics::new();
    let watched = Watched::kept_in(home.folder(), (processes, boot), clock, &said);
    (watched, lines)
}

/// [`start_on`], where `told` says what runs, in the boot of the tests and at their time, once it
/// is held that the start had nothing to say.
fn start(home: &Home, told: &Arc<Told>) -> Watched {
    let clock = SimulatedClock::new(minute(0));
    let (watched, lines) = start_on(home, Arc::clone(told) as _, Some(BOOT), &clock);
    assert_eq!(lines.taken(), "", "the start has nothing to say");
    watched
}

/// A hub of a test that watches in `home`, as a daemon that starts there does.
fn hub_in(home: &Home, told: &Arc<Told>) -> Hubbed {
    let hubbed = hub(told);
    *hubbed.hub.watched() = start(home, told);
    hubbed
}

/// The harness of a session, held under the process `id` made at `made`.
fn under(id: u32, made: u64) -> Held {
    Held::Under(Process { id, made })
}

/// What the watch follows, in the order of the sessions: [`Watched::harnesses`] without the
/// processes that it keeps beside.
fn followed(watched: &Watched) -> Vec<(SessionId, Held)> {
    let sessions = watched.sessions.iter();
    sessions
        .map(|(session, hold)| (*session, hold.held))
        .collect()
}

/// [`followed`], without its sessions.
fn held(watched: &Watched) -> Vec<Held> {
    let followed = followed(watched);
    followed.into_iter().map(|(_, held)| held).collect()
}

/// The file of `home`.
fn file(home: &Home) -> PathBuf {
    home.folder().join(WATCH_FILE)
}

/// What the file of `home` holds.
fn kept(home: &Home) -> KeptWatch {
    read(&file(home))
        .expect("the file reads")
        .expect("the file is there")
}

/// Writes a file of `home` that holds each of `held`: a session with the id and the time of its
/// process, named by a hook at the time of the tests.
fn write_kept(home: &Home, held: &[(SessionId, u32, u64)]) {
    let held = held.iter().map(|&(session, process, made)| KeptHold {
        session,
        process,
        made,
        fired: minute(0),
        by_record: false,
    });
    let kept = KeptWatch {
        version: VERSION,
        boot: Some(BOOT),
        held: held.collect(),
        named: Vec::new(),
        unnamed: BTreeMap::new(),
        reported: BTreeMap::new(),
        nameless: Nameless::default(),
    };
    write(&file(home), &kept).expect("the file is written");
}

/// Over a restart the process of a session that sent no hook since is still that session's: the
/// file holds it from the hook that named it on, with no tick between, and the start holds it once
/// the system says that it runs.
#[test]
fn a_session_that_sent_no_hook_since_a_restart_is_held_under_its_process() {
    let (home, told) = (home(), Arc::new(Told::default()));
    told.runs(41, 7);
    let mut hubbed = hub_in(&home, &told);
    assert!(!file(&home).exists(), "a watch of nothing keeps no file");
    assert_eq!(
        post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
        200
    );
    let before = hubbed.hub.watched().harnesses();
    assert_eq!(held(&hubbed.hub.watched()), [under(41, 7)]);
    let again = start(&home, &told);
    assert_eq!(
        again.harnesses(),
        before,
        "Watched::watch keeps what it changed before it ends: crates/hive/src/daemon/watch.rs"
    );
}

/// A process that the system made at another time under the id of a kept one, one that is gone,
/// and one that the system refuses to tell of are no harness of the session, and the start holds
/// none of them. The next write leaves them out of the file.
#[test]
fn a_later_process_under_the_id_of_a_harness_is_not_held() {
    let (home, told) = (home(), Arc::new(Told::default()));
    let sessions = [1, 2, 3, 4].map(draw_session);
    write_kept(
        &home,
        &[
            (sessions[0], 41, 7),
            (sessions[1], 42, 7),
            (sessions[2], 43, 7),
            (sessions[3], 44, 7),
        ],
    );
    told.runs(41, 7);
    told.runs(42, 8);
    told.ended(43);
    told.refuses(44);
    let mut watched = start(&home, &told);
    assert_eq!(
        watched.harnesses(),
        [(sessions[0], under(41, 7))],
        "Watched::ask_of_the_untold holds a process that runs as it was made alone"
    );
    watched.look(|_| false);
    let sessions_kept: Vec<_> = kept(&home).held.iter().map(|kept| kept.session).collect();
    assert_eq!(sessions_kept, [sessions[0]]);
}

/// A process of which the system does not tell at the start is held, and never as gone. Each tick
/// asks again: once the system says that the process is gone, the watch lets go of the session and
/// ends nothing, as where the start had found it gone; and once it says that the process runs, the
/// session is held as any other, and ends `lost` at the second tick that finds its harness gone.
#[test]
fn a_process_of_which_the_system_does_not_tell_is_held_and_never_ends_its_session() {
    let (home, told) = (home(), Arc::new(Told::default()));
    told.runs(41, 7);
    told.runs(42, 7);
    let mut hubbed = hub_in(&home, &told);
    for (session, process) in [("goes", "41"), ("stays", "42")] {
        let input = hook("SessionStart", session);
        assert_eq!(post(&mut hubbed, &input, Some(process)), 200);
    }
    told.fails(41);
    told.fails(42);
    *hubbed.hub.watched() = start(&home, &told);
    let both = |hubbed: &Hubbed| {
        let mut both = held(&hubbed.hub.watched());
        both.sort_unstable_by_key(|held| held.id());
        both
    };
    assert_eq!(both(&hubbed), [under(41, 7), under(42, 7)], "unanswered");
    ticks(&mut hubbed, 3);
    assert_eq!(both(&hubbed), [under(41, 7), under(42, 7)], "still so");
    told.ended(41);
    told.runs(42, 7);
    ticks(&mut hubbed, 3);
    assert_eq!(both(&hubbed), [under(42, 7)], "one is gone and one runs");
    assert_eq!(
        ends(&hubbed),
        Vec::<String>::new(),
        "its harness may have gone while no daemon ran, and the importer has not looked: Watched::look asks of the untold first"
    );
    told.ended(42);
    tick(&mut hubbed);
    assert_eq!(ends(&hubbed), Vec::<String>::new(), "the first tick");
    tick(&mut hubbed);
    assert_eq!(ends(&hubbed), ["lost"], "a harness that ran since");
}

/// The start asks of each process that still runs whether the system shows its environment, so a
/// session with more rights than the daemon is told as one before the first tick and the first hook.
/// No later look asks again.
#[test]
fn a_start_tells_the_sessions_with_more_rights_than_the_daemon() {
    let (home, told) = (home(), Arc::new(Told::default()));
    let [one, two] = [1, 2].map(draw_session);
    write_kept(&home, &[(one, 41, 7), (two, 42, 7)]);
    told.runs(41, 7);
    told.runs(42, 7);
    told.shows(42, Shown::Closed);
    let clock = SimulatedClock::new(minute(0));
    let (mut watched, _lines) = start_on(&home, Arc::clone(&told) as _, Some(BOOT), &clock);
    assert_eq!(watched.closed(), Some((two, 42)));
    assert_eq!(told.asked_shown(), [41, 42]);
    assert_eq!(watched.look(|_| false), Looked::default());
    assert_eq!(told.asked_shown(), Vec::<u32>::new());
    assert_eq!(watched.closed(), Some((two, 42)));
}

/// Processes of a test that ended, of which the system tells at each question that `fails` does not
/// name.
struct Flaky {
    asked: Mutex<usize>,
    fails: &'static [usize],
}

impl Processes for Flaky {
    fn process(&self, _: u32) -> Seen {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        *asked += 1;
        if self.fails.contains(&*asked) {
            Seen::Unanswered
        } else {
            Seen::Gone
        }
    }

    fn role(&self, _: Process) -> Role {
        Role::Harness
    }

    fn shown(&self, _: Process) -> Shown {
        Shown::Open
    }
}

/// A tick asks once of a process of which the system has not told since the start, so no two ticks
/// find it gone between questions that fail: the session does not end, and the watch lets go of it
/// at the first tick at which the system says that the process is gone.
#[test]
fn a_tick_asks_once_of_a_process_of_which_the_system_has_not_told() {
    let home = home();
    write_kept(&home, &[(draw_session(1), 41, 7)]);
    let flaky = Flaky {
        asked: Mutex::new(0),
        // The start, the first tick, and where a tick asked twice, the second one.
        fails: &[1, 2, 4],
    };
    let clock = SimulatedClock::new(minute(0));
    let (mut watched, _lines) = start_on(&home, Arc::new(flaky), Some(BOOT), &clock);
    assert!(watched.look(|_| false).is_empty(), "the first tick");
    assert_eq!(held(&watched), [under(41, 7)], "the system has not told");
    assert!(
        watched.look(|_| false).is_empty(),
        "Watched::look finds gone what the system told of alone: crates/hive/src/daemon/watch.rs"
    );
    assert!(watched.is_empty(), "the second tick let go of it");
}

/// A file that is empty, cut short, no such file, of another version, or past the bound names no
/// process. The start says so once, and the file is written anew.
#[test]
fn a_file_that_does_not_read_holds_nothing_and_is_written_anew() {
    let whole = {
        let home = home();
        write_kept(&home, &[(draw_session(1), 41, 7)]);
        fs::read_to_string(file(&home)).expect("the file reads")
    };
    let cut = &whole[..whole.len() - 2];
    let later = whole.replacen("\"version\":1", "\"version\":2", 1);
    assert_ne!(later, whole, "the file states its version");
    let long = format!("{whole}{}", " ".repeat(FILE_MOST));
    for text in ["", cut, "[41]", "{\"version\":1}", &later, &long] {
        let (home, told) = (home(), Arc::new(Told::default()));
        told.runs(41, 7);
        told.runs(42, 7);
        fs::write(file(&home), text).expect("the file is written");
        let clock = SimulatedClock::new(minute(0));
        let (mut watched, lines) = start_on(&home, Arc::clone(&told) as _, Some(BOOT), &clock);
        let shown = &text[..text.len().min(80)];
        assert!(watched.is_empty(), "nothing is held of {shown:?}");
        let said = lines.taken();
        assert_eq!(said.lines().count(), 1, "one line of {shown:?}: {said}");
        assert!(said.contains(WATCH_FILE), "it names the file: {said}");
        watched.look(|_| false);
        assert_eq!(kept(&home).held, [], "the first tick wrote it: {shown:?}");
        let session = draw_session(2);
        watched.watch(&[session], 42, minute(1));
        assert_eq!(start(&home, &told).harnesses(), [(session, under(42, 7))]);
    }
}

/// A file of another boot of the system names nothing that runs, though the system names a process
/// of the id and the time of an entry, as Linux may, which counts the time of a process from its
/// boot. So does a file on Linux where the system does not say which boot this is. The other
/// systems name no boot.
#[test]
fn a_file_of_another_boot_of_the_system_holds_nothing() {
    let (home, told) = (home(), Arc::new(Told::default()));
    told.runs(41, 7);
    write_kept(&home, &[(draw_session(1), 41, 7)]);
    let clock = SimulatedClock::new(minute(0));
    assert_eq!(start(&home, &told).len(), 1, "its own boot");
    for boot in [Some(Uuid::from_u128(0x5b)), None] {
        write_kept(&home, &[(draw_session(1), 41, 7)]);
        let (mut watched, lines) = start_on(&home, Arc::clone(&told) as _, boot, &clock);
        assert!(
            watched.is_empty(),
            "the boot {boot:?}: in_this_boot in crates/hive/src/daemon/watch/kept.rs"
        );
        assert_eq!(lines.taken(), "", "a restart of the system is no error");
        watched.look(|_| false);
        let now = kept(&home);
        assert_eq!((now.boot, now.held), (boot, vec![]), "the first tick");
    }
    assert!(!in_this_boot(None, Some(BOOT)), "a file that names no boot");
    assert_eq!(
        in_this_boot(None, None),
        !cfg!(target_os = "linux"),
        "Linux counts from the boot, and a boot that it does not name is any boot"
    );
}

/// Two daemons of two homes keep each its own watch.
#[test]
fn two_homes_keep_each_its_own_watch() {
    let (one, two, told) = (home(), home(), Arc::new(Told::default()));
    told.runs(41, 7);
    told.runs(42, 7);
    let sessions = [1, 2].map(draw_session);
    start(&one, &told).watch(&[sessions[0]], 41, minute(0));
    start(&two, &told).watch(&[sessions[1]], 42, minute(0));
    assert_eq!(
        start(&one, &told).harnesses(),
        [(sessions[0], under(41, 7))]
    );
    assert_eq!(
        start(&two, &told).harnesses(),
        [(sessions[1], under(42, 7))]
    );
}

/// A hook that finds its session held under the process that it names writes nothing, however many
/// come, and so does a tick that finds nothing changed. A hook that names another process that runs
/// writes the file.
#[test]
fn a_hook_that_finds_its_session_held_writes_nothing() {
    let (home, told) = (home(), Arc::new(Told::default()));
    told.runs(41, 7);
    told.runs(42, 7);
    let mut hubbed = hub_in(&home, &told);
    assert_eq!(
        post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
        200
    );
    fs::remove_file(file(&home)).expect("the file was written");
    for _ in 0..3 {
        assert_eq!(
            post(&mut hubbed, &hook("PreToolUse", "one"), Some("41")),
            200
        );
        assert!(
            !file(&home).exists(),
            "Watched::hold says a change where there is none: crates/hive/src/daemon/watch.rs"
        );
        tick(&mut hubbed);
        assert!(!file(&home).exists(), "Watched::keep writes what is kept");
    }
    assert_eq!(
        post(&mut hubbed, &hook("PreToolUse", "one"), Some("42")),
        200
    );
    assert_eq!(held(&start(&home, &told)), [under(42, 7)]);
}

/// A session that a hook moves to a process that is gone, or whose question fails, leaves the file:
/// the process that the file held is no longer its harness, and a start does not hold it.
#[test]
fn a_session_that_moved_to_a_process_with_no_time_leaves_the_file() {
    for (n, moved) in [Seen::Gone, Seen::Unanswered, Seen::Refused]
        .into_iter()
        .enumerate()
    {
        let (home, told) = (home(), Arc::new(Told::default()));
        let session = draw_session(1);
        told.runs(41, 7);
        let mut watched = start(&home, &told);
        watched.watch(&[session], 41, minute(0));
        assert_eq!(kept(&home).held.len(), 1);
        told.fails(41);
        told.says(42, moved);
        watched.watch(&[session], 42, minute(1));
        assert_eq!(kept(&home).held, [], "the case {n}, {moved:?}");
    }
}

/// A session that ended leaves the file at the tick after the one that let go of it.
#[test]
fn a_session_that_ended_leaves_the_file_on_a_tick() {
    let (home, told) = (home(), Arc::new(Told::default()));
    told.runs(41, 7);
    let mut hubbed = hub_in(&home, &told);
    for point in ["SessionStart", "SessionEnd"] {
        assert_eq!(post(&mut hubbed, &hook(point, "one"), Some("41")), 200);
    }
    assert_eq!(kept(&home).held.len(), 1);
    ticks(&mut hubbed, 2);
    assert_eq!(kept(&home).held, []);
}

/// A session that the ticks ended `lost` leaves the file at the tick after.
#[test]
fn a_session_that_ended_lost_leaves_the_file_on_a_tick() {
    let (home, told) = (home(), Arc::new(Told::default()));
    told.runs(41, 7);
    let mut hubbed = hub_in(&home, &told);
    let start = hook("SessionStart", "one");
    assert_eq!(post(&mut hubbed, &start, Some("41")), 200);
    told.ended(41);
    ticks(&mut hubbed, 2);
    assert_eq!(ends(&hubbed), ["lost"]);
    assert_eq!(
        kept(&home).held.len(),
        1,
        "the job of the tick wrote no file"
    );
    tick(&mut hubbed);
    assert_eq!(
        kept(&home).held,
        [],
        "Watched::ended says no change: crates/hive/src/daemon/watch.rs"
    );
}

/// A session that a record of the harness holds is kept as held by it, so that a record that names
/// another session for the process lets go of it after a restart as before, and does not let go of
/// one that a hook named.
#[test]
fn a_session_held_by_a_record_is_let_go_by_it_after_a_restart() {
    let (home, told) = (home(), Arc::new(Told::default()));
    told.runs(52, 7);
    told.runs(53, 7);
    let [by_record, by_hook] = [1, 2].map(draw_session);
    let mut watched = start(&home, &told);
    let named = record(52, 7, "one", minute(0));
    watched.watch_record(by_record, &named, minute(0));
    watched.keep();
    watched.watch(&[by_hook], 53, minute(0));
    let mut again = start(&home, &told);
    assert_eq!(again.len(), 2);
    again.moved_on(&record(52, 7, "other", minute(1)), None);
    again.moved_on(&record(53, 7, "other", minute(1)), None);
    assert_eq!(followed(&again), [(by_hook, under(53, 7))]);
    again.look(|_| false);
    assert_eq!(kept(&home).held.len(), 1, "it leaves the file on the tick");
}

/// The tick keeps what the records of the live processes named, before the lock of the hub goes.
#[test]
fn the_tick_keeps_what_the_records_named() {
    let (home, told) = (home(), Arc::new(Told::default()));
    told.runs(52, 7);
    let mut hubbed = hub_in(&home, &told);
    assert_eq!(post(&mut hubbed, &hook("SessionStart", "one"), None), 200);
    hubbed.hub.looked(crate::daemon::quiet::Look {
        harness: "claude-code".to_owned(),
        grown: std::collections::BTreeSet::new(),
        found: std::collections::BTreeSet::new(),
        left: std::collections::BTreeSet::new(),
        began: minute(0),
        ended: minute(0),
        whole: true,
        is_cut: false,
        records: hive_claude::sessions::Read {
            records: vec![record(52, 7, "one", minute(0))],
            ..hive_claude::sessions::Read::default()
        },
    });
    tick(&mut hubbed);
    assert_eq!(held(&start(&home, &told)), [under(52, 7)]);
}

/// A write that fails leaves the session held, is said once, and is tried again by each tick until
/// one passes.
#[test]
fn a_write_that_fails_is_said_once_and_tried_again_on_each_tick() {
    let (home, told) = (home(), Arc::new(Told::default()));
    told.runs(41, 7);
    let mut hubbed = hub(&told);
    let clock = SimulatedClock::new(minute(0));
    let (watched, lines) = start_on(&home, Arc::clone(&told) as _, Some(BOOT), &clock);
    *hubbed.hub.watched() = watched;
    // A folder in the place of the file, onto which no file is moved.
    fs::create_dir(file(&home)).expect("a folder");
    assert_eq!(
        post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
        200,
        "the hook is taken"
    );
    assert_eq!(held(&hubbed.hub.watched()), [under(41, 7)]);
    ticks(&mut hubbed, 2);
    let said = lines.taken();
    assert_eq!(said.lines().count(), 1, "said once: {said}");
    assert!(said.contains("are not kept in"), "{said}");
    fs::remove_dir(file(&home)).expect("the folder goes");
    tick(&mut hubbed);
    assert_eq!(held(&start(&home, &told)), [under(41, 7)]);
    // A write passed since, so the next one that fails is said again.
    fs::remove_file(file(&home)).expect("the file was written");
    fs::create_dir(file(&home)).expect("a folder");
    told.runs(42, 7);
    let on = hook("PreToolUse", "one");
    assert_eq!(post(&mut hubbed, &on, Some("42")), 200);
    ticks(&mut hubbed, 2);
    assert_eq!(lines.taken().lines().count(), 1, "a new row of failures");
}

/// Processes of a test each question of which takes 400 ms of the clock of the test.
struct Slow {
    told: Arc<Told>,
    clock: Arc<SimulatedClock>,
}

impl Processes for Slow {
    fn process(&self, id: u32) -> Seen {
        self.clock
            .advance(Duration::from_millis(400).expect("a duration"));
        self.told.process(id)
    }

    fn role(&self, process: Process) -> Role {
        self.told.role(process)
    }

    fn shown(&self, process: Process) -> Shown {
        self.told.shown(process)
    }
}

/// The start asks the system for a second at the most. The processes that it did not come to are
/// held as those of which the system did not tell, and the first tick asks of them.
#[test]
fn a_start_asks_for_a_second_at_the_most_and_the_first_tick_asks_the_rest() {
    let (home, told) = (home(), Arc::new(Told::default()));
    let entries: Vec<_> = (1..=5_u8)
        .map(|n| (draw_session(u64::from(n)), 40 + u32::from(n), 7))
        .collect();
    write_kept(&home, &entries);
    let clock = Arc::new(SimulatedClock::new(minute(0)));
    let slow = Slow {
        told,
        clock: Arc::clone(&clock),
    };
    // No process of the file runs any more.
    let (mut watched, _lines) = start_on(&home, Arc::new(slow), Some(BOOT), &clock);
    let asked = clock.now().since(minute(0)).expect("a duration");
    assert_eq!(
        asked.as_millis(),
        1_200,
        "ASK_FOR_MS bounds the questions, and the one under way ends"
    );
    assert_eq!(watched.len(), 2, "the two that it did not come to");
    watched.look(|_| false);
    assert!(watched.is_empty(), "the first tick asked of them");
    assert_eq!(kept(&home).held, [], "and wrote what the system said");
}

/// A time of the file that lies after the start counts as the start, so that the next hook of the
/// session takes it back from whatever process the file named.
#[test]
fn a_time_of_the_file_after_the_start_holds_no_hook_back() {
    let (home, told) = (home(), Arc::new(Told::default()));
    told.runs(41, 7);
    told.runs(42, 7);
    let session = draw_session(1);
    let ahead = KeptHold {
        session,
        process: 41,
        made: 7,
        fired: minute(60),
        by_record: false,
    };
    let kept = KeptWatch {
        version: VERSION,
        boot: Some(BOOT),
        held: vec![ahead],
        named: Vec::new(),
        unnamed: BTreeMap::new(),
        reported: BTreeMap::new(),
        nameless: Nameless::default(),
    };
    write(&file(&home), &kept).expect("the file is written");
    let mut watched = start(&home, &told);
    assert_eq!(held(&watched), [under(41, 7)]);
    watched.watch(&[session], 42, minute(1));
    assert_eq!(
        held(&watched),
        [under(42, 7)],
        "KeptHold::hold in crates/hive/src/daemon/watch/kept.rs"
    );
}

/// The file keeps when the hook that named a process was fired: after a restart, a late hook of the
/// earlier process of the session, which runs as well, changes nothing.
#[test]
fn a_late_hook_of_an_earlier_process_changes_nothing_after_a_restart() {
    let (home, told) = (home(), Arc::new(Told::default()));
    told.runs(41, 7);
    told.runs(42, 7);
    let session = draw_session(1);
    let mut watched = start(&home, &told);
    watched.watch(&[session], 41, minute(-10));
    watched.watch(&[session], 42, minute(-5));
    let mut again = start(&home, &told);
    again.watch(&[session], 41, minute(-7));
    assert_eq!(
        held(&again),
        [under(42, 7)],
        "KeptHold::of keeps the time of the hook: crates/hive/src/daemon/watch/kept.rs"
    );
}

/// The file keeps that the last start of a session named no harness, with the processes that were named for
/// it before: after a restart neither a record nor a hook of one of them holds the session, and what comes
/// from it is the session's while it runs. Where it was killed and left its record, no tick after the restart
/// ends the session for it. So it is where the file reads only after such a start. A file of a build that kept
/// none of this reads.
#[test]
fn a_start_that_named_no_harness_is_kept_over_a_restart() {
    let (other, home, told) = (home(), home(), Arc::new(Told::default()));
    told.runs(41, 7);
    told.runs(42, 7);
    let session = draw_session(1);
    let again = [Start {
        session,
        resumed: true,
    }];
    let named = record(41, 7, "one", minute(3));
    let held_by_none = |watched: &mut Watched, runs: bool| {
        for _ in 0..3 {
            assert!(watched.look(|_| false).gone.is_empty(), "nothing is lost");
            // Before a hook of the process names it again.
            let of_the_first = watched.harnesses() == [(session, under(41, 7))];
            assert_eq!(of_the_first, runs, "what comes from it is the session's");
            watched.watch_record(session, &named, minute(3));
            watched.watch(&[session], 41, minute(4));
            assert!(!watched.holds(session) && !watched.knows(session));
            assert_eq!(watched.may_wait(session), runs, "no silence ends it");
        }
    };
    let mut watched = start(&home, &told);
    watched.watch(&[session], 41, minute(-5));
    watched.started(&again, None, minute(-4));
    // The home keeps it at once and not at the next tick, as a daemon that is killed has none.
    held_by_none(&mut start(&home, &told), true);
    held_by_none(&mut start(&home, &told), true);
    held_by_none(&mut watched, true);
    told.ended(41);
    held_by_none(&mut start(&home, &told), false);
    let mut later = start(&home, &told);
    let before = &later.unnamed[&session].before;
    assert_eq!(
        *before,
        std::collections::BTreeSet::from([(41, 7)]),
        "Unnamed::before"
    );
    later.watch(&[session], 42, minute(5));
    assert!(!later.knows(session), "a process that was not named before");
    later.started(&again, Some(42.into()), minute(6));
    later.watch(&[session], 42, minute(6));
    assert!(later.knows(session), "a start names it");
    assert!(start(&home, &told).holds(session), "and the file does");

    // The daemon ran at no start of the session but the last, which named none.
    let mut first = start(&other, &told);
    first.started(&again, None, minute(-2));
    let mut then = start(&other, &told);
    then.watch(&[session], 42, minute(-3));
    assert!(!then.holds(session), "a hook of before that start");

    // The start came before the file could be read, which names the earlier process.
    told.runs(41, 7);
    write_kept(&home, &[(session, 41, 7)]);
    let closed = shut(&file(&home));
    let clock = SimulatedClock::new(minute(0));
    let (mut late, _lines) = start_on(&home, Arc::clone(&told) as _, Some(BOOT), &clock);
    late.started(&again, None, minute(1));
    drop(closed);
    late.look(|_| false);
    held_by_none(&mut late, true);

    let text = std::fs::read_to_string(file(&home)).expect("the file");
    let mut older: serde_json::Value = serde_json::from_str(&text).expect("it reads");
    let fields = older.as_object_mut().expect("fields");
    let took = ["named", "unnamed", "reported"].map(|field| fields.remove(field));
    assert!(took.iter().all(Option::is_some), "the premise: {took:?}");
    std::fs::write(file(&home), older.to_string()).expect("a file of an earlier build");
    let mut earlier = start(&home, &told);
    assert!(!earlier.holds(session));
    earlier.watch(&[session], 41, minute(4));
    assert!(earlier.knows(session));
}

/// A process that a hook names first while a start that named no harness stands makes the session known no more
/// than one of before it. What comes from it is the session's all the same, also after a restart.
#[test]
fn a_process_that_is_named_while_such_a_start_stands_counts_as_one_of_the_session() {
    let (home, told) = (home(), Arc::new(Told::default()));
    told.runs(43, 7);
    let session = draw_session(1);
    let again = Start {
        session,
        resumed: true,
    };
    let mut watched = start(&home, &told);
    watched.started(&[again], None, minute(-2));
    watched.watch(&[session], 43, minute(-1));
    for watched in [&watched, &start(&home, &told)] {
        assert!(!watched.knows(session), "the premise");
        assert_eq!(watched.harnesses(), [(session, under(43, 7))]);
    }
}

/// The file of an earlier build says neither whether a hook named a process nor whether one said that its harness
/// names none. A daemon that starts with it keeps what else it says: the start that named no harness, and the
/// process that is the session's.
#[test]
fn a_file_that_does_not_say_who_named_a_process_keeps_the_rest() {
    let (home, told) = (home(), Arc::new(Told::default()));
    told.runs(41, 7);
    let session = draw_session(1);
    let mut before = start(&home, &told);
    before.watch(&[session], 41, minute(-3));
    before.acts_unnamed(&[session], minute(-2));
    let text = std::fs::read_to_string(file(&home)).expect("the file");
    let mut older: serde_json::Value = serde_json::from_str(&text).expect("it reads");
    let id = session.to_string();
    let took = [
        ("/named/0", "by_a_hook"),
        (&*format!("/unnamed/{id}"), "says_so"),
    ]
    .map(|(at, field)| {
        let fields = older
            .pointer_mut(at)
            .and_then(serde_json::Value::as_object_mut);
        fields.expect("an entry").remove(field)
    });
    assert_eq!(took, [Some(true.into()), Some(true.into())], "the premise");
    std::fs::write(file(&home), older.to_string()).expect("a file of an earlier build");
    let mut then = start(&home, &told);
    then.watch(&[session], 41, minute(1));
    assert!(!then.knows(session), "the start stands");
    assert_eq!(then.harnesses(), [(session, under(41, 7))]);
}

/// How often a hook said that its harness names no process outlives a restart of the daemon and one of the system,
/// also where the file reads only after the first of the new ones. A home without the file says none.
#[test]
fn how_often_no_process_was_named_is_kept_over_a_restart_of_the_system() {
    let (home, told) = (home(), Arc::new(Told::default()));
    let counted = |hooks: u64, at: i64| Nameless {
        hooks,
        last: Some(minute(at)),
    };
    assert_eq!(nameless(home.folder()), Nameless::default());
    let again = Start {
        session: draw_session(1),
        resumed: true,
    };
    let mut watched = start(&home, &told);
    for at in [1, 2, 2] {
        watched.none_named(minute(at));
        watched.started(&[again], None, minute(at));
    }
    assert_eq!(nameless(home.folder()), counted(2, 2));
    let closed = shut(&file(&home));
    let clock = SimulatedClock::new(minute(3));
    let boot = Some(Uuid::from_u128(0x0c));
    let (mut then, _lines) = start_on(&home, Arc::clone(&told) as _, boot, &clock);
    then.none_named(minute(4));
    drop(closed);
    then.look(|_| false);
    then.keep();
    assert_eq!(nameless(home.folder()), counted(3, 4));
}

/// After a restart the record of a harness names the process first. A harness that nobody names acts then: it is
/// another one where a hook had named the process before the restart, and not where its record alone had.
#[test]
fn the_home_keeps_whether_a_hook_named_a_process() {
    for by_a_hook in [true, false] {
        let (home, told) = (home(), Arc::new(Told::default()));
        told.runs(41, 7);
        let session = draw_session(1);
        let left = record(41, 7, "one", minute(-1));
        let mut watched = start(&home, &told);
        watched.watch_record(session, &left, minute(-1));
        watched.look(|_| false);
        if by_a_hook {
            watched.watch(&[session], 41, minute(-1));
        }
        let mut then = start(&home, &told);
        then.watch_record(session, &left, minute(1));
        assert!(then.knows(session), "the premise");
        then.acts_unnamed(&[session], minute(2));
        assert_eq!(then.knows(session), !by_a_hook, "by a hook: {by_a_hook}");
        // The home is written at the first act, and not at each one after it.
        std::fs::remove_file(file(&home)).expect("the file of the watch");
        then.acts_unnamed(&[session], minute(3));
        assert!(!file(&home).exists(), "by a hook: {by_a_hook}");
    }
}

/// A process that went on in another session is in the one of before no more, also after a restart and a hook of between
/// its start and its end that comes late, until a hook of it says that it came back. A file of an earlier build does not say
/// that it left, so it counts as one that did not.
#[test]
fn the_home_keeps_who_left_a_session() {
    for (what, is_told, is_in) in [
        ("as this build writes it", true, false),
        ("as an earlier one did", false, true),
    ] {
        let (home, told) = (home(), Arc::new(Told::default()));
        told.runs(41, 7);
        let session = draw_session(1);
        let in_it = [Process { id: 41, made: 7 }];
        let mut watched = start(&home, &told);
        watched.watch(&[session], 41, minute(-5));
        assert_eq!(watched.are_in(session), in_it, "{what}");
        watched.left(session, 41, minute(-2));
        watched.reported_end(session, 41, minute(-2));
        assert_eq!(watched.are_in(session), [], "{what}");
        if !is_told {
            let text = std::fs::read_to_string(file(&home)).expect("the file");
            let mut older: serde_json::Value = serde_json::from_str(&text).expect("it reads");
            let naming = older.pointer_mut("/named/0");
            let naming = naming.and_then(serde_json::Value::as_object_mut);
            let took = naming.expect("an entry").remove("left");
            assert!(took.is_some_and(|left| !left.is_null()), "the premise");
            std::fs::write(file(&home), older.to_string()).expect("a file of before");
        }
        let mut then = start(&home, &told);
        assert_eq!(then.are_in(session).len(), usize::from(is_in), "{what}");
        then.watch(&[session], 41, minute(-3));
        assert_eq!(then.are_in(session).len(), usize::from(is_in), "{what}");
        then.watch(&[session], 41, minute(1));
        let mut later = start(&home, &told);
        for watched in [&mut then, &mut later] {
            assert_eq!(watched.are_in(session), in_it, "{what}: it came back");
        }
    }
}

/// A harness that nobody names acts after a start of the daemon, before the file of the home reads. Once it
/// does, it says that a hook named another harness, so the last act counts, but where a start that names its
/// harness came after it.
#[test]
fn an_act_before_the_file_reads_counts_once_it_does() {
    let session = draw_session(1);
    let again = [Start {
        session,
        resumed: true,
    }];
    for (started_at, knows) in [(None, false), (Some(1), false), (Some(3), true)] {
        let (home, told) = (home(), Arc::new(Told::default()));
        told.runs(41, 7);
        start(&home, &told).watch(&[session], 41, minute(-9));
        let closed = shut(&file(&home));
        let clock = SimulatedClock::new(minute(0));
        let (mut watched, _lines) = start_on(&home, Arc::clone(&told) as _, Some(BOOT), &clock);
        if let Some(at) = started_at {
            watched.started(&again, Some(41.into()), minute(at));
        }
        for at in [0, 2] {
            watched.acts_unnamed(&[session], minute(at));
        }
        drop(closed);
        watched.look(|_| false);
        watched.watch(&[session], 41, minute(4));
        assert_eq!(watched.knows(session), knows, "a start at {started_at:?}");
    }
}

/// A daemon that starts again serves the hooks at once and takes the spool beside them. So the start that named
/// no harness may come after a hook of the earlier process that is later than it, and counts all the same,
/// whatever the file says of the time at which that process was named, and also where it comes before the file
/// reads.
#[test]
fn a_late_start_that_named_no_harness_counts_after_a_restart() {
    let (one, told) = (home(), Arc::new(Told::default()));
    told.runs(41, 7);
    let session = draw_session(1);
    let again = [Start {
        session,
        resumed: true,
    }];
    for (at, refused) in [(-5, false), (-5, true), (0, true), (1, true)] {
        write_kept(&one, &[(session, 41, 7)]);
        let closed = refused.then(|| shut(&file(&one)));
        let clock = SimulatedClock::new(minute(2));
        let (mut late, _lines) = start_on(&one, Arc::clone(&told) as _, Some(BOOT), &clock);
        late.watch(&[session], 41, minute(2));
        assert_eq!(late.knows(session), !refused, "the premise: the hook first");
        late.started(&again, None, minute(at));
        drop(closed);
        late.look(|_| false);
        late.watch(&[session], 41, minute(3));
        assert!(!late.knows(session), "a start at {at}, refused: {refused}");
    }

    // One that says of itself that it is the first of the session counts where a process was named before it. The
    // file says so of each by its first hook.
    let first = [Start {
        session,
        resumed: false,
    }];
    let two = home();
    let mut watched = start(&two, &told);
    watched.watch(&[session], 41, minute(-10));
    watched.watch(&[session], 41, minute(-3));
    watched.changed();
    watched.keep();
    assert_eq!(kept(&two).held[0].fired, minute(-3), "the premise");
    for (at, stays) in [(-10, true), (-5, false)] {
        let mut late = start(&two, &told);
        late.watch(&[session], 41, minute(1));
        late.started(&first, None, minute(at));
        assert_eq!(late.knows(session), stays, "KeptNaming::since, at {at}");
    }
}

/// Starts that come late from the spool may come before the file reads, which holds another one. The last of all
/// counts, so a start that named its harness and was fired before it says nothing of the session.
#[test]
fn the_last_of_such_starts_counts_once_the_file_reads() {
    let session = draw_session(1);
    let again = [Start {
        session,
        resumed: true,
    }];
    for (of_the_file, late) in [(-5, [-7, -7]), (-7, [-5, -7]), (-7, [-7, -5])] {
        let (home, told) = (home(), Arc::new(Told::default()));
        told.runs(41, 7);
        told.runs(42, 7);
        let mut before = start(&home, &told);
        before.watch(&[session], 41, minute(-8));
        before.started(&again, None, minute(of_the_file));
        let closed = shut(&file(&home));
        let clock = SimulatedClock::new(minute(0));
        let (mut watched, _lines) = start_on(&home, Arc::clone(&told) as _, Some(BOOT), &clock);
        for at in late {
            watched.started(&again, None, minute(at));
        }
        drop(closed);
        watched.look(|_| false);
        for (at, holds) in [(-6, false), (-4, true)] {
            watched.started(&again, Some(42.into()), minute(at));
            watched.watch(&[session], 42, minute(at));
            assert_eq!(
                watched.knows(session),
                holds,
                "Watched::take_up: a start of it at {at}, the file holds the other at {of_the_file}"
            );
        }
    }
}

/// Several harnesses that all run may have run the session. The file names each, and not the last alone, so a start
/// that names none makes no hook of any of them hold the session after a restart, in whatever order they come,
/// and also where the file reads only after both.
#[test]
fn every_process_that_was_named_is_kept_over_a_restart() {
    let session = draw_session(1);
    let again = [Start {
        session,
        resumed: true,
    }];
    let ways = [false, true].map(|refused| [false, true].map(|hook_first| (refused, hook_first)));
    for (refused, hook_first) in ways.into_iter().flatten() {
        let case = format!("the file is refused: {refused}, the hook came first: {hook_first}");
        let (home, told) = (home(), Arc::new(Told::default()));
        told.runs(41, 7);
        told.runs(43, 7);
        let mut before = start(&home, &told);
        // The hook of the first came late. It moves nothing, and the file names its process at once.
        before.watch(&[session], 43, minute(-8));
        before.watch(&[session], 41, minute(-9));
        let closed = refused.then(|| shut(&file(&home)));
        let clock = SimulatedClock::new(minute(0));
        let (mut watched, _lines) = start_on(&home, Arc::clone(&told) as _, Some(BOOT), &clock);
        if !refused {
            assert_eq!(watched.harnesses(), before.harnesses(), "{case}");
        }
        if hook_first {
            watched.watch(&[session], 41, minute(2));
        }
        watched.started(&again, None, minute(1));
        watched.watch(&[session], 41, minute(3));
        assert!(!watched.knows(session), "Watched::started: {case}");
        drop(closed);
        for at in 4..7 {
            assert!(watched.look(|_| false).gone.is_empty(), "{case}");
            watched.watch(&[session], 41, minute(at));
            assert!(!watched.knows(session), "Watched::take_up: {case}");
        }
        assert_eq!(kept(&home).named.len(), 2, "{case}");
    }
}

/// While the file cannot be read, a hook alone does not make a session known, and the record of its keeper does
/// where Hive launched it.
#[test]
fn a_launched_session_is_known_while_the_file_is_refused() {
    let (home, told) = (home(), Arc::new(Told::default()));
    told.runs(41, 7);
    let session = draw_session(1);
    start(&home, &told).watch(&[session], 41, minute(-9));
    let _closed = shut(&file(&home));
    let clock = SimulatedClock::new(minute(0));
    let (mut watched, _lines) = start_on(&home, Arc::clone(&told) as _, Some(BOOT), &clock);
    watched.watch(&[session], 41, minute(1));
    watched.ask_the_keepers(home.folder());
    assert!(!watched.knows(session), "by a hook alone");
    write_record(home.folder(), session, &record_of(41, Some(7)));
    watched.ask_the_keepers(home.folder());
    assert!(watched.knows(session), "Watched::ask_the_keepers");
    let again = [Start {
        session,
        resumed: true,
    }];
    watched.acts_unnamed(&[session], minute(2));
    assert!(!watched.knows(session), "another harness acts");
    watched.started(&again, Some(41.into()), minute(3));
    watched.acts_unnamed(&[session], minute(2));
    assert!(watched.knows(session), "a start after that act");
}

/// A harness that nobody names acts beside the one that Hive started, and ends. The record of the keeper makes the
/// session known from that end on, with this daemon and with one that starts before a tick, also where the act came
/// before the file read.
#[test]
fn an_end_that_names_none_leaves_a_launched_session_to_its_keeper() {
    let session = draw_session(1);
    let again = [Start {
        session,
        resumed: true,
    }];
    for shuts in [false, true] {
        let (home, told) = (home(), Arc::new(Told::default()));
        told.runs(41, 7);
        write_record(home.folder(), session, &record_of(41, Some(7)));
        start(&home, &told).watch(&[session], 41, minute(-9));
        let closed = shuts.then(|| shut(&file(&home)));
        let clock = SimulatedClock::new(minute(0));
        let (mut watched, _lines) = start_on(&home, Arc::clone(&told) as _, Some(BOOT), &clock);
        watched.acts_unnamed(&[session], minute(2));
        watched.ask_the_keepers(home.folder());
        assert!(!watched.knows(session), "it acts, shut: {shuts}");
        watched.ends_unnamed(&[session], minute(1));
        assert!(
            !watched.knows(session),
            "an end of before the act, shut: {shuts}"
        );
        watched.ends_unnamed(&[session], minute(3));
        assert!(watched.knows(session), "it ended, shut: {shuts}");
        assert!(shuts || kept(&home).unnamed.is_empty(), "the home");
        // One of the spool may be of the harness that Hive started, whatever the other one said before its end.
        watched.started(&again, None, minute(4));
        assert!(
            watched.knows(session),
            "a start of the spool, shut: {shuts}"
        );
        drop(closed);
        for mut watched in [watched, start(&home, &told)] {
            watched.look(|_| false);
            watched.ask_the_keepers(home.folder());
            assert!(watched.knows(session), "and later, shut: {shuts}");
        }
    }
}

/// A start that names no harness comes before the file reads, and so does the end of that one. Once the file does,
/// the process that it names is the session's with its next hook.
#[test]
fn an_end_that_names_none_before_the_file_reads_takes_its_start_with_it() {
    let session = draw_session(1);
    let again = [Start {
        session,
        resumed: true,
    }];
    for (ended_at, knows) in [(2, true), (0, false)] {
        let (home, told) = (home(), Arc::new(Told::default()));
        told.runs(41, 7);
        start(&home, &told).watch(&[session], 41, minute(-9));
        let closed = shut(&file(&home));
        let clock = SimulatedClock::new(minute(0));
        let (mut watched, _lines) = start_on(&home, Arc::clone(&told) as _, Some(BOOT), &clock);
        watched.started(&again, None, minute(1));
        watched.ends_unnamed(&[session], minute(ended_at));
        drop(closed);
        watched.look(|_| false);
        watched.watch(&[session], 41, minute(3));
        assert_eq!(watched.knows(session), knows, "an end at {ended_at}");
    }
}

/// A start of the spool in a session that Hive launched may be of the harness that Hive started, or of another one,
/// and leaves the session as it is: unknown after a hook of a harness that names none, also with a daemon that starts
/// again, and known where no such hook came.
#[test]
fn a_start_of_the_spool_takes_no_act_back() {
    for acts in [true, false] {
        let (home, told) = (home(), Arc::new(Told::default()));
        told.runs(41, 7);
        let session = draw_session(1);
        let again = [Start {
            session,
            resumed: true,
        }];
        write_record(home.folder(), session, &record_of(41, Some(7)));
        let mut watched = start(&home, &told);
        watched.watch(&[session], 41, minute(-9));
        if acts {
            watched.acts_unnamed(&[session], minute(-8));
        }
        watched.started(&again, None, minute(-7));
        for mut watched in [watched, start(&home, &told)] {
            watched.ask_the_keepers(home.folder());
            assert_eq!(watched.knows(session), !acts, "an act before it: {acts}");
        }
    }
}

/// A session that Hive launched, with a start of the spool that says of no harness. An act of another harness that
/// was fired before the last start that named one says nothing, and one that was fired after both does.
#[test]
fn an_act_of_before_the_last_named_start_says_nothing() {
    let (home, told) = (home(), Arc::new(Told::default()));
    told.runs(41, 7);
    let session = draw_session(1);
    let again = [Start {
        session,
        resumed: true,
    }];
    let mut watched = start(&home, &told);
    write_record(home.folder(), session, &record_of(41, Some(7)));
    watched.started(&again, Some(41.into()), minute(3));
    watched.watch(&[session], 41, minute(3));
    watched.started(&again, None, minute(5));
    watched.ask_the_keepers(home.folder());
    for (at, knows) in [(2, true), (3, true), (6, false)] {
        watched.acts_unnamed(&[session], minute(at));
        assert_eq!(watched.knows(session), knows, "an act at {at}");
    }
}

/// The harness that the file names may be gone before the file reads, and after a later word of it. Its first hook
/// is that of the file, so a start of after that hook and before that word counts, and the watch does not end
/// the session.
#[test]
fn a_harness_that_is_gone_before_the_file_reads_ends_no_session_that_goes_on() {
    let (home, told) = (home(), Arc::new(Told::default()));
    told.runs(41, 7);
    let session = draw_session(1);
    let again = [Start {
        session,
        resumed: true,
    }];
    start(&home, &told).watch(&[session], 41, minute(-9));
    let closed = shut(&file(&home));
    let clock = SimulatedClock::new(minute(0));
    let (mut watched, _lines) = start_on(&home, Arc::clone(&told) as _, Some(BOOT), &clock);
    watched.started(&again, None, minute(-5));
    watched.watch(&[session], 41, minute(-3));
    told.ended(41);
    watched.watch(&[session], 41, minute(-2));
    watched.look(|_| false);
    drop(closed);
    for _ in 0..3 {
        assert!(watched.look(|_| false).gone.is_empty(), "Watched::take_up");
        assert!(!watched.holds(session), "it goes on in another");
    }
}

/// While the file cannot be read, a start that names its harness makes the session known, and one after it that
/// names none ends that: a hook of a process that the file may name as one of before says nothing.
#[test]
fn a_start_that_names_none_ends_what_one_since_said_while_the_file_is_refused() {
    let (home, told) = (home(), Arc::new(Told::default()));
    told.runs(41, 7);
    told.runs(43, 7);
    let session = draw_session(1);
    let again = [Start {
        session,
        resumed: true,
    }];
    start(&home, &told).watch(&[session], 41, minute(-9));
    let closed = shut(&file(&home));
    let clock = SimulatedClock::new(minute(0));
    let (mut watched, _lines) = start_on(&home, Arc::clone(&told) as _, Some(BOOT), &clock);
    watched.started(&again, Some(43.into()), minute(1));
    watched.watch(&[session], 43, minute(1));
    assert!(watched.knows(session), "the premise");
    watched.started(&again, None, minute(2));
    watched.watch(&[session], 41, minute(3));
    assert!(
        !watched.knows(session),
        "is_open in crates/hive/src/daemon/watch.rs"
    );
    drop(closed);
    watched.look(|_| false);
    watched.watch(&[session], 41, minute(4));
    assert!(!watched.knows(session), "Watched::take_up");
}

/// The end that one of two earlier harnesses reports is kept at once, so a daemon that starts again before the
/// next tick does not take it for that of the harness that nobody named. It is so too where the start of that
/// one comes only then, and where the end comes before the file reads. Once no process that was named runs and no
/// such start stands, the file keeps it no longer.
#[test]
fn an_end_that_an_earlier_harness_reports_is_kept_over_a_restart() {
    let session = draw_session(1);
    let again = [Start {
        session,
        resumed: true,
    }];
    let end = |at| SessionEnd {
        at: minute(at),
        cause: EndCause::Closed {},
    };
    let ticks = |watched: &mut Watched, end: &SessionEnd| {
        for _ in 0..2 {
            for ended in watched.look(|_| true).done {
                watched.let_go(ended);
            }
            watched.forget_starts(|_| Some(Some(end)));
        }
    };
    let ways = [false, true].map(|late| [false, true].map(|refused| (late, refused)));
    for (late, refused) in ways.into_iter().flatten() {
        let case = format!("the start comes late: {late}, the file is refused: {refused}");
        let (home, told) = (home(), Arc::new(Told::default()));
        told.runs(41, 7);
        told.runs(43, 7);
        let mut before = start(&home, &told);
        before.watch(&[session], 41, minute(-9));
        before.watch(&[session], 43, minute(-8));
        if !late {
            before.started(&again, None, minute(-7));
        }
        let ends = |watched: &mut Watched| {
            watched.watch(&[session], 41, minute(-6));
            watched.reported_end(session, 41, minute(-6));
            told.ended(41);
        };
        if !refused {
            ends(&mut before);
        }
        let closed = refused.then(|| shut(&file(&home)));
        let clock = SimulatedClock::new(minute(0));
        let (mut watched, _lines) = start_on(&home, Arc::clone(&told) as _, Some(BOOT), &clock);
        if refused {
            ends(&mut watched);
        }
        if late {
            watched.started(&again, None, minute(-7));
        }
        ticks(&mut watched, &end(-6));
        drop(closed);
        ticks(&mut watched, &end(-6));
        watched.watch(&[session], 43, minute(1));
        assert!(!watched.knows(session), "{case}");
        told.ended(43);
        ticks(&mut watched, &end(2));
        watched.look(|_| true);
        let left = kept(&home);
        assert!(
            left.unnamed.is_empty() && left.reported.is_empty(),
            "{case}"
        );
    }
    // No start stands, so the end of the last harness that was named takes it out of the file alone.
    let (home, told) = (home(), Arc::new(Told::default()));
    told.runs(41, 7);
    told.runs(43, 7);
    let mut watched = start(&home, &told);
    watched.watch(&[session], 43, minute(-9));
    watched.watch(&[session], 41, minute(-8));
    watched.reported_end(session, 41, minute(-7));
    told.ended(41);
    ticks(&mut watched, &end(-7));
    assert_eq!(kept(&home).reported.len(), 1, "43 runs");
    told.ended(43);
    watched.look(|_| true);
    let ended = end(-7);
    watched.forget_starts(|_| Some(Some(&ended)));
    watched.look(|_| true);
    assert!(kept(&home).reported.is_empty(), "Watched::forget_starts");
}

/// While the file cannot be read, one input may give a start of a session and a resume of it at one time. The
/// resume says that another process ran the session before, so a record of that one holds the session no more
/// once the file reads, in whatever order the two stand.
#[test]
fn a_resume_wins_over_a_start_of_the_same_time_while_the_file_is_refused() {
    let session = draw_session(1);
    for order in [[false, true], [true, false], [false, false]] {
        let (home, told) = (home(), Arc::new(Told::default()));
        told.runs(41, 7);
        // Another session, so that there is a file.
        start(&home, &told).watch(&[draw_session(2)], 41, minute(-9));
        let closed = shut(&file(&home));
        let clock = SimulatedClock::new(minute(0));
        let (mut watched, _lines) = start_on(&home, Arc::clone(&told) as _, Some(BOOT), &clock);
        let starts = order.map(|resumed| Start { session, resumed });
        watched.started(&starts, None, minute(2));
        drop(closed);
        watched.look(|_| false);
        let older = record(41, 7, "one", minute(1));
        watched.watch_record(session, &older, minute(1));
        let resumed = order.contains(&true);
        assert_eq!(
            watched.knows(session),
            !resumed,
            "Watched::started: {order:?}"
        );
    }
}

/// A clock that was set back makes the first hook of a process one of a time to come. A daemon that starts again
/// counts it as of its own start, so a later start that names no harness has that process as one of before it.
#[test]
fn a_process_that_the_file_says_was_named_in_a_time_to_come_counts_as_one_of_before() {
    let (home, told) = (home(), Arc::new(Told::default()));
    told.runs(41, 7);
    let session = draw_session(1);
    let again = [Start {
        session,
        resumed: true,
    }];
    start(&home, &told).watch(&[session], 41, minute(60));
    assert_eq!(kept(&home).named[0].since, minute(60), "the premise");
    let mut watched = start(&home, &told);
    watched.started(&again, None, minute(1));
    let before = &kept(&home).unnamed[&session].before;
    assert_eq!(before.len(), 1, "Watched::take_up_what_was_kept");
}

/// A start that names a harness, and the end of the session, take the kept start out of the file as well: the
/// first at once, and the second within the tick, so that a daemon that starts again right after it knows no more of
/// that start either.
#[test]
fn the_file_drops_such_a_start_as_the_watch_does() {
    let session = draw_session(1);
    let again = [Start {
        session,
        resumed: true,
    }];
    let end = SessionEnd {
        at: minute(9),
        cause: EndCause::Closed {},
    };
    for named in [true, false] {
        let (home, told) = (home(), Arc::new(Told::default()));
        told.runs(41, 7);
        let mut watched = start(&home, &told);
        watched.started(&again, None, minute(1));
        assert_eq!(kept(&home).unnamed.len(), 1, "the premise");
        if named {
            watched.started(&again, Some(41.into()), minute(2));
        } else {
            watched.forget_starts(|_| Some(Some(&end)));
        }
        assert!(
            kept(&home).unnamed.is_empty(),
            "a harness was named: {named}"
        );
    }
}

/// A clock that was set back makes such a start one of a time to come. A daemon that starts again counts it as
/// of its own start, so the next start that names a harness is later.
#[test]
fn a_start_that_the_file_says_is_to_come_counts_as_of_now() {
    let (home, told) = (home(), Arc::new(Told::default()));
    told.runs(41, 7);
    let session = draw_session(1);
    let again = [Start {
        session,
        resumed: true,
    }];
    start(&home, &told).started(&again, None, minute(60));
    let mut watched = start(&home, &told);
    watched.started(&again, Some(41.into()), minute(1));
    watched.watch(&[session], 41, minute(1));
    assert!(watched.knows(session), "Watched::take_up");
}

/// While the file cannot be read, nobody can say whether a session goes on in a process that nobody named: it is
/// not known, and nothing ends it as lost, but where a start since named its harness. Once it reads, such a start
/// stands as if the file had read at first, unless a later start named its harness.
#[test]
fn a_file_that_cannot_be_read_at_first_lets_nobody_through_and_ends_nothing() {
    let session = draw_session(1);
    let again = [Start {
        session,
        resumed: true,
    }];
    // What comes before the file reads, and whether the session is known before and after it does.
    let cases = [
        ("nothing", None, false, false),
        ("a hook of the earlier one", Some((41, 4)), false, false),
        ("a hook of another one", Some((42, 4)), false, false),
        (
            "a hook of another one, of before",
            Some((42, -6)),
            false,
            false,
        ),
        ("a record of the earlier one", None, false, false),
        ("a start in it", Some((41, 4)), true, true),
        ("a start in it, of before", Some((41, -9)), false, false),
    ];
    let lengths = [
        "one try",
        "the first hook",
        "the first tick",
        "three ticks",
        "for ever",
    ];
    let ways = [false, true].map(|killed| lengths.map(|length| (killed, length)));
    for (what, hook, at_first, then) in cases {
        for (killed, length) in ways.into_iter().flatten() {
            let case = format!("{what}, refused {length}, the earlier one was killed: {killed}");
            let (home, told) = (home(), Arc::new(Told::default()));
            told.runs(41, 7);
            told.runs(42, 7);
            let mut before = start(&home, &told);
            before.watch(&[session], 41, minute(-8));
            before.started(&again, None, minute(-5));
            if killed && !at_first {
                told.ended(41);
            }
            let mut closed = Some(shut(&file(&home)));
            let clock = SimulatedClock::new(minute(0));
            let (mut watched, _lines) = start_on(&home, Arc::clone(&told) as _, Some(BOOT), &clock);
            closed.take_if(|_| length == "one try");
            if let Some((id, at)) = hook {
                if what.contains("a start") {
                    watched.started(&again, Some(id.into()), minute(at));
                }
                watched.watch(&[session], id, minute(at));
            }
            if what.contains("record") {
                watched.watch_record(session, &record(41, 7, "one", minute(4)), minute(4));
            }
            assert_eq!(
                watched.knows(session),
                at_first,
                "Watched::knows: {case}, unread"
            );
            closed.take_if(|_| length == "the first hook");
            for tick in 1..=3 {
                let looked = watched.look(|_| false);
                assert!(
                    looked.gone.is_empty(),
                    "Watched::look: {case}, the tick {tick}"
                );
                let known = if closed.is_some() { at_first } else { then };
                assert_eq!(watched.knows(session), known, "{case}, the tick {tick}");
                closed.take_if(|_| length == "the first tick");
            }
            if closed.is_some() {
                let runs = match hook {
                    Some((id, _)) => id == 42 || at_first || !killed,
                    None => what.contains("record") && !killed,
                };
                assert_eq!(
                    watched.holds(session),
                    runs,
                    "Watched::holds: the silence of one that is gone ends it, {case}"
                );
            }
            closed.take_if(|_| length == "three ticks");
            if closed.take().is_some() {
                assert_eq!(kept(&home).unnamed.len(), 1, "nothing is written: {case}");
                continue;
            }
            for _ in 0..3 {
                let looked = watched.look(|_| false);
                assert!(looked.gone.is_empty(), "Watched::take_up: {case}");
                assert_eq!(watched.knows(session), then, "Watched::take_up: {case}");
            }
            let marks = usize::from(!then);
            assert_eq!(kept(&home).unnamed.len(), marks, "{case}");
        }
    }
}

/// An earlier process of such a session may have more rights than the daemon, and then every answer from a
/// terminal is refused. The start asks for it, as for a process that the watch holds, and not the first tick.
#[test]
fn a_start_asks_for_the_environment_of_an_earlier_process() {
    let (home, told) = (home(), Arc::new(Told::default()));
    told.runs(41, 7);
    let session = draw_session(1);
    let mut watched = start(&home, &told);
    watched.watch(&[session], 41, minute(-5));
    let again = [Start {
        session,
        resumed: true,
    }];
    watched.started(&again, None, minute(-4));
    told.shows(41, Shown::Closed);
    let mut then = start(&home, &told);
    assert_eq!(then.closed(), Some((session, 41)), "ask_of_the_untold");
    told.ended(41);
    assert_eq!(start(&home, &told).harnesses(), [], "one that is gone");
    then.look(|_| false);
    assert_eq!(then.closed(), None);
}

/// A session is held by the file alone from the start on, whatever the system says of its process
/// and whatever ticks pass, until a hook or a record of the harness names that process, though it
/// was written before what the file says, or another one. A hook of whose process the system does
/// not tell names none.
#[test]
fn a_session_is_held_by_the_file_alone_until_its_harness_is_named() {
    let (home, told) = (home(), Arc::new(Told::default()));
    let (session, new) = (draw_session(1), draw_session(2));
    let begun = || {
        told.runs(41, 7);
        told.runs(42, 7);
        write_kept(&home, &[(session, 41, 7)]);
        let mut watched = start(&home, &told);
        watched.look(|_| false);
        assert!(watched.by_the_file_alone(session), "a tick names nothing");
        assert!(!watched.knows(session), "the file lets nothing through");
        watched
    };
    let mut hook = begun();
    hook.watch(&[session, new], 41, minute(1));
    let mut late = begun();
    late.watch(&[session], 41, minute(-1));
    let mut other = begun();
    other.watch(&[session], 42, minute(1));
    let mut by_record = begun();
    let named = record(41, 7, "one", minute(-1));
    by_record.watch_record(session, &named, minute(-1));
    for (n, (watched, id)) in [(&hook, 41), (&late, 41), (&other, 42), (&by_record, 41)]
        .into_iter()
        .enumerate()
    {
        assert_eq!(watched.harnesses()[0], (session, under(id, 7)), "{n}");
        assert!(
            !watched.by_the_file_alone(session),
            "the case {n}: Watched::hold in crates/hive/src/daemon/watch.rs"
        );
        assert!(watched.knows(session), "the case {n}");
    }
    assert!(!hook.by_the_file_alone(new), "a session that a hook named");
    assert!(!other.by_the_file_alone(new), "one that it does not hold");
    for seen in [Seen::Unanswered, Seen::Refused] {
        let mut watched = begun();
        told.says(41, seen);
        watched.watch(&[session], 41, minute(1));
        assert_eq!(held(&watched), [under(41, 7)]);
        assert!(watched.by_the_file_alone(session), "{seen:?}");
    }
}

/// A session that the file holds under a process that runs holds up no command that starts one, but only once
/// the system said whether it shows the daemon the environment of that process: until then nobody could tell
/// that the session has more rights than the daemon. Where the question failed at the start, a tick asks again.
#[test]
fn a_hold_of_the_file_counts_as_running_once_the_system_said_whether_it_shows_the_environment() {
    for shown in [Shown::Open, Shown::Closed] {
        let (home, told) = (home(), Arc::new(Told::default()));
        let session = draw_session(1);
        told.runs(41, 7);
        write_kept(&home, &[(session, 41, 7)]);
        told.shows(41, Shown::Unsaid);
        let mut watched = start(&home, &told);
        assert!(!watched.runs_by_the_file(session), "{shown:?}: the start");
        watched.look(|_| false);
        assert!(!watched.runs_by_the_file(session), "{shown:?}: a tick");
        told.shows(41, shown);
        watched.look(|_| false);
        assert!(watched.runs_by_the_file(session), "{shown:?}: it said");
        assert_eq!(watched.closed().is_some(), shown == Shown::Closed);
        let again = start(&home, &told);
        assert!(again.runs_by_the_file(session), "{shown:?}: at the start");
    }
}

/// What comes from a process that the file named is a session's for as long as the process runs,
/// whatever a later hook names, and also where the file was read only after that hook. The ticks
/// drop it once it is gone, and the start keeps none that is.
#[test]
fn a_process_that_the_file_named_counts_until_it_is_gone() {
    let (home, told) = (home(), Arc::new(Told::default()));
    let session = draw_session(1);
    told.runs(41, 7);
    told.runs(42, 7);
    write_kept(&home, &[(session, 41, 7)]);
    let both = [(session, under(42, 7)), (session, under(41, 7))];

    let mut watched = start(&home, &told);
    watched.watch(&[session], 42, minute(1));
    assert_eq!(watched.harnesses(), both, "Watched::take_up");
    watched.look(|_| false);
    assert_eq!(watched.harnesses(), both, "a tick while both run");

    // The hook came before the file could be read.
    write_kept(&home, &[(session, 41, 7)]);
    let (said, _lines) = Diagnostics::new();
    let mut late = Watched::new(told.clone());
    late.watch(&[session], 42, minute(1));
    late.keeping = Some(Keeping {
        path: file(&home),
        boot: Some(BOOT),
        said,
        started: minute(0),
        read: Reading::Refused,
        behind: false,
        failed: false,
    });
    late.look(|_| false);
    assert_eq!(late.harnesses(), both, "a file that a tick reads");

    told.ended(41);
    watched.look(|_| false);
    assert_eq!(watched.harnesses(), both[..1]);
    write_kept(&home, &[(session, 41, 7)]);
    assert!(start(&home, &told).harnesses().is_empty(), "the start");
}

/// A file that names for a session another process that runs than its own, as another process of
/// the user may write one, makes the watch hold the session while its real harness counts as no
/// session's: only the word that the file alone says so tells that from a session whose process is
/// known. A record that the harness wrote before the start does not move the watch, though what
/// comes from the harness is the session's from then on, and the next hook of the session takes it
/// back.
#[test]
fn a_file_that_names_another_process_for_a_session_is_its_only_word() {
    let home = home();
    let session = draw_session(1);
    let [harness, another] = [Claude::start(), Claude::start()];
    let made = |of: &Claude| keeper::start_of(of.id()).expect("the harness runs");
    let forged = KeptWatch {
        version: VERSION,
        boot: keeper::boot(),
        held: vec![KeptHold {
            session,
            process: another.id(),
            made: made(&another),
            fired: minute(60),
            by_record: false,
        }],
        named: Vec::new(),
        unnamed: BTreeMap::new(),
        reported: BTreeMap::new(),
        nameless: Nameless::default(),
    };
    write(&file(&home), &forged).expect("the file is written");
    let (said, _lines) = Diagnostics::new();
    let mut watched = Watched::of_home(home.folder(), &SimulatedClock::new(minute(0)), &said);
    let whose = |watched: &Watched| {
        let holders = Holders::Held(vec![Holder {
            id: harness.id(),
            end_made: None,
        }]);
        let mut tree = holder::OfTheSystem::default();
        climbed(&holders, &watched.harnesses(), &mut tree)
    };
    assert_eq!(whose(&watched), Whose::NoSession);
    assert!(!watched.knows(session));
    let nobody = Vec::<SessionId>::new();
    assert_eq!(watched.run_by(another.id()), nobody, "a file names nobody");
    let own = record(harness.id(), made(&harness), "one", minute(-1));
    watched.watch_record(session, &own, minute(-1));
    assert!(watched.holds(session));
    assert_eq!(
        whose(&watched),
        Whose::Session(session, harness.id()),
        "the record names it"
    );
    assert!(
        watched.by_the_file_alone(session),
        "so it is taken as unknown"
    );
    watched.watch(&[session], harness.id(), minute(0));
    assert_eq!(whose(&watched), Whose::Session(session, harness.id()));
    assert!(!watched.by_the_file_alone(session));
    assert_eq!(watched.harnesses().len(), 2, "both count while they run");
    assert_eq!(watched.run_by(harness.id()), [session]);
    assert_eq!(watched.run_by(another.id()), nobody);
}

/// A hook that names a process of which the system has not told since the start shows that the
/// harness ran since, though the system does not tell of it then either: once the process is gone,
/// the session ends `lost` at the second tick, as any other.
#[test]
fn a_hook_of_a_process_of_which_the_system_has_not_told_makes_its_end_one_as_any_other() {
    let (home, told) = (home(), Arc::new(Told::default()));
    told.runs(41, 7);
    let mut hubbed = hub_in(&home, &told);
    let start_of_one = hook("SessionStart", "one");
    assert_eq!(post(&mut hubbed, &start_of_one, Some("41")), 200);
    told.fails(41);
    *hubbed.hub.watched() = start(&home, &told);
    let on = hook("PreToolUse", "one");
    assert_eq!(post(&mut hubbed, &on, Some("41")), 200);
    told.ended(41);
    ticks(&mut hubbed, 2);
    assert_eq!(
        ends(&hubbed),
        ["lost"],
        "Watched::hold takes the mark away: crates/hive/src/daemon/watch.rs"
    );
}

/// A file that others may change, and a link to a file that is the user's own, name no process: the
/// start says so once, and the first tick puts a file of the user's own in its place.
#[test]
fn a_file_that_others_may_change_or_a_link_holds_nothing() {
    let (home, elsewhere, told) = (home(), home(), Arc::new(Told::default()));
    told.runs(41, 7);
    let holds_nothing = |what: &str| {
        let clock = SimulatedClock::new(minute(0));
        let (mut watched, lines) = start_on(&home, Arc::clone(&told) as _, Some(BOOT), &clock);
        assert!(
            watched.is_empty(),
            "{what}: read in crates/hive/src/daemon/watch/kept.rs takes a file by read_own alone"
        );
        assert_eq!(lines.taken().lines().count(), 1, "{what} is said once");
        watched.look(|_| false);
        assert_eq!(kept(&home).held, [], "{what}");
        crate::daemon::home::testing::is_owners_alone(&file(&home));
    };
    write_kept(&home, &[(draw_session(1), 41, 7)]);
    crate::daemon::home::testing::let_others_write(&file(&home));
    holds_nothing("a file that others may change");

    write_kept(&elsewhere, &[(draw_session(1), 41, 7)]);
    fs::remove_file(file(&home)).expect("the file is there");
    #[cfg(unix)]
    let linked = std::os::unix::fs::symlink(file(&elsewhere), file(&home));
    // Windows lets a user make a link only where the developer mode is on or the user has the right.
    #[cfg(windows)]
    let linked = std::os::windows::fs::symlink_file(file(&elsewhere), file(&home));
    if cfg!(unix) || linked.is_ok() {
        linked.expect("a link");
        holds_nothing("a link");
        assert_eq!(kept(&elsewhere).held.len(), 1, "what it named stays");
    }
}

/// The system refuses every open of a file to read it while this lives: on Windows as another
/// program that holds it open and shares nothing has it, and elsewhere by its mode.
struct Shut {
    #[cfg(windows)]
    _file: fs::File,
    #[cfg(unix)]
    path: PathBuf,
}

/// Shuts the file at `path`.
fn shut(path: &Path) -> Shut {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        let mut options = fs::OpenOptions::new();
        let file = options.read(true).share_mode(0).open(path);
        Shut {
            _file: file.expect("the file opens"),
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(0o000)).expect("the file is shut");
        Shut {
            path: path.to_owned(),
        }
    }
}

#[cfg(unix)]
impl Drop for Shut {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = fs::Permissions::from_mode(0o600);
        fs::set_permissions(&self.path, mode).expect("the file opens again");
    }
}

/// A file that the system does not let the start read, as one that another program holds for a
/// moment, is not taken for one that names nothing: the start says so once, nothing is written over
/// it, though a hook changes the watch, and the first tick that reads it holds what it names, asks of
/// it, and keeps it beside what the hooks named since. A session whose process is gone by then is
/// not held, and one that a hook named since stays as the hook named it.
#[test]
fn a_file_that_cannot_be_read_yet_is_read_by_a_tick_and_never_lost() {
    let (home, told) = (home(), Arc::new(Told::default()));
    let [waits, moved, went, new] = [1, 2, 3, 4].map(draw_session);
    write_kept(&home, &[(waits, 41, 7), (moved, 42, 7), (went, 43, 7)]);
    for id in [41, 42, 44, 45] {
        told.runs(id, 7);
    }
    told.ended(43);
    let before = shut(&file(&home));
    let clock = SimulatedClock::new(minute(0));
    let (mut watched, lines) = start_on(&home, Arc::clone(&told) as _, Some(BOOT), &clock);
    assert!(watched.is_empty(), "nothing is known of it yet");
    watched.watch(&[new], 44, minute(1));
    watched.watch(&[moved], 45, minute(1));
    for _ in 0..2 {
        assert!(watched.look(|_| false).is_empty());
    }
    let said = lines.taken();
    assert_eq!(said.lines().count(), 1, "said once: {said}");
    assert!(said.contains("cannot be read now"), "{said}");
    drop(before);
    let whole: Vec<_> = kept(&home).held.iter().map(|kept| kept.session).collect();
    assert_eq!(
        whole,
        [waits, moved, went],
        "Watched::keep writes over a file that was not read: crates/hive/src/daemon/watch/kept.rs"
    );
    assert!(watched.look(|_| false).is_empty());
    let all = [(waits, 41), (moved, 45), (new, 44)];
    let mut all = all.map(|(session, id)| (session, under(id, 7)));
    all.sort_unstable_by_key(|&(session, _)| session);
    assert_eq!(followed(&watched), all, "the tick read it");
    let mut named = all.to_vec();
    named.push((moved, under(42, 7)));
    assert_eq!(
        watched.harnesses(),
        named,
        "and the one that it names beside"
    );
    assert_eq!(start(&home, &told).harnesses(), named, "and kept them all");
    assert!(watched.by_the_file_alone(waits));
    assert!(!watched.by_the_file_alone(moved));
    assert_eq!(lines.taken(), "", "nothing more to say");
}

/// A write does not wait for another program that holds the file under an oplock, whether one that
/// any open breaks or one of a scanner or an indexer, which only an open that shares nothing breaks:
/// it fails at once, the session is held all the same, and the next tick after the oplock went keeps
/// it.
#[cfg(windows)]
#[test]
fn on_windows_a_write_does_not_wait_for_an_oplock_on_the_file() {
    use crate::daemon::home::testing::oplock;
    for hold in [oplock::hold, oplock::hold_reading] {
        let (home, told) = (home(), Arc::new(Told::default()));
        told.runs(41, 7);
        told.runs(42, 7);
        let session = draw_session(1);
        let mut watched = start(&home, &told);
        watched.watch(&[session], 41, minute(0));
        let holds = hold(&file(&home));
        let (done, wait) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            watched.watch(&[session], 42, minute(1));
            let _ = done.send(watched);
        });
        // A channel timeout, far past what a write takes: only a write that waits on the oplock
        // reaches it.
        let wrote = wait.recv_timeout(std::time::Duration::from_secs(30));
        // The write that waited, where the rule is broken, ends once the oplock goes.
        drop(holds);
        let mut watched = wrote.expect(
            "write looks whether another program holds the file before it moves one onto it: crates/hive/src/daemon/watch/kept.rs",
        );
        assert_eq!(held(&watched), [under(42, 7)], "held all the same");
        assert_eq!(kept(&home).held[0].process, 41, "the write failed");
        watched.look(|_| false);
        assert_eq!(held(&start(&home, &told)), [under(42, 7)]);
    }
}

/// The file is its owner's alone.
#[test]
fn the_file_of_the_watch_is_its_owners_alone() {
    let home = home();
    write_kept(&home, &[(draw_session(1), 41, 7)]);
    crate::daemon::home::testing::is_owners_alone(&file(&home));
}

/// A daemon started in `home`, on a simulated clock and seeded randomness, over the system's own
/// processes.
fn daemon(home: &Home) -> Started {
    let at = minute(0);
    crate::daemon::kept::keep_a_port_of_the_system(home.folder(), at).expect("a port is kept");
    listen::start(
        &Config {
            home: home.folder().to_owned(),
            until_stdin_ends: false,
            detached: false,
            dev: None,
        },
        Arc::new(SimulatedClock::new(at)),
        Arc::new(SeededEntropy::new(7)),
        Diagnostics::new().0,
    )
    .unwrap_or_else(|why| panic!("the daemon of the test does not start: {why}"))
}

/// Posts a hook to the hub of `started`, which names the process `id` where one is given, and gives
/// its status.
fn posted(started: &Started, input: &str, id: Option<u32>) -> u16 {
    let host = format!("127.0.0.1:{}", started.port);
    let bearer = format!("Bearer {}", started.token.as_str());
    let id = id.map(|id| id.to_string());
    let mut headers = vec![("Host", host.as_str()), ("Authorization", bearer.as_str())];
    headers.extend(id.as_deref().map(|id| (HARNESS_PROCESS, id)));
    let mut hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
    // As the serving does before it hands a hook.
    hub.doors().looks(input.as_bytes());
    hub.handle(&Request {
        method: "POST",
        path: "/hooks/claude-code",
        query: "",
        headers: &headers,
        body: input.as_bytes(),
    })
    .status
}

/// The harnesses that the daemon `started` holds.
fn harnesses(started: &Started) -> Vec<(SessionId, Held)> {
    let hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
    let followed = followed(&hub.watched());
    drop(hub);
    followed
}

/// Hands the hook `input` to the daemon `started` as its drain hands one of the spool whose frame says nothing
/// beside it, and gives the status of its answer.
fn spooled(started: &Started, input: &str) -> u16 {
    let host = format!("127.0.0.1:{}", started.port);
    let bearer = format!("Bearer {}", started.token.as_str());
    let request = Request {
        method: "POST",
        path: "/hooks/claude-code",
        query: "",
        headers: &[("Host", &host), ("Authorization", &bearer)],
        body: input.as_bytes(),
    };
    let mut hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
    hub.doors().looks(input.as_bytes());
    let Served::Waits(waiting) = hub.serve_spooled(&request, &Note::default(), None, None) else {
        panic!("a hook of the spool is a job of the hub");
    };
    hub.answer_kept(waiting.kept_now()).status
}

/// The kinds of the events in the log of the daemon `started` that say that a session started or
/// ended.
fn spans(started: &Started) -> Vec<String> {
    let host = format!("127.0.0.1:{}", started.port);
    let bearer = format!("Bearer {}", started.token.as_str());
    let mut hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
    let answer = hub.handle(&Request {
        method: "GET",
        path: "/v1/events",
        query: "limit=1000",
        headers: &[("Host", &host), ("Authorization", &bearer)],
        body: b"",
    });
    drop(hub);
    let page: serde_json::Value = serde_json::from_slice(&answer.body).expect("a page");
    let items = page["items"].as_array().expect("the items").iter();
    items
        .filter_map(|item| item["event"]["kind"].as_str())
        .filter(|kind| ["session.started", "session.ended"].contains(kind))
        .map(str::to_owned)
        .collect()
}

/// An entry that names a process that can be no harness, as an earlier build of Hive wrote one at
/// the word of a hook, is let go of at the start and leaves the file at the next tick. It counts for
/// no session then, also where a hook named the harness before the file could be read. One whose
/// program the system does not say stays, as one of which it has not told, until it does.
#[test]
fn an_entry_that_names_no_harness_leaves_the_file_at_the_start() {
    let (home, told) = (home(), Arc::new(Told::default()));
    let [one, two, three] = [1, 2, 3].map(draw_session);
    write_kept(&home, &[(one, 41, 7), (two, 77, 3), (three, 78, 4)]);
    for id_and_made in [(41, 7), (77, 3), (78, 4)] {
        told.runs(id_and_made.0, id_and_made.1);
    }
    told.plays(77, Role::Other);
    told.plays(78, Role::Untold);
    let clock = SimulatedClock::new(minute(0));
    let (mut watched, lines) = start_on(&home, Arc::clone(&told) as _, Some(BOOT), &clock);
    assert_eq!(
        watched.harnesses(),
        [(one, under(41, 7)), (three, under(78, 4))]
    );
    let words = lines.taken();
    assert!(words.contains("the process 77 was named"), "{words}");
    assert_eq!(words.lines().count(), 1, "{words}");
    told.plays(78, Role::Other);
    assert_eq!(watched.look(|_| false), Looked::default());
    assert_eq!(watched.harnesses(), [(one, under(41, 7))]);
    let left: Vec<SessionId> = kept(&home).held.iter().map(|held| held.session).collect();
    assert_eq!(left, [one]);

    // The file could not be read at the start, and a hook named the harness since.
    let (mut late, _lines) = start_on(&home, Arc::clone(&told) as _, Some(BOOT), &clock);
    late.watch(&[two], 41, minute(1));
    let naming = Naming {
        since: minute(0),
        last: minute(0),
        left: None,
        shown: Shown::Unsaid,
        by_a_hook: false,
    };
    late.named.insert((two, 77, 3), naming);
    assert_eq!(late.look(|_| false), Looked::default());
    let of_two = |watched: &Watched| -> Vec<Held> {
        let all = watched.harnesses().into_iter();
        all.filter(|(of, _)| *of == two)
            .map(|(_, held)| held)
            .collect()
    };
    assert_eq!(of_two(&late), [under(41, 7)]);
}

/// A daemon that stops and starts again over the system's own processes: a process below the
/// harness of a session that sent no hook since is still that session's, as the climb of
/// `holder.rs` finds it, and once the system would name a process of the id made at another time it
/// is no session's.
#[test]
fn after_a_restart_of_the_daemon_a_child_of_the_harness_is_still_the_sessions() {
    let home = home();
    let started = daemon(&home);
    let (harness, below) = Claude::with_a_child();
    let start = hook("SessionStart", "waits");
    assert_eq!(posted(&started, &start, Some(harness.id())), 200);
    let before = harnesses(&started);
    listen::stop(started).expect("the daemon stops");

    let whose = |started: &Started| {
        let holders = Holders::Held(vec![Holder {
            id: below,
            end_made: None,
        }]);
        let mut tree = holder::OfTheSystem::default();
        climbed(&holders, &harnesses(started), &mut tree)
    };
    let started = daemon(&home);
    assert_eq!(harnesses(&started), before, "held before any hook");
    assert_eq!(whose(&started), Whose::Session(before[0].0, harness.id()));
    listen::stop(started).expect("the daemon stops");

    // The harness ended, and the system gave its id to another one.
    let mut earlier = kept(&home);
    earlier.held[0].made -= 1;
    write(&file(&home), &earlier).expect("the file is written");
    let started = daemon(&home);
    assert_eq!(harnesses(&started), [], "a later process under its id");
    assert_eq!(whose(&started), Whose::NoSession);
    listen::stop(started).expect("the daemon stops");
}

/// Has the daemon of `home` end at `step` of its next write of the file.
fn ends_at(home: &Home, step: Step) {
    ENDS_AT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push((file(home), step));
}

/// A daemon that ends in the job of a hook that moves a session to a new process, before the file
/// has its place or after it and before the store keeps the events of the hook, gives the hook no
/// answer. The daemon after it holds the session under the new process where the file had its
/// place, and else does not hold it: it never holds it under the process that ended. The log says
/// in both that the session is live. The hook comes again from the spool, here in a frame that
/// does not say its process, and the next hook of the session has it held.
#[test]
fn a_daemon_that_ends_in_a_write_leaves_the_session_live_and_held_right_or_not_at_all() {
    for step in [Step::Beside, Step::Moved] {
        let home = home();
        let started = daemon(&home);
        let earlier = Claude::start();
        let start = hook("SessionStart", "one");
        assert_eq!(posted(&started, &start, Some(earlier.id())), 200);
        let session = harnesses(&started)[0].0;
        drop(earlier);

        let claude = Claude::start();
        let harness = claude.id();
        let on = hook("PreToolUse", "one");
        // The keeper undoes the job that ended, and the hook is not taken.
        ends_at(&home, step);
        assert_eq!(posted(&started, &on, Some(harness)), 500, "{step:?}");
        listen::stop(started).expect("the daemon stops");

        let started = daemon(&home);
        let now = keeper::start_of(harness).expect("the harness runs");
        let holds = [(session, under(harness, now))];
        let after = harnesses(&started);
        match step {
            Step::Beside => assert_eq!(after, [], "not held"),
            Step::Moved => assert_eq!(after, holds, "held under its new process"),
        }
        assert_eq!(spooled(&started, &on), 200, "the hook of the spool");
        assert_eq!(harnesses(&started), after, "it names no process");
        assert_eq!(spans(&started), ["session.started"], "the session is live");
        assert_eq!(posted(&started, &on, Some(harness)), 200);
        assert_eq!(harnesses(&started), holds, "its next hook");
        assert_eq!(kept(&home).held.len(), 1, "the file is written again");
        listen::stop(started).expect("the daemon stops");
    }
}

/// A daemon that ends between the file and the store at the first hook of a session leaves a file
/// that names a session of which the store knows nothing. The start holds it, and the first tick of
/// the ends lets go of it where its hook never came again.
#[test]
fn a_session_that_the_store_never_kept_is_let_go_on_the_first_tick() {
    let home = home();
    let started = daemon(&home);
    ends_at(&home, Step::Moved);
    let start = hook("SessionStart", "one");
    let harness = Claude::start();
    assert_eq!(posted(&started, &start, Some(harness.id())), 500);
    listen::stop(started).expect("the daemon stops");

    let started = daemon(&home);
    assert_eq!(harnesses(&started).len(), 1, "the file names it");
    assert_eq!(spans(&started), Vec::<String>::new(), "the log does not");
    {
        let mut hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
        let waiting = hub.lose_gone().expect("the tick finds it");
        let kept = waiting.kept_now();
        hub.lost(kept);
    }
    assert_eq!(harnesses(&started), []);
    listen::stop(started).expect("the daemon stops");
}

mod drawn;
