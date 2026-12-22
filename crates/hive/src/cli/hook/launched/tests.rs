//! The tests of the hook of setup in a session that Hive launched, with the process of the test as
//! the harness. `crates/hive/tests/launched_hook.rs` runs the program itself under a keeper.

use std::cell::Cell;
use std::path::PathBuf;

use hive_testkit::runner::home::Home;

use super::super::tests::{Daemon, GO_ON, answer, around, counts};
use super::super::{Around, Delivered, Dropped, deliver};
use super::*;
use crate::daemon::home::testing::let_others_write;
use crate::daemon::home::{make_own_folder, write_own_file};
use crate::daemon::hub::HOOK_MOST;
use crate::daemon::spool;

/// The input of a hook at `point` of the session `session`.
fn input_at(point: HookPoint, session: &str) -> Vec<u8> {
    format!(
        r#"{{"session_id":"{session}","cwd":"/work/shop","hook_event_name":"{}"}}"#,
        point.name()
    )
    .into_bytes()
}

/// The points at which the launch of a test gives its session a hook of its own.
const GIVEN: [HookPoint; 3] = [
    HookPoint::PermissionRequest,
    HookPoint::PostToolUse,
    HookPoint::Stop,
];

/// A session that Hive launched, in a home without a daemon, where the spool keeps what the shim
/// hands over. The process of the test is the harness that its keeper started.
struct LaunchedSession<'a> {
    /// The home whose daemon launched the session.
    home: &'a Path,
    /// The home that the hooks write to.
    hooks: &'a Path,
    /// How many hooks ran, each with a stamp of its own.
    ran: Cell<u8>,
}

impl<'a> LaunchedSession<'a> {
    /// The session in `home`, with the record that its keeper writes of the process of the test.
    fn new(home: &'a Home) -> Self {
        Self::in_two_homes(home.folder(), home.folder())
    }

    /// The session that the daemon of `home` launched, with hooks that write to `hooks`.
    fn in_two_homes(home: &'a Path, hooks: &'a Path) -> Self {
        let session = Self {
            home,
            hooks,
            ran: Cell::new(0),
        };
        session.records(&Self::this_process());
        session
    }

    /// The record that a keeper writes of the process of the test.
    fn this_process() -> Record {
        Record {
            harness: std::process::id(),
            start: start_of(std::process::id()),
            keeper_start: None,
            boot: boot(),
        }
    }

    /// The folder of the session.
    fn folder(&self) -> PathBuf {
        self.home.join(SESSIONS).join("one")
    }

    /// Writes the record of the keeper.
    fn records(&self, record: &Record) {
        make_own_folder(&self.home.join(SESSIONS)).expect("the folder of the sessions");
        let text = serde_json::to_vec(record).expect("a record as JSON");
        write_own_file(&self.folder(), TREE, &text).expect("the record");
    }

    /// The variable that the launch sets.
    fn variable(&self) -> String {
        let folder = self.folder();
        Launched::new("one", folder.to_str().expect("a folder of text"), GIVEN).text()
    }

    /// What the shim of `harness`, run with `words` by the process `process` and with the variable
    /// `variable`, makes of `input`, beside how many inputs the spool took of it.
    fn hook(
        &self,
        harness: &str,
        words: &[&str],
        process: Option<u32>,
        variable: Option<&str>,
        input: &[u8],
    ) -> (Delivered, usize) {
        self.ran.set(self.ran.get() + 1);
        let around = Around {
            harness: process,
            launched: said(harness, words, &|name| {
                assert_eq!(name, "HIVE_LAUNCHED_SESSION");
                variable.map(Into::into)
            }),
            ..around(self.ran.get())
        };
        let before = self.kept();
        let mut output = Vec::new();
        let delivered = deliver(harness, self.hooks, &mut &input[..], &mut output, &around);
        assert_eq!(output, b"", "the shim says nothing to the harness");
        (delivered, self.kept() - before)
    }

