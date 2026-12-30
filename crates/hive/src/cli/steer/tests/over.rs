//! `hive steer over` against a daemon of a unit test: what it lists, what it asks of the person, what it sends, and that
//! nothing is sent where the yes does not come, no terminal is there, or the session gave a sign of life meanwhile.

use std::cell::{Cell, RefCell};
use std::io;
use std::path::Path;

use hive_core::id::{ProjectId, SessionId};
use hive_core::time::Timestamp;
use serde_json::{Value, json};

use super::super::over::{
    LEARNS, LISTED, MAY_STAND, NO_TERMINAL, NONE, NOT_SAID, OLDER_BUILD, Says, over,
};
use super::{EVENT, Ran, nothing, problem};
use crate::cli::client::{Answered, Api};
use crate::cli::code::Code;
use crate::cli::look::fake::{self, Fake};
use crate::cli::out::{Out, Style};
use crate::cli::words::{Asked, Call, engine};
use crate::daemon::hub::over::{Ends, Over, Silent, Silents};
use crate::daemon::paths::OVER;

const FIRST: &str = "019af463-8f9b-7101-8203-0405060708a1";
const SECOND: &str = "019af463-8f9b-7102-8203-0405060708a2";

/// What a daemon of a test answers to the word.
#[derive(Clone, Copy)]
enum Then {
    Takes,
    Problem(u16, &'static str),
    Unread,
    Nothing,
}

/// A daemon that lists these sessions, one list at each look and the last at every later one.
struct Of {
    fake: Fake,
    lists: Vec<Value>,
    looks: Cell<usize>,
    /// Whether it knows the path.
    knows: bool,
    then: Then,
    said: RefCell<Vec<Value>>,
}

impl Api for Of {
    fn get(&self, target: &str) -> io::Result<Answered> {
        if target != OVER {
            return self.fake.get(target);
        }
        if !self.knows {
            return Ok(answer(404, &problem("not_found")));
        }
        let look = self.looks.replace(self.looks.get() + 1);
        Ok(answer(200, &self.lists[look.min(self.lists.len() - 1)]))
    }
}

impl Says for Of {
    fn say(&self, body: &[u8]) -> io::Result<Answered> {
        let read: Over = serde_json::from_slice(body).expect("the daemon reads the word");
        self.said.borrow_mut().push(json!(read));
        match self.then {
            Then::Takes => Ok(answer(
                200,
                &Ends {
                    session: read.session,
                    event: EVENT.parse().expect("an event"),
                },
            )),
            Then::Problem(status, error) => Ok(answer(status, &problem(error))),
            Then::Unread => Ok(answer(200, &json!({ "taken": true }))),
            Then::Nothing => Err(nothing()),
        }
    }
}

fn answer(status: u16, body: &impl serde::Serialize) -> Answered {
    Answered {
        status,
        body: serde_json::to_vec(body).expect("an answer writes"),
    }
}

fn session(id: &str) -> SessionId {
    id.parse().expect("an id")
}

/// The session `id` of the project `n`, in `folder`, with its last sign of life at `last`.
fn silent(id: &str, n: u16, folder: Option<&str>, last: &str) -> Silent {
    Silent {
        session: session(id),
        project: fake::id::<ProjectId>(n),
        folder: folder.map(str::to_owned),
        last: last.parse().expect("a time"),
    }
}

fn list(sessions: &[Silent]) -> Value {
    let now: Timestamp = "2026-12-06T13:12:30.000Z".parse().expect("a time");
    json!(Silents {
        now,
        learns: false,
        sessions: sessions.to_vec(),
    })
}

/// The two sessions of the tests.
fn two() -> [Silent; 2] {
    [
        silent(FIRST, 901, Some("/work/pears"), "2026-12-06T10:00:00.000Z"),
        silent(SECOND, 902, None, "2026-12-06T13:12:00.000Z"),
    ]
}

fn of(lists: Vec<Value>) -> Of {
    let view = |id: &str| {
        let mut view = fake::session(1, (801, 701), "running", None, None);
        view["session"]["id"] = json!(id);
        view
    };
    let mut installation = fake::installation("Europe/Vienna");
    installation["zone"] = json!("Europe/Vienna");
    let fake = Fake::new()
        .with("/v1/installation", installation)
        .with("/v1/runs", fake::page(json!([])))
        .with(
            "/v1/projects",
            fake::page(json!([fake::project(901, "pears")])),
        )
        .with(
            "/v1/sessions",
            fake::page(json!([view(FIRST), view(SECOND), view(EVENT)])),
        );
    Of {
        fake,
        lists,
        looks: Cell::new(0),
        knows: true,
        then: Then::Takes,
        said: RefCell::default(),
    }
}

/// Runs `hive steer over <words>` against `daemon`, with `input` on its standard input.
fn ran(daemon: &Of, words: &[&str], input: &[u8], is_terminal: bool) -> Ran {
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let mut words = words.to_vec();
    words.splice(0..0, ["steer", "over"]);
    let code = {
        let Ok(Asked::Run(_, parsed)) = engine::read(crate::cli::COMMANDS, &words) else {
            panic!("hive {} reads", words.join(" "));
        };
        let mut out = Out::new(&mut output, Style::PLAIN);
        let mut call = Call {
            home: Path::new("home"),
            parsed: &parsed,
            look: None,
            out: &mut out,
            errors: &mut errors,
            input: &mut { input },
        };
        over(&mut call, daemon, is_terminal)
    };
    Ran {
        code,
        output: String::from_utf8_lossy(&output).into_owned(),
        errors: String::from_utf8_lossy(&errors).into_owned(),
    }
}

/// Without a session it lists those of which the word is taken, in a pipe too, and says nothing to the daemon.
#[test]
fn without_a_session_it_lists_those_that_it_can_be_said_of() {
    let daemon = of(vec![list(&two())]);
    let said = ran(&daemon, &[], b"yes\n", false);
    assert_eq!(said.code, Code::Done, "{}", said.errors);
    let project = fake::id::<ProjectId>(902);
    let lists = format!(
        "060708a1  silent for 3h12m  pears\n  /work/pears\n060708a2  silent for <1m  {project}\n  a folder that is not known\n\n{LISTED}"
    );
    assert_eq!(said.output, lists);
    assert_eq!(said.errors, "");
    let printed = ran(&daemon, &["--json"], b"", false);
    let printed: Value = serde_json::from_str(&printed.output).expect("one line of JSON");
    assert_eq!(printed, list(&two()));
    assert!(daemon.said.borrow().is_empty());
    let none = ran(&of(vec![list(&[])]), &[], b"", false);
    assert_eq!((none.code, none.output.as_str()), (Code::Done, NONE));
}

/// The question names the session, its project, its folder and since when it is silent, and says that nothing is stopped and
/// what a session that still runs does. The word goes to the daemon on yes alone.
#[test]
fn the_question_says_which_session_it_is_and_what_a_wrong_word_does() {
    for (input, goes) in [
        (&b"yes\n"[..], true),
        (b"Y\r\n", true),
        (b"no\n", false),
        (b"\n", false),
        (b"yes", false),
        (b"", false),
    ] {
        let daemon = of(vec![list(&two())]);
        let ran = ran(&daemon, &[FIRST], input, true);
        let shown = String::from_utf8_lossy(input);
        for says in [
            "The session 060708a1 of the project pears, in /work/pears, gave its last sign of life on Sun 6 Dec  11:00 (Europe/Vienna), 3h12m ago.",
            "By your word no launch waits for this session any more, and what it asked in the inbox goes with it.",
            "The word stops nothing. A session that still runs goes on, and works beside the next one in the same folder.",
            "Is the session 060708a1 over? Type yes to say so: ",
        ] {
            assert!(ran.errors.contains(says), "{shown:?}: {}", ran.errors);
        }
        if goes {
            assert_eq!(ran.code, Code::Done, "{shown:?}: {}", ran.errors);
            assert_eq!(*daemon.said.borrow(), [json!({ "session": FIRST })]);
            for says in [
                FIRST,
                EVENT,
                "what it asked in the inbox is gone",
                "a launch is refused for it again",
            ] {
                assert!(ran.output.contains(says), "{says}: {}", ran.output);
            }
        } else {
            assert_eq!(ran.code, Code::Failed, "{shown:?}");
            assert!(daemon.said.borrow().is_empty(), "{shown:?} says nothing");
            assert!(
                ran.errors
                    .ends_with(&format!("hive steer over: {NOT_SAID}\n"))
            );
            assert_eq!(ran.output, "");
        }
    }
}

/// Right after its start the daemon may know the process of a listed session a moment later. The list and the question say so
/// then, and only then.
#[test]
fn while_the_daemon_learns_which_sessions_run_the_person_is_told() {
    for learns in [false, true] {
        let mut lists = list(&two());
        lists["learns"] = json!(learns);
        let daemon = of(vec![lists]);
        let listed = ran(&daemon, &[], b"", false);
        assert_eq!(listed.output.contains(LEARNS), learns, "{}", listed.output);
        let asked = ran(&daemon, &[FIRST], b"yes\n", true);
        assert_eq!(asked.errors.contains(LEARNS), learns, "{}", asked.errors);
        assert_eq!(asked.code, Code::Done, "{}", asked.errors);
    }
}

/// A session chooses the name of its folder, and a file of its folder the name of its project. What a terminal would obey in
/// them, as an erased line, is shown as text in the list and in the question.
#[test]
fn what_a_session_may_write_moves_no_terminal() {
    const ERASES: &str = "\u{1b}[2K\r";
    let [mut first, _] = two();
    first.folder = Some(format!("/work/{ERASES}pears"));
    let mut daemon = of(vec![list(&[first])]);
    let mut view = fake::project(901, "pears");
    view["path"] = json!(format!("{ERASES}pears"));
    daemon.fake = daemon.fake.with("/v1/projects", fake::page(json!([view])));
    for (words, input) in [(&[][..], &b""[..]), (&[FIRST], b"no\n")] {
        let ran = ran(&daemon, words, input, true);
        let shown = if words.is_empty() {
            &ran.output
        } else {
            &ran.errors
        };
        assert_eq!(shown.matches("pears").count(), 2, "both are shown: {shown}");
        for obeyed in ['\u{1b}', '\r'] {
            assert!(!shown.contains(obeyed), "{words:?}: {shown:?}");
        }
    }
}

/// Where no terminal shows the question and gives the answer, nothing is asked of the person or of the daemon, and no word of
/// the command stands for the yes.
#[test]
fn no_script_says_it() {
    let daemon = of(vec![list(&two())]);
    let ran = ran(&daemon, &[FIRST], b"yes\n", false);
    assert_eq!(ran.code, Code::Failed);
    assert_eq!(ran.errors, format!("hive steer over: {NO_TERMINAL}\n"));
    assert_eq!((daemon.looks.get(), daemon.fake.asked().len()), (0, 0));
    assert!(daemon.said.borrow().is_empty());
    let words = ["steer", "over", FIRST, "--yes"];
    assert!(engine::read(crate::cli::COMMANDS, &words).is_err());
}

/// A session that the daemon does not list is asked about by nobody, and the words say where it stands.
#[test]
fn of_a_session_that_is_not_listed_nothing_is_asked() {
    let daemon = of(vec![list(&two())]);
    for (word, code, says) in [
        (EVENT, Code::Failed, "it ended, or Hive launched it"),
        (
            EVENT,
            Code::Failed,
            "taken up again by hand since, by its end there. Where that one is open nowhere any more, take it up once more and end it.",
        ),
        ("019af463", Code::Words, "fits"),
        ("00000000", Code::NotThere, "No session is"),
    ] {
        let ran = ran(&daemon, &[word], b"yes\n", true);
        assert_eq!(ran.code, code, "{word}: {}", ran.errors);
        assert!(ran.errors.contains(says), "{word}: {}", ran.errors);
        assert!(!ran.errors.contains("Type yes"), "{word}: {}", ran.errors);
    }
    assert!(daemon.said.borrow().is_empty());
    // Its last characters name it as well.
    let ran = ran(&daemon, &["060708a2"], b"yes\n", true);
    assert_eq!(ran.code, Code::Done, "{}", ran.errors);
    assert_eq!(*daemon.said.borrow(), [json!({ "session": SECOND })]);
}

/// The yes is to what the question showed. A session that gave a sign of life while it waited, or that is not listed any
/// more, is not said to be over.
#[test]
fn a_session_that_was_heard_of_meanwhile_is_not_said_to_be_over() {
    let [first, second] = two();
    let mut later = first.clone();
    later.last = "2026-12-06T13:12:10.000Z".parse().expect("a time");
    for now in [list(&[later, second.clone()]), list(&[second])] {
        let daemon = of(vec![list(&two()), now]);
        let ran = ran(&daemon, &[FIRST], b"yes\n", true);
        assert_eq!(ran.code, Code::Failed, "{}", ran.errors);
        assert!(
            ran.errors.contains("heard of it while the question waited"),
            "{}",
            ran.errors
        );
        assert!(daemon.said.borrow().is_empty());
    }
}

/// A refusal of the daemon is said in its words, and where nobody knows whether it took the word, that is said beside it.
#[test]
fn what_the_daemon_does_not_take_is_said() {
    for (then, code, may_stand) in [
        (Then::Problem(422, "command_refused"), Code::Failed, false),
        (Then::Problem(404, "not_found"), Code::NotThere, false),
        (Then::Problem(500, "internal"), Code::Failed, true),
        (Then::Unread, Code::Failed, true),
        (Then::Nothing, Code::NoDaemon, true),
    ] {
        let mut daemon = of(vec![list(&two())]);
        daemon.then = then;
        let ran = ran(&daemon, &[FIRST], b"yes\n", true);
        assert_eq!(ran.code, code, "{}", ran.errors);
        assert_eq!(ran.errors.contains(MAY_STAND), may_stand, "{}", ran.errors);
        assert_eq!(ran.output, "");
        assert_eq!(daemon.said.borrow().len(), 1);
    }
    for words in [&[][..], &[FIRST]] {
        let mut daemon = of(vec![list(&two())]);
        daemon.knows = false;
        let ran = ran(&daemon, words, b"yes\n", true);
        assert_eq!(ran.code, Code::Version);
        assert_eq!(ran.errors, format!("hive steer over: {OLDER_BUILD}\n"));
        assert!(daemon.said.borrow().is_empty());
    }
}
