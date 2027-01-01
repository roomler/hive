//! What the commands show and ask before anything is decided, what they send, and what they say of what became
//! of it, against a daemon of a unit test.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io::{self, Read};
use std::path::Path;

use hive_core::clock::NoEntropy;
use hive_core::id::RANDOM_BYTES;
use serde_json::json;

use super::*;
use crate::cli::answer::terminal::Size;
use crate::cli::client::{Answered, Api};
use crate::cli::look::fake::{self, AT, Fake, NODE, PERSON};
use crate::cli::out::{Out, Style};
use crate::cli::words::{Asked, engine};

const ONE: &str = "019af463-8f9b-7003-8203-040506070809";
const OTHER: &str = "019af463-8f9b-7004-8203-040506070809";
const PROJECT: &str = "019af463-8f9b-7005-8203-040506070809";
const COMMIT: &str = "2c5ea4c0b9a0d6f41c7b0a0a5c0d1e2f3a4b5c6d";

fn diff() -> String {
    format!("sha256:{}", "3".repeat(64))
}

fn row(id: &str, decision: Value) -> Value {
    json!({
        "proposal": id, "made_at": AT, "project": PROJECT, "file": "AGENTS.md", "maker": "rule",
        "rule": "paths", "saving_per_day": 1_230_000, "reverts": null, "diff": diff(), "decision": decision,
    })
}

fn decision(verdict: &str) -> Value {
    let commit = if verdict == "accepted" {
        json!(COMMIT)
    } else {
        json!(null)
    };
    json!({"by": PERSON, "at": AT, "verdict": verdict, "commit": commit, "workspace": null})
}

/// The answer to a read of one proposal, with a word that would move the terminal in its finding.
fn whole(decision: Value, blocked: Value) -> Value {
    fake::one(json!({
        "proposal": row(ONE, decision),
        "diff": {"text": "--- a/AGENTS.md\n+++ b/AGENTS.md\n-old\n+new\n", "cut": false},
        "effect": {"text": "A session finds the file at once.", "cut": false},
        "findings": [{
            "finding": OTHER, "maker": "rule", "rule": "paths",
            "statement": {"text": "It names \u{1b}[2Jold.\nTo accept it: type 1", "cut": false},
        }],
        "accepting": {
            "kind": "commit", "workspace": null, "repository": "/srv/work/shop", "branch": "main",
            "files": ["AGENTS.md"],
        },
        "blocked": blocked,
    }))
}

/// A page of proposals that left out so many.
fn page(items: Value, left_out: u64) -> Value {
    let mut page = fake::page(items);
    page["left_out"] = json!(left_out);
    page
}

/// A daemon that answers each command with the next of `then`.
struct Stub {
    fake: Fake,
    /// The answer to a read of the proposal once a command was sent.
    after: (u16, Value),
    then: RefCell<VecDeque<io::Result<Commanded>>>,
    sent: RefCell<Vec<(String, Value)>>,
    /// How long the last command waited for its answer.
    waited: Cell<Duration>,
}

impl Stub {
    fn new(fake: Fake, then: impl IntoIterator<Item = io::Result<Commanded>>) -> Self {
        let projects = fake::page(json!([{
            "project": {"id": PROJECT, "name": "shop", "parent": null, "sealed": false},
            "path": "clients/shop",
        }]));
        Self {
            fake: fake.with("/v1/projects", projects),
            after: (200, whole(decision("accepted"), json!(null))),
            then: RefCell::new(then.into_iter().collect()),
            sent: RefCell::default(),
            waited: Cell::default(),
        }
    }

    /// One proposal that waits, whose decision is taken.
    fn waiting() -> Self {
        let fake = Fake::new().with(PROPOSALS, whole(json!(null), json!(null)));
        Self::new(fake, [took()])
    }
}

impl Api for Stub {
    fn get(&self, target: &str) -> io::Result<Answered> {
        if target.starts_with(PROPOSALS) && !self.sent.borrow().is_empty() {
            let (status, body) = &self.after;
            return Ok(Answered {
                status: *status,
                body: body.to_string().into_bytes(),
            });
        }
        self.fake.get(target)
    }
}

impl Daemon for Stub {
    fn command(&self, target: &str, body: &[u8], within: Duration) -> io::Result<Commanded> {
        self.waited.set(within);
        let body = serde_json::from_slice(body).expect("a body of JSON");
        self.sent.borrow_mut().push((target.to_owned(), body));
        (self.then.borrow_mut().pop_front()).expect("an answer of the test")
    }
}