    /// What the hook of setup makes of `input` in the session, run by the harness of the launch.
    fn by_setup(&self, input: &[u8]) -> (Delivered, usize) {
        self.hook(
            "claude-code",
            &["claude-code", "--home", "/srv/hive"],
            Some(std::process::id()),
            Some(&self.variable()),
            input,
        )
    }

    /// How many inputs the spool holds of the home that the hooks write to.
    fn kept(&self) -> usize {
        spool::waiting(self.hooks).expect("the spool reads").len()
    }
}

/// Whether the shim handed its input over: the spool of a home without a daemon took it.
fn handed_over((delivered, kept): &(Delivered, usize)) -> bool {
    matches!(delivered, Delivered::Spooled(_)) && *kept == 1
}

/// In a session that Hive launched, the hook of setup and the hook of the launch run beside each
/// other at the points that the launch names, and the input is handed over once, by the hook of the
/// launch. At every other point the hook of setup is the only one, also at a point that a rule can
/// answer and at which this launch gave no hook.
#[test]
fn an_input_of_a_launched_session_is_handed_over_once() {
    let home = Home::new("shim").expect("a home of the test");
    let session = LaunchedSession::new(&home);
    for point in HookPoint::READ.iter().copied() {
        let input = input_at(point, "one");
        let by_setup = session.by_setup(&input);
        if GIVEN.contains(&point) {
            assert_eq!(by_setup, (Delivered::StoodDown, 0), "{point:?}");
        } else {
            assert!(handed_over(&by_setup), "{point:?}: {by_setup:?}");
        }
        let by_launch = session.hook(
            "claude-code",
            &["claude-code", "--launched"],
            Some(std::process::id()),
            Some(&session.variable()),
            &input,
        );
        assert!(handed_over(&by_launch), "{point:?}: {by_launch:?}");
    }
    assert_eq!(counts(session.home), Vec::new(), "nothing counted");
}

/// A hook that stands down asks no daemon: the daemon of the test hears one request, that of the hook
/// of the launch, which comes second.
#[test]
fn a_hook_that_stands_down_posts_nothing() {
    let daemon = Daemon::start(Some(answer("200 OK", GO_ON)));
    let session = LaunchedSession::new(&daemon.home);
    let input = input_at(HookPoint::PermissionRequest, "one");
    assert_eq!(session.by_setup(&input), (Delivered::StoodDown, 0));
    let launch = around(2);
    let mut output = Vec::new();
    let by_launch = deliver(
        "claude-code",
        session.home,
        &mut &input[..],
        &mut output,
        &launch,
    );
    assert_eq!(
        (by_launch, output),
        (Delivered::Answered, GO_ON.as_bytes().to_vec())
    );
    let heard = daemon.heard();
    let stamp = launch.stamp.expect("a stamp").text();
    assert!(
        heard.contains(&stamp),
        "the one request is that of the hook of the launch: {heard}"
    );
}

/// After a `/clear` the harness goes on under another id, as the same process with the same hooks,
/// so the hook of setup stands down as before and a permission is asked of the person once.
#[test]
fn after_a_clear_the_hook_of_setup_still_stands_down() {
    let home = Home::new("shim").expect("a home of the test");
    let session = LaunchedSession::new(&home);
    let input = input_at(HookPoint::PermissionRequest, "after-the-clear");
    assert_eq!(session.by_setup(&input), (Delivered::StoodDown, 0));
}

/// A user may have two homes side by side, each with a hook of setup in the settings of one profile.
/// The hook of the launch hands its inputs to the home that launched the session alone, so the hook
/// that writes to the other home hands them over there, also where one home lies inside the other.
#[test]
fn a_hook_of_another_home_than_that_of_the_launch_hands_over() {
    for inside in [false, true] {
        let home = Home::new("shim").expect("a home of the test");
        let beside = Home::new("shim").expect("a second home of the test");
        let launching = if inside {
            home.folder().join("inside")
        } else {
            beside.folder().to_owned()
        };
        make_own_folder(&launching).expect("the home of the launch");
        let elsewhere = LaunchedSession::in_two_homes(&launching, home.folder());
        let there = LaunchedSession::in_two_homes(&launching, &launching);
        for point in GIVEN {
            let input = input_at(point, "one");
            let by_setup = elsewhere.by_setup(&input);
            assert!(handed_over(&by_setup), "{point:?}, {inside}: {by_setup:?}");
            assert_eq!(there.by_setup(&input), (Delivered::StoodDown, 0));
        }
    }
}

