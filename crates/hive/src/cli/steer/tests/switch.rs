//! `hive steer on` and `hive steer off` against a daemon of a unit test: what each asks of the person
//! and of the daemon, in which order, and what it says of what came of it.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io::{self, Read};
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};

use hive_core::clock::{Entropy, NoEntropy};
use hive_core::id::RANDOM_BYTES;
use hive_testkit::runner::home::Home;
use serde_json::{Value, json};

use super::{SESSION, nothing, problem};
use crate::cli::answer::terminal::{Size, Terminal};
use crate::cli::client::Answered;
use crate::cli::code::Code;
use crate::cli::out::{Out, Style};
use crate::cli::steer::rules::ask::{LEAST, MORE, question};
use crate::cli::steer::switch::{
    GOES_IN, Here, NO_DAEMON, NO_TERMINAL, NOT_ASKED, OLDER_BUILD, RUNS_UNKNOWN, RUNS_UNSAID,
    SHOWN, Said, Switch, off, on, turn,
};
use crate::cli::words::{Asked, Call, engine};
use crate::daemon::steered::OFF_NOT_WRITTEN;

/// A daemon of a test, which holds the setting as the daemon does: a turn on holds from its next start,
/// and a turn off at once.
struct Stub {
    holds: Cell<bool>,
    next: Cell<bool>,
    why: RefCell<Option<&'static str>>,
    launched: Vec<&'static str>,
    /// Whether it knows what it holds.
    known: bool,
    /// Whether it refuses a turn, as one of a session.
    refuses: bool,
    /// Whether it says before a turn on whether it would take it, which one of an older build does not.
    looks: bool,
    /// Whether its next start comes.
    comes: bool,
    /// Whether that start holds what was turned.
    reads: bool,
    asked: RefCell<Vec<String>>,
}

impl Stub {
    fn new(holds: bool, next: bool, why: Option<&'static str>) -> Self {
        Self {
            holds: Cell::new(holds),
            next: Cell::new(next),
            why: RefCell::new(why),
            launched: Vec::new(),
            known: true,
            refuses: false,
            looks: true,
            comes: true,
            reads: true,
            asked: RefCell::default(),
        }
    }

    /// One whose person never turned steer.
    fn never() -> Self {
        Self::new(false, false, Some("never"))
    }

    /// One that holds steer on.
    fn on() -> Self {
        Self::new(true, true, None)
    }

    fn asked(&self) -> Vec<String> {
        self.asked.borrow().clone()
    }
}

const READS: &str = "GET /daemon/steer";
const LOOKS: &str = "GET /daemon/steer/on";
const TURNS_ON: &str = "POST /daemon/steer/on";
const TURNS_OFF: &str = "POST /daemon/steer/off";
const AGAIN: &str = "restart";

impl Switch for Stub {
    fn ask(&self, method: &str, path: &str) -> io::Result<Answered> {
        let line = format!("{method} {path}");
        self.asked.borrow_mut().push(line.clone());
        if line == LOOKS && !self.looks {
            let body = serde_json::to_vec(&problem("method_not_allowed")).expect("a body");
            return Ok(Answered { status: 405, body });
        }
        if line != READS && self.refuses {
            let body = serde_json::to_vec(&problem("command_refused")).expect("a body");
            return Ok(Answered { status: 422, body });
        }
        if [TURNS_ON, TURNS_OFF].contains(&line.as_str()) {
            let on = line == TURNS_ON;
            self.next.set(on);
            self.holds.set(self.holds.get() && on);
            *self.why.borrow_mut() = (!on).then_some("off");
        }
        let said = json!({
            "holds": self.holds.get(),
            "next": self.next.get(),
            "why": *self.why.borrow(),
            "at": null,
            "start_ms": 12_345,
            "launched": self.launched,
            "launched_known": self.known,
        });
        Ok(Answered {
            status: 200,
            body: said.to_string().into_bytes(),
        })
    }

    fn again(&self, _: &mut Call<'_, '_>) -> bool {
        self.asked.borrow_mut().push(AGAIN.to_owned());
        if self.comes && self.reads {
            self.holds.set(self.next.get());
        }
        self.comes
    }
}

/// The digits of the first question and of the second.
struct Drawn(AtomicU8);

