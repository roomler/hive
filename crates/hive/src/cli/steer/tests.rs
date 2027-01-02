//! `hive steer stop` and `hive steer pause` against a daemon of a unit test: what each prints in
//! every state of the answer, what it asks of the daemon, and the question that a stop asks once
//! more. And both through the client of the command line, over a socket, against the hub of the
//! daemon with the setting steer on, which takes them ([`hub`]). An answer to an item of the inbox
//! shows on every surface within a second ([`second`]), and the panel of the terminal UI and `hive answer`
//! take the same options of a permission ([`alike`]).

mod alike;
mod all;
mod budget;
mod hub;
mod launching;
mod over;
mod rules;
mod second;
mod starts;
mod switch;

use std::cell::RefCell;
use std::io;
use std::path::Path;

use hive_api::contract::{MAJOR, REVISION};
use serde_json::json;

use super::session::{self, Action, Daemon, KEPT};
use crate::cli::client::{Answered, Api, Commanded, NothingListens};
use crate::cli::code::Code;
use crate::cli::look::fake::{self, Fake};
use crate::cli::out::{Out, Style};
use crate::cli::words::{Asked, Call, engine};

/// The session of the tests.
const SESSION: &str = "019af463-8f9b-7101-8203-040506070809";

/// The event and the command of an answer that took a command.
const EVENT: &str = "019af463-8f9b-7c00-8abc-000000000023";