/// The home of a hook is that of the launch however the two are written: a link to it on the systems
/// that have file modes, and on Windows other letters and separators.
#[test]
fn one_home_written_in_two_ways_is_one_home() {
    let home = Home::new("shim").expect("a home of the test");
    #[cfg(unix)]
    let (_beside, written) = {
        let beside = Home::new("shim").expect("a folder for the link");
        let link = beside.folder().join("link");
        std::os::unix::fs::symlink(home.folder(), &link).expect("a link to the home");
        (beside, link)
    };
    #[cfg(not(unix))]
    let written = {
        let text = home.folder().to_str().expect("a home of text");
        PathBuf::from(text.to_uppercase().replace('\\', "/"))
    };
    assert_ne!(written.as_os_str(), home.folder().as_os_str());
    let session = LaunchedSession::in_two_homes(home.folder(), &written);
    let input = input_at(HookPoint::Stop, "one");
    assert_eq!(session.by_setup(&input), (Delivered::StoodDown, 0));
}

/// A second harness that resumes the same session inherits the variable and has no hook of the
/// launch, so the hook of setup hands each of its inputs over; and so it does for a harness that
/// does not name its process.
#[test]
fn the_inputs_of_a_second_harness_with_the_same_session_are_handed_over() {
    let home = Home::new("shim").expect("a home of the test");
    let session = LaunchedSession::new(&home);
    for process in [Some(std::process::id().wrapping_add(4)), None] {
        for point in GIVEN {
            let input = input_at(point, "one");
            let by_setup = session.hook(
                "claude-code",
                &["claude-code"],
                process,
                Some(&session.variable()),
                &input,
            );
            assert!(
                handed_over(&by_setup),
                "{point:?}, {process:?}: {by_setup:?}"
            );
        }
    }
}

/// The process of a harness is the one that the keeper started only where the record says so by the
/// id, the time and the boot. In every doubt the input is handed over: with no record, as before the
/// keeper wrote it, with one that does not read or does not say all three, and with one that others
/// may change.
#[test]
fn in_doubt_of_the_process_the_input_is_handed_over() {
    let home = Home::new("shim").expect("a home of the test");
    let session = LaunchedSession::new(&home);
    let input = input_at(HookPoint::PermissionRequest, "one");
    let right = LaunchedSession::this_process();
    assert_eq!(session.by_setup(&input), (Delivered::StoodDown, 0));

    let other_boot = uuid::Uuid::from_u128(right.boot.map_or(1, |boot| boot.as_u128() ^ 1));
    let mut wrong = vec![
        (
            "another process",
            Record {
                harness: right.harness.wrapping_add(4),
                ..right
            },
        ),
        (
            "an earlier process of the same id",
            Record {
                start: right.start.map(|start| start - 1),
                ..right
            },
        ),
        (
            "a start that the system did not say",
            Record {
                start: None,
                ..right
            },
        ),
        (
            "another boot",
            Record {
                boot: Some(other_boot),
                ..right
            },
        ),
    ];
    if cfg!(target_os = "linux") {
        wrong.push((
            "a boot that the system did not say",
            Record {
                boot: None,
                ..right
            },
        ));
    }
    for (case, record) in wrong {
        session.records(&record);
        let by_setup = session.by_setup(&input);
        assert!(handed_over(&by_setup), "{case}: {by_setup:?}");
    }

    let gone = Record {
        harness: u32::MAX,
        start: None,
        ..right
    };
    session.records(&gone);
    let of_no_process = session.hook(
        "claude-code",
        &["claude-code"],
        Some(u32::MAX),
        Some(&session.variable()),
        &input,
    );
    assert!(
        handed_over(&of_no_process),
        "a process that does not run has no start, and neither has the record: {of_no_process:?}"
    );

    write_own_file(&session.folder(), TREE, b"{").expect("a record that breaks off");
    let by_setup = session.by_setup(&input);
    assert!(handed_over(&by_setup), "a broken record: {by_setup:?}");
    std::fs::remove_file(session.folder().join(TREE)).expect("the record goes");
    let by_setup = session.by_setup(&input);
    assert!(handed_over(&by_setup), "no record: {by_setup:?}");
    session.records(&right);
    assert_eq!(session.by_setup(&input), (Delivered::StoodDown, 0));
    let_others_write(&session.folder().join(TREE));
    let by_setup = session.by_setup(&input);
    assert!(
        handed_over(&by_setup),
        "a record that others may change: {by_setup:?}"
    );
}