const FIRST: &str = "4827";
const SECOND: &str = "4828";

impl Entropy for Drawn {
    fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
        let last = self.0.fetch_add(1, Ordering::Relaxed);
        Ok([0, 0, 18, last, 9, 9, 9, 9, 9, 9])
    }
}

/// A terminal of a test and what the person types at each question.
struct Desk {
    there: bool,
    /// Whether what is written stands on it.
    shows: bool,
    size: Size,
    types: RefCell<VecDeque<String>>,
    typed: RefCell<VecDeque<u8>>,
}

impl Desk {
    fn new(types: &[&str]) -> Self {
        Self {
            there: true,
            shows: true,
            size: Size {
                columns: 80,
                rows: 60,
            },
            types: RefCell::new(types.iter().map(|line| format!("{line}\n")).collect()),
            typed: RefCell::default(),
        }
    }

    /// A script, whose standard input says `line`.
    fn script(line: &str) -> Self {
        Self {
            there: false,
            shows: false,
            ..Self::new(&[line])
        }
    }
}

impl Terminal for Desk {
    fn answers(&self) -> bool {
        self.there
    }

    fn shows(&self) -> bool {
        self.shows
    }

    fn size(&self) -> Option<Size> {
        self.there.then_some(self.size)
    }

    fn drop_typed(&self) -> io::Result<()> {
        self.typed.borrow_mut().clear();
        Ok(())
    }
}

impl Read for &Desk {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut typed = self.typed.borrow_mut();
        if typed.is_empty() {
            typed.extend(
                self.types
                    .borrow_mut()
                    .pop_front()
                    .unwrap_or_default()
                    .bytes(),
            );
        }
        typed.read(buffer)
    }
}

/// Runs `hive steer <words>` at `desk` against `daemon`, on a system where the sender check was
/// `shown`: its code, its output and its errors.
fn at(desk: &Desk, daemon: &dyn Switch, words: &[&str], shown: bool) -> (Code, String, String) {
    let whole = [&["steer"], words].concat();
    let Ok(Asked::Run(command, parsed)) = engine::read(crate::cli::COMMANDS, &whole) else {
        panic!("hive {} reads", whole.join(" "));
    };
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let drawn = Drawn(AtomicU8::new(219));
    let here = Here {
        terminal: desk,
        entropy: &drawn,
        shown,
    };
    let mut out = Out::new(&mut output, Style::PLAIN);
    let code = turn(
        &mut Call {
            home: Path::new("home"),
            parsed: &parsed,
            look: None,
            out: &mut out,
            errors: &mut errors,
            input: &mut &*desk,
        },
        daemon,
        &here,
        command.name == "on",
    );
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).expect("a text");
    (code, text(output), text(errors))
}

/// The person reads what steer does before the question, and the daemon that is started again holds it.
#[test]
fn the_digits_of_the_question_turn_steer_on_and_the_daemon_is_started_again() {
    let daemon = Stub::never();
    let (code, output, errors) = at(&Desk::new(&[FIRST]), &daemon, &["on"], true);
    assert_eq!(
        (code, output.as_str()),
        (Code::Done, "Steer is on.\n"),
        "{errors}"
    );
    assert_eq!(daemon.asked(), [READS, LOOKS, TURNS_ON, AGAIN, READS]);
    let flat = errors.split_whitespace().collect::<Vec<_>>().join(" ");
    for said in [
        "Steer is off.",
        "where Hive launched that session",
        "A session that you started yourself stays as it is",
        "An answer that you gave before goes in as well",
        "only you answer. Hive refuses an answer that it can lay to a session.",
        "a process that hides where it came from is taken as yours",
        "No update turns it on",
        "The last start took 12.3 seconds.",
    ] {
        assert!(flat.contains(said), "{said}\nis not in\n{flat}");
    }
    assert!(errors.contains(&question(FIRST)), "{errors}");
    assert!(
        !errors.contains(&question(SECOND)),
        "one question is enough here"
    );
}

