//! The tests of what the keepers' records say, with records that the tests write.

use std::sync::Arc;

use hive_core::clock::SimulatedClock;
use hive_core::id::{AgentId, RANDOM_BYTES, RunId};
use hive_core::time::Timestamp;
use hive_testkit::runner::home::Home;
use uuid::Uuid;

use super::super::tests::{Told, draw_session, minute};
use super::*;
use crate::daemon::diagnostics::Diagnostics;
use crate::daemon::sources::Shown;
use crate::daemon::watch::{Held, Start};

/// Writes in `home` what the launch of `session` and its keeper leave: the record that Hive keeps
/// of the session, and the bytes `tree` as the record of its tree.
pub(crate) fn write_record(home: &Path, session: SessionId, tree: &[u8]) {
    let folder = home.join(SESSIONS).join(session.to_string());
    fs::create_dir_all(&folder).expect("the folder of the session");
    let kept = Kept {
        session,
        run: RunId::new(Timestamp::MIN, [1; RANDOM_BYTES]),
        agent: AgentId::new(Timestamp::MIN, [2; RANDOM_BYTES]),
        reach: "reach".to_owned(),
    };
    let kept = serde_json::to_vec(&kept).expect("a record is JSON");
    fs::write(folder.join(KEPT), kept).expect("the record of the session");
    fs::write(folder.join(TREE), tree).expect("the record of its tree");
}

/// The record of a keeper of this boot whose harness is the process `harness`, made at `start`.
pub(crate) fn record_of(harness: u32, start: Option<u64>) -> Vec<u8> {
    let record = Record {
        harness,
        start,
        keeper_start: None,
        boot: keeper::boot(),
    };
    serde_json::to_vec(&record).expect("a record is JSON")
}

fn home() -> Home {
    Home::new("keepers").expect("a home of the test")
}

/// A session that Hive launched is one whose process is known where the record of its keeper names
/// a process that runs, and it is the very process that the record names: not one made at another
/// time, not one that is gone, and not one of a record that states no start, of another boot, or
/// that does not read.
#[test]
fn the_record_of_a_keeper_names_the_process_of_its_session_where_that_process_runs() {
    let told = Arc::new(Told::default());
    told.runs(41, 7);
    let session = draw_session(1);
    let mut other_boot: Record = serde_json::from_slice(&record_of(41, Some(7))).expect("a record");
    other_boot.boot = Some(Uuid::from_u128(0x0b));
    let other_boot = serde_json::to_vec(&other_boot).expect("a record is JSON");
    for (case, tree, known) in [
        ("its process", record_of(41, Some(7)), true),
        ("one made at another time", record_of(41, Some(8)), false),
        ("one that is gone", record_of(42, Some(7)), false),
        ("no start", record_of(41, None), false),
        ("another boot", other_boot, false),
        ("no record", b"{\"harness\":41".to_vec(), false),
    ] {
        let home = home();
        write_record(home.folder(), session, &tree);
        let mut watched = Watched::new(Arc::clone(&told) as _);
        assert!(!watched.knows(session), "{case}: nothing was asked yet");
        watched.ask_the_keepers(session, home.folder());
        assert_eq!(watched.knows(session), known, "{case}");
        let under = Held::Under(Process { id: 41, made: 7 });
        let harnesses = if known {
            vec![(session, under)]
        } else {
            Vec::new()
        };
        assert_eq!(watched.harnesses(), harnesses, "{case}");
        assert!(!watched.knows(draw_session(2)), "{case}: another session");
    }
    let mut watched = Watched::new(told);
    watched.ask_the_keepers(session, home().folder());
    assert!(!watched.knows(session), "a home that launched nothing");
}