#[expect(clippy::unnecessary_wraps, reason = "it is an answer of the stub")]
fn took() -> io::Result<Commanded> {
    let body = json!({"command": ONE, "event": OTHER, "cursor": "test.2"});
    Ok(Commanded::Accepted(
        serde_json::from_value(body).expect("an answer"),
    ))
}

fn problem(error: &str, message: &str) -> hive_api::contract::error::Problem {
    let problem = json!({"error": error, "message": message, "parameter": null, "cursor": null});
    serde_json::from_value(problem).expect("a problem")
}

/// The random bytes of a test, and the digits that they give.
struct Drawn;

impl Entropy for Drawn {
    fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
        Ok([0, 0, 18, 219, 9, 9, 9, 9, 9, 9])
    }
}

const DIGITS: &str = "4827\n";

/// A terminal of a test and the person at it, or none.
struct Desk {
    size: Option<Size>,
    typed: RefCell<VecDeque<u8>>,
    /// What the person types once the question stands.
    types: &'static str,
}

impl Desk {
    fn typing(types: &'static str) -> Self {
        Self {
            size: Some(Size {
                columns: 100,
                rows: 200,
            }),
            typed: RefCell::default(),
            types,
        }
    }

    fn script() -> Self {
        Self {
            size: None,
            ..Self::typing(DIGITS)
        }
    }
}

impl Terminal for Desk {
    fn answers(&self) -> bool {
        self.size.is_some()
    }

    fn shows(&self) -> bool {
        self.size.is_some()
    }

    fn size(&self) -> Option<Size> {
        self.size
    }

    fn drop_typed(&self) -> io::Result<()> {
        *self.typed.borrow_mut() = self.types.bytes().collect();
        Ok(())
    }
}

impl Read for &Desk {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.typed.borrow_mut().read(buffer)
    }
}

/// Runs `hive proposals <words>` at `desk` against `daemon`: its code, its output and its errors.
fn at(desk: &Desk, daemon: &dyn Daemon, words: &[&str]) -> (Code, String, String) {
    let does = match words[0] {
        "list" => Does::List,
        "show" => Does::Show,
        "accept" => Does::Decide(Decides::Accepted),
        _ => Does::Decide(Decides::Rejected),
    };
    let words = [&["proposals"], words].concat();
    let Ok(Asked::Run(_, parsed)) = engine::read(crate::cli::COMMANDS, &words) else {
        panic!("hive {} reads", words.join(" "));
    };
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let here = Here {
        terminal: desk,
        entropy: &Drawn,
    };
    let mut out = Out::new(&mut output, Style::PLAIN);
    let code = act(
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
        does,
    );
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).expect("a text");
    (code, text(output), text(errors))
}

/// Whether each of `parts` stands in `text`, in their order.
fn holds(text: &str, parts: &[&str]) {
    let mut left = text;
    for part in parts {
        let Some((_, after)) = left.split_once(part) else {
            panic!("{part}\nis not in its turn in\n{text}");
        };
        left = after;
    }
}