/// On a low terminal the text before the question goes over screens, and each of its sentences stands on one of them.
#[test]
fn each_sentence_before_the_question_stands_on_one_screen() {
    let whole = {
        let (_, _, errors) = at(&Desk::new(&[""]), &Stub::never(), &["on"], true);
        errors
    };
    assert!(!whole.contains(MORE), "{whole}");
    let between = format!("{MORE}\n");
    for rows in 12..=24 {
        let desk = Desk {
            size: Size { columns: 80, rows },
            ..Desk::new(&[""; 40])
        };
        let (code, _, errors) = at(&desk, &Stub::never(), &["on"], true);
        assert_eq!(code, Code::Failed);
        assert_eq!(errors.replace(&between, ""), whole, "{rows} rows");
        let screens: Vec<&str> = errors.split(&between).collect();
        assert!(screens.len() > 1, "{rows} rows: {errors}");
        for screen in &screens[..screens.len() - 1] {
            assert!(screen.ends_with("\n\n"), "{rows} rows: {screen}");
        }
    }
}

/// Nothing is turned by a yes, by other digits, by Enter, or by a line that a script holds, and no word
/// of the command stands for the digits.
#[test]
fn nothing_but_the_digits_turns_steer_on() {
    for typed in ["yes", "y", "", "4828", "on"] {
        let daemon = Stub::never();
        let (code, output, errors) = at(&Desk::new(&[typed]), &daemon, &["on"], true);
        assert_eq!((code, output.as_str()), (Code::Failed, ""), "{typed:?}");
        assert!(
            errors.contains("the digits of the question were not typed"),
            "{errors}"
        );
        assert_eq!(daemon.asked(), [READS, LOOKS], "{typed:?}");
    }
    let daemon = Stub::never();
    let (code, _, errors) = at(&Desk::script(FIRST), &daemon, &["on"], true);
    assert_eq!(code, Code::Failed);
    assert!(errors.contains(NO_TERMINAL), "{errors}");
    assert_eq!(daemon.asked(), [READS, LOOKS]);
    let words = engine::read(crate::cli::COMMANDS, &["steer", "on", "--yes"]);
    assert!(
        !matches!(words, Ok(Asked::Run(..))),
        "steer on takes no --yes"
    );
}

/// Where the sender check was not shown on a system, the person is told so and asked once more, for
/// other digits.
#[test]
fn where_the_check_was_not_shown_the_person_is_asked_once_more() {
    let daemon = Stub::never();
    let (code, _, errors) = at(&Desk::new(&[FIRST, SECOND]), &daemon, &["on"], false);
    assert_eq!(code, Code::Done, "{errors}");
    let flat = errors.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(flat.contains("not on the system that you run"), "{flat}");
    for types in [&[FIRST][..], &[FIRST, FIRST], &[FIRST, ""]] {
        let daemon = Stub::never();
        let (code, _, _) = at(&Desk::new(types), &daemon, &["on"], false);
        assert_eq!(code, Code::Failed, "{types:?}");
        assert_eq!(daemon.asked(), [READS, LOOKS], "{types:?}");
    }
}

/// The check was tried on Windows alone, so everywhere else the person is asked twice.
#[test]
fn the_check_counts_as_shown_on_windows_alone() {
    assert_eq!(SHOWN, std::env::consts::OS == "windows");
}

/// A terminal on which the person cannot read all of it, as one that is smaller than the question needs or
/// whose text goes to a file, is asked on by nothing.
#[test]
fn a_terminal_on_which_the_text_cannot_be_read_is_not_asked_on() {
    let narrow = Size {
        columns: LEAST.columns - 1,
        ..LEAST
    };
    let low = Size {
        rows: LEAST.rows - 1,
        ..LEAST
    };
    for (size, shows, says) in [
        (narrow, true, "Run it in a larger one."),
        (low, true, "Run it in a larger one."),
        (LEAST, false, NO_TERMINAL),
    ] {
        let desk = Desk {
            size,
            shows,
            ..Desk::new(&[FIRST])
        };
        let daemon = Stub::never();
        let (code, output, errors) = at(&desk, &daemon, &["on"], true);
        assert_eq!((code, output.as_str()), (Code::Failed, ""), "{size:?}");
        assert!(errors.contains(says), "{size:?}: {errors}");
        assert!(!errors.contains(&question(FIRST)), "{size:?}: {errors}");
        assert_eq!(daemon.asked(), [READS, LOOKS], "{size:?}");
    }
}