/// Where Linux does not say the boot, a start says nothing of which boot it counts from, so a record
/// without one names no process there. On the other systems a start is a time of day.
#[test]
fn a_start_without_its_boot_names_no_process_on_linux() {
    let record = Record {
        harness: 7,
        start: Some(11),
        keeper_start: None,
        boot: None,
    };
    assert_eq!(
        names(&record, 7, Some(11), None),
        !cfg!(target_os = "linux")
    );
}

/// A session started by hand is as before, and so is a hook that cannot tell: with no variable, one
/// that does not read, the hook of another harness, and an input that names no point or does not
/// read.
#[test]
fn in_doubt_of_the_launch_the_input_is_handed_over() {
    let home = Home::new("shim").expect("a home of the test");
    let session = LaunchedSession::new(&home);
    let words = ["claude-code"];
    let me = Some(std::process::id());
    for point in HookPoint::READ.iter().copied() {
        let input = input_at(point, "one");
        for variable in [None, Some(""), Some("one")] {
            let by_setup = session.hook("claude-code", &words, me, variable, &input);
            assert!(
                handed_over(&by_setup),
                "{point:?}, {variable:?}: {by_setup:?}"
            );
        }
    }
    let variable = session.variable();
    let input = input_at(HookPoint::Stop, "one");
    let of_another = session.hook("another", &["another"], me, Some(&variable), &input);
    assert!(handed_over(&of_another), "{of_another:?}");
    for input in [
        r#"{"session_id":"one"}"#,
        r#"{"session_id":"one","hook_event_name":"NewPoint"}"#,
        r#"{"session_id":"one","hook_event_name":7}"#,
        r#"{"hook_event_name":"Stop","session_id":"one""#,
        r#"{"hook_event_name":"Stop"} {}"#,
        r#"["Stop"]"#,
    ] {
        let by_setup = session.by_setup(input.as_bytes());
        assert!(handed_over(&by_setup), "{input}: {by_setup:?}");
    }
}

/// An input over the bound is dropped, and counted once: the hook of setup leaves it to the hook of
/// the launch where the input names its point before the bound.
#[test]
fn an_input_over_the_bound_is_counted_once() {
    let home = Home::new("shim").expect("a home of the test");
    let session = LaunchedSession::new(&home);
    let long = "x".repeat(HOOK_MOST);
    let over = |head: &str| format!(r#"{{{head}"tool_response":"{long}"}}"#).into_bytes();
    let named = over(r#""hook_event_name":"PostToolUse","#);
    assert_eq!(session.by_setup(&named), (Delivered::StoodDown, 0));
    assert_eq!(counts(session.home), Vec::new());
    let by_launch = session.hook(
        "claude-code",
        &["claude-code", "--launched"],
        Some(std::process::id()),
        Some(&session.variable()),
        &named,
    );
    assert_eq!(by_launch, (Delivered::Dropped(Dropped::TooLarge), 0));
    assert_eq!(counts(session.home), [("too_large", 1)]);
    for unnamed in [over(""), over(r#""hook_event_name":"PreToolUse","#)] {
        assert_eq!(
            session.by_setup(&unnamed),
            (Delivered::Dropped(Dropped::TooLarge), 0),
            "no hook of the launch is known to count it"
        );
    }
    assert_eq!(counts(session.home), [("too_large", 3)]);
}