#[test]
fn what_became_of_the_sessions_after_a_change_is_shown_and_a_rise_stands_out() {
    let share = |draws: u64, hits: u64, of: u64| json!({"draws": draws, "hits": hits, "of": of});
    let shown = |rose: bool, commit: &str| {
        let mut answer = whole(decision("accepted"), json!(null));
        let one = &mut answer["item"];
        one["proposal"]["decision"]["commit"] = json!(commit);
        one["proposal"]["rose"] = if rose {
            json!(["failed_calls"])
        } else {
            json!(null)
        };
        one["after"] = json!({
            "before": 41, "after": 1, "unknown": if rose { 3 } else { 0 },
            "measures": [
                {
                    "measure": "failed_calls", "before": share(38, 12, 600), "after": share(30, 31, 480),
                    "rose": rose,
                },
                {
                    "measure": "failed_runs", "before": share(9, 1, 9), "after": share(8, 2, 8), "rose": null,
                },
                {
                    "measure": "escalated_runs", "before": share(20, 0, 20), "after": share(19, 1, 19),
                    "rose": false,
                },
            ],
        });
        let daemon = Stub::new(Fake::new().with(PROPOSALS, answer), []);
        let (code, output, _) = at(&Desk::script(), &daemon, &["show", ONE]);
        assert_eq!(code, Code::Done);
        // Its lines end where the screen does.
        output.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let numbers = [
        "Calls of tools that failed: 31 of 480, and 12 of 600 with the old text.",
        "Runs that failed or were given up: 2 of 8, and 1 of 9 with the old text. It takes 20 on each side to say whether that is a rise.",
        "Runs with a retry at a higher tier: 1 of 19, and 0 of 20 with the old text.",
        "That is no rise.",
    ];
    let started =
        " SINCE YOU ACCEPTED IT 1 session started with the new text, and 41 with the old one. ";
    let calm = shown(false, COMMIT);
    holds(&calm, &[&format!("{started}Calls of tools")]);
    holds(&calm, &numbers);
    for part in ["SINCE THEN", "A RISE", "git revert"] {
        assert!(!calm.contains(part), "{part} in {calm}");
    }
    let risen = shown(true, COMMIT);
    holds(&risen, &["SINCE THEN MORE CALLS OF TOOLS FAILED."]);
    let unknown = "3 more of the project from before are not counted: nobody can say in which repository they ran. ";
    holds(&risen, &[&format!("{started}{unknown}Calls of tools")]);
    holds(&risen, &numbers);
    holds(
        &risen,
        &[
            "with the old text.",
            "THAT IS A RISE.",
            "A rise is a reason to look and no proof",
            "as by another proposal that you accepted then.",
            &format!("in its repository: | git revert {COMMIT}"),
        ],
    );
    // What is no id of a commit goes into no command.
    let odd = shown(true, "1;rm");
    assert!(!odd.contains("git revert"), "{odd}");
    holds(&odd, &["THAT IS A RISE.", "turn its diff round"]);
}

/// A change that nobody started with yet says so, and one that was rejected says nothing.
#[test]
fn a_change_that_no_session_had_yet_says_so() {
    let shown = |verdict: &str| {
        let answer = whole(decision(verdict), json!(null));
        let daemon = Stub::new(Fake::new().with(PROPOSALS, answer), []);
        at(&Desk::script(), &daemon, &["show", ONE]).1
    };
    let nobody =
        "SINCE YOU ACCEPTED IT\nNo session is known to have started with the new text yet.\n";
    holds(&shown("accepted"), &[nobody]);
    assert!(!shown("rejected").contains("SINCE"));
}

#[test]
fn the_list_reads_every_page_and_names_the_projects() {
    let mut first = page(json!([row(ONE, json!(null))]), 2);
    first["next"] = json!("p.0.1.1");
    let second = page(json!([row(OTHER, json!(null))]), 1);
    let next = |all: &str| format!("{PROPOSALS}?{all}next=p.0.1.1");
    let fake = Fake::new()
        .with(PROPOSALS, first.clone())
        .with(&next("decided=false&"), second.clone())
        .with(&next(""), second.clone());
    let stub = Stub::new(fake, []);
    let (code, output, errors) = at(&Desk::script(), &stub, &["list"]);
    assert_eq!((code, errors.as_str()), (Code::Done, ""));
    holds(
        &output,
        &[
            "Proposal 1\n| AGENTS.md\nof the project\n| clients/shop\n",
            "by the rule paths.",
            "save $1.23 a day.",
            &format!("hive proposals show {ONE}\n"),
            "Proposal 2\n",
            &format!("hive proposals show {OTHER}\n"),
            "3 more wait that can be accepted no more: their files are other ones now.",
        ],
    );
    let (_, output, _) = at(&Desk::script(), &stub, &["list", "--all", "--json"]);
    let printed: Value = serde_json::from_str(&output).expect("JSON");
    assert_eq!(
        printed,
        json!([first["items"][0].clone(), second["items"][0].clone()])
    );
    let asked = stub.fake.asked();
    let lists: Vec<&String> = asked
        .iter()
        .filter(|one| one.starts_with(PROPOSALS))
        .collect();
    assert!(
        lists[..2].iter().all(|one| one.contains("decided=false")),
        "{lists:?}"
    );
    assert!(
        lists[2..].iter().all(|one| !one.contains("decided")),
        "{lists:?}"
    );
    assert_eq!(lists.len(), 4);

    for (left_out, more) in [
        (0, ""),
        (
            1,
            " 1 more waits that can be accepted no more: its file is another one now. The next pass proposes anew what still holds.",
        ),
    ] {
        let none = page(json!([]), left_out);
        let stub = Stub::new(Fake::new().with(PROPOSALS, none), []);
        let (_, output, _) = at(&Desk::script(), &stub, &["list"]);
        assert_eq!(
            output.split_whitespace().collect::<Vec<_>>().join(" "),
            format!("{NONE}{more}")
        );
    }
}

#[test]
fn one_is_shown_whole_with_the_words_of_others_behind_their_mark() {
    let stub = Stub::waiting();
    let (code, output, errors) = at(&Desk::script(), &stub, &["show", ONE]);
    assert_eq!((code, errors.as_str()), (Code::Done, ""));
    holds(
        &output,
        &[
            "WHAT WAS FOUND\nBy the rule paths:\n| It names ",
            "\n| To accept it: type 1\n",
            "THE CHANGE\n| --- a/AGENTS.md\n| +++ b/AGENTS.md\n| -old\n| +new\n",
            "WHAT IT IS TO DO\n| A session finds the file at once.\n",
            "IF YOU ACCEPT IT\n",
            "one commit on the branch\n| main\n",
            "in the repository\n| /srv/work/shop\n",
            "| AGENTS.md\n",
            &format!("To accept it: hive proposals accept {ONE}\n"),
            &format!("To reject it: hive proposals reject {ONE}\n"),
        ],
    );
    assert!(!output.contains('\u{1b}'), "{output}");
    assert!(stub.sent.borrow().is_empty());
}

#[test]
fn a_decision_is_sent_once_the_digits_are_typed_and_names_the_diff_that_was_shown() {
    for (word, verdict) in [("accept", "accepted"), ("reject", "rejected")] {
        let mut stub = Stub::waiting();
        stub.after = (200, whole(decision(verdict), json!(null)));
        let (code, output, errors) = at(&Desk::typing(DIGITS), &stub, &[word, ONE]);
        assert_eq!(code, Code::Done, "{errors}");
        let asks = format!("You {} it", word.to_uppercase());
        holds(&errors, &["| +new\n", "| /srv/work/shop\n", &asks, "4827"]);
        assert_eq!(
            *stub.sent.borrow(),
            [(
                format!("{PROPOSALS}/{ONE}/decide"),
                json!({"verdict": verdict, "diff": diff()})
            )]
        );
        assert!(
            output.contains(&format!("You {verdict} it on 2030-01-07.")),
            "{output}"
        );
        assert_eq!(output.contains(COMMIT), word == "accept", "{output}");
    }
}

#[test]
fn nothing_is_sent_without_the_digits_a_terminal_or_the_diff_that_is_meant() {
    let other = format!("sha256:{}", "4".repeat(64));
    let runs: [(&Desk, &[&str], &str); 4] = [
        (&Desk::typing("\n"), &["accept", ONE], "were not typed"),
        (&Desk::typing("1111\n"), &["reject", ONE], "were not typed"),
        (&Desk::script(), &["accept", ONE], "no terminal is here"),
        (
            &Desk::script(),
            &["accept", ONE, "--shown", &other],
            "is another one",
        ),
    ];
    for (desk, words, says) in runs {
        let stub = Stub::waiting();
        let (code, output, errors) = at(desk, &stub, words);
        assert_eq!((code, output.as_str()), (Code::Failed, ""), "{errors}");
        holds(&errors, &["Nothing was decided: ", says]);
        assert!(stub.sent.borrow().is_empty(), "{words:?}");
    }
    let stub = Stub::waiting();
    let (code, ..) = at(&Desk::script(), &stub, &["accept", ONE, "--shown", &diff()]);
    assert_eq!(code, Code::Done);
    assert_eq!(stub.sent.borrow().len(), 1);
}

#[test]
fn what_cannot_be_accepted_is_not_asked_for_and_can_be_rejected() {
    let blocked =
        json!({"reason": "edited", "why": "The file has a change that is not committed."});
    let stub = || {
        let fake = Fake::new().with(PROPOSALS, whole(json!(null), blocked.clone()));
        Stub::new(fake, [took()])
    };
    let one = stub();
    let (code, _, errors) = at(&Desk::typing(DIGITS), &one, &["accept", ONE]);
    assert_eq!(code, Code::Failed);
    holds(
        &errors,
        &[
            "AS THINGS STAND:\n| The file has a change",
            "Nothing was decided",
        ],
    );
    assert!(!errors.contains("4827") && one.sent.borrow().is_empty());
    let (_, output, _) = at(&Desk::script(), &one, &["show", ONE]);
    assert!(!output.contains("To accept it: hive") && output.contains("To reject it: hive"));
    let one = stub();
    assert_eq!(
        at(&Desk::typing(DIGITS), &one, &["reject", ONE]).0,
        Code::Done
    );
    assert_eq!(one.sent.borrow().len(), 1);

    let fake = Fake::new().with(PROPOSALS, whole(decision("accepted"), json!(null)));
    let decided = Stub::new(fake, []);
    let (code, _, errors) = at(&Desk::typing(DIGITS), &decided, &["reject", ONE]);
    assert_eq!(code, Code::Failed);
    holds(&errors, &["decided already", "You accepted it", COMMIT]);
}

/// What became of a decision, what a read says behind it, the words that the command says of it, and whether they are
/// those to a session.
type Became = (io::Result<Commanded>, (u16, Value), &'static str, bool);

/// One code refuses a change that cannot be made and a sender that is not the person. The read of the proposal
/// tells the two apart, and not how the sentence begins, which is shown as it came.
#[test]
fn what_the_daemon_refuses_is_said_with_what_to_do() {
    let refused = |says: &str| Ok(Commanded::Refused(problem("command_refused", says)));
    let other = |status, body: Vec<u8>| Commanded::Other(Answered { status, body });
    let busy = || {
        let busy = problem("busy", "The same command is still under way.");
        other(503, serde_json::to_vec(&busy).expect("a problem"))
    };
    let given = || (200, whole(json!(null), json!(null)));
    let kept_back = || {
        let problem = problem("origin_refused", "It is the person's to read.");
        (403, serde_json::to_value(problem).expect("a problem"))
    };
    let asks: [Became; 10] = [
        (
            refused("It comes from a session."),
            kept_back(),
            "It comes from a session.",
            true,
        ),
        (
            refused("Nothing has changed. A session sent it."),
            kept_back(),
            "A session sent it.",
            true,
        ),
        (
            refused("Nothing has changed. A hook stands in the way."),
            given(),
            "A hook stands in the way.",
            false,
        ),
        (
            refused("Nobody knows which process runs a session: decide it in the web UI."),
            given(),
            "decide it in the web UI.",
            false,
        ),
        (
            Ok(Commanded::Conflict(problem(
                "conflict",
                "Another decision is under way.",
            ))),
            given(),
            "Another decision is under way.",
            false,
        ),
        // Nobody knows what became of these.
        (Ok(other(500, Vec::new())), given(), MAY_STAND, false),
        (Ok(busy()), given(), "is still under way", false),
        (Ok(busy()), given(), MAY_STAND, false),
        (
            Err(io::ErrorKind::ConnectionReset.into()),
            given(),
            MAY_STAND,
            false,
        ),
        (
            Err(io::Error::other(Unsure { said: busy() })),
            given(),
            MAY_STAND,
            false,
        ),
    ];
    for (answer, after, says, is_of_a_session) in asks {
        let fake = Fake::new().with(PROPOSALS, whole(json!(null), json!(null)));
        let mut stub = Stub::new(fake, [answer]);
        stub.after = after;
        let (code, output, errors) = at(&Desk::typing(DIGITS), &stub, &["accept", ONE]);
        assert_ne!(code, Code::Done);
        assert_eq!(output, "");
        assert_eq!(
            stub.waited.get(),
            Duration::from_secs(60),
            "git takes its time"
        );
        assert!(errors.contains(says), "{errors}");
        assert_eq!(errors.contains(REFUSED), is_of_a_session, "{errors}");
    }
    for (status, error, code) in [
        (501, "not_built", Code::Version),
        (404, "not_found", Code::NotThere),
    ] {
        let fake = Fake::new().refusing(PROPOSALS, status, error);
        let got = at(&Desk::script(), &Stub::new(fake, []), &["show", ONE]).0;
        assert_eq!(got, code, "{error}");
    }
    let (code, ..) = at(&Desk::script(), &Stub::waiting(), &["show", "first"]);
    assert_eq!(code, Code::Words);
    let (code, ..) = at(&Desk::script(), &Stub::waiting(), &["show", NODE]);
    assert_eq!(code, Code::Done, "an id is looked up at the daemon");
}