/// Where the person turned steer on before and it reads as off, they read why before the question.
#[test]
fn the_person_reads_why_steer_is_off_where_they_had_turned_it_on() {
    let copied = "this home was copied or moved";
    let later = "made by a later build of Hive";
    for (why, says) in [
        ("elsewhere", Some(copied)),
        ("unread", Some(later)),
        ("off", None),
        ("never", None),
    ] {
        let daemon = Stub::new(false, false, Some(why));
        let (_, _, errors) = at(&Desk::new(&[FIRST]), &daemon, &["on"], true);
        let flat = errors.split_whitespace().collect::<Vec<_>>().join(" ");
        for words in [copied, later] {
            assert_eq!(flat.contains(words), says == Some(words), "{why}: {flat}");
        }
    }
}

/// Where no daemon of the home is found, nothing is turned. Of off the person reads that steer may be on from
/// the next start, and what to do.
#[test]
fn a_home_without_a_daemon_is_said() {
    let home = Home::new("steer-without-a-daemon").expect("a folder");
    for (word, turns) in [("on", on as fn(&mut Call<'_, '_>) -> Code), ("off", off)] {
        let Ok(Asked::Run(_, parsed)) = engine::read(crate::cli::COMMANDS, &["steer", word]) else {
            panic!("hive steer {word} reads");
        };
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let mut out = Out::new(&mut output, Style::PLAIN);
        let code = turns(&mut Call {
            home: home.folder(),
            parsed: &parsed,
            look: None,
            out: &mut out,
            errors: &mut errors,
            input: &mut io::empty(),
        });
        let errors = String::from_utf8(errors).expect("a text");
        assert_ne!(code, Code::Done, "{word}: {errors}");
        assert!(output.is_empty(), "{word}");
        assert_eq!(errors.contains(NO_DAEMON), word == "off", "{errors}");
    }
}

/// Where the daemon would refuse the turn, the person reads why before they are asked for anything, and also where no terminal
/// is there to ask on.
#[test]
fn what_is_in_the_way_of_steer_is_said_before_the_question() {
    let nowhere = Desk {
        there: false,
        ..Desk::new(&[])
    };
    for desk in [Desk::new(&[FIRST]), nowhere] {
        let daemon = Stub {
            refuses: true,
            ..Stub::never()
        };
        let (code, output, errors) = at(&desk, &daemon, &["on"], true);
        assert_eq!((code, output.as_str()), (Code::Failed, ""), "{errors}");
        assert_eq!(daemon.asked(), [READS, LOOKS], "{errors}");
        assert!(!errors.contains(&question(FIRST)), "{errors}");
        for said in ["command_refused: refused by the test", NOT_ASKED] {
            assert!(errors.contains(said), "{said}: {errors}");
        }
    }
}

/// The daemon has the last word: what it refuses is said, and it is not started again.
#[test]
fn a_turn_that_the_daemon_refuses_is_said_and_starts_nothing() {
    for (words, daemon, asked) in [
        ("on", Stub::never(), vec![READS, LOOKS, TURNS_ON, READS]),
        ("off", Stub::on(), vec![TURNS_OFF, READS]),
    ] {
        let daemon = Stub {
            refuses: true,
            looks: false,
            ..daemon
        };
        let (code, output, errors) = at(&Desk::new(&[FIRST]), &daemon, &[words], true);
        assert_eq!(
            (code, output.as_str()),
            (Code::Failed, ""),
            "{words}: {errors}"
        );
        assert_eq!(daemon.asked(), asked, "{words}");
        let still = errors.contains("Steer is still on.");
        assert_eq!(still, words == "off", "{words}: {errors}");
        assert!(!errors.contains("It is not known"), "{words}: {errors}");
    }
}

/// What a daemon answers to one request after the other, and `None` where it answers nothing. A start of it
/// comes, and changes none of them.
struct Answers(RefCell<VecDeque<Option<(u16, Value)>>>);

impl Switch for Answers {
    fn ask(&self, _: &str, _: &str) -> io::Result<Answered> {
        let answer = (self.0.borrow_mut().pop_front()).expect("no more is asked");
        let (status, body) = answer.ok_or_else(nothing)?;
        Ok(Answered {
            status,
            body: body.to_string().into_bytes(),
        })
    }

