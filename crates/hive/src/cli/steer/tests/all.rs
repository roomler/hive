//! `hive steer stop --all` against a daemon of a unit test: which sessions it names, what it asks, what it
//! sends, how long it looks for the ends, and what it says of each. And how a command on one session finds one
//! that Hive launched and that has not started yet, by its short id.

use std::cell::{Cell, RefCell};
use std::io;
use std::path::Path;

use hive_core::id::SessionId;
use serde_json::{Value, json};

use super::super::all::{
    self, ENDS_WITHIN, KEPT, NONE, NOT_ASKED, NOT_KNOWN, STARTS_WITHIN, STEER_IS_OFF, question,
};
use super::super::launch::prompt;
use super::super::session::{self, Action, Daemon, NOT_ALL, act, starting};
use super::super::switch::RUNS_UNKNOWN;
use super::launching::called;
use super::{EVENT, Ran, Stub, Then};
use crate::cli::client::{Answered, Api, Commanded};
use crate::cli::code::Code;
use crate::cli::look::fake::{self, Fake};
use crate::cli::out::{Out, Style};
use crate::cli::words::{Asked, Call, engine};
use crate::daemon::paths::STEER;

/// A daemon that names the sessions of `lists` as those that it launched, one list at each look and the last at
/// every later one, and that takes each stop but those of `refuses` and `unknown`.
struct Of {
    stub: Stub,
    is_on: bool,
    lists: Vec<Vec<SessionId>>,
    looks: Cell<usize>,
    /// From which look on the list does not read any more.
    unread_from: usize,
    /// From which look on the daemon does not know what it holds.
    unknown_from: usize,
    /// What stands in the list beside the sessions.
    odd: Option<&'static str>,
    refuses: Option<SessionId>,
    /// A session that the daemon does not know, for so many stops.
    unknown: Option<(SessionId, Cell<usize>)>,
    asked: RefCell<Vec<String>>,
    pauses: Cell<usize>,
}

impl Api for Of {
    fn get(&self, target: &str) -> io::Result<Answered> {
        if target != STEER {
            return self.stub.get(target);
        }
        let look = self.looks.replace(self.looks.get() + 1);
        let list = &self.lists[look.min(self.lists.len() - 1)];
        let mut list: Vec<String> = list.iter().map(ToString::to_string).collect();
        list.extend(self.odd.map(str::to_owned));
        let said = json!({
            "holds": self.is_on, "next": self.is_on, "why": null, "start_ms": 1, "launched": list,
            "launched_known": look < self.unknown_from,
        });
        let body = serde_json::to_vec(&said).expect("the setting writes");
        Ok(Answered {
            status: 200,
            body: if look < self.unread_from {
                body
            } else {
                b"{".to_vec()
            },
        })
    }
}

impl Daemon for Of {
    fn command(&self, target: &str, body: &[u8]) -> io::Result<Commanded> {
        self.asked.borrow_mut().push(target.to_owned());
        let is_of = |one: SessionId| target.contains(&one.to_string());
        if self.refuses.is_some_and(is_of) {
            return Stub::new(Then::Problem(422, "command_refused")).command(target, body);
        }
        if let Some((_, left)) = self.unknown.as_ref().filter(|(one, _)| is_of(*one))
            && left.get() > 0
        {
            left.set(left.get() - 1);
            return Stub::new(Then::Other(404, Some("not_found"))).command(target, body);
        }
        self.stub.command(target, body)
    }
}

/// The session `n` of the tests.
fn session(n: u16) -> SessionId {
    fake::id(n)
}

/// A daemon with steer on that names these sessions at each look.
fn of(lists: &[&[u16]]) -> Of {
    let view = |n: u16, state: &str| -> Value { fake::session(n, (801, 701), state, None, None) };
    let mut stub = Stub::new(Then::Took);
    stub.fake = stub
        .fake
        .with(
            "/v1/projects",
            fake::page(json!([fake::project(901, "pears")])),
        )
        .with(
            "/v1/sessions",
            fake::page(json!([
                view(3, "running"),
                view(2, "waiting"),
                view(1, "idle")
            ])),
        );
    let ids = |of: &&[u16]| of.iter().map(|n| session(*n)).collect();
    Of {
        stub,
        is_on: true,
        lists: lists.iter().map(ids).collect(),
        looks: Cell::new(0),
        unread_from: usize::MAX,
        unknown_from: usize::MAX,
        odd: None,
        refuses: None,
        unknown: None,
        asked: RefCell::new(Vec::new()),
        pauses: Cell::new(0),
    }
}

