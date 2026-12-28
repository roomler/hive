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
    record_under(None, harness, start)
}

/// The record of a keeper that states `keeper_start` as its own start, as [`record_of`] makes one.
pub(crate) fn record_under(keeper_start: Option<u64>, harness: u32, start: Option<u64>) -> Vec<u8> {
    let record = Record {
        harness,
        start,
        keeper_start,
        boot: keeper::boot(),
    };
    serde_json::to_vec(&record).expect("a record is JSON")
}

/// Writes in `home` where the keeper of `session`, the process `keeper`, is reached.
pub(crate) fn write_reach(home: &Path, session: SessionId, keeper: u32) {
    let reach = format!("{{\"port\":1,\"token\":\"t\",\"keeper\":{keeper}}}");
    let folder = home.join(SESSIONS).join(session.to_string());
    fs::write(folder.join(REACH), reach).expect("where the keeper is reached");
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
        watched.ask_the_keepers(home.folder());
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
    watched.ask_the_keepers(home().folder());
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
        watched.ask_the_keepers(home.folder());
        assert_eq!(watched.knows(session), known, "{role:?}");
        assert_eq!(watched.harnesses().len(), usize::from(known), "{role:?}");
        assert_eq!(lines.taken().lines().count(), count, "{role:?}");
    }
}