    fn again(&self, _: &mut Call<'_, '_>) -> bool {
        true
    }
}

/// How a daemon says that steer stands.
fn stands(holds: bool, next: bool) -> Option<(u16, Value)> {
    let why = (!next).then_some("off");
    Some((200, json!({"holds": holds, "next": next, "why": why})))
}

/// A problem in place of it.
fn not(status: u16, code: &str) -> Option<(u16, Value)> {
    let body = serde_json::to_value(problem(code)).expect("a problem");
    Some((status, body))
}

/// The answer of a later build, which this one does not read.
fn later() -> Option<(u16, Value)> {
    Some((200, json!({"steer": "on"})))
}

/// A turn on of which the daemon does not say what came is not said to have failed: steer may be on now, or
/// from the next start.
#[test]
fn on_says_that_steer_may_be_on_where_the_daemon_does_not_say_what_came_of_it() {
    let off = || stands(false, false);
    let unknown = "It is not known whether steer is on";
    let from_the_next = "Steer is on from the next start of the daemon.";
    for (answers, says) in [
        (vec![off(), None, None], Some(unknown)),
        (vec![off(), later(), later()], Some(unknown)),
        (vec![off(), None, stands(false, true)], Some(from_the_next)),
        (vec![off(), None, off()], None),
        (vec![off(), stands(false, true), None], Some(unknown)),
        (vec![off(), stands(false, true), later()], Some(unknown)),
    ] {
        let mut each: VecDeque<_> = answers.clone().into();
        each.insert(1, not(405, "method_not_allowed"));
        let daemon = Answers(RefCell::new(each));
        let (code, output, errors) = at(&Desk::new(&[FIRST]), &daemon, &["on"], true);
        assert_ne!(code, Code::Done, "{answers:?}: {errors}");
        assert_eq!(output, "", "{answers:?}");
        for word in [unknown, from_the_next] {
            let is_said = errors.contains(word);
            assert_eq!(is_said, says == Some(word), "{answers:?}: {errors}");
        }

        assert!(daemon.0.borrow().is_empty(), "{answers:?}");
    }
}

/// A daemon that starts takes no turn, and one whose log refuses it holds it to its end alone. The person
/// who turns steer off reads whether it is on still, and what to do.
#[test]
fn off_says_whether_steer_is_on_still_where_the_daemon_does_not_take_it() {
    let starts = || not(503, "busy");
    let failed = || not(500, "internal");
    // It holds steer off, its log refuses the turn, and says so in words that leave nothing to add.
    let unwritten = || {
        let mut said = not(500, "internal").expect("a problem");
        said.1["message"] = json!(OFF_NOT_WRITTEN);
        Some(said)
    };
    let unwritten_and_out = || {
        let mut said = unwritten().expect("a problem");
        said.1["message"] = json!(format!("{OFF_NOT_WRITTEN} {STILL_OUT}"));
        Some(said)
    };
    // One of another build says the same in other words, and what may still arrive behind them.
    let of_another_build = || {
        let mut said = not(503, "busy").expect("a problem");
        said.1["message"] = json!(format!("Steer is off in this daemon. {STILL_OUT}"));
        Some(said)
    };
    for (answers, says) in [
        (vec![starts(), starts()], Some("take it as on")),
        (
            vec![starts(), stands(true, true)],
            Some("Steer is still on."),
        ),
        (
            vec![failed(), stands(false, true)],
            Some("on again from its next start"),
        ),
        (
            vec![failed(), stands(false, false)],
            Some("Steer is off all the same"),
        ),
        (
            vec![None, stands(false, false)],
            Some("Steer is off all the same"),
        ),
        (vec![unwritten(), failed()], None),
        (vec![of_another_build(), failed()], None),
        (vec![unwritten_and_out(), failed()], None),
        (
            vec![unwritten(), stands(false, true)],
            Some("on again from its next start"),
        ),
        // A daemon of a later build, and one of an older build, which holds no such setting.
        (vec![later(), later()], Some("take it as on")),
        (vec![not(404, "not_found")], None),
    ] {
        let daemon = Answers(RefCell::new(answers.clone().into()));
        let (code, output, errors) = at(&Desk::new(&[]), &daemon, &["off"], true);
        assert_ne!(code, Code::Done, "{answers:?}: {errors}");
        assert_eq!(output, "", "{answers:?}");
        for word in [
            "take it as on",
            "Steer is still on.",
            "on again from its next start",
            "Steer is off all the same",
        ] {
            assert_eq!(
                errors.contains(word),
                says == Some(word),
                "{answers:?}: {errors}"
            );
        }
        assert!(
            daemon.0.borrow().is_empty(),
            "{answers:?}: it is asked again"
        );
    }
}