/// A session whose launch is under way is known: where no keeper was handed what it starts there is no process to look
/// for, and else its keeper is that process, for as long as it runs. What was said before counts no more.
#[test]
fn a_launch_under_way_makes_its_session_known_by_the_keeper_that_starts_it() {
    let told = Arc::new(Told::default());
    told.runs(41, 7);
    // It runs the program of Hive, which is no harness.
    told.plays(41, Role::Other);
    let session = draw_session(1);
    let mut watched = Watched::new(told as _);
    let under = |id, start| Begins::Under { id, start };
    for (case, begins, known, keeper) in [
        ("no keeper yet", Some(Begins::NotYet), true, false),
        ("its keeper", Some(under(41, 7)), true, true),
        ("one of another start", Some(under(41, 8)), false, false),
        ("one that is gone", Some(under(42, 7)), false, false),
        ("its keeper again", Some(under(41, 7)), true, true),
        ("no launch", None, false, false),
    ] {
        watched.are_beginning(begins.map(|begins| (session, begins)).into_iter().collect());
        assert_eq!(watched.knows(session), known, "{case}");
        let process = Held::Under(Process { id: 41, made: 7 });
        let harnesses = Vec::from_iter(keeper.then_some((session, process)));
        assert_eq!(watched.harnesses(), harnesses, "{case}");
        assert!(!watched.told_of(session), "{case}: no harness is named");
        assert!(!watched.knows(draw_session(2)), "{case}: another session");
    }
}

/// A launch under way makes its session known no more once a hook says that another harness acts in it and names no
/// process.
#[test]
fn a_launch_under_way_makes_no_session_known_in_which_another_harness_acts_that_names_none() {
    for begins in [Begins::NotYet, Begins::Under { id: 40, start: 7 }] {
        let told = Arc::new(Told::default());
        told.runs(40, 7);
        told.runs(41, 7);
        let session = draw_session(1);
        let mut watched = Watched::new(told as _);
        watched.are_beginning([(session, begins)].into());
        watched.watch(&[session], 41, minute(1));
        assert!(watched.knows(session), "{begins:?}: its harness acts");
        watched.acts_unnamed(&[session], minute(2));
        assert!(!watched.knows(session), "{begins:?}: another one acts");
    }
}

/// A record that names a process that can be no harness, as the terminal of the person, makes nothing
/// of the person's a session's, and is said once. One whose program the system does not say counts
/// for nothing until it does.
#[test]
fn a_record_that_names_no_harness_counts_for_nothing() {
    let (home, told) = (home(), Arc::new(Told::default()));
    let session = draw_session(1);
    told.runs(41, 7);
    write_record(home.folder(), session, &record_of(41, Some(7)));
    let (said, lines) = Diagnostics::new();
    let mut watched = Watched::new(Arc::clone(&told) as _).saying(&said);
    for (role, known, count) in [
        (Role::Untold, false, 0),
        (Role::Other, false, 1),
        (Role::Other, false, 0),
        (Role::Harness, true, 0),
    ] {
        told.plays(41, role);
        watched.ask_the_keepers(session, home.folder());
        assert_eq!(watched.knows(session), known, "{role:?}");
        assert_eq!(watched.harnesses().len(), usize::from(known), "{role:?}");
        assert_eq!(lines.taken().lines().count(), count, "{role:?}");
    }
}

/// A harness that runs with more rights than the daemon is told as such by the record of its keeper
/// alone, and the system is asked for it once, also where the record is read at each question.
#[test]
fn a_record_tells_a_session_with_more_rights_than_the_daemon() {
    let (home, told) = (home(), Arc::new(Told::default()));
    let session = draw_session(1);
    told.runs(41, 7);
    told.shows(41, Shown::Closed);
    write_record(home.folder(), session, &record_of(41, Some(7)));
    let mut watched = Watched::new(Arc::clone(&told) as _);
    assert_eq!(watched.closed(), None, "nothing was asked yet");
    for asked in [vec![41], vec![]] {
        watched.ask_the_keepers(session, home.folder());
        assert_eq!(watched.closed(), Some((session, 41)));
        assert_eq!(told.asked_shown(), asked);
    }
}