/// The keeper records the harness before that runs its program. While the launch is under way nothing is said of a
/// process that runs none yet, and what stays so is said once the launch is done.
#[test]
fn a_harness_that_runs_no_program_yet_is_not_said_while_its_launch_is_under_way() {
    for begins in [Begins::NotYet, Begins::Under { id: 40, start: 7 }] {
        let (home, told) = (home(), Arc::new(Told::default()));
        let [session, other] = [1, 2].map(draw_session);
        for (id, session) in [(41, session), (42, other)] {
            told.runs(id, 7);
            told.plays(id, Role::Other);
            write_record(home.folder(), session, &record_of(id, Some(7)));
        }
        told.runs(40, 7);
        let (diagnostics, lines) = Diagnostics::new();
        let mut watched = Watched::new(Arc::clone(&told) as _).saying(&diagnostics);
        watched.are_beginning([(session, begins)].into());
        watched.ask_the_keepers(home.folder());
        let said = lines.taken();
        assert!(!said.contains(&session.to_string()), "{begins:?}: {said}");
        assert!(said.contains(&other.to_string()), "{begins:?}: {said}");
        watched.are_beginning(BTreeMap::new());
        watched.ask_the_keepers(home.folder());
        let said = lines.taken();
        assert!(said.contains(&session.to_string()), "{begins:?}: {said}");
        assert_eq!(said.lines().count(), 1, "{begins:?}: {said}");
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
        watched.ask_the_keepers(home.folder());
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
        watched.ask_the_keepers(home.folder());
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
    watched.ask_the_keepers(home.folder());
    assert_eq!([one, two].map(|of| watched.knows(of)), [true, true]);
    told.ended(41);
    watched.ask_the_keepers(home.folder());
    assert_eq!([one, two].map(|of| watched.knows(of)), [false, true]);
    let folder = home.folder().join(SESSIONS).join(two.to_string());
    fs::remove_file(folder.join(TREE)).expect("the record goes");
    watched.ask_the_keepers(home.folder());
    assert_eq!([one, two].map(|of| watched.knows(of)), [false, false]);
}

/// The keeper itself counts as a process of its session, after the harness and also where the program of that is none
/// that the daemon knows, for as long as it runs. It makes no session known. A process that runs another program than
/// Hive is no keeper, whatever the files say, and neither is one that was made at another time or whose start the
/// record does not state.
#[test]
fn a_keeper_counts_for_its_session_beside_the_harness_and_names_no_other_program() {
    let session = draw_session(1);
    let under = |id| (session, Held::Under(Process { id, made: 7 }));
    for (case, harness, start, keeper, counts) in [
        ("both", 41, Some(7), 77, &[41, 77][..]),
        ("a harness that node runs", 42, Some(7), 77, &[77]),
        ("a keeper of another start", 41, Some(8), 77, &[41]),
        ("one that states no start", 41, None, 77, &[41]),
        ("the terminal of the person", 41, Some(7), 50, &[41]),
        ("one that is gone", 41, Some(7), 78, &[41]),
    ] {
        let (home, told) = (home(), Arc::new(Told::default()));
        for id in [41, 42, 50, 77] {
            told.runs(id, 7);
        }
        told.plays(42, Role::Other);
        told.plays(50, Role::Other);
        told.keeps(77);
        write_record(
            home.folder(),
            session,
            &record_under(start, harness, Some(7)),
        );
        write_reach(home.folder(), session, keeper);
        let mut watched = Watched::new(Arc::clone(&told) as _);
        watched.ask_the_keepers(home.folder());
        let counts: Vec<_> = counts.iter().copied().map(under).collect();
        assert_eq!(watched.harnesses(), counts, "{case}");
        assert_eq!(watched.knows(session), harness == 41, "{case}");
        // Its files are gone, as once it ended or where another hand took them away.
        fs::remove_dir_all(home.folder().join(SESSIONS)).expect("the folder goes");
        watched.ask_the_keepers(home.folder());
        assert_eq!(watched.harnesses(), counts, "{case}, without its files");
        told.ended(77);
        watched.needs_the_keepers(&[], Some(&BTreeSet::from([session])));
        assert!(
            !watched.harnesses().contains(&under(77)),
            "{case}: it ended"
        );
    }
}

/// The records are read while the process of a live session is not told, and while that of a session which Hive
/// launched is not or its keeper is not, whether the log holds that session or not. Where nobody says which sessions
/// Hive launched they are read as well, and else they are not.
#[test]
fn the_records_are_read_for_what_hive_launched_whatever_the_log_holds() {
    let (home, told) = (home(), Arc::new(Told::default()));
    let [one, two] = [1, 2].map(draw_session);
    for id in [41, 42, 77] {
        told.runs(id, 7);
    }
    told.keeps(77);
    let mut watched = Watched::new(Arc::clone(&told) as _);
    let launched = |sessions: &[SessionId]| Some(BTreeSet::from_iter(sessions.iter().copied()));
    let needs = |watched: &mut Watched, live: &[SessionId], launched: Option<BTreeSet<_>>| {
        watched.needs_the_keepers(live, launched.as_ref())
    };
    assert!(!needs(&mut watched, &[], launched(&[])), "no session");
    assert!(needs(&mut watched, &[], None), "nobody says");
    assert!(needs(&mut watched, &[one], launched(&[])), "a live one");
    assert!(needs(&mut watched, &[], launched(&[one])), "a launched one");
    watched.watch(&[one], 41, minute(0));
    assert!(!needs(&mut watched, &[one], launched(&[])), "a hook did");
    assert!(needs(&mut watched, &[one], launched(&[one])), "its keeper");
    write_record(home.folder(), one, &record_under(Some(7), 41, Some(7)));
    write_reach(home.folder(), one, 77);
    watched.ask_the_keepers(home.folder());
    assert!(!needs(&mut watched, &[one], launched(&[one])), "both");
    assert!(
        needs(&mut watched, &[one], launched(&[one, two])),
        "another"
    );
    let mut unheard = Watched::new(Arc::clone(&told) as _);
    assert!(needs(&mut unheard, &[], launched(&[one])), "no hook of it");
    unheard.ask_the_keepers(home.folder());
    assert!(!needs(&mut unheard, &[], launched(&[one])), "one look does");
    told.fails(77);
    assert!(!needs(&mut watched, &[one], launched(&[one])), "no answer");
    told.runs(77, 8);
    assert!(needs(&mut watched, &[one], launched(&[one])), "a later one");
    told.runs(77, 7);
    watched.ask_the_keepers(home.folder());
    assert!(!needs(&mut watched, &[one], launched(&[one])), "it is back");
    assert!(!needs(&mut watched, &[one], launched(&[])), "not held");
    assert_eq!(watched.harnesses().len(), 1, "its keeper is let go");
    watched.ask_the_keepers(home.folder());
    told.ended(77);
    assert!(needs(&mut watched, &[one], launched(&[one])), "it ended");
}

/// A launched session of which no process is known, as one whose record does not read, is said once. One that is known
/// is not, and neither is one whose launch is under way.
#[test]
fn a_launched_session_of_which_no_process_is_known_is_said_once() {
    let (home, told) = (home(), Arc::new(Told::default()));
    told.runs(41, 7);
    let [known, begins, cut] = [1, 2, 3].map(draw_session);
    write_record(home.folder(), known, &record_of(41, Some(7)));
    write_record(home.folder(), cut, b"{\"harness\":4");
    let (diagnostics, said) = Diagnostics::new();
    let mut watched = Watched::new(told as _).saying(&diagnostics);
    watched.are_beginning([(begins, Begins::NotYet)].into());
    for _ in 0..2 {
        watched.ask_the_keepers(home.folder());
        let harnesses = watched.harnesses();
        watched.says_the_unplaced(&[known, begins, cut].into(), &harnesses);
    }
    let said = said.taken();
    assert_eq!(said.matches("knows no process of it").count(), 1, "{said}");
    assert!(said.contains(&cut.to_string()), "{said}");
}

/// A session whose process a hook named needs no record. One that the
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
    assert!(!watched.needs_the_keepers(&[session], Some(&BTreeSet::new())));
    assert!(watched.knows(session));
    write_record(home.folder(), session, &record_of(42, Some(7)));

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
    again.ask_the_keepers(home.folder());
    assert!(again.knows(session), "by the record of its keeper");
    assert_eq!(again.harnesses().len(), 2, "what the file named counts too");
}