/// Off is the brake: it is the first thing that the daemon is asked for, whatever runs and whatever the daemon knows, and
/// what it leaves behind is named after it. The word `--yes` changes nothing.
#[test]
fn off_goes_out_before_anything_is_asked_and_names_what_it_leaves_behind() {
    for (launched, known) in [(vec![], true), (vec![SESSION], true), (vec![], false)] {
        for words in [&["off"][..], &["off", "--yes"]] {
            let daemon = Stub {
                launched: launched.clone(),
                known,
                ..Stub::on()
            };
            let (code, output, errors) = at(&Desk::new(&[]), &daemon, words, true);
            assert_eq!((code, output.as_str()), (Code::Done, "Steer is off.\n"));
            assert_eq!(daemon.asked(), [TURNS_OFF]);
            let is_named = errors.contains(SESSION) && errors.contains("hive steer stop --all");
            assert_eq!(is_named, !launched.is_empty(), "{errors}");
            assert_eq!(errors.contains(RUNS_UNKNOWN), !known, "{errors}");
            let may_run = !launched.is_empty() || !known;
            assert_eq!(errors.contains(GOES_IN), may_run, "{errors}");
            assert_eq!(errors.is_empty(), launched.is_empty() && known, "{errors}");
        }
    }
}

/// Where the turn is not answered in time, as with a log that hangs, the daemon is asked once after it, and what that
/// says is left behind is named.
#[test]
fn off_that_the_log_does_not_hold_yet_names_what_it_leaves_behind() {
    let mut unwritten = not(503, "busy").expect("a problem");
    unwritten.1["message"] = json!(OFF_NOT_WRITTEN);
    for holds in [false, true] {
        let mut after = stands(holds, true).expect("how it stands");
        after.1["launched"] = json!([SESSION]);
        let daemon = Answers(RefCell::new(
            vec![Some(unwritten.clone()), Some(after)].into(),
        ));
        let (code, output, errors) = at(&Desk::new(&[]), &daemon, &["off"], true);
        assert_eq!((code == Code::Done, output.as_str()), (false, ""));
        assert!(errors.contains(OFF_NOT_WRITTEN), "{errors}");
        assert_eq!(errors.contains(SESSION), !holds, "{errors}");
    }
}

/// The daemon does not know which sessions it holds, does not come to say it in time, or says nothing at all: the person
/// reads each as it is, after a turn that the log holds and after one that it does not hold yet. Where steer is on still,
/// nothing is left behind.
#[test]
fn off_says_where_the_sessions_that_it_leaves_behind_are_not_known() {
    let how = |holds, known, late| {
        let mut said = stands(holds, holds).expect("how it stands");
        said.1["launched_known"] = json!(known);
        said.1["launched_late"] = json!(late);
        Some(said)
    };
    let unwritten = || {
        let mut said = not(503, "busy").expect("a problem");
        said.1["message"] = json!(OFF_NOT_WRITTEN);
        Some(said)
    };
    for (answers, says) in [
        (vec![how(false, true, false)], None),
        (vec![how(false, false, false)], Some(RUNS_UNKNOWN)),
        (vec![how(false, false, true)], Some(RUNS_UNSAID)),
        (vec![unwritten(), how(false, true, false)], None),
        (
            vec![unwritten(), how(false, false, false)],
            Some(RUNS_UNKNOWN),
        ),
        (
            vec![unwritten(), how(false, false, true)],
            Some(RUNS_UNSAID),
        ),
        (vec![unwritten(), unwritten()], Some(RUNS_UNSAID)),
        (vec![unwritten(), how(true, false, false)], None),
    ] {
        let daemon = Answers(RefCell::new(answers.clone().into()));
        let (_, _, errors) = at(&Desk::new(&[]), &daemon, &["off"], true);
        for words in [RUNS_UNKNOWN, RUNS_UNSAID] {
            let is_said = errors.contains(words);
            assert_eq!(is_said, says == Some(words), "{answers:?}: {errors}");
        }
        let goes_in = errors.contains(GOES_IN);
        assert_eq!(goes_in, says.is_some(), "{answers:?}: {errors}");
    }
    // Each says how those that run are ended, with steer off as well.
    assert!(RUNS_UNKNOWN.contains("--session-id"));
    assert!(RUNS_UNSAID.contains("hive steer stop --all"));
}