/// The record of a keeper names the harness that Hive started, and none that runs the session beside it. Once a hook
/// says that such a one acts and names no process, the record makes the session known no more, also after a restart
/// of the daemon, until a start names its harness. A start of the spool, which says nothing of its harness, changes
/// nothing of that, and neither does an act where no hook named the harness that Hive started.
#[test]
fn a_record_makes_no_session_known_in_which_another_harness_acts_that_names_none() {
    let (home, told) = (home(), Arc::new(Told::default()));
    let session = draw_session(1);
    told.runs(41, 7);
    told.runs(43, 7);
    write_record(home.folder(), session, &record_of(41, Some(7)));
    let knows = |watched: &mut Watched| {
        watched.ask_the_keepers(session, home.folder());
        watched.knows(session)
    };
    let again = Start {
        session,
        resumed: true,
    };
    let clock = SimulatedClock::new(minute(0));
    let begins = || {
        let (said, _lines) = Diagnostics::new();
        let system = (Arc::clone(&told) as _, keeper::boot());
        Watched::kept_in(home.folder(), system, &clock, &said)
    };
    let mut watched = begins();
    watched.acts_unnamed(&[session], minute(1));
    assert!(knows(&mut watched), "the record alone names the harness");
    watched.acts_unnamed(&[session], minute(2));
    assert!(knows(&mut watched), "no hook named it yet");
    watched.watch(&[session], 41, minute(3));
    watched.started(&[again], None, minute(4));
    assert!(
        knows(&mut watched),
        "a start that says nothing of its harness"
    );
    watched.acts_unnamed(&[session], minute(5));
    assert!(!knows(&mut watched), "another harness acts");
    watched.watch(&[session], 41, minute(6));
    assert!(!knows(&mut watched), "beside the one that Hive started");
    let mut watched = begins();
    assert!(!knows(&mut watched), "after a restart");
    watched.started(&[again], Some(43.into()), minute(7));
    watched.watch(&[session], 43, minute(7));
    assert!(knows(&mut watched), "a start names its harness");
}

/// Each question reads the records anew: a harness that ended since the last is not known any
/// more, and neither is a session whose record is gone.
#[test]
fn the_records_are_read_at_each_question() {
    let (home, told) = (home(), Arc::new(Told::default()));
    let [one, two] = [1, 2].map(draw_session);
    told.runs(41, 7);
    told.runs(42, 7);
    write_record(home.folder(), one, &record_of(41, Some(7)));
    write_record(home.folder(), two, &record_of(42, Some(7)));
    let mut watched = Watched::new(Arc::clone(&told) as _);
    watched.ask_the_keepers(one, home.folder());
    assert_eq!([one, two].map(|of| watched.knows(of)), [true, true]);
    told.ended(41);
    watched.ask_the_keepers(one, home.folder());
    assert_eq!([one, two].map(|of| watched.knows(of)), [false, true]);
    let folder = home.folder().join(SESSIONS).join(two.to_string());
    fs::remove_file(folder.join(TREE)).expect("the record goes");
    watched.ask_the_keepers(two, home.folder());
    assert_eq!([one, two].map(|of| watched.knows(of)), [false, false]);
}

/// A session whose process a hook named needs no record, and none is read for it. One that the
/// watch holds by the file of the home alone is known once the record of its keeper names its
/// process.
#[test]
fn a_record_is_asked_only_where_no_hook_named_the_process() {
    let (home, told) = (home(), Arc::new(Told::default()));
    let session = draw_session(1);
    told.runs(41, 7);
    told.runs(42, 7);
    let mut watched = Watched::new(Arc::clone(&told) as _);
    watched.watch(&[session], 41, minute(0));
    write_record(home.folder(), session, &record_of(42, Some(7)));
    watched.ask_the_keepers(session, home.folder());
    assert_eq!(watched.harnesses().len(), 1, "the record is not read");
    assert!(watched.knows(session));

    let start = || {
        let (said, _lines) = Diagnostics::new();
        let clock = SimulatedClock::new(minute(0));
        let processes = Arc::clone(&told) as Arc<dyn super::super::Processes>;
        Watched::kept_in(home.folder(), (processes, keeper::boot()), &clock, &said)
    };
    start().watch(&[session], 41, minute(0));
    let mut again = start();
    assert!(again.by_the_file_alone(session));
    assert!(!again.knows(session));
    again.ask_the_keepers(session, home.folder());
    assert!(again.knows(session), "by the record of its keeper");
    assert_eq!(again.harnesses().len(), 2, "what the file named counts too");
}