/// An output that takes nothing, as a full disk behind `>`.
struct Full;

impl io::Write for Full {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("the disk is full"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn ran(daemon: &Of, words: &[&str], input: &[u8], is_terminal: bool) -> Ran {
    let mut output = Vec::new();
    let (code, errors) = ran_into(daemon, words, input, is_terminal, &mut output);
    Ran {
        code,
        output: String::from_utf8_lossy(&output).into_owned(),
        errors,
    }
}

/// [`ran`], with `output` as the standard output: the code and the errors.
fn ran_into(
    daemon: &Of,
    words: &[&str],
    mut input: &[u8],
    is_terminal: bool,
    output: &mut dyn io::Write,
) -> (Code, String) {
    let words = [&["steer", "stop"], words].concat();
    let mut errors = Vec::new();
    let code = {
        let Ok(Asked::Run(_, parsed)) = engine::read(crate::cli::COMMANDS, &words) else {
            panic!("hive {} reads", words.join(" "));
        };
        let mut out = Out::new(output, Style::PLAIN);
        let mut call = Call {
            home: Path::new("home"),
            parsed: &parsed,
            look: None,
            out: &mut out,
            errors: &mut errors,
            input: &mut input,
        };
        if parsed.flag("--all") {
            all::stop(&mut call, daemon, is_terminal, &|_| {
                daemon.pauses.set(daemon.pauses.get() + 1);
            })
        } else {
            act(&mut call, daemon, Action::Stop)
        }
    };
    (code, String::from_utf8_lossy(&errors).into_owned())
}

/// The targets of the stops of these sessions, in this order.
fn stops(of: &[u16]) -> Vec<String> {
    let target = |n: &u16| format!("/v1/sessions/{}/stop", session(*n));
    of.iter().map(target).collect()
}

/// The end of the id of the session `n`, as the list shows it.
fn shown(n: u16) -> String {
    let id = session(n).to_string();
    id[id.len() - 8..].to_owned()
}

fn recorded(n: u16) -> String {
    let id = session(n);
    format!("The stop of the session {id} is recorded as the event {EVENT}.\n")
}

fn ended(n: u16) -> String {
    format!("The session {} has ended.\n", session(n))
}

/// The sessions stand before the one question, each with its state and its project, and after a yes each is
/// stopped, and said to have ended once the daemon names it no more. A session that Hive did not launch is neither
/// named nor stopped.
#[test]
fn all_are_named_and_asked_about_once_and_each_is_followed_to_its_end() {
    let daemon = of(&[&[1, 3], &[1, 3], &[3], &[]]);
    let ran = ran(&daemon, &["--all"], b"yes\n", true);
    assert_eq!(ran.code, Code::Done, "{}", ran.errors);
    let asks = format!(
        "Hive launched these sessions, and they may run:\n  {}  idle  pears\n  {}  running  pears\n{}\n",
        shown(1),
        shown(3),
        question(2)
    );
    assert_eq!(ran.errors, asks);
    assert_eq!(*daemon.asked.borrow(), stops(&[1, 3]));
    let says = [recorded(1), recorded(3), ended(1), ended(3)].concat();
    assert_eq!(ran.output, says);
    assert_eq!(daemon.pauses.get(), 2);
}

/// No line that says yes stops nothing, and neither does a question that no terminal shows, whatever the input
/// says. `--yes` stops without one, and reads nothing for a list that nobody is asked about.
#[test]
fn nothing_is_stopped_without_a_yes() {
    for (input, is_terminal, says) in [
        (&b"no\n"[..], true, KEPT),
        (b"", true, KEPT),
        (b"yes\n", false, NOT_ASKED),
    ] {
        let daemon = of(&[&[1, 2]]);
        let ran = ran(&daemon, &["--all"], input, is_terminal);
        assert_eq!(ran.code, Code::Failed, "{}", ran.errors);
        assert!(ran.errors.ends_with(&format!("{says}\n")), "{}", ran.errors);
        assert!(daemon.asked.borrow().is_empty(), "{}", ran.errors);
    }
    let daemon = of(&[&[1, 2], &[]]);
    let ran = ran(&daemon, &["--all", "--yes"], b"", false);
    assert_eq!((ran.code, ran.errors.as_str()), (Code::Done, ""));
    assert_eq!(*daemon.asked.borrow(), stops(&[1, 2]));
    let read = daemon.stub.fake.asked();
    let of_a_list = |target: &&String| !target.starts_with("/v1/installation");
    assert_eq!(read.iter().find(of_a_list), None);
}

/// With steer off no stop goes in, which the command says once and before anything is asked, with what to do. It
/// sends nothing.
#[test]
fn with_steer_off_that_is_said_once_and_nothing_is_sent() {
    for words in [&["--all"][..], &["--all", "--yes"]] {
        let mut daemon = of(&[&[1, 2]]);
        daemon.is_on = false;
        let ran = ran(&daemon, words, b"yes\n", true);
        assert_eq!((ran.code, ran.output.as_str()), (Code::Failed, ""));
        assert!(daemon.asked.borrow().is_empty(), "{}", ran.errors);
        assert!(ran.errors.contains(&shown(2)), "{}", ran.errors);
        assert!(!ran.errors.contains("Type yes"), "{}", ran.errors);
        assert_eq!(ran.errors.matches("steer is off").count(), 1);
        let last = ran.errors.lines().last().unwrap_or_default();
        assert!(last.ends_with(STEER_IS_OFF), "{last}");
    }
}

/// A daemon that does not say the names of the sessions asks and stops them all the same.
#[test]
fn what_has_no_name_is_stopped_all_the_same() {
    let mut daemon = of(&[&[1, 2], &[]]);
    daemon.stub.fake = Fake::new()
        .refusing("/v1/projects", 500, "internal")
        .refusing("/v1/sessions", 500, "internal");
    let ran = ran(&daemon, &["--all"], b"yes\n", true);
    assert_eq!(ran.code, Code::Done, "{}", ran.errors);
    assert_eq!(ran.errors.matches("not known").count(), 4, "{}", ran.errors);
    // What the views do not hold is named whole, since the end of its id names no session.
    for n in [1, 2] {
        assert!(
            ran.errors.contains(&format!("  {}  starting", session(n))),
            "{}",
            ran.errors
        );
    }
    assert_eq!(*daemon.asked.borrow(), stops(&[1, 2]));
}

/// A session that stands on the second page of the sessions has its state, and a project is shown without what
/// would steer the terminal.
#[test]
fn the_list_reads_each_page_and_shows_no_control_character() {
    let mut daemon = of(&[&[1, 3], &[]]);
    let mut project = fake::project(901, "pears");
    project["path"] = json!("pe\u{1b}[2Jars");
    let mut first = fake::page(json!([fake::session(3, (801, 701), "running", None, None)]));
    first["next"] = json!("store.2");
    let second = fake::page(json!([fake::session(1, (801, 701), "idle", None, None)]));
    let fake = std::mem::take(&mut daemon.stub.fake);
    daemon.stub.fake = fake
        .with("/v1/projects", fake::page(json!([project])))
        .with("/v1/sessions", first)
        .with("/v1/sessions?limit=200&next=", second);
    let ran = ran(&daemon, &["--all"], b"yes\n", true);
    assert_eq!(ran.code, Code::Done, "{}", ran.errors);
    assert!(
        ran.errors.contains(&format!("{}  idle  pe", shown(1))),
        "{}",
        ran.errors
    );
    assert!(!ran.errors.contains('\u{1b}'), "{:?}", ran.errors);
}

/// A stop that the daemon refuses is said with its session, the next one goes out all the same, and the command
/// ends with 1. It waits for none that was refused.
#[test]
fn one_that_is_not_stopped_holds_up_no_other_and_changes_the_code() {
    let mut daemon = of(&[&[1, 2, 3], &[2]]);
    daemon.refuses = Some(session(2));
    let ran = ran(&daemon, &["--all", "--yes"], b"", false);
    assert_eq!(ran.code, Code::Failed, "{}", ran.errors);
    assert_eq!(*daemon.asked.borrow(), stops(&[1, 2, 3]));
    assert_eq!(
        ran.output,
        [recorded(1), recorded(3), ended(1), ended(3)].concat()
    );
    assert!(ran.errors.contains("refused by the test"), "{}", ran.errors);
    let not = all::not_stopped(session(2));
    assert!(ran.errors.ends_with(&format!("{not}\n")), "{}", ran.errors);
    assert_eq!(daemon.pauses.get(), 0);
}

/// A session that is just being launched is not known to the daemon yet, so its stop goes out again until it is. The
/// daemon that never comes to know it is given a minute.
#[test]
fn the_stop_of_one_that_is_just_being_launched_is_sent_again() {
    let mut daemon = of(&[&[1, 2], &[2], &[2], &[2], &[]]);
    daemon.unknown = Some((session(2), Cell::new(2)));
    let one = ran(&daemon, &["--all", "--yes"], b"", false);
    assert_eq!((one.code, one.errors.as_str()), (Code::Done, ""));
    assert_eq!(*daemon.asked.borrow(), stops(&[1, 2, 2, 2]));
    assert_eq!(
        one.output,
        [recorded(1), ended(1), recorded(2), ended(2)].concat()
    );

    let mut daemon = of(&[&[2]]);
    daemon.unknown = Some((session(2), Cell::new(usize::MAX)));
    let never = ran(&daemon, &["--all", "--yes"], b"", false);
    assert_eq!(never.code, Code::Failed, "{}", never.errors);
    assert_eq!(daemon.pauses.get(), STARTS_WITHIN);
    let last = never.errors.lines().last().unwrap_or_default();
    assert!(last.ends_with(&all::not_known(session(2))), "{last}");
}

/// Each session has its half minute from its own stop on, also where the daemon took that only after a while.
#[test]
fn the_half_minute_of_a_session_begins_with_its_stop() {
    let late = 50;
    let mut daemon = of(&[&[2]]);
    daemon.unknown = Some((session(2), Cell::new(late)));
    let ran = ran(&daemon, &["--all", "--yes"], b"", false);
    assert_eq!(ran.code, Code::Failed, "{}", ran.errors);
    assert_eq!(daemon.asked.borrow().len(), late + 1);
    assert_eq!(daemon.pauses.get(), late + ENDS_WITHIN);
    let last = ran.errors.lines().last().unwrap_or_default();
    assert!(last.ends_with(&all::still_ending(&[session(2)])), "{last}");
}

/// A daemon that does not know what it holds may run one that it does not name: nothing is said to have ended, and
/// that there is nothing to stop is not said either.
#[test]
fn a_daemon_that_does_not_know_what_it_holds_is_no_empty_list() {
    for (lists, from, stopped) in [
        (&[&[][..]][..], 0, &[][..]),
        (&[&[1][..], &[]], 1, &[1]),
        (&[&[1][..], &[]], 0, &[1]),
    ] {
        let mut daemon = of(lists);
        daemon.unknown_from = from;
        let ran = ran(&daemon, &["--all", "--yes"], b"", false);
        assert_eq!(ran.code, Code::Failed, "{}", ran.errors);
        assert!(ran.errors.contains(RUNS_UNKNOWN), "{}", ran.errors);
        let recorded: String = stopped.iter().map(|n| recorded(*n)).collect();
        assert_eq!(ran.output, recorded);
        assert_eq!(*daemon.asked.borrow(), stops(stopped));
    }
}

/// The list is not shown as if it were whole: not where steer is off, not before the question, and not without a
/// terminal.
#[test]
fn a_list_that_may_lack_one_says_so() {
    for (is_on, is_terminal, words) in [
        (false, true, all::STEER_IS_OFF),
        (true, true, all::KEPT),
        (true, false, all::NOT_ASKED),
    ] {
        for is_known in [true, false] {
            let mut daemon = of(&[&[1]]);
            daemon.is_on = is_on;
            daemon.unknown_from = if is_known { usize::MAX } else { 0 };
            let ran = ran(&daemon, &["--all"], b"no\n", is_terminal);
            assert_eq!(ran.code, Code::Failed, "{}", ran.errors);
            assert!(ran.errors.contains(words), "{}", ran.errors);
            assert_eq!(
                ran.errors.contains(RUNS_UNKNOWN),
                !is_known,
                "{}",
                ran.errors
            );
            assert!(daemon.asked.borrow().is_empty());
        }
    }
}

/// An id of the list that does not read is a fault: a session that left the list in silence would be one that runs
/// and that nobody hears of. Nothing is stopped before the list reads.
#[test]
fn an_id_that_does_not_read_is_a_fault() {
    let mut daemon = of(&[&[1]]);
    daemon.odd = Some("no id");
    let ran = ran(&daemon, &["--all", "--yes"], b"", false);
    assert_ne!(ran.code, Code::Done, "{}", ran.output);
    assert!(!ran.errors.is_empty());
    assert_eq!(ran.output, "");
    assert!(daemon.asked.borrow().is_empty());
}

/// One that the daemon did not know and names no more is not run by Hive, which is no failure.
#[test]
fn one_that_hive_runs_no_more_is_no_failure() {
    let mut daemon = of(&[&[1, 2], &[]]);
    daemon.unknown = Some((session(2), Cell::new(usize::MAX)));
    let ran = ran(&daemon, &["--all", "--yes"], b"", false);
    assert_eq!((ran.code, ran.errors.as_str()), (Code::Done, ""));
    assert_eq!(
        ran.output,
        [recorded(1), ended(1), all::not_run(session(2))].concat()
    );
}

/// One whose stop is recorded and that the daemon still holds after half a minute may run, and is said to.
#[test]
fn one_that_does_not_end_is_said_and_changes_the_code() {
    let daemon = of(&[&[1, 2], &[2]]);
    let ran = ran(&daemon, &["--all", "--yes"], b"", false);
    assert_eq!(ran.code, Code::Failed, "{}", ran.errors);
    assert_eq!(ran.output, [recorded(1), recorded(2), ended(1)].concat());
    assert_eq!(daemon.pauses.get(), ENDS_WITHIN);
    let last = ran.errors.lines().last().unwrap_or_default();
    assert!(last.ends_with(&all::still_ending(&[session(2)])), "{last}");
}

/// A session that came while the others were stopped was in no question: it is named, not stopped, and the code
/// is 1.
#[test]
fn one_that_came_meanwhile_is_named_and_not_stopped() {
    let daemon = of(&[&[1], &[1, 3], &[3]]);
    let ran = ran(&daemon, &["--all", "--yes"], b"", false);
    assert_eq!(ran.code, Code::Failed, "{}", ran.errors);
    assert_eq!(*daemon.asked.borrow(), stops(&[1]));
    let last = ran.errors.lines().last().unwrap_or_default();
    assert!(last.contains(&session(3).to_string()), "{last}");
    assert!(!last.contains(&session(1).to_string()), "{last}");
}

/// Where the daemon does not say the list again, nobody knows what ended, and the code is 1.
#[test]
fn a_list_that_does_not_come_again_is_said() {
    let mut daemon = of(&[&[1]]);
    daemon.unread_from = 1;
    let ran = ran(&daemon, &["--all", "--yes"], b"", false);
    assert_eq!(ran.code, Code::Failed, "{}", ran.errors);
    assert!(
        ran.errors.ends_with(&format!("{NOT_KNOWN}\n")),
        "{}",
        ran.errors
    );
}

/// An output that takes nothing changes the code alone: no stop that the daemon took is said to be in doubt, and
/// each of the others still goes out.
#[test]
fn an_output_that_takes_nothing_holds_up_no_stop() {
    let daemon = of(&[&[1, 2], &[]]);
    let (code, errors) = ran_into(&daemon, &["--all", "--yes"], b"", false, &mut Full);
    assert_ne!(code, Code::Done, "{errors}");
    assert_eq!(errors, "");
    assert_eq!(*daemon.asked.borrow(), stops(&[1, 2]));
}

/// Where Hive holds none, nothing is asked and the code is 0, with steer off too.
#[test]
fn none_to_stop_is_said_and_is_no_failure() {
    for is_on in [true, false] {
        let mut daemon = of(&[&[]]);
        daemon.is_on = is_on;
        let ran = ran(&daemon, &["--all"], b"", false);
        assert_eq!((ran.code, ran.output.as_str()), (Code::Done, NONE));
        assert_eq!(ran.errors, "");
        assert!(daemon.asked.borrow().is_empty());
    }
}

/// The stop of one session says that it is just being started, where the daemon names it and does not know it yet,
/// and that there is none of that id where it does not name it.
#[test]
fn a_stop_of_one_that_is_just_being_launched_says_so() {
    let id = session(2).to_string();
    for (list, is_starting) in [(&[2][..], true), (&[][..], false)] {
        let mut daemon = of(&[list]);
        daemon.unknown = Some((session(2), Cell::new(usize::MAX)));
        let ran = ran(&daemon, &[&id, "--yes"], b"", false);
        let code = if is_starting {
            Code::Failed
        } else {
            Code::NotThere
        };
        assert_eq!(ran.code, code, "{}", ran.errors);
        let says = ran.errors.contains(&starting(session(2)));
        assert_eq!(says, is_starting, "{}", ran.errors);
        assert_eq!(ran.errors.lines().count(), 1, "{}", ran.errors);
    }
}

/// One that was launched and that no list of sessions holds yet.
const NEW: &str = "019af463-90aa-7abc-8203-0a0b0c0d0e0f";

/// Three sessions that started, with one more that the daemon launched and that has not started.
fn with_a_new_one() -> Of {
    let mut daemon = of(&[&[1, 2]]);
    daemon.lists[0].push(NEW.parse().expect("an id"));
    daemon
}

#[test]
fn a_session_that_has_not_started_is_found_by_its_short_id() {
    let asks = session::question(NEW.parse().expect("an id"));
    for word in ["0c0d0e0f", "0C0D0E0F", "019af463-90aa", NEW] {
        let daemon = with_a_new_one();
        let stopped = ran(&daemon, &[word], b"yes\n", true);
        assert_eq!(stopped.code, Code::Done, "{word}: {}", stopped.errors);
        assert!(stopped.errors.starts_with(&asks), "{}", stopped.errors);
        let words = ["steer", "prompt", word, "Go on."];
        let prompted = called(Path::new("home"), &words, &b""[..], |call| {
            prompt(call, &daemon)
        });
        assert_eq!(prompted.code, Code::Done, "{word}: {}", prompted.errors);
        let sent = ["stop", "prompt"].map(|last| format!("/v1/sessions/{NEW}/{last}"));
        assert_eq!(*daemon.asked.borrow(), sent, "{word}");
    }
    // A part of an id that no surface shows is none, and so is every word where the daemon does not say what it
    // launched.
    for (word, unread_from) in [("c0d0e0f", usize::MAX), ("0c0d0e0f", 0)] {
        let mut daemon = with_a_new_one();
        daemon.unread_from = unread_from;
        let ran = ran(&daemon, &[word, "--yes"], b"", false);
        assert_eq!(ran.code, Code::NotThere, "{word}: {}", ran.errors);
        let said = format!("hive steer stop: No session is \"{word}\".");
        assert!(ran.errors.contains(&said), "{}", ran.errors);
        assert!(daemon.asked.borrow().is_empty(), "{word}");
    }
}

/// So much of an id of these tests names one session alone.
const PART: usize = "019af463-8f9b-7001".len();

/// A session that runs stands in a list and among those that the daemon launched, and is one all the same.
#[test]
fn a_session_that_runs_is_stopped_by_its_short_id_though_the_list_and_the_daemon_both_name_it() {
    let id = session(1).to_string();
    let daemon = of(&[&[1, 2]]);
    let ran = ran(&daemon, &[&id[..PART], "--yes"], b"", false);
    assert_eq!((ran.code, ran.errors.as_str()), (Code::Done, ""));
    assert_eq!(*daemon.asked.borrow(), [format!("/v1/sessions/{id}/stop")]);
}

/// Where the daemon does not name all that it launched, one that has not started may fit the word too. The person
/// is told, and sees the session in the question. With `--yes` there is none, so only a whole id is taken.
#[test]
fn a_short_id_is_no_guess_where_the_daemon_does_not_name_all_that_it_launched() {
    let id = session(1).to_string();
    let part = &id[..PART];
    let stop = [format!("/v1/sessions/{id}/stop")];
    for (unread_from, unknown_from) in [(0, usize::MAX), (usize::MAX, 0)] {
        let not_sure = || {
            let mut daemon = of(&[&[1, 2]]);
            (daemon.unread_from, daemon.unknown_from) = (unread_from, unknown_from);
            daemon
        };
        let daemon = not_sure();
        let asked = ran(&daemon, &[part], b"yes\n", true);
        assert_eq!(asked.code, Code::Done, "{}", asked.errors);
        let question = session::question(session(1));
        let said = format!("hive steer stop: {NOT_ALL}\n{question}");
        assert!(asked.errors.starts_with(&said), "{}", asked.errors);
        assert_eq!(*daemon.asked.borrow(), stop);

        let daemon = not_sure();
        let refused = ran(&daemon, &[part, "--yes"], b"", false);
        assert_eq!(refused.code, Code::Words, "{}", refused.errors);
        assert_eq!(
            refused.errors,
            format!("hive steer stop: {}\n", session::guessed(part))
        );
        assert!(daemon.asked.borrow().is_empty());

        let daemon = not_sure();
        let whole = ran(&daemon, &[&id, "--yes"], b"", false);
        assert_eq!((whole.code, whole.errors.as_str()), (Code::Done, ""));
        assert_eq!(*daemon.asked.borrow(), stop);

        // A prompt shows no session before it goes, and cannot be taken back.
        let prompts = |word: &str| {
            let daemon = not_sure();
            let words = ["steer", "prompt", word, "Go on."];
            let ran = called(Path::new("home"), &words, &b""[..], |call| {
                prompt(call, &daemon)
            });
            let sent = daemon.asked.take();
            (ran, sent)
        };
        let (refused, sent) = prompts(part);
        assert_eq!(refused.code, Code::Words, "{}", refused.errors);
        assert_eq!(
            refused.errors,
            format!(
                "hive steer prompt: {}\n",
                session::guessed_for_a_prompt(part)
            )
        );
        assert!(sent.is_empty());
        let (whole, sent) = prompts(&id);
        assert_eq!((whole.code, whole.errors.as_str()), (Code::Done, ""));
        assert_eq!(sent, [format!("/v1/sessions/{id}/prompt")]);

        // A pause can be undone, so it goes, and says the same beside it.
        let daemon = not_sure();
        let paused = called(
            Path::new("home"),
            &["steer", "pause", part],
            &b""[..],
            |call| act(call, &daemon, Action::Pause),
        );
        assert_eq!(paused.code, Code::Done, "{}", paused.errors);
        assert_eq!(paused.errors, format!("hive steer pause: {NOT_ALL}\n"));

        // A name of a session is no part of an id, so none that has not started fits it.
        let daemon = not_sure();
        let named = ran(&daemon, &["no-such-name", "--yes"], b"", false);
        assert_eq!(named.code, Code::NotThere);
        assert!(!named.errors.contains(NOT_ALL), "{}", named.errors);
    }
}

/// The start of an id is the time at which it was made, so one that has not started may begin as one of the list.
#[test]
fn a_word_that_fits_a_session_of_the_list_and_one_that_has_not_started_takes_neither() {
    let mut daemon = with_a_new_one();
    let listed = json!([fake::session(3, (801, 701), "running", None, None)]);
    daemon.stub.fake = Fake::new().with("/v1/sessions", fake::page(listed));
    daemon.lists[0].retain(|one| one.to_string() == NEW);
    let ran = ran(&daemon, &["019af463", "--yes"], b"", false);
    assert_eq!(ran.code, Code::Words, "{}", ran.errors);
    let both = format!(
        "hive steer stop: \"019af463\" fits 2 sessions, and none is taken. Name one by its id:\n  {}\n  {NEW}\n",
        session(3)
    );
    assert_eq!(ran.errors, both);
    assert!(daemon.asked.borrow().is_empty());
}

/// A prompt to one that the daemon names and does not hold yet says so, as a stop does.
#[test]
fn a_prompt_to_one_that_is_just_being_launched_says_so() {
    let new: SessionId = NEW.parse().expect("an id");
    let mut daemon = with_a_new_one();
    daemon.unknown = Some((new, Cell::new(usize::MAX)));
    let words = ["steer", "prompt", "0c0d0e0f", "Go on."];
    let ran = called(Path::new("home"), &words, &b""[..], |call| {
        prompt(call, &daemon)
    });
    assert_eq!(ran.code, Code::Failed, "{}", ran.errors);
    assert_eq!(
        ran.errors,
        format!("hive steer prompt: {}\n", starting(new))
    );
}