/// What the daemon says where an act hangs as steer is turned off (`daemon/steered.rs`, `still_out`).
const STILL_OUT: &str = "One act was already on its way and may still arrive: 019af463.";

/// The person who turns steer off reads what may still arrive in a session.
#[test]
fn off_says_what_may_still_arrive() {
    let mut off = stands(false, false).expect("how it stands");
    off.1["still_out"] = json!(STILL_OUT);
    let daemon = Answers(RefCell::new(vec![Some(off)].into()));
    let (code, output, errors) = at(&Desk::new(&[]), &daemon, &["off"], true);
    let said = format!("Steer is off. {STILL_OUT}\n");
    assert_eq!((code, output), (Code::Done, said), "{errors}");
}

/// The turn went out and its answer was lost, or was another fault. What the daemon says then of an act that hangs is said,
/// and once, where the first words held it as well.
#[test]
fn off_says_what_may_still_arrive_where_the_first_answer_was_none() {
    let mut unwritten = not(503, "busy").expect("a problem");
    unwritten.1["message"] = json!(format!("{OFF_NOT_WRITTEN} {STILL_OUT}"));
    for first in [None, not(500, "internal"), Some(unwritten)] {
        let mut off = stands(false, false).expect("how it stands");
        off.1["still_out"] = json!(STILL_OUT);
        let daemon = Answers(RefCell::new(vec![first.clone(), Some(off)].into()));
        let (code, _, errors) = at(&Desk::new(&[]), &daemon, &["off"], true);
        assert_ne!(code, Code::Done, "{first:?}: {errors}");
        assert_eq!(errors.matches(STILL_OUT).count(), 1, "{first:?}: {errors}");
    }
}

/// Off asks nothing, on a terminal and in a script.
#[test]
fn off_asks_nothing() {
    for desk in [Desk::new(&[]), Desk::script("")] {
        let daemon = Stub::on();
        let (code, output, errors) = at(&desk, &daemon, &["off"], true);
        assert_eq!(
            (code, output.as_str()),
            (Code::Done, "Steer is off.\n"),
            "{errors}"
        );
        assert_eq!(daemon.asked(), [TURNS_OFF]);
        assert_eq!(errors, "");
    }
}

/// Only the turn off says that the daemon does not know what it holds: one may run that no list names.
#[test]
fn on_says_nothing_of_what_the_daemon_does_not_know() {
    // With steer on each of them is reached, so on does not say it.
    let turned_on = Stub {
        known: false,
        ..Stub::never()
    };
    let (code, _, errors) = at(&Desk::new(&[FIRST]), &turned_on, &["on"], true);
    assert_eq!(code, Code::Done, "{errors}");
    assert!(!errors.contains(RUNS_UNKNOWN), "{errors}");
    // A daemon of an older build does not say whether it knows, and is not taken for one that does.
    let older = json!({ "holds": true, "next": true, "launched": [] });
    let older: Said = serde_json::from_value(older).expect("an older answer reads");
    assert_eq!(older.unknown(), Some(OLDER_BUILD));
    assert!(OLDER_BUILD.contains("hive daemon restart"));
}

/// Off is recorded where steer reads as off for another reason, since the home may go back to where it
/// was on. Such a daemon holds it off, so it is not started again.
#[test]
fn off_is_recorded_where_steer_was_on_at_another_place() {
    let daemon = Stub::new(false, false, Some("elsewhere"));
    let (code, output, _) = at(&Desk::new(&[]), &daemon, &["off"], true);
    assert_eq!((code, output.as_str()), (Code::Done, "Steer is off.\n"));
    assert_eq!(daemon.asked(), [TURNS_OFF]);
}

