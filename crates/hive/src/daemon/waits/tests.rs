//! The inputs of the sessions that wait for their folder, in files of a home of the test.

use hive_testkit::runner::home::Home;

use super::super::spool::{keep, waiting_beside};
use super::*;

/// Where the rules are stated.
const RULES: &str = "the module doc of crates/hive/src/daemon/waits.rs";

const HARNESS: &str = "claude-code";

/// The text of an event that this build reads, and of one of a later version.
const DECIDED: [&str; 2] = [
    include_str!("../../../tests/fuzz/fuzz_event/a-first-event-of-the-skeleton.json"),
    include_str!("../../../tests/fuzz/fuzz_event/b-an-event-of-a-later-version.json"),
];

thread_local! {
    /// After how many bytes the disk is full at the next write of this thread, where it is.
    pub(super) static FULL: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// The names of what stands in the folder of the sessions that wait.
fn names(home: &Home) -> Vec<String> {
    let folder = home.folder().join(SPOOL).join(HARNESS).join(FOLDER);
    let files = listed(&folder).expect("it lists").into_iter();
    files
        .map(|file| name_of(&file).expect("a name").to_owned())
        .collect()
}

fn session(n: u8) -> SessionId {
    SessionId::new(Timestamp::MIN, [n; 10])
}

fn stamp(at: i64) -> Stamp {
    let seed = u8::try_from(at % 251).expect("a small number");
    Stamp {
        at: Timestamp::from_unix_millis(at).expect("a time"),
        seed: [seed; SEED_BYTES],
    }
}

/// An input of the time `at` whose body says it, `more` bytes longer.
fn input(at: i64, more: usize) -> Input {
    Input {
        stamp: stamp(at),
        said: Said::of(Kind::Hook, "/work/shop".to_owned()),
        note: Note::default(),
        body: format!("{at}{}", " ".repeat(more)).into_bytes(),
    }
}

fn opened(home: &Home, bounds: Bounds) -> Waits {
    let (waits, lines) = Waits::open(home.folder(), bounds);
    assert_eq!(lines, [""; 0], "{RULES}");
    waits
}

/// What a later build wrote of one input: a kind that this build does not know.
fn of_later() -> Vec<u8> {
    let said = br#"{"kind":"of_a_later_build","folder":"/work/shop"}"#;
    let later = [&said[..], b"{}"].map(|body| noted(&stamp(2), &Note::default(), body));
    later.map(|frame| frame.expect("a frame")).concat()
}

/// Writes behind what stands in the file of a session.
fn adds(home: &Home, session: SessionId, bytes: &[u8]) {
    let mut file = in_its_folder(&file(home, session), append_own).expect("it opens");
    file.write_all(bytes).expect("it is written");
}

/// All that waits of a session, in its order.
fn all(waits: &mut Waits, session: SessionId) -> Vec<Input> {
    waits.next(session, usize::MAX, u64::MAX).expect("it reads")
}

fn times(inputs: &[Input]) -> Vec<i64> {
    inputs
        .iter()
        .map(|one| one.stamp.at.unix_millis())
        .collect()
}

fn file(home: &Home, session: SessionId) -> PathBuf {
    let folder = home.folder().join(SPOOL).join(HARNESS).join(FOLDER);
    folder.join(format!("{session}.{INPUTS}"))
}

/// Everything that is said of an input comes back with it, in the order of the stamps, from the daemon that kept it and
/// from the next one.
#[test]
fn what_waits_comes_back_whole_and_in_the_order_of_time() {
    let home = Home::new("waits").expect("a home");
    let mut waits = opened(&home, BOUNDS);
    let mut told = input(30, 0);
    told.said.kind = Kind::Telemetry("application/x-protobuf".to_owned());
    told.said.decided = vec![DECIDED[0].to_owned(); 2];
    assert_eq!(told.said.decided().expect("they read").len(), 2);
    told.said.by_key = true;
    told.note.closed = Some("caps".to_owned());
    told.note.process = Some(super::super::spool::Named::None);
    told.body = (0..=u8::MAX).cycle().take(5_000).collect();
    let mut line = input(20, 0);
    line.said.kind = Kind::StatusLine;
    for one in [&told, &line, &input(10, 0)] {
        let kept = waits.keep((HARNESS, session(1)), one);
        assert_eq!(kept.expect("it is written"), Kept::Waits, "{RULES}");
    }
    let expected = [input(10, 0), line, told];
    assert_eq!(all(&mut waits, session(1)), expected, "{RULES}");
    let mut next = opened(&home, BOUNDS);
    assert_eq!(all(&mut next, session(1)), expected, "{RULES}");
    assert!(next.holds(session(1)) && !next.holds(session(2)), "{RULES}");
    for waits in [waits, next] {
        let [waiting] = &waits.waiting()[..] else {
            panic!("one session waits: {RULES}");
        };
        // The oldest one tells since when, by its own time, whenever it came.
        let told = (waiting.folder.as_str(), waiting.inputs, waiting.lost);
        assert_eq!(told, ("/work/shop", 3, 0), "{RULES}");
        assert_eq!(waiting.since.unix_millis(), 10, "{RULES}");
    }
}

/// The shim keeps an input whose answer came too late, and the drain brings it once more.
#[test]
fn an_input_that_comes_again_waits_once() {
    let home = Home::new("waits").expect("a home");
    let mut whole = None;
    for _ in 0..2 {
        let mut waits = opened(&home, BOUNDS);
        for _ in 0..2 {
            let kept = waits.keep((HARNESS, session(1)), &input(10, 0));
            assert_eq!(kept.expect("it is written"), Kept::Waits, "{RULES}");
            let bytes = fs::read(file(&home, session(1))).expect("it reads");
            assert_eq!(*whole.get_or_insert(bytes.clone()), bytes, "{RULES}");
        }
        assert_eq!(times(&all(&mut waits, session(1))), [10], "{RULES}");
    }
}

/// The inputs go to the log a few at a time. A daemon that ends in the middle hands the rest at its next start, and
/// those that went as well, whose stamps the record of the hooks taken knows.
#[test]
fn what_went_is_let_go_and_the_file_goes_with_the_last() {
    let home = Home::new("waits").expect("a home");
    let mut waits = opened(&home, BOUNDS);
    for at in 1..=5 {
        waits
            .keep((HARNESS, session(1)), &input(at, 0))
            .expect("it is written");
    }
    let first = waits.next(session(1), 2, u64::MAX).expect("it reads");
    assert_eq!(times(&first), [1, 2], "{RULES}");
    let went = waits.went(session(1), &[stamp(1), stamp(2)]);
    assert_eq!(went.expect("it is let go"), None, "three are left: {RULES}");
    // One that comes meanwhile goes after them.
    waits
        .keep((HARNESS, session(1)), &input(6, 0))
        .expect("it is written");
    assert_eq!(times(&all(&mut waits, session(1))), [3, 4, 5, 6], "{RULES}");
    // The file holds those that went too, and a start hands them once more.
    let mut known: Vec<_> = waits.stamps().map(|one| one.at.unix_millis()).collect();
    known.sort_unstable();
    assert_eq!(known, [1, 2, 3, 4, 5, 6], "{RULES}");
    let mut next = opened(&home, BOUNDS);
    assert_eq!(
        times(&all(&mut next, session(1))),
        [1, 2, 3, 4, 5, 6],
        "{RULES}"
    );
    drop(next);
    // Its file does not go, as where another program holds it, nor does its count. It waits on until both do.
    let (file_of, aside) = (file(&home, session(1)), home.folder().join("aside"));
    let count = file_of.with_extension(LOST);
    fs::write(&count, b"").expect("it is written");
    for one in [&file_of, &count] {
        fs::rename(one, &aside).expect("it is away");
        fs::create_dir(one).expect("a folder in its place");
        let went = waits.went(session(1), &[3, 4, 5, 6].map(stamp));
        assert!(went.is_err(), "{}: {RULES}", one.display());
        assert!(waits.holds(session(1)), "{RULES}");
        assert_eq!(all(&mut waits, session(1)), [], "{RULES}");
        fs::remove_dir(one).expect("it is removed");
        fs::rename(&aside, one).expect("it is back");
    }
    let went = waits.went(session(1), &[]);
    assert_eq!(went.expect("it is let go"), Some(0), "{RULES}");
    assert!(!waits.holds(session(1)), "{RULES}");
    assert!(!file(&home, session(1)).exists(), "{RULES}");
    assert!(!opened(&home, BOUNDS).holds(session(1)), "{RULES}");
}

/// An input with no stamp of its own goes behind all that waits of its session, whatever its seed is.
#[test]
fn what_has_no_stamp_goes_behind_the_last_input() {
    let home = Home::new("waits").expect("a home");
    let mut waits = opened(&home, BOUNDS);
    assert_eq!(waits.behind(session(1)), None, "nothing waits");
    for at in [5, 9, 7] {
        let kept = waits.keep((HARNESS, session(1)), &input(at, 0));
        kept.expect("it is written");
    }
    assert_eq!(waits.behind(session(1)), Some(stamp(10).at), "{RULES}");
}

/// How much is read at once has a bound in bytes too, and a large input goes alone.
#[test]
fn a_step_takes_no_more_than_its_bytes_and_one_at_least() {
    let home = Home::new("waits").expect("a home");
    let mut waits = opened(&home, BOUNDS);
    for (at, more) in [(1, 9_000), (2, 10), (3, 10), (4, 9_000)] {
        waits
            .keep((HARNESS, session(1)), &input(at, more))
            .expect("it is written");
    }
    let mut steps = Vec::new();
    while waits.holds(session(1)) {
        let step = waits.next(session(1), 10, 2_000).expect("it reads");
        let stamps: Vec<_> = step.iter().map(|one| one.stamp).collect();
        waits.went(session(1), &stamps).expect("it is let go");
        steps.push(times(&step));
    }
    assert_eq!(steps, [vec![1], vec![2, 3], vec![4]], "{RULES}");
}

/// A session that waits long takes no room of another one, and what has no room is counted, also over a start.
#[test]
fn what_has_no_room_is_counted_and_takes_none_of_the_others() {
    let home = Home::new("waits").expect("a home");
    let bounds = Bounds {
        of_one: 3_000,
        of_all: 5_000,
    };
    let mut waits = opened(&home, bounds);
    let keeps = |waits: &mut Waits, n, at| {
        let kept = waits.keep((HARNESS, session(n)), &input(at, 1_000));
        kept.expect("it is written") == Kept::Waits
    };
    let first: Vec<_> = (1..=5).map(|at| keeps(&mut waits, 1, at)).collect();
    assert_eq!(first, [true, true, false, false, false], "{RULES}");
    assert!(keeps(&mut waits, 2, 6), "another has its own room: {RULES}");
    assert!(keeps(&mut waits, 2, 7), "{RULES}");
    assert!(
        !keeps(&mut waits, 3, 8),
        "all of them have no more: {RULES}"
    );
    let mut waits = opened(&home, bounds);
    let lost = |waits: &Waits| -> Vec<_> {
        let waiting = waits.waiting().into_iter();
        waiting
            .map(|one| (one.session, one.inputs, one.lost))
            .collect()
    };
    // Of the third nothing is kept but that.
    let expected = [(session(1), 2, 3), (session(2), 2, 0), (session(3), 0, 1)];
    assert_eq!(lost(&waits), expected, "{RULES}");
    let third = waits.waiting().pop().expect("it waits");
    let of = (third.harness.as_str(), third.folder.as_str(), third.since);
    let at = stamp(8).at;
    assert_eq!(of, (HARNESS, &*input(8, 0).said.folder, at), "{RULES}");
    assert!(!keeps(&mut waits, 3, 9), "{RULES}");
    let mut waits = opened(&home, bounds);
    assert_eq!(waits.lost(session(3)), 2, "it is counted on: {RULES}");
    let went = waits.went(session(3), &[]);
    assert_eq!(went.expect("it is let go"), Some(2), "{RULES}");
    let mut waits = opened(&home, bounds);
    assert_eq!(lost(&waits), expected[..2], "{RULES}");
    assert!(!keeps(&mut waits, 1, 9), "{RULES}");
    let went = waits.went(session(1), &[stamp(1), stamp(2)]);
    assert_eq!(went.expect("it is let go"), Some(4), "{RULES}");
    // The next time that it waits it lost nothing.
    assert!(keeps(&mut waits, 1, 10), "{RULES}");
    let again = opened(&home, bounds);
    assert_eq!(
        lost(&again),
        [(session(2), 2, 0), (session(1), 1, 0)],
        "{RULES}"
    );
}

/// What just fits is kept, and one byte more is not: of one session, and of all of them.
#[test]
fn a_bound_that_is_just_reached_is_not_passed() {
    let length = frames_of(&input(1, 0)).expect("two frames").len() as u64;
    let (two, wide) = (2 * length, 9 * length);
    for (of_one, of_all, second) in [(two, wide, 1), (wide, two, 2)] {
        for less in [0, 1] {
            let home = Home::new("waits").expect("a home");
            let bounds = Bounds {
                of_one: of_one - less,
                of_all: of_all - less,
            };
            let mut waits = opened(&home, bounds);
            for (n, at, fits) in [(1, 1, true), (second, 2, less == 0)] {
                let of = (HARNESS, session(n));
                let kept = waits.keep(of, &input(at, 0)).expect("it is written");
                assert_eq!(kept == Kept::Waits, fits, "{bounds:?}: {RULES}");
            }
        }
    }
}

/// The disk may say that nothing is where a folder was. Its session waits for a day then, from the time of its oldest input, and a
/// start of the daemon does not begin that anew. So does one of which everything was lost.
#[test]
fn a_wait_is_over_after_a_day() {
    let of = |at: u64| Timestamp::from_unix_millis(at.cast_signed()).expect("a time");
    let none = Bounds {
        of_one: 0,
        of_all: 0,
    };
    for bounds in [BOUNDS, none] {
        let home = Home::new("waits").expect("a home");
        let mut waits = opened(&home, bounds);
        assert!(!waits.is_over(session(1), of(9 * LONGEST)), "{RULES}");
        for at in [500, 700] {
            waits
                .keep((HARNESS, session(1)), &input(at, 0))
                .expect("it is written");
        }
        for waits in [waits, opened(&home, bounds)] {
            for (now, is_over) in [
                (0, false),
                (500 + LONGEST - 1, false),
                (500 + LONGEST, true),
            ] {
                let is = waits.is_over(session(1), of(now));
                assert_eq!(is, is_over, "{now}, {bounds:?}: {RULES}");
            }
        }
    }
}

/// The clock was ahead when the session began, and is right again. Its wait is over then, and does not last until that time comes.
/// What is as little after now as two looks at one clock can be is of this moment.
#[test]
fn a_wait_that_began_after_now_is_over() {
    let home = Home::new("waits").expect("a home");
    let mut waits = opened(&home, BOUNDS);
    let kept = waits.keep((HARNESS, session(1)), &input(100_000, 0));
    kept.expect("it is written");
    for (now, is_over) in [(100_000, false), (40_000, false), (39_999, true)] {
        let is = waits.is_over(session(1), stamp(now).at);
        assert_eq!(is, is_over, "{now}: {RULES}");
    }
}

/// A session whose wait has an end loses nothing past the bound, of itself or of all of them. It is over by it, also after a start.
#[test]
fn a_wait_is_over_past_the_bound_and_loses_nothing() {
    let length = frames_of(&input(1, 0)).expect("two frames").len() as u64;
    let (two, wide) = (2 * length, 9 * length);
    for (of_one, of_all, other) in [(two, wide, 1), (wide, two, 2)] {
        let home = Home::new("waits").expect("a home");
        let bounds = Bounds { of_one, of_all };
        let mut waits = opened(&home, bounds);
        let now = stamp(9).at;

        for (n, at, is_over) in [(other, 1, false), (1, 2, false), (1, 3, true)] {
            let kept = waits.keep_past_the_bound((HARNESS, session(n)), &input(at, 0));
            assert_eq!(kept.expect("it is written"), Kept::Waits, "{RULES}");
            assert_eq!(
                waits.is_over(session(1), now),
                is_over,
                "{at}, {bounds:?}: {RULES}"
            );
        }
        for waits in [waits, opened(&home, bounds)] {
            assert!(waits.is_over(session(1), now), "{bounds:?}: {RULES}");
            assert_eq!(waits.lost(session(1)), 0, "{RULES}");
            let inputs: usize = waits.waiting().iter().map(|one| one.inputs).sum();
            assert_eq!(inputs, 3, "{RULES}");
        }
    }
}

/// The file of a session does not go, and the daemon ends. The next one still knows how many inputs were lost.
#[test]
fn a_count_goes_after_its_file() {
    let home = Home::new("waits").expect("a home");
    let of = (HARNESS, session(1));
    let mut waits = opened(&home, BOUNDS);
    waits.keep(of, &input(1, 0)).expect("it is written");
    waits.bounds.of_one = 0;
    let kept = waits.keep(of, &input(2, 0)).expect("it is counted");
    assert_eq!(kept, Kept::Lost);
    let (file, aside) = (file(&home, session(1)), home.folder().join("aside"));
    fs::rename(&file, &aside).expect("it is away");
    fs::create_dir(&file).expect("a folder in its place");
    assert!(waits.went(session(1), &[stamp(1)]).is_err());
    fs::remove_dir(&file).expect("it is removed");
    fs::rename(&aside, &file).expect("it is back");
    let mut waits = opened(&home, BOUNDS);
    let went = waits.went(session(1), &[stamp(1)]);
    assert_eq!(went.expect("it is let go"), Some(1), "{RULES}");
    // Its file goes and its count does not. It waits on to be let go, and a sync finds nothing that somebody removed.
    waits.keep(of, &input(3, 0)).expect("it is written");
    let count = file.with_extension(LOST);
    fs::create_dir(&count).expect("a folder in its place");
    assert!(waits.went(session(1), &[stamp(3)]).is_err(), "{RULES}");
    // What comes meanwhile opens a run of its own.
    waits.keep(of, &input(5, 0)).expect("it is written");
    assert_eq!(waits.waiting()[0].since, stamp(5).at, "{RULES}");
    assert!(waits.went(session(1), &[stamp(5)]).is_err(), "{RULES}");
    is_held(&mut waits);
    assert_eq!(waits.waiting().len(), 1, "{RULES}");
    fs::remove_dir(&count).expect("it is removed");
    let went = waits.went(session(1), &[]);
    assert_eq!(went.expect("it is let go"), Some(0), "{RULES}");
    // A copy beside them does not go. The count is there for the next daemon as well.
    waits.bounds.of_one = 0;
    let kept = waits.keep(of, &input(4, 0)).expect("it is counted");
    assert_eq!(kept, Kept::Lost);
    fs::create_dir(beside(&file)).expect("a folder in its place");
    assert!(waits.went(session(1), &[]).is_err(), "{RULES}");
    fs::remove_dir(beside(&file)).expect("it is removed");
    assert_eq!(opened(&home, BOUNDS).lost(session(1)), 1, "{RULES}");
}

/// All that a session kept went to the log, its file did not go, and then somebody removes that. Nothing is lost, and what comes
/// next opens a run of its own.
#[test]
fn a_file_that_somebody_removes_once_all_of_it_went_is_no_loss() {
    for is_asked in [false, true] {
        let home = Home::new("waits").expect("a home");
        let of = (HARNESS, session(1));
        let mut waits = opened(&home, BOUNDS);
        waits.keep(of, &input(1, 0)).expect("it is written");
        let file = file(&home, session(1));
        fs::remove_file(&file).expect("it is removed");
        fs::create_dir(&file).expect("a folder in its place");
        assert!(waits.went(session(1), &[stamp(1)]).is_err(), "the premise");
        fs::remove_dir(&file).expect("it is removed");
        if is_asked {
            is_held(&mut waits);
            assert_eq!(names(&home), [""; 0], "nothing was lost: {RULES}");
        }
        waits.keep(of, &input(5, 0)).expect("it is written");
        let one = waits.waiting().remove(0);
        assert_eq!((one.since, one.lost), (stamp(5).at, 0), "{RULES}");
        assert_eq!(names(&home).len(), 1, "nothing was lost: {RULES}");
    }
}

/// The disk is full at any byte of a write, of the first input of a session and of a later one. What was written goes at once, the
/// input is not taken for kept, and it is once it comes again. With the last input of the session nothing of it is left.
#[test]
fn a_disk_that_is_full_leaves_nothing_behind() {
    let length = frames_of(&input(2, 0)).expect("two frames").len();
    for before in [0, 1] {
        for most in 0..length {
            let home = Home::new("waits").expect("a home");
            let of = (HARNESS, session(1));
            let mut waits = opened(&home, BOUNDS);
            let first = [input(1, 0)];
            for one in &first[..before] {
                waits.keep(of, one).expect("it is written");
            }
            let bytes = || fs::read(file(&home, session(1))).unwrap_or_default();
            let whole = bytes();
            FULL.set(Some(most));
            let full = waits.keep(of, &input(2, 0)).expect_err(RULES).kind();
            assert_eq!(full, io::ErrorKind::StorageFull, "the premise");
            assert_eq!(names(&home).len(), before, "{most}: {RULES}");
            assert_eq!(bytes(), whole, "{most}: {RULES}");
            assert_eq!(all(&mut waits, session(1)), first[..before], "{RULES}");
            waits.keep(of, &input(2, 0)).expect("it is written");
            let there = all(&mut waits, session(1));
            assert_eq!(there.last(), Some(&input(2, 0)), "{most}: {RULES}");
            assert_eq!(there.len(), before + 1, "{most}: {RULES}");
            let went = waits.went(session(1), &[stamp(1), stamp(2)]);
            assert_eq!(went.expect("it is let go"), Some(0), "{most}: {RULES}");
            assert_eq!(names(&home), [""; 0], "{most}: {RULES}");
        }
    }
}

/// A daemon ended in the middle of a write. The copy beside the place of a file, and a file with no whole input, may hold a part
/// of an input, and go at the next start, or with the last input of the session. What others put there stays, and whoever only
/// reads takes nothing away.
#[test]
fn what_a_write_left_goes_at_the_next_start() {
    let home = Home::new("waits").expect("a home");
    let mut waits = opened(&home, BOUNDS);
    for n in [1, 2] {
        let kept = waits.keep((HARNESS, session(n)), &input(1, 0));
        kept.expect("it is written");
    }
    let folder = home.folder().join(SPOOL).join(HARNESS).join(FOLDER);
    let puts = |name: &str| fs::write(folder.join(name), b"a part").expect("it is written");
    let (one, torn) = (session(1), session(2));
    puts(&format!("{torn}.log"));
    let kept = [
        format!("{one}.log"),
        "notes.new".to_owned(),
        "notes.txt".to_owned(),
    ];
    let left = [
        format!("{one}.log.new"),
        format!("{one}.lost.new"),
        format!("{}.log.new", session(3)),
        format!("{}.lost", session(4)),
    ];
    // What stands beside the folders of the harnesses is none.
    fs::write(home.folder().join(SPOOL).join("claude-code.count"), b"").expect("it is written");
    for name in kept[1..].iter().chain(&left) {
        puts(name);
    }
    let (read, lines) = Waits::read(home.folder(), BOUNDS);
    assert_eq!((read.waiting().len(), lines.len()), (1, 1), "{lines:?}");
    assert_eq!(names(&home).len(), 8, "nothing is taken: {RULES}");
    let (mut waits, lines) = Waits::open(home.folder(), BOUNDS);
    // The one with bytes of no input is said, and that it goes.
    let place = file(&home, torn).display().to_string();
    assert!(lines.iter().all(|line| line.contains(&place)), "{lines:?}");
    assert!(
        lines.len() == 2 && lines[1].contains("is removed"),
        "{lines:?}: {RULES}"
    );
    assert_eq!(names(&home), kept, "{RULES}");
    assert_eq!(times(&all(&mut waits, one)), [1], "{RULES}");
    opened(&home, BOUNDS);
    for name in &left[..2] {
        puts(name);
    }
    let went = waits.went(one, &[stamp(1)]).expect("it is let go");
    assert_eq!(went, Some(0));
    assert_eq!(names(&home), kept[1..], "{RULES}");
    // A part behind what a later build wrote, which holds nobody, and behind a whole input.
    let whole = frames_of(&input(3, 0)).expect("two frames");
    let part = &whole[..whole.len() - 1];
    adds(&home, session(5), &of_later());
    adds(
        &home,
        session(6),
        &frames_of(&input(1, 0)).expect("two frames"),
    );
    let files = [5, 6].map(|n| file(&home, session(n)));
    let before = files
        .each_ref()
        .map(|file| fs::read(file).expect("it reads"));
    for n in [5, 6] {
        adds(&home, session(n), part);
    }
    let (_, lines) = Waits::open(home.folder(), BOUNDS);
    let cut = format!("the last {} bytes", part.len());
    let cut = lines.iter().filter(|line| line.starts_with(&cut));
    assert_eq!(cut.count(), 2, "{lines:?}: {RULES}");
    let after = files
        .each_ref()
        .map(|file| fs::read(file).expect("it reads"));
    assert_eq!(after, before, "{RULES}");
    for file in &files {
        fs::remove_file(file).expect("it is removed");
    }
    // One that does not go is said.
    let shut = folder.join(&left[2]);
    fs::create_dir(&shut).expect("a folder in its place");
    let (_, lines) = Waits::open(home.folder(), BOUNDS);
    let place = shut.display().to_string();
    assert!(lines.len() == 1 && lines[0].contains(&place), "{lines:?}");
}

/// A folder of sessions that wait does not list. That is said, nobody takes it for one that is empty, and it is listed again.
#[cfg(unix)]
#[test]
fn a_folder_that_does_not_list_is_said_and_listed_again() {
    let home = Home::new("waits").expect("a home");
    let mut waits = opened(&home, BOUNDS);
    for (harness, n, at) in [(HARNESS, 1, 1), ("another", 2, 2), ("another", 2, 3)] {
        let kept = waits.keep((harness, session(n)), &input(at, 0));
        kept.expect("it is written");
    }
    let folder = home.folder().join(SPOOL).join(HARNESS).join(FOLDER);
    let aside = home.folder().join("aside");
    fs::rename(&folder, &aside).expect("it is away");
    std::os::unix::fs::symlink(&folder, &folder).expect("a link to itself");
    let (mut waits, lines) = Waits::open(home.folder(), BOUNDS);
    let place = folder.display().to_string();
    assert!(lines.len() == 1 && lines[0].contains(&place), "{lines:?}");
    assert!(!waits.are_known(), "{RULES}");
    assert_eq!(waits.reads_again(), [""; 0], "it was said: {RULES}");
    assert!(!waits.are_known(), "{RULES}");
    let went = waits.went(session(2), &[stamp(2)]);
    assert_eq!(went.expect("one is left"), None);
    fs::remove_file(&folder).expect("it is removed");
    fs::rename(&aside, &folder).expect("it is back");
    assert_eq!(waits.reads_again(), [""; 0], "{RULES}");
    assert!(waits.are_known() && waits.holds(session(1)), "{RULES}");
    assert_eq!(times(&all(&mut waits, session(1))), [1], "{RULES}");
    let other = times(&all(&mut waits, session(2)));
    assert_eq!(other, [3], "one that was known is as it was: {RULES}");
}

/// A name that leads out of the spool is that of no harness.
#[test]
fn nothing_is_kept_beside_the_spool() {
    let home = Home::new("waits").expect("a home");
    let mut waits = opened(&home, BOUNDS);
    let kept = waits.keep(("../../out", session(1)), &input(1, 0));
    let kind = kept.expect_err(RULES).kind();
    assert_eq!(kind, io::ErrorKind::InvalidInput, "{RULES}");
    assert!(!home.folder().join(SPOOL).exists(), "{RULES}");
}

/// Somebody puts a link in the place of a file. What it leads to is no input of the session.
#[cfg(unix)]
#[test]
fn no_link_leads_to_an_input() {
    let home = Home::new("waits").expect("a home");
    let mut waits = opened(&home, BOUNDS);
    waits
        .keep((HARNESS, session(1)), &input(1, 0))
        .expect("it is written");
    let (file, aside) = (file(&home, session(1)), home.folder().join("aside"));
    fs::rename(&file, &aside).expect("it is away");
    std::os::unix::fs::symlink(&aside, &file).expect("a link in its place");
    assert!(
        waits.next(session(1), usize::MAX, u64::MAX).is_err(),
        "{RULES}"
    );
}

/// What lay in the spool comes behind later inputs. The oldest that is kept opens the run, so its folder is the one that counts,
/// also after a start. One that was lost opens nothing.
#[test]
fn a_session_waits_for_the_folder_of_the_oldest_input() {
    let home = Home::new("waits-oldest").expect("a home");
    let bounds = Bounds {
        of_one: 1_900,
        of_all: 1_900,
    };
    let mut waits = opened(&home, bounds);
    let waits_for = |waits: &Waits| {
        let waiting = waits.waiting();
        let one = waiting.first().expect("it waits");
        (one.folder.as_str().to_owned(), one.since)
    };
    let of = |at: i64, folder: &str| {
        let mut input = input(at, 0);
        input.said.folder = folder.to_owned();
        input
    };
    let mut large = of(1, "/srv/away");
    large.body = vec![b' '; 2_000];
    let kept = waits.keep((HARNESS, session(1)), &large);
    assert_eq!(kept.expect("it is counted"), Kept::Lost);
    for (at, folder, oldest) in [
        (5, "/srv/till", (5, "/srv/till")),
        (9, "/work/shop", (5, "/srv/till")),
        (1, "/work/pears", (1, "/work/pears")),
        (3, "/work/shop", (1, "/work/pears")),
    ] {
        let kept = waits.keep(("claude-code", session(1)), &of(at, folder));
        assert_eq!(kept.expect("it is kept"), Kept::Waits);
        let expected = (oldest.1.to_owned(), stamp(oldest.0).at);
        assert_eq!(waits_for(&waits), expected, "{RULES}");
        assert_eq!(
            waits_for(&opened(&home, BOUNDS)),
            expected,
            "a start: {RULES}"
        );
    }
}

/// A session of which nothing had room has no file, and ends to wait as any other.
#[test]
fn a_session_of_which_everything_was_lost_ends_to_wait() {
    let home = Home::new("waits").expect("a home");
    let bounds = Bounds {
        of_one: 10,
        of_all: 10,
    };
    let mut waits = opened(&home, bounds);
    let kept = waits.keep((HARNESS, session(1)), &input(1, 0));
    assert_eq!(kept.expect("it is counted"), Kept::Lost, "{RULES}");
    assert!(waits.holds(session(1)), "{RULES}");
    assert_eq!(all(&mut waits, session(1)), [], "{RULES}");
    let went = waits.went(session(1), &[]);
    assert_eq!(went.expect("it is let go"), Some(1), "{RULES}");
    assert!(!waits.holds(session(1)), "{RULES}");
}

/// The daemon is killed at any byte of a write, or the disk is full there, for the first input of a session and for a later one.
/// What was whole before stands, nothing is made up, and what comes after is kept as ever: another input, or the same once more, as
/// its shim brings it, to the daemon that failed or to the next one.
#[test]
fn a_write_that_was_cut_at_any_byte_takes_nothing_else_with_it() {
    for (before, starts, again) in [
        (0, true, 2),
        (0, true, 3),
        (1, true, 2),
        (1, true, 3),
        (1, false, 2),
        (1, false, 3),
    ] {
        let home = Home::new("waits").expect("a home");
        let mut waits = opened(&home, BOUNDS);
        let file = file(&home, session(1));
        let mut keeps = |at| {
            let kept = waits.keep((HARNESS, session(1)), &input(at, 0));
            assert_eq!(kept.expect("it is written"), Kept::Waits, "{RULES}");
            fs::read(&file).expect("it reads")
        };
        let mut expected = Vec::new();
        let mut first = 0;
        if before == 1 {
            expected.push(input(1, 0));
            first = keeps(1).len();
        }
        let whole = keeps(2);
        expected.push(input(again, 0));
        for cut in first..whole.len() {
            let case = format!("{before} {starts} {again} {cut}: {RULES}");
            let held = &whole[..if starts { cut } else { first }];
            fs::write(&file, held).expect("it is cut");
            let (mut waits, lines) = Waits::open(home.folder(), BOUNDS);
            // How many bytes are passed over, and that they or their file go.
            let said = 2 * usize::from(held.len() > first);
            assert_eq!(lines.len(), said, "{lines:?}: {case}");
            assert_eq!(all(&mut waits, session(1)), expected[..before], "{case}");
            if !starts {
                fs::write(&file, &whole[..cut]).expect("a write of this daemon fails");
            }
            let kept = waits.keep((HARNESS, session(1)), &input(again, 0));
            assert_eq!(kept.expect("it is written"), Kept::Waits, "{case}");
            assert_eq!(all(&mut waits, session(1)), expected, "{case}");
            assert_eq!(
                all(&mut opened(&home, BOUNDS), session(1)),
                expected,
                "{case}"
            );
        }
    }
}

/// A build with a smaller bound reads what an earlier one kept. Only what comes now has no room.
#[test]
fn a_file_above_the_bound_reads() {
    let home = Home::new("waits").expect("a home");
    let mut waits = opened(&home, BOUNDS);
    for at in [1, 2] {
        let kept = waits.keep((HARNESS, session(1)), &input(at, 1_000));
        assert_eq!(kept.expect("it is written"), Kept::Waits, "{RULES}");
    }
    let small = Bounds {
        of_one: 500,
        of_all: 500,
    };
    let mut waits = opened(&home, small);
    assert_eq!(times(&all(&mut waits, session(1))), [1, 2], "{RULES}");
    let kept = waits.keep((HARNESS, session(1)), &input(3, 0));
    assert_eq!(kept.expect("it is counted"), Kept::Lost, "{RULES}");
}

/// Somebody removes the folder while the daemon runs. What it held is gone and counted, and what comes now is kept.
#[test]
fn what_somebody_removed_is_counted_as_lost() {
    let home = Home::new("waits").expect("a home");
    let mut waits = opened(&home, BOUNDS);
    let mut keeps = |at| {
        let kept = waits.keep((HARNESS, session(1)), &input(at, 0));
        assert_eq!(kept.expect("it is written"), Kept::Waits, "{RULES}");
        let since = waits.waiting()[0].since.unix_millis();
        let held = times(&all(&mut waits, session(1)));
        (held, waits.lost(session(1)), since)
    };
    keeps(1);
    assert_eq!(keeps(2), (vec![1, 2], 0, 1), "{RULES}");
    fs::remove_dir_all(home.folder().join(SPOOL)).expect("it is removed");
    assert_eq!(keeps(3), (vec![3], 2, 3), "{RULES}");
    assert_eq!(keeps(4), (vec![3, 4], 2, 3), "{RULES}");
    // What is counted does not write. It is neither forgotten nor counted twice.
    let (file, count) = (
        file(&home, session(1)),
        file(&home, session(1)).with_extension(LOST),
    );
    fs::remove_file(&file).expect("it is removed");
    fs::remove_file(&count).expect("it is removed");
    fs::create_dir(&count).expect("a folder in its place");
    let of = (HARNESS, session(1));
    assert!(waits.keep(of, &input(5, 0)).is_err(), "{RULES}");
    assert!(waits.next(session(1), 1, 1).is_err(), "{RULES}");
    fs::remove_dir(&count).expect("it is removed");
    // Whoever asks for the inputs hears that none is there, and the session ends to wait.
    assert_eq!(all(&mut waits, session(1)), [], "{RULES}");
    assert_eq!(waits.lost(session(1)), 4, "{RULES}");
    let went = waits.went(session(1), &[]);
    assert_eq!(went.expect("it is let go"), Some(4), "{RULES}");
}

/// The home may be open to others. What waits is not.
#[cfg(unix)]
#[test]
fn each_folder_on_the_way_is_for_the_user_alone() {
    use std::os::unix::fs::PermissionsExt as _;
    let mode = |path: &Path| {
        fs::metadata(path)
            .expect("it is there")
            .permissions()
            .mode()
            & 0o777
    };
    let bounds = Bounds {
        of_one: 0,
        of_all: 0,
    };
    for bounds in [BOUNDS, bounds] {
        let home = Home::new("waits").expect("a home");
        fs::set_permissions(home.folder(), fs::Permissions::from_mode(0o755)).expect("it is open");
        opened(&home, bounds)
            .keep((HARNESS, session(1)), &input(1, 0))
            .expect("it is written");
        let inputs = file(&home, session(1));
        let modes: Vec<_> = inputs.ancestors().skip(1).take(3).map(mode).collect();
        assert_eq!(modes, [0o700; 3], "{RULES}");
        let files = listed(inputs.parent().expect("its folder")).expect("it lists");
        let modes: Vec<_> = files.iter().map(|file| mode(file)).collect();
        assert_eq!(modes, [0o600], "{RULES}");
    }
}

/// The disk holds all that waits, and nobody has anything to say of it.
fn is_held(waits: &mut Waits) {
    let unsynced = waits.sync();
    assert_eq!(unsynced.says, [""; 0], "{RULES}");
    assert_eq!(unsynced.of, BTreeSet::new(), "{RULES}");
}

/// Whoever removes the place where an input stood before asks for a sync first, and is told where the disk does not hold what
/// came since the last one. What it holds already is not asked for again.
#[test]
fn a_sync_says_whether_the_disk_holds_what_came_since_the_last_one() {
    let home = Home::new("waits-sync").expect("a home");
    let mut waits = opened(&home, BOUNDS);
    let keeps = |waits: &mut Waits, at: i64| {
        let kept = waits.keep((HARNESS, session(1)), &input(at, 0));
        assert_eq!(kept.expect("it is written"), Kept::Waits);
    };
    keeps(&mut waits, 1);
    is_held(&mut waits);
    let aside = home.folder().join("aside");
    std::fs::rename(file(&home, session(1)), &aside).expect("it is away");
    is_held(&mut waits);
    std::fs::rename(&aside, file(&home, session(1))).expect("it is back");
    keeps(&mut waits, 2);
    std::fs::rename(file(&home, session(1)), &aside).expect("it is away");
    std::fs::create_dir(file(&home, session(1))).expect("a folder in its place");
    // Another one is held all the same.
    let other = waits.keep((HARNESS, session(2)), &input(1, 0));
    other.expect("it is written");
    for is_first in [true, false] {
        let unsynced = waits.sync();
        assert!(unsynced.holds(&input(1, 0).stamp), "{RULES}");
        assert!(unsynced.holds(&input(2, 0).stamp), "{RULES}");
        assert_eq!(unsynced.says.len(), usize::from(is_first), "{RULES}");
    }
    let away = home.folder().join("away");
    std::fs::rename(file(&home, session(2)), &away).expect("it is away");
    // Somebody removed it. That is said once, and what comes again is kept.
    std::fs::remove_dir(file(&home, session(1))).expect("it is removed");
    let gone = waits.sync();
    assert_eq!(gone.says.len(), 1, "{RULES}");
    assert!(gone.holds(&input(2, 0).stamp), "{RULES}");
    assert_eq!(waits.lost(session(1)), 2, "{RULES}");
    is_held(&mut waits);
    assert_eq!(waits.lost(session(2)), 0, "the other was held: {RULES}");
    std::fs::rename(&away, file(&home, session(2))).expect("it is back");
    keeps(&mut waits, 2);
    assert_eq!(waits.lost(session(1)), 2, "it counts on: {RULES}");
    is_held(&mut waits);
    // It did since, so it is said once more.
    keeps(&mut waits, 3);
    std::fs::rename(file(&home, session(1)), &away).expect("it is away");
    std::fs::create_dir(file(&home, session(1))).expect("a folder in its place");
    assert_eq!(waits.sync().says.len(), 1, "it does not open: {RULES}");
    std::fs::remove_dir(file(&home, session(1))).expect("it is removed");
    std::fs::rename(&away, file(&home, session(1))).expect("it is back");
    is_held(&mut waits);
    // The daemon before may have ended ahead of its sync.
    let mut waits = opened(&home, BOUNDS);
    std::fs::rename(file(&home, session(1)), &aside).expect("it is away");
    assert_eq!(waits.sync().says.len(), 1, "a start: {RULES}");
}

/// Somebody removed the file of a session, and another call finds that ahead of the sync. Whoever asks for the sync hears of it all
/// the same, once.
#[test]
fn a_sync_says_what_another_call_found_to_be_gone() {
    for is_kept in [false, true] {
        let home = Home::new("waits").expect("a home");
        let mut waits = opened(&home, BOUNDS);
        let of = (HARNESS, session(1));
        waits.keep(of, &input(1, 0)).expect("it is written");
        is_held(&mut waits);
        fs::remove_file(file(&home, session(1))).expect("it is removed");
        if is_kept {
            waits.keep(of, &input(2, 0)).expect("it is written");
        } else {
            assert_eq!(all(&mut waits, session(1)), [], "{RULES}");
        }
        let gone = waits.sync();
        assert_eq!(gone.says.len(), 1, "{RULES}");
        assert!(gone.holds(&input(1, 0).stamp), "{RULES}");
        assert!(!gone.holds(&input(2, 0).stamp), "{RULES}");
        is_held(&mut waits);
        assert_eq!(waits.lost(session(1)), 1, "{RULES}");
    }
}

/// A file does not read, as where another program holds it. It holds its session, and what comes of that is neither kept nor
/// lost, until the file reads.
#[test]
fn a_file_that_does_not_read_now_holds_its_session() {
    let home = Home::new("waits").expect("a home");
    let mut waits = opened(&home, BOUNDS);
    let keeps = |waits: &mut Waits, at| waits.keep((HARNESS, session(1)), &input(at, 0));
    keeps(&mut waits, 1).expect("it is written");
    let (file, aside) = (file(&home, session(1)), home.folder().join("aside"));
    for reads_by_a_hook in [false, true] {
        fs::rename(&file, &aside).expect("it is away");
        fs::create_dir(&file).expect("a folder in its place");
        let (mut waits, lines) = Waits::open(home.folder(), BOUNDS);
        let [line] = &lines[..] else {
            panic!("one line: {lines:?}: {RULES}");
        };
        let place = file.display().to_string();
        assert!(line.contains(&place), "{line}: {RULES}");
        assert_eq!(waits.reads_again(), [""; 0], "it was said: {RULES}");
        assert!(waits.holds(session(1)), "{RULES}");
        assert_eq!(waits.waiting(), [], "nobody knows its folder: {RULES}");
        assert!(!waits.are_known(), "{RULES}");
        assert_eq!(waits.folder_of(session(1)).as_deref(), Some(""), "{RULES}");
        assert!(keeps(&mut waits, 2).is_err(), "{RULES}");
        assert!(waits.holds(session(1)), "{RULES}");
        fs::remove_dir(&file).expect("it is removed");
        fs::rename(&aside, &file).expect("it is back");
        if reads_by_a_hook {
            keeps(&mut waits, 1).expect("it waits");
        } else {
            assert_eq!(waits.reads_again(), [""; 0], "{RULES}");
        }
        assert_eq!(times(&all(&mut waits, session(1))), [1], "{RULES}");
        assert_eq!(waits.waiting().len(), 1, "{RULES}");
        assert!(waits.are_known(), "{RULES}");
        let folder = waits.folder_of(session(1));
        assert_eq!(folder.as_deref(), Some("/work/shop"), "{RULES}");
    }
}

/// An input of a later build, of a kind that this one does not know, is passed over and said. What comes now goes behind it, and
/// it stays when the others go.
#[test]
fn an_input_of_a_later_build_stays() {
    let home = Home::new("waits").expect("a home");
    let mut waits = opened(&home, BOUNDS);
    let mut keeps = |at| {
        let kept = waits.keep((HARNESS, session(1)), &input(at, 0));
        kept.expect("it is written");
    };
    keeps(1);
    let file = file(&home, session(1));
    // A kind that this build does not know, and a decision that it does not read.
    let mut decided = input(9, 0);
    decided.said.decided = DECIDED.map(str::to_owned).to_vec();
    let mut later = of_later();
    later.extend(frames_of(&decided).expect("two frames"));
    fs::write(&file, &later).expect("it is written");
    let (mut waits, lines) = Waits::open(home.folder(), BOUNDS);
    let [line] = &lines[..] else {
        panic!("one line: {lines:?}: {RULES}");
    };
    let bytes = format!("{} bytes", later.len());
    assert!(line.contains(&bytes), "{line}: {RULES}");
    assert!(!waits.holds(session(1)), "nothing of it reads: {RULES}");
    let kept = waits.keep((HARNESS, session(1)), &input(3, 0));
    assert_eq!(kept.expect("it is written"), Kept::Waits, "{RULES}");
    assert_eq!(times(&all(&mut waits, session(1))), [3], "{RULES}");
    let whole = fs::read(&file).expect("it reads");
    assert!(whole.starts_with(&later), "{RULES}");
    let went = waits.went(session(1), &[stamp(3)]);
    assert_eq!(went.expect("it is let go"), Some(0), "{RULES}");
    assert!(!waits.holds(session(1)), "{RULES}");
    assert_eq!(fs::read(&file).expect("it reads"), later, "{RULES}");
    // The count beside it does not go. It is asked again, and what a later build wrote stays as it is.
    waits
        .keep((HARNESS, session(1)), &input(6, 0))
        .expect("it is written");
    let count = file.with_extension(LOST);
    fs::create_dir(&count).expect("a folder in its place");
    for _ in 0..2 {
        assert!(waits.went(session(1), &[stamp(6)]).is_err(), "{RULES}");
        assert_eq!(fs::read(&file).expect("it reads"), later, "{RULES}");
    }
    // What comes then goes behind it.
    let kept = waits.keep((HARNESS, session(1)), &input(7, 0));
    kept.expect("it is written");
    assert_eq!(times(&all(&mut waits, session(1))), [7], "{RULES}");
    let whole = fs::read(&file).expect("it reads");
    assert!(whole.starts_with(&later), "{RULES}");
    fs::remove_dir(&count).expect("it is removed");
    let went = waits.went(session(1), &[stamp(7)]);
    assert_eq!(went.expect("it is let go"), Some(0), "{RULES}");
    assert_eq!(fs::read(&file).expect("it reads"), later, "{RULES}");
    // Somebody removes it. Nothing of the next input is taken for it.
    let mut keeps = |at| {
        let kept = waits.keep((HARNESS, session(1)), &input(at, 0));
        assert_eq!(kept.expect("it is written"), Kept::Waits, "{RULES}");
    };
    keeps(4);
    fs::remove_file(&file).expect("it is removed");
    keeps(5);
    let went = waits.went(session(1), &[stamp(5)]);
    assert_eq!(went.expect("it is let go"), Some(1), "{RULES}");
    assert!(!file.exists(), "{RULES}");
}

/// It stands behind one that this build reads, and moves to the front as that goes. The count beside the file does not go, so the
/// session is asked to go once more, and the input of the later build is found where it stands by then.
#[test]
fn an_input_of_a_later_build_is_found_where_it_moved() {
    let home = Home::new("waits").expect("a home");
    let file = file(&home, session(1));
    let of = (HARNESS, session(1));
    let kept = opened(&home, BOUNDS).keep(of, &input(1, 0));
    kept.expect("it is written");
    let mut later = input(2, 0);
    later.said.decided = DECIDED.map(str::to_owned).to_vec();
    let later = frames_of(&later).expect("two frames");
    let both = [fs::read(&file).expect("it reads"), later.clone()].concat();
    fs::write(&file, both).expect("it is written");
    let (mut waits, _) = Waits::open(home.folder(), BOUNDS);
    let count = file.with_extension(LOST);
    fs::create_dir(&count).expect("a folder in its place");
    for _ in 0..2 {
        assert!(waits.went(session(1), &[stamp(1)]).is_err(), "{RULES}");
        assert_eq!(fs::read(&file).expect("it reads"), later, "{RULES}");
    }
    fs::remove_dir(&count).expect("it is removed");
    let went = waits.went(session(1), &[]);
    assert_eq!(went.expect("it is let go"), Some(0), "{RULES}");
    assert_eq!(fs::read(&file).expect("it reads"), later, "{RULES}");
}

/// The disk does not say that it holds the move of the file which has no more than the input of a later build. The file is the new
/// one all the same. Or it takes no new file, and the old one stands. What goes then and what comes next leaves that input whole
/// in both.
#[cfg(unix)]
#[test]
fn an_input_of_a_later_build_is_whole_where_a_folder_is_not_synced() {
    use std::os::unix::fs::PermissionsExt as _;

    // A file in the folder opens and moves, and the folder itself does not open; or no file is made in it.
    let modes = [(0o300, true), (0o500, false)];
    for ((rights, is_moved), is_kept) in modes
        .into_iter()
        .flat_map(|one| [(one, false), (one, true)])
    {
        let home = Home::new("waits").expect("a home");
        let of = (HARNESS, session(1));
        opened(&home, BOUNDS)
            .keep(of, &input(1, 0))
            .expect("it is written");
        let later = [of_later(), of_later()].concat();
        adds(&home, session(1), &later);
        let (mut waits, _) = Waits::open(home.folder(), BOUNDS);
        let file = file(&home, session(1));
        let folder = file.parent().expect("its folder");
        let mode = |mode| fs::set_permissions(folder, fs::Permissions::from_mode(mode));
        mode(rights).expect("its rights are set");
        let went = waits.went(session(1), &[stamp(1)]);
        mode(0o700).expect("its rights are set");
        assert!(went.is_err(), "the premise");
        let there = fs::read(&file).expect("it reads");
        assert_eq!(there == later, is_moved, "the premise");
        assert!(there.ends_with(&later), "{RULES}");
        if is_kept {
            waits.keep(of, &input(5, 0)).expect("it is written");
            let whole = fs::read(&file).expect("it reads");
            assert!(whole.starts_with(&there), "{RULES}");
            assert_eq!(times(&all(&mut waits, session(1))), [5], "{RULES}");
        }
        let went = waits.went(session(1), &[stamp(5)]);
        assert_eq!(went.expect("it is let go"), Some(0), "{RULES}");
        assert_eq!(fs::read(&file).expect("it reads"), later, "{RULES}");
    }
}

/// All that this build kept of a session went to the log, and the count beside the file does not go. What comes next opens a run of
/// its own, also where the file holds what a later build wrote.
#[test]
fn a_run_of_its_own_begins_beside_an_input_of_a_later_build() {
    let home = Home::new("waits").expect("a home");
    let of = (HARNESS, session(1));
    opened(&home, BOUNDS)
        .keep(of, &input(1, 0))
        .expect("it is written");
    adds(&home, session(1), &of_later());
    let (mut waits, _) = Waits::open(home.folder(), BOUNDS);
    let count = file(&home, session(1)).with_extension(LOST);
    fs::create_dir(&count).expect("a folder in its place");
    assert!(waits.went(session(1), &[stamp(1)]).is_err(), "the premise");
    fs::remove_dir(&count).expect("it is removed");
    waits.keep(of, &input(500, 0)).expect("it is written");
    assert_eq!(waits.waiting()[0].since, stamp(500).at, "{RULES}");
    // A copy beside the file does not go, so all of it stands. The one that went opens the run, for the next daemon as well.
    let copy = beside(&file(&home, session(1)));
    fs::create_dir(&copy).expect("a folder in its place");
    assert!(
        waits.went(session(1), &[stamp(500)]).is_err(),
        "the premise"
    );
    fs::remove_dir(&copy).expect("it is removed");
    waits.keep(of, &input(700, 0)).expect("it is written");
    assert_eq!(waits.waiting()[0].since, stamp(500).at, "{RULES}");
    let (next, _) = Waits::open(home.folder(), BOUNDS);
    assert_eq!(next.waiting()[0].since, stamp(500).at, "{RULES}");
}

/// A folder of another harness does not list, so the files are looked for at each pass. What a later build wrote is said once.
#[cfg(unix)]
#[test]
fn what_a_later_build_wrote_is_said_once() {
    use std::os::unix::fs::PermissionsExt as _;

    let home = Home::new("waits").expect("a home");
    adds(&home, session(1), &of_later());
    let another = home.folder().join(SPOOL).join("another").join(FOLDER);
    fs::create_dir_all(&another).expect("a folder");
    let mode = |mode| fs::set_permissions(&another, fs::Permissions::from_mode(mode));
    mode(0o300).expect("it does not list");
    let (mut waits, lines) = Waits::open(home.folder(), BOUNDS);
    let again: Vec<_> = (0..3).flat_map(|_| waits.reads_again()).collect();
    mode(0o700).expect("it lists");
    assert_eq!((lines.len(), again), (2, Vec::new()), "{lines:?}: {RULES}");
}

/// The disk lost the second frame of an input. The first frame of the next one stands behind the first of that now, and the two are
/// no input.
#[test]
fn two_frames_of_two_inputs_are_none() {
    let home = Home::new("waits").expect("a home");
    let keeps = |at| {
        let kept = opened(&home, BOUNDS).keep((HARNESS, session(1)), &input(at, 0));
        kept.expect("it is written");
        fs::read(file(&home, session(1))).expect("it reads")
    };
    let first = keeps(1);
    let whole = keeps(2);
    let (_, _, _, length) = frame_at(&whole).expect("a frame");
    let torn = [&whole[..length], &whole[first.len()..]].concat();
    fs::write(file(&home, session(1)), torn).expect("it is written");
    let (mut waits, lines) = Waits::open(home.folder(), BOUNDS);
    let bytes = format!("{length} bytes");
    assert!(lines[0].starts_with(&bytes), "{lines:?}: {RULES}");
    assert_eq!(all(&mut waits, session(1)), [input(2, 0)], "{RULES}");
}

/// The spool of the harness beside them neither takes what waits nor counts it.
#[test]
fn the_spool_beside_them_knows_nothing_of_what_waits() {
    let home = Home::new("waits").expect("a home");
    let mut waits = opened(&home, BOUNDS);
    waits
        .keep((HARNESS, session(1)), &input(1, 4_000))
        .expect("it is written");
    let small = spool_bound(2_000);
    let kept = keep(home.folder(), HARNESS, &stamp(2), b"{}", &small).expect("it is kept");
    assert!(
        matches!(kept, super::super::spool::Kept::File(_)),
        "{RULES}"
    );
    let (hooks, closed) = waiting_beside(home.folder()).expect("it reads");
    let hooks: Vec<_> = hooks.iter().map(|hook| hook.stamp).collect();
    assert_eq!((hooks, closed), (vec![stamp(2)], Vec::new()), "{RULES}");
    assert_eq!(times(&all(&mut waits, session(1))), [1], "{RULES}");
}

fn spool_bound(bytes: u64) -> super::super::spool::Bound {
    super::super::spool::Bound { bytes }
}

/// A line for a file that does not read says which file, also where that is the one that counts what was lost. Beside the lines of
/// a start, which tell of files that read as well, those of what does not read now can be had alone.
#[test]
fn what_does_not_read_is_named_and_told_apart() {
    let home = Home::new("waits").expect("a home");
    let mut waits = opened(&home, BOUNDS);
    for n in 1..=3 {
        let kept = waits.keep((HARNESS, session(n)), &input(i64::from(n), 0));
        kept.expect("it is written");
    }
    drop(waits);
    let log = file(&home, session(1));
    fs::rename(&log, home.folder().join("aside")).expect("it is away");
    fs::create_dir(&log).expect("a folder in its place");
    let count = file(&home, session(2)).with_extension(LOST);
    fs::create_dir(&count).expect("a folder in its place");
    adds(&home, session(3), &of_later());
    let (mut waits, lines) = Waits::open(home.folder(), BOUNDS);
    let unread = waits.does_not_read();
    assert_eq!((lines.len(), unread.len()), (3, 2), "{lines:?}: {RULES}");
    for (line, place) in unread.iter().zip([&log, &count]) {
        assert!(
            line.contains(&place.display().to_string()),
            "{line}: {RULES}"
        );
        assert!(lines.contains(line), "{line}: {RULES}");
    }
    let places: Vec<_> = waits
        .unread()
        .map(|(of, place)| (of, place.to_owned()))
        .collect();
    assert_eq!(
        places,
        [(session(1), log), (session(2), count.clone())],
        "{RULES}"
    );
    fs::remove_dir(&count).expect("it is removed");
    assert_eq!(waits.reads_again(), [""; 0], "{RULES}");
    assert_eq!(waits.does_not_read(), unread[..1], "{RULES}");
}

/// One with no stamp of its own is behind all that waited as it came, also where the clock of the daemon was set back since, and
/// where one behind it was given such a time as well. So it is for the next daemon.
#[test]
fn what_is_posted_keeps_its_place_though_the_clock_goes_back() {
    let home = Home::new("waits").expect("a home");
    let mut waits = opened(&home, BOUNDS);
    let mut keeps = |at: i64, is_posted: bool| {
        let mut one = input(at, 0);
        let behind = waits.behind(session(1));
        one.said.order =
            is_posted.then(|| behind.map_or(one.stamp.at, |behind| behind.max(one.stamp.at)));
        let kept = waits.keep((HARNESS, session(1)), &one);
        assert_eq!(kept.expect("it is written"), Kept::Waits, "{RULES}");
    };
    // The clock says 50, then 20 and 10.
    for (at, is_posted) in [(30, false), (50, true), (20, true), (10, true), (40, false)] {
        keeps(at, is_posted);
    }
    for mut waits in [waits, opened(&home, BOUNDS)] {
        assert_eq!(
            times(&all(&mut waits, session(1))),
            [30, 40, 50, 20, 10],
            "{RULES}"
        );
        // Each is known by its stamp, also where it goes behind one of a later time.
        let has = |at| waits.has(&stamp(at));
        assert_eq!([10, 20, 30, 40, 50].map(has), [true; 5], "{RULES}");
        assert_eq!([9, 21, 31, 51].map(has), [false; 4], "{RULES}");
        let order = |at| {
            let order = waits.order_of(session(1), &stamp(at));
            order.expect("it waits").unix_millis() - stamp(at).at.unix_millis()
        };
        assert_eq!(
            [10, 20, 30, 40, 50].map(order),
            [42, 31, 0, 0, 0],
            "{RULES}"
        );
        assert_eq!(waits.order_of(session(2), &stamp(30)), None, "{RULES}");
        // Each is let go by its own stamp.
        let went = waits.went(session(1), &[30, 40, 50, 20].map(stamp));
        assert_eq!(went.expect("it is let go"), None, "{RULES}");
        assert_eq!(times(&all(&mut waits, session(1))), [10], "{RULES}");
    }
}

/// A hook that the daemon answered comes once more from its shim, which had the answer too late. It is kept behind the first, once,
/// and each of the two is let go by the same stamp. Of one that its shim answered no second one is kept.
#[test]
fn a_hook_that_was_answered_too_late_is_kept_with_what_its_shim_did() {
    let posted = || {
        let mut one = input(1, 0);
        one.said.answered = Some(Answered::Refused);
        one
    };
    let brought = || {
        let mut one = input(1, 0);
        one.note.closed = Some("caps".to_owned());
        one
    };
    let cases = [
        (
            vec![posted(), brought(), brought(), posted()],
            vec![posted(), brought()],
        ),
        (vec![brought(), posted(), brought()], vec![brought()]),
    ];
    for (keeps, expected) in cases {
        let home = Home::new("waits").expect("a home");
        let mut waits = opened(&home, BOUNDS);
        for one in keeps {
            let kept = waits.keep((HARNESS, session(1)), &one);
            assert_eq!(kept.expect("it is written"), Kept::Waits, "{RULES}");
        }
        for mut waits in [waits, opened(&home, BOUNDS)] {
            assert_eq!(all(&mut waits, session(1)), expected, "{RULES}");
        }
        let mut waits = opened(&home, BOUNDS);
        for left in (0..expected.len()).rev() {
            let went = waits.went(session(1), &[stamp(1)]).expect("it is let go");
            assert_eq!(went.is_none(), left > 0, "{RULES}");
            assert_eq!(all(&mut waits, session(1)).len(), left, "{RULES}");
        }
    }
}

/// An input of a build that said less of it, for which the module doc says how it reads.
#[test]
fn an_input_that_says_less_reads_as_one_that_its_shim_answered() {
    let home = Home::new("waits").expect("a home");
    let said = br#"{"kind":"hook","folder":"/work/shop"}"#;
    let frames = [&said[..], b"2"].map(|body| noted(&stamp(2), &Note::default(), body));
    adds(
        &home,
        session(1),
        &frames.map(|frame| frame.expect("a frame")).concat(),
    );
    let mut waits = opened(&home, BOUNDS);
    assert_eq!(all(&mut waits, session(1)), [input(2, 0)], "{RULES}");
    let running: Vec<_> = waits.running(stamp(3).at).into_iter().collect();
    assert_eq!(running, [(session(1), stamp(2).at)], "{RULES}");
}

/// Whether a session runs goes by what each input said of it, kept or lost, in the order of their times: an end stands where it
/// did not go on after that. A start and a reading of its status say neither.
#[test]
fn a_session_runs_until_its_end_is_among_what_came() {
    use Life::{Ended, GoesOn, Unsaid};
    let none = Bounds {
        of_one: 0,
        of_all: 0,
    };
    let cases: [(&[(i64, Life)], bool); 6] = [
        (&[(1, Unsaid)], true),
        (&[(1, Unsaid), (2, GoesOn), (3, Ended)], false),
        // The end came first, as out of the spool.
        (&[(3, Ended), (2, GoesOn), (1, Unsaid)], false),
        (&[(1, Ended), (2, Unsaid)], false),
        (&[(1, Ended), (2, GoesOn)], true),
        (&[(2, Ended), (2, GoesOn)], false),
    ];
    for (n, (inputs, runs)) in (0..).zip(cases) {
        for bounds in [BOUNDS, none] {
            let home = Home::new("waits").expect("a home");
            let mut waits = opened(&home, bounds);
            for (seed, (at, life)) in (0..).zip(inputs) {
                let mut one = input(*at, 0);
                one.stamp.seed = [seed; SEED_BYTES];
                one.said.life = *life;
                waits
                    .keep((HARNESS, session(1)), &one)
                    .expect("it is written");
            }
            for mut waits in [waits, opened(&home, bounds)] {
                let running = !waits.running(stamp(9).at).is_empty();
                let unended = !waits.unended().is_empty();
                assert_eq!((running, unended), (runs, runs), "{n}, {bounds:?}: {RULES}");
            }
        }
    }
}

/// A session of which nothing was heard for an hour runs no more, though nobody knows its end. An input from after now, as of a
/// clock that was ahead, counts from when it was seen first, and no longer than another.
#[test]
fn a_session_runs_for_an_hour_after_it_was_heard() {
    let hour = i64::try_from(QUIET_FOR_MS).expect("a small number");
    let of = |waits: &mut Waits, at: i64| {
        waits
            .running(Timestamp::from_unix_millis(at).expect("a time"))
            .len()
    };
    let home = Home::new("waits").expect("a home");
    let mut waits = opened(&home, BOUNDS);
    waits
        .keep((HARNESS, session(1)), &input(500, 0))
        .expect("it is written");
    waits
        .keep((HARNESS, session(1)), &input(100, 0))
        .expect("it is written");
    for (at, runs) in [(500, 1), (499 + hour, 1), (500 + hour, 0), (9 * hour, 0)] {
        assert_eq!(of(&mut waits, at), runs, "{at}: {RULES}");
        assert_eq!(waits.unended().len(), 1, "nobody knows its end: {RULES}");
    }
    waits
        .keep((HARNESS, session(1)), &input(20 * hour, 0))
        .expect("it is written");
    for (at, runs) in [(9 * hour, 1), (10 * hour - 1, 1), (10 * hour, 0)] {
        assert_eq!(of(&mut waits, at), runs, "{at}, ahead: {RULES}");
    }

    // So it is with one of which nothing had room, whatever the order in which that came.
    let home = Home::new("waits").expect("a home");
    let no_room = Bounds {
        of_one: 1,
        of_all: 1,
    };
    let mut waits = opened(&home, no_room);
    for at in [500, 100] {
        let kept = waits.keep((HARNESS, session(1)), &input(at, 0));
        assert_eq!(kept.expect("it is counted"), Kept::Lost, "{RULES}");
    }
    for (at, runs) in [(500, 1), (499 + hour, 1), (500 + hour, 0)] {
        assert_eq!(of(&mut waits, at), runs, "{at}, lost: {RULES}");
    }
}

/// Some of a session went to the log. Where nothing that is left says that it goes on, the log says whether it runs.
#[test]
fn what_is_left_of_a_session_that_ended_in_the_log_says_not_that_it_runs() {
    let home = Home::new("waits").expect("a home");
    let mut waits = opened(&home, BOUNDS);
    for (at, life) in [(1, Life::GoesOn), (2, Life::Ended), (3, Life::Unsaid)] {
        let mut one = input(at, 0);
        one.said.life = life;
        waits
            .keep((HARNESS, session(1)), &one)
            .expect("it is written");
    }
    assert!(waits.running(stamp(9).at).is_empty(), "{RULES}");
    let went = waits.went(session(1), &[stamp(1), stamp(2)]);
    assert_eq!(went.expect("it is let go"), None, "{RULES}");
    assert!(waits.running(stamp(9).at).is_empty(), "{RULES}");
}