/// What a daemon of a test answers to a command.
#[derive(Clone)]
enum Then {
    /// `202`, with the event [`EVENT`].
    Took,
    /// `409`, or `422`, with the problem `error`.
    Problem(u16, &'static str),
    /// Any other status, with the problem `error`, or a body that is no problem.
    Other(u16, Option<&'static str>),
    /// No answer: nothing listens.
    Nothing,
}

/// A daemon of a test: the installation of [`Fake`], and one answer to every command.
struct Stub {
    fake: Fake,
    then: Then,
    /// Whether nothing listens, to the look as well.
    down: bool,
    /// Whether the daemon speaks the revision after this build's.
    later: bool,
    /// How many events of its log are not known, as its installation says it.
    unknown: Option<u32>,
    /// How many of them a damaged index only hides, as the list of them says it. Without a number it answers no such list.
    hidden: Option<u32>,
    commands: RefCell<Vec<(String, Vec<u8>)>>,
}

impl Stub {
    fn new(then: Then) -> Self {
        Self {
            fake: Fake::new(),
            then,
            down: false,
            later: false,
            unknown: None,
            hidden: None,
            commands: RefCell::new(Vec::new()),
        }
    }
}

/// The problem `error` as the daemon writes it.
fn problem(error: &str) -> hive_api::contract::error::Problem {
    serde_json::from_value(json!({
        "error": error,
        "message": "refused by the test",
        "parameter": null,
        "cursor": null,
    }))
    .expect("a problem")
}

/// The error of a connection to a port at which nothing listens.
fn nothing() -> io::Error {
    io::Error::new(
        io::ErrorKind::ConnectionRefused,
        NothingListens { port: 43_210 },
    )
}

impl Api for Stub {
    fn get(&self, target: &str) -> io::Result<Answered> {
        if self.down {
            return Err(nothing());
        }
        if let (Some(hidden), "/v1/unknown-events") = (self.hidden, target) {
            let list = json!({"held": self.unknown, "accepted": 0, "unlisted": hidden, "hidden": hidden, "rows": []});
            return Fake::new().with(target, fake::one(list)).get(target);
        }
        let mut answered = self.fake.get(target)?;
        if target == "/v1/installation" {
            let mut installation: serde_json::Value =
                serde_json::from_slice(&answered.body).expect("an installation");
            if self.later {
                installation["api"]["revision"] = json!(REVISION + 1);
            }
            if let Some(unknown) = self.unknown {
                installation["unknown_events"] = json!(unknown);
            }
            answered.body = serde_json::to_vec(&installation).expect("an installation writes");
        }
        Ok(answered)
    }
}

impl Daemon for Stub {
    fn command(&self, target: &str, body: &[u8]) -> io::Result<Commanded> {
        self.commands
            .borrow_mut()
            .push((target.to_owned(), body.to_vec()));
        Ok(match &self.then {
            Then::Took => Commanded::Accepted(
                serde_json::from_value(json!({
                    "command": EVENT,
                    "event": EVENT,
                    "cursor": "store.7",
                }))
                .expect("an answer that took a command"),
            ),
            Then::Problem(409, error) => Commanded::Conflict(problem(error)),
            Then::Problem(_, error) => Commanded::Refused(problem(error)),
            Then::Other(status, error) => Commanded::Other(Answered {
                status: *status,
                body: error.map_or_else(
                    || b"not json".to_vec(),
                    |error| serde_json::to_vec(&problem(error)).expect("a problem writes"),
                ),
            }),
            Then::Nothing => return Err(nothing()),
        })
    }
}

/// What a run of a command line ended with: its code, its output and its errors.
struct Ran {
    code: Code,
    output: String,
    errors: String,
}

/// Runs `hive <words>` against `stub`, with `input` on its standard input, as the dispatcher runs
/// a command of the table once the words read and the daemon is found.
fn ran(stub: &dyn Daemon, words: &[&str], input: &[u8]) -> Ran {
    ran_with(stub, words, &mut { input })
}

/// [`ran`], with `input` as the standard input.
fn ran_with(stub: &dyn Daemon, words: &[&str], mut input: &mut dyn io::Read) -> Ran {
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let code = {
        let Ok(Asked::Run(command, parsed)) = engine::read(crate::cli::COMMANDS, words) else {
            panic!("hive {} reads", words.join(" "));
        };
        let action = match command.name {
            "stop" => Action::Stop,
            "pause" => Action::Pause,
            other => panic!("hive steer {other} is no action of a session"),
        };
        let mut out = Out::new(&mut output, Style::PLAIN);
        let mut call = Call {
            home: Path::new("home"),
            parsed: &parsed,
            look: None,
            out: &mut out,
            errors: &mut errors,
            input: &mut input,
        };
        session::act(&mut call, stub, action)
    };
    Ran {
        code,
        output: String::from_utf8_lossy(&output).into_owned(),
        errors: String::from_utf8_lossy(&errors).into_owned(),
    }
}

/// The commands that `stub` was sent, by their targets.
fn sent(stub: &Stub) -> Vec<String> {
    stub.commands
        .borrow()
        .iter()
        .map(|(target, body)| {
            assert!(body.is_empty(), "a command of a session has no body");
            target.clone()
        })
        .collect()
}

#[test]
fn a_stop_with_yes_sends_the_command_and_says_the_event_that_records_it() {
    let stub = Stub::new(Then::Took);
    let ran = ran(&stub, &["steer", "stop", SESSION, "--yes"], b"");
    assert_eq!(ran.code, Code::Done, "{}", ran.errors);
    assert_eq!(
        ran.output,
        format!(
            "The stop of the session {SESSION} is recorded as the event {EVENT}, and the daemon now ends its processes. Where its harness runs on, or Hive cannot tell, hive inbox says so after about a minute, with what to do. Any other failure is in the daemon's log.\n"
        )
    );
    assert_eq!(ran.errors, "", "a stop with --yes asks nothing");
    assert_eq!(sent(&stub), [format!("/v1/sessions/{SESSION}/stop")]);
    assert_eq!(
        stub.fake.asked(),
        ["/v1/installation"],
        "the look reads the installation before the command"
    );
}

#[test]
fn a_pause_asks_nothing_and_sends_the_interrupt() {
    let stub = Stub::new(Then::Took);
    let ran = ran(&stub, &["steer", "pause", SESSION], b"");
    assert_eq!(ran.code, Code::Done, "{}", ran.errors);
    assert_eq!(
        ran.output,
        format!(
            "The pause of the session {SESSION} is recorded as the event {EVENT}, and the daemon now interrupts its turn. hive sessions shows its state, and where the interrupt did not reach the session, or may not have, hive inbox says so, with what to do.\n"
        )
    );
    assert_eq!(ran.errors, "");
    assert_eq!(sent(&stub), [format!("/v1/sessions/{SESSION}/interrupt")]);
}

#[test]
fn a_stop_asks_once_more_and_stops_on_yes_alone() {
    let question = session::question(SESSION.parse().expect("an id"));
    for (input, stops) in [
        (&b"yes\n"[..], true),
        (b"y\r\n", true),
        (b"  YES  \n", true),
        (b"no\n", false),
        (b"yes please\n", false),
        (b"\n", false),
        (b"", false),
        // A line with no end answers nothing: the input may have been cut.
        (b"yes", false),
        (b"y", false),
    ] {
        let stub = Stub::new(Then::Took);
        let ran = ran(&stub, &["steer", "stop", SESSION], input);
        let shown = String::from_utf8_lossy(input);
        assert!(
            ran.errors.starts_with(&question),
            "the question comes first for {shown:?}: {}",
            ran.errors
        );
        if stops {
            assert_eq!(ran.code, Code::Done, "{shown:?}");
            assert_eq!(sent(&stub).len(), 1, "{shown:?} stops");
        } else {
            assert_eq!(ran.code, Code::Failed, "{shown:?}");
            assert!(sent(&stub).is_empty(), "{shown:?} sends nothing");
            assert_eq!(ran.output, "");
            assert!(
                ran.errors.ends_with(&format!("hive steer stop: {KEPT}\n")),
                "{}",
                ran.errors
            );
        }
    }
}

#[test]
fn an_input_that_fails_or_never_ends_its_line_stops_nothing() {
    /// An input that gives `yes` and then fails.
    struct Fails(&'static [u8]);

    impl io::Read for Fails {
        fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
            match self.0.read(into)? {
                0 => Err(io::Error::other("the test fails the input")),
                read => Ok(read),
            }
        }
    }

    let mut long = vec![b' '; 4096];
    long.extend_from_slice(b"yes\n");
    let mut inputs: [(&str, Box<dyn io::Read>); 2] = [
        ("yes and a failure", Box::new(Fails(b"yes"))),
        ("a line past the bound", Box::new(io::Cursor::new(long))),
    ];
    for (case, input) in &mut inputs {
        let stub = Stub::new(Then::Took);
        let ran = ran_with(&stub, &["steer", "stop", SESSION], input.as_mut());
        assert_eq!(ran.code, Code::Failed, "{case}");
        assert!(sent(&stub).is_empty(), "{case} sends nothing");
    }
}

#[test]
fn a_daemon_of_a_later_revision_is_said_and_its_answer_that_does_not_read_ends_with_five() {
    let newer = format!(
        "hive steer pause: The daemon speaks revision {MAJOR}.{} of the API, and this build {MAJOR}.{REVISION}: what the later revision adds is not shown.\n",
        REVISION + 1
    );
    for (then, code, said) in [
        (Then::Took, Code::Done, ""),
        (
            Then::Other(202, None),
            Code::Version,
            "hive steer pause: The answer of sessions.interrupt does not read: the daemon is of a later revision of the API than this build.\n",
        ),
    ] {
        let mut stub = Stub::new(then);
        stub.later = true;
        let ran = ran(&stub, &["steer", "pause", SESSION], b"");
        assert_eq!(ran.code, code, "{}", ran.errors);
        assert_eq!(ran.errors, format!("{newer}{said}"));
    }
}

#[test]
fn json_prints_the_answer_of_the_daemon() {
    let stub = Stub::new(Then::Took);
    let ran = ran(&stub, &["steer", "pause", SESSION, "--json"], b"");
    assert_eq!(ran.code, Code::Done);
    let printed: serde_json::Value = serde_json::from_str(&ran.output).expect("one line of JSON");
    assert_eq!(
        printed,
        json!({"command": EVENT, "event": EVENT, "cursor": "store.7"})
    );
}

#[test]
fn every_refusal_ends_with_its_code_and_says_the_problem() {
    for (then, code, said) in [
        (
            Then::Problem(422, "command_refused"),
            Code::Failed,
            "The daemon refused with 422 command_refused: refused by the test",
        ),
        (
            Then::Problem(409, "command_conflict"),
            Code::Failed,
            "The daemon refused with 409 command_conflict: refused by the test",
        ),
        (
            Then::Other(404, Some("not_found")),
            Code::NotThere,
            "The daemon refused with 404 not_found: refused by the test",
        ),
        (
            Then::Other(501, Some("not_built")),
            Code::Version,
            "The daemon refused with 501 not_built: refused by the test",
        ),
        (
            Then::Other(500, None),
            Code::Failed,
            "The answer of sessions.interrupt does not read.",
        ),
        (
            Then::Other(202, None),
            Code::Failed,
            "The answer of sessions.interrupt does not read.",
        ),
    ] {
        let stub = Stub::new(then);
        let ran = ran(&stub, &["steer", "pause", SESSION], b"");
        assert_eq!(ran.code, code, "{said}");
        assert_eq!(ran.output, "", "{said}");
        assert_eq!(ran.errors, format!("hive steer pause: {said}\n"));
    }

    // The command line writes the sentence of a missing daemon for every command, so its start alone is
    // held here, and that it names the command of the daemon.
    let stub = Stub::new(Then::Nothing);
    let ran = ran(&stub, &["steer", "pause", SESSION], b"");
    assert_eq!(ran.code, Code::NoDaemon, "{}", ran.errors);
    assert_eq!(ran.output, "");
    assert!(
        ran.errors.starts_with("hive steer pause: No daemon ")
            && ran.errors.contains(" hive daemon start"),
        "{}",
        ran.errors
    );
    assert_eq!(ran.errors.lines().count(), 1, "{}", ran.errors);
}

#[test]
fn no_daemon_ends_with_three_before_the_question() {
    let mut stub = Stub::new(Then::Took);
    stub.down = true;
    let ran = ran(&stub, &["steer", "stop", SESSION], b"yes\n");
    assert_eq!(ran.code, Code::NoDaemon);
    assert!(sent(&stub).is_empty());
    assert!(
        !ran.errors.contains("Type yes"),
        "nothing is asked of the person without a daemon: {}",
        ran.errors
    );
}

/// The word names the session that it names for every command (`look::named`). The question of a stop
/// says the whole id, and where the word names no session, or several, nothing is asked or sent.
#[test]
fn a_session_is_named_as_for_every_command_and_nothing_is_sent_where_none_is() {
    const OTHER: &str = "5d20f6a1-8f9b-7000-8203-04059c41be07";
    let held = || {
        let views = [(1, SESSION), (2, OTHER)].map(|(n, id)| {
            let mut view = fake::session(n, (12, 700 + n), "running", None, None);
            view["session"]["id"] = json!(id);
            view
        });
        let run = fake::run_view(12, "ep-7", "shop", 5, (0, 0), 2, 0, None);
        let mut stub = Stub::new(Then::Took);
        stub.fake = Fake::new()
            .with("/v1/runs", fake::page(json!([])))
            .with("/v1/runs?name=ep-7&", fake::page(json!([run])))
            .with("/v1/sessions", fake::page(json!(views)))
            .with(
                crate::daemon::paths::STEER,
                json!({"holds": true, "next": true, "why": null, "start_ms": 1, "launched": [], "launched_known": true}),
            );
        stub
    };
    let stub = held();
    let stopped = ran(&stub, &["steer", "stop", "9c41be07"], b"yes\n");
    assert_eq!(stopped.code, Code::Done, "{}", stopped.errors);
    assert!(
        stopped
            .errors
            .starts_with(&session::question(OTHER.parse().expect("an id"))),
        "{}",
        stopped.errors
    );
    let paused = ran(&stub, &["steer", "pause", "9c41be07"], b"");
    assert_eq!(paused.code, Code::Done, "{}", paused.errors);
    assert_eq!(
        sent(&stub),
        [
            format!("/v1/sessions/{OTHER}/stop"),
            format!("/v1/sessions/{OTHER}/interrupt")
        ]
    );
    for (word, code, said) in [
        ("9c41be08", Code::NotThere, "No session is \"9c41be08\"."),
        (
            "ep-7",
            Code::Words,
            "\"ep-7\" fits 2 sessions, and none is taken.",
        ),
    ] {
        let stub = held();
        for words in [
            &["steer", "stop", word][..],
            &["steer", "stop", word, "--yes"],
            &["steer", "pause", word],
        ] {
            let ran = ran(&stub, words, b"yes\n");
            assert_eq!((ran.code, ran.output.as_str()), (code, ""), "{words:?}");
            assert!(
                ran.errors
                    .starts_with(&format!("hive steer {}: {said}", words[1])),
                "{}",
                ran.errors
            );
            assert!(!ran.errors.contains("Stop the session"), "{}", ran.errors);
        }
        assert_eq!(sent(&stub), [] as [String; 0]);
    }
}

/// A pause takes a session, and a stop takes one or `--all`, and never both.
#[test]
fn an_action_says_what_it_is_for() {
    for words in [
        &["steer", "pause"][..],
        &["steer", "pause", "--all"],
        &["steer", "stop", SESSION, "--all"],
        &["steer", "stop", "--all", "--json"],
    ] {
        let read = engine::read(crate::cli::COMMANDS, words);
        assert!(read.is_err(), "hive {} is wrong words", words.join(" "));
    }
    let Ok(Asked::Run(_, parsed)) = engine::read(crate::cli::COMMANDS, &["steer", "stop"]) else {
        panic!("hive steer stop reads, and says itself what it lacks");
    };
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let code = super::stop(&mut Call {
        home: Path::new("home"),
        parsed: &parsed,
        look: None,
        out: &mut Out::new(&mut output, Style::PLAIN),
        errors: &mut errors,
        input: &mut io::empty(),
    });
    let errors = String::from_utf8_lossy(&errors);
    assert_eq!(code, Code::Words);
    assert_eq!(errors, format!("hive steer stop: {}\n", super::NO_SESSION));
    assert!(
        engine::read(crate::cli::COMMANDS, &["steer", "pause", SESSION, "--yes"]).is_err(),
        "a pause asks nothing, so it takes no --yes"
    );
}

/// `hive inbox` over one item of the test in the state `state`, answered where it says so.
fn listed(state: &str) -> String {
    use crate::cli::look::fake::{after, id, page, ran};

    let event: hive_core::event::EventId = id(2);
    let person: hive_core::id::PersonId = id(3);
    let answer = (state == "answered").then(|| {
        json!({
            "event": event, "by": {"kind": "person", "person": person}, "at": after(-1),
            "choice": 0,
        })
    });
    let item = json!({
        "item": id::<hive_core::needs::NeedsYouId>(1), "number": 1,
        "kind": {"kind": "question"}, "question": format!("sha256:{}", "a".repeat(64)),
        "options": [], "recommended": null, "deadline": after(30), "raised_at": after(-4),
        "project": null, "run": null, "agent": null, "session": null, "state": state,
        "answer": answer, "aside_until": null, "blocked": 3, "cold_at": null,
        "late_costs": null, "unpriced": false, "way": {"kind": "session"}, "rule_takes": null,
    });
    let (code, text, errors) = ran(
        &Fake::new().with("/v1/inbox", page(json!([item]))),
        &["inbox"],
    );
    assert_eq!((code, errors.as_str()), (Code::Done, ""));
    text
}

/// The API may keep an item in the list that was answered, while its answer did not reach the
/// session. The person reads there that it asks nothing any more.
#[test]
fn hive_inbox_says_what_became_of_an_item_that_waits_no_more_and_asks_for_no_answer_to_it() {
    let asks = "Do not answer before";
    let waits = listed("open");
    assert!(
        waits.contains(asks) && waits.ends_with("    expires in 30m, 3 blocked\n"),
        "{waits}"
    );
    for state in ["answered", "expired", "withdrawn"] {
        let text = listed(state);
        assert!(text.ends_with(&format!("\n    {state}\n")), "{text}");
        assert!(!text.contains(asks) && !text.contains("blocked"), "{text}");
    }
}