/// On is not asked for again. Off goes out all the same, and the daemon writes nothing where the log says so already
/// (`daemon/steered.rs`, `turn`).
#[test]
fn a_setting_that_stands_so_already_is_left_as_it_is() {
    for (words, daemon, says, asked) in [
        ("on", Stub::on(), "Steer is on already.\n", READS),
        ("off", Stub::never(), "Steer is off.\n", TURNS_OFF),
    ] {
        let (code, output, errors) = at(&Desk::new(&[]), &daemon, &[words], true);
        assert_eq!((code, output.as_str()), (Code::Done, says), "{errors}");
        assert_eq!(daemon.asked(), [asked]);
    }
    // It was turned on, and the start that would hold it never came: the yes was given then.
    let waits = Stub::new(false, true, None);
    let (code, output, _) = at(&Desk::new(&[]), &waits, &["on"], true);
    assert_eq!((code, output.as_str()), (Code::Done, "Steer is on.\n"));
    assert_eq!(waits.asked(), [READS, AGAIN, READS]);
}

/// What did not come about is never said to have.
#[test]
fn a_start_that_does_not_come_or_does_not_hold_it_is_said() {
    let gone = Stub {
        comes: false,
        ..Stub::never()
    };
    let (code, output, errors) = at(&Desk::new(&[FIRST]), &gone, &["on"], true);
    assert_eq!((code, output.as_str()), (Code::Failed, ""));
    assert!(
        errors.contains("a daemon that still runs holds it off"),
        "{errors}"
    );
    let without = Stub {
        reads: false,
        ..Stub::never()
    };
    let (code, output, errors) = at(&Desk::new(&[FIRST]), &without, &["on"], true);
    assert_eq!((code, output.as_str()), (Code::Failed, ""));
    assert!(errors.contains("does not hold steer on"), "{errors}");
}

/// A daemon of an older build has no such path, and one that is gone answers nothing.
#[test]
fn a_daemon_that_does_not_know_the_setting_is_said() {
    struct Older(bool);
    impl Switch for Older {
        fn ask(&self, _: &str, _: &str) -> io::Result<Answered> {
            if self.0 {
                return Err(nothing());
            }
            let body = serde_json::to_vec(&problem("not_found")).expect("a body");
            Ok(Answered { status: 404, body })
        }

        fn again(&self, _: &mut Call<'_, '_>) -> bool {
            panic!("it is not started again")
        }
    }
    let (code, _, errors) = at(&Desk::new(&[FIRST]), &Older(false), &["on"], true);
    assert_eq!(code, Code::Version, "{errors}");
    assert!(errors.contains("hive daemon restart"), "{errors}");
    let (code, output, _) = at(&Desk::new(&[FIRST]), &Older(true), &["on"], true);
    assert_eq!((code == Code::Done, output.as_str()), (false, ""));
}

/// A script reads what the person reads: how steer stands, and after a turn off the sessions that may run on, whether the
/// daemon knows them all, and what may still arrive.
#[test]
fn json_says_what_the_daemon_holds_and_what_off_leaves_behind() {
    let prints = |daemon: &dyn Switch, word: &str| -> Value {
        let (code, output, errors) = at(&Desk::new(&[]), daemon, &[word, "--json"], true);
        assert_eq!(code, Code::Done, "{errors}");
        serde_json::from_str(&output).expect("JSON")
    };
    assert_eq!(prints(&Stub::on(), "on"), json!({"on": true}));
    for known in [true, false] {
        for out in [json!(null), json!(STILL_OUT)] {
            let mut off = stands(false, false).expect("how it stands");
            off.1["launched"] = json!([SESSION]);
            off.1["launched_known"] = json!(known);
            off.1["still_out"] = out.clone();
            let daemon = Answers(RefCell::new(vec![Some(off)].into()));
            assert_eq!(
                prints(&daemon, "off"),
                json!({"on": false, "launched": [SESSION], "launched_known": known, "still_out": out})
            );
        }
    }
}
