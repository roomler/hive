//! What `hive db accept` shows and asks, what it sends, and what it says of what became of it.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};

use hive_core::clock::{Entropy, NoEntropy};
use hive_core::id::RANDOM_BYTES;
use hive_store::contract::Counts;
use hive_store::sqlite::backup::Integrity;
use serde_json::{Value, json};

use super::super::{Damaged, Why};
use super::*;
use crate::cli::answer::terminal::{Size, Terminal};
use crate::cli::client::{Answered, Api};
use crate::cli::look::fake::{Fake, one};

mod whole;

const EVENT: &str = "01a1b016-1680-7004-8001-000000000009";
const DIGITS: &str = "4827\n";
const SIZE: Size = Size {
    columns: 100,
    rows: 400,
};

/// The hash of a list, by a number.
fn mark(of: u8) -> String {
    format!("sha256:{of:064}")
}

/// `text` in one line, whatever its rows.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A row of the change `change` of the kind `kind`.
fn row(change: u64, kind: Option<&str>) -> Value {
    let mut row = json!({"change": change, "why": "its text is no JSON"});
    if let Some(kind) = kind {
        row["kind"] = json!(kind);
        row["at"] = json!("2030-01-07T08:00:00.000Z");
        row["id"] = json!(EVENT);
    }
    row
}

/// A list of `rows` with the hash `shown`, of which `unlisted` more are lost.
fn list(shown: u8, rows: &[Value], unlisted: usize) -> Value {
    let mut list = json!({
        "held": rows.len() + unlisted, "accepted": 0, "unlisted": unlisted, "hidden": 0, "rows": rows,
    });
    if !rows.is_empty() {
        list["shown"] = json!(mark(shown));
    }
    list
}

/// A person at a terminal of the size `size`, or none, who types `types`, one at each question.
struct Person<'a> {
    size: Option<Size>,
    types: RefCell<VecDeque<&'static str>>,
    left: RefCell<Vec<u8>>,
    /// What happens while each question stands.
    meanwhile: RefCell<VecDeque<Box<dyn FnOnce() + 'a>>>,
    drawn: Drawn,
    /// What the next start does with a damaged database that no test wrote, or why nobody can say it, and whether the look at it
    /// takes long.
    damaged: Option<Result<Does, &'static str>>,
    is_large: bool,
}

impl Person<'_> {
    fn new(types: &[&'static str]) -> Self {
        Self {
            size: Some(SIZE),
            types: RefCell::new(types.iter().copied().collect()),
            left: RefCell::default(),
            meanwhile: RefCell::default(),
            drawn: Drawn(AtomicU8::new(219), 0),
            damaged: None,
            is_large: false,
        }
    }

    /// Runs the command against `daemon`, which holds the database of `home`: its code, its output and its errors.
    fn runs(&self, home: &Path, daemon: &dyn Daemon) -> (Code, String, String) {
        self.runs_over(home, daemon, &|| after_this_daemon(home))
    }

    /// The same, where `next_start` says what the next start does.
    fn runs_over(
        &self,
        home: &Path,
        daemon: &dyn Daemon,
        next_start: &dyn Fn() -> Result<NextStart, StoreError>,
    ) -> (Code, String, String) {
        let parsed = Parsed {
            path: vec!["db", "accept"],
            values: BTreeMap::new(),
        };
        let here = Here {
            terminal: self,
            entropy: &self.drawn,
            default_home: Some(PathBuf::from("home")),
        };
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = act(
            &mut Call {
                home,
                parsed: &parsed,
                look: None,
                out: &mut Out::new(&mut output, Style::PLAIN),
                errors: &mut errors,
                input: &mut &*self,
            },
            daemon,
            &here,
            &Database {
                is_large: self.is_large,
                next_start,
            },
        );
        let text = |bytes| String::from_utf8(bytes).expect("a text");
        (code, text(output), text(errors))
    }
}

/// A person, and the daemon, which gives `lists` one after the other, the last again and again, and answers each
/// command with the next of `then`.
struct Stand {
    person: Person<'static>,
    fake: Fake,
    lists: RefCell<VecDeque<Value>>,
    then: RefCell<VecDeque<Commanded>>,
    sent: RefCell<Vec<Value>>,
}

impl Stand {
    fn new(types: &[&'static str], lists: &[Value], then: Vec<Commanded>) -> Self {
        Self {
            person: Person::new(types),
            fake: Fake::new(),
            lists: RefCell::new(lists.iter().cloned().collect()),
            then: RefCell::new(then.into()),
            sent: RefCell::default(),
        }
    }

    /// Runs the command: its code, its output, its errors, and the hashes that it sent.
    fn runs(&self) -> (Code, String, String, Vec<Value>) {
        let quick = Integrity {
            schema: 8,
            counts: Counts::default(),
            problems: Vec::new(),
            damaged: Vec::new(),
        };
        let next_start = || match self.person.damaged.clone() {
            Some(Ok(does)) => Ok(NextStart::Damaged(broken(does))),
            Some(Err(why)) => Err(StoreError::new(why)),
            None => Ok(NextStart::Takes(quick.clone())),
        };
        let home = Path::new("home");
        let (code, output, errors) = self.person.runs_over(home, self, &next_start);
        (code, output, errors, self.sent.take())
    }
}

impl Terminal for Person<'_> {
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
        let meanwhile = self.meanwhile.borrow_mut().pop_front();
        if let Some(meanwhile) = meanwhile {
            meanwhile();
        }
        Ok(())
    }
}

impl Read for &Person<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut left = self.left.borrow_mut();
        if left.is_empty() {
            left.extend(self.types.borrow_mut().pop_front().unwrap_or("").bytes());
        }
        let read = left.as_slice().read(buffer)?;
        left.drain(..read);
        Ok(read)
    }
}

impl Api for Stand {
    fn get(&self, target: &str) -> io::Result<Answered> {
        let mut lists = self.lists.borrow_mut();
        let next = match lists.len() {
            _ if target != LIST => None,
            0 | 1 => lists.front().cloned(),
            _ => lists.pop_front(),
        };
        next.map_or_else(
            || self.fake.get(target),
            |list| {
                Ok(Answered {
                    status: 200,
                    body: one(list).to_string().into_bytes(),
                })
            },
        )
    }
}

impl Daemon for Stand {
    fn command(&self, target: &str, body: &[u8]) -> io::Result<Commanded> {
        assert_eq!(target, ACCEPT);
        let body: Value = serde_json::from_slice(body).expect("a body of JSON");
        assert_eq!(
            body.as_object().map(serde_json::Map::len),
            Some(1),
            "{body}"
        );
        self.sent.borrow_mut().push(body["shown"].clone());
        let then = self.then.borrow_mut().pop_front();
        then.ok_or_else(|| io::ErrorKind::ConnectionReset.into())
    }
}

/// The last of the bytes that give the digits of the next question, and how much more it is for each that follows. The digits of
/// the first are 4827, and so are all where that is nothing.
struct Drawn(AtomicU8, u8);

impl Entropy for Drawn {
    fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
        let last = self.0.fetch_add(self.1, Ordering::Relaxed);
        Ok([0, 0, 18, last, 9, 9, 9, 9, 9, 9])
    }
}

fn took() -> Commanded {
    let accepted = json!({"command": EVENT, "event": EVENT, "cursor": "store.7"});
    Commanded::Accepted(serde_json::from_value(accepted).expect("an answer that took it"))
}

fn problem(error: &str, message: &str) -> hive_api::contract::error::Problem {
    let problem = json!({"error": error, "message": message, "parameter": null, "cursor": null});
    serde_json::from_value(problem).expect("a problem")
}

/// Each row stands with what is known of it and with what may be lost, and one that nobody knows is said to be that. The
/// digits send the hash of the list and nothing else.
#[test]
fn the_digits_accept_the_rows_that_were_shown() {
    let rows = [row(17, Some("budget.set")), row(40, None)];
    let none = list(0, &[], 0);
    let stand = Stand::new(
        &[DIGITS],
        &[list(1, &rows, 0), list(1, &rows, 0), none],
        vec![took()],
    );
    let (code, output, errors, sent) = stand.runs();
    assert_eq!(code, Code::Done, "{errors}");
    assert_eq!(sent, [json!(mark(1))]);
    for says in [
        "The log lost 2 events that may have been a stop or a limit of yours",
        "\nChange 17\n| budget.set\n| 2030-01-07T08:00:00.000Z\n| event 01a1b016-1680-7004-8001-000000000009\nIts text is no JSON.\nIt set the cap of a budget",
        "\nChange 40\nIts text is no JSON.\nNobody knows what it was: ",
        "It brings none of them back",
        "it stays off until you turn it on with hive steer on.",
        "Type 4827 to confirm all of this",
    ] {
        assert!(flat(&errors).contains(&flat(says)), "{says}\n---\n{errors}");
    }
    assert!(
        output.contains("is recorded, as the event 01a1b016"),
        "{output}"
    );
    assert!(!output.contains("still held"), "{output}");
}

/// Nothing but the digits says yes, and no terminal means no question.
#[test]
fn without_the_digits_nothing_is_sent() {
    let lists = [list(1, &[row(17, Some("budget.set"))], 0)];
    for typed in ["\n", "yes\n", "4828\n", ""] {
        let (code, _, errors, sent) = Stand::new(&[typed], &lists, vec![took()]).runs();
        assert_eq!((code, sent), (Code::Failed, vec![]), "{typed:?}: {errors}");
        assert!(
            errors.contains("the digits of the question were not typed"),
            "{errors}"
        );
    }
    let mut script = Stand::new(&[DIGITS], &lists, vec![took()]);
    script.person.size = None;
    let (code, output, errors, sent) = script.runs();
    assert_eq!((code, sent), (Code::Failed, vec![]));
    assert!(
        output.contains("Change 17") && errors.contains(NO_TERMINAL),
        "{errors}"
    );
    assert!(!errors.contains("Type 4827"), "{errors}");
}

/// A row that is damaged while the person reads is told alone, and the ones that they read are counted, both where the
/// second reading finds it and where the daemon does.
#[test]
fn what_changed_is_told_alone_and_asked_about_with_the_rest() {
    let read: Vec<Value> = (1..=30)
        .map(|change| row(change, Some("session.ended")))
        .collect();
    let more = [read.clone(), vec![row(31, Some("steer.switched"))]].concat();
    let less = more[1..].to_vec();
    let (first, second, third) = (list(1, &read, 0), list(2, &more, 0), list(3, &less, 0));
    let conflict = || Commanded::Conflict(problem("command_conflict", "Another list."));
    let lists = [
        // The question, and the reading after it.
        first,
        second.clone(),
        // The reading after the second question, and that after the conflict.
        second,
        third.clone(),
        third,
        list(0, &[], 0),
    ];
    let stand = Stand::new(&[DIGITS, DIGITS, DIGITS], &lists, vec![conflict(), took()]);
    let (code, _, errors, sent) = stand.runs();
    assert_eq!(code, Code::Done, "{errors}");
    assert_eq!(sent, [json!(mark(2)), json!(mark(3))]);
    // What an event of a kind may have said stands once.
    let hint = may_have_said(&"session.ended".to_owned().try_into().expect("a kind"));
    assert_eq!(flat(&errors).matches(hint).count(), 1, "{errors}");
    let parts: Vec<&str> = errors.split(DIFFERS).collect();
    let [_, second, third] = parts[..] else {
        panic!("two changes: {errors}");
    };
    assert_eq!(errors.matches("\nChange 7\n").count(), 1, "{errors}");
    assert!(
        second.contains(&format!("{NEW}\n\nChange 31\n| steer.switched")),
        "{second}"
    );
    assert!(
        second.contains("30 other rows stand in it, as you read them above."),
        "{second}"
    );
    assert!(!second.contains(GONE), "{second}");
    assert!(
        third.contains(&format!("{GONE}\nChange 1\n")) && !third.contains(NEW),
        "{third}"
    );
    assert!(
        third.contains("30 other rows stand in it, as you read them above."),
        "{third}"
    );
}

/// Each question has digits of its own, so those of the one before say no yes to another list.
#[test]
fn each_question_draws_its_digits_anew() {
    let rows = [row(17, Some("budget.set")), row(18, Some("steer.switched"))];
    let (one, two) = (list(1, &rows[..1], 0), list(2, &rows, 0));
    for (second, code, sends) in [
        (DIGITS, Code::Failed, vec![]),
        ("4828\n", Code::Done, vec![json!(mark(2))]),
    ] {
        let lists = [one.clone(), two.clone(), two.clone(), list(0, &[], 0)];
        let mut stand = Stand::new(&[DIGITS, second], &lists, vec![took()]);
        stand.person.drawn.1 = 1;
        let (ends, _, errors, sent) = stand.runs();
        assert_eq!((ends, sent), (code, sends), "{second:?}: {errors}");
        assert_eq!(
            errors.matches("Type 4827 to confirm").count(),
            1,
            "{errors}"
        );
        assert_eq!(
            errors.matches("Type 4828 to confirm").count(),
            1,
            "{errors}"
        );
    }
}

/// A row that lost more of what no line shows changes the hash alone.
#[test]
fn a_row_that_lost_more_is_told_where_no_line_shows_it() {
    let rows = [row(17, None)];
    let lists = [
        list(1, &rows, 0),
        list(2, &rows, 0),
        list(2, &rows, 0),
        list(0, &[], 0),
    ];
    let (code, _, errors, sent) = Stand::new(&[DIGITS, DIGITS], &lists, vec![took()]).runs();
    assert_eq!((code, sent), (Code::Done, vec![json!(mark(2))]));
    let errors = flat(&errors);
    assert!(errors.contains(ONE_LOST_MORE), "{errors}");
}

/// A refusal ends the command with what the daemon says and what the person does then. It asks for no other digits: what
/// stands in the way takes them longer than an answer to a question.
#[test]
fn a_refusal_is_told_and_ends_the_command() {
    let why = "The daemon does not know which process runs the session of this test.";
    let refusal = || Commanded::Refused(problem("command_refused", why));
    let rows = [row(17, Some("budget.set"))];
    let lists = [list(1, &rows, 0)];
    let stand = Stand::new(&[DIGITS, DIGITS], &lists, vec![refusal(), took()]);
    let (code, output, errors, sent) = stand.runs();
    assert_eq!((code, sent), (Code::Failed, vec![json!(mark(1))]));
    assert_eq!(output, "");
    let (_, after) = errors
        .split_once("or press Enter to leave it: ")
        .expect("the question");
    assert_eq!(
        after,
        "\n\nNothing is accepted yet. The daemon says:\nThe daemon does not know which process runs the session of this test.\nRun hive db accept again once that is mended, in a terminal that no session\nstarted. The list stands as you read it.\n"
    );
}

/// The list was accepted in another window while the person read it, whole or in part. The command says that, and not that
/// nothing is accepted.
#[test]
fn what_was_accepted_in_another_window_is_said_to_be() {
    let rows = [row(17, None), row(40, Some("budget.set"))];
    let accepted = |mut list: Value, accepted: u64| {
        list["accepted"] = json!(accepted);
        list
    };
    let first = accepted(list(1, &rows, 0), 1);
    let none = accepted(list(0, &[], 0), 3);
    let conflict = || Commanded::Conflict(problem("command_conflict", "Another list."));
    for (lists, then, sends) in [
        (vec![first.clone(), none.clone()], vec![], 0),
        (
            vec![first.clone(), first.clone(), none],
            vec![conflict()],
            1,
        ),
    ] {
        let (code, output, errors, sent) = Stand::new(&[DIGITS], &lists, then).runs();
        assert_eq!((code, sent.len()), (Code::Done, sends), "{errors}");
        let output = flat(&output);
        assert!(
            output.contains("The events that you read were accepted meanwhile, from another window. There is nothing left to accept."),
            "{output}"
        );
        for not in [DIFFERS, GONE, "No row of those", "Nothing was accepted"] {
            assert!(!output.contains(not) && !errors.contains(not), "{not}");
        }
    }

    let left = accepted(list(2, &rows[1..], 0), 2);
    let (code, _, errors, sent) = Stand::new(&[DIGITS, "\n"], &[first, left], vec![]).runs();
    assert_eq!((code, sent), (Code::Failed, vec![]));
    let errors = flat(&errors);
    assert!(
        errors.contains(&format!("{MEANWHILE} {GONE} Change 17 ")),
        "{errors}"
    );
    assert!(!errors.contains(DIFFERS), "{errors}");
}

/// An answer of the person may be among what is lost, and then its item is open again and no rule answers it after the
/// word. So they read how many items are open before the digits, and which the first of them are.
#[test]
fn the_items_that_a_yes_leaves_to_the_person_are_said_before_the_digits() {
    use crate::cli::look::fake::{after, id, page};
    use hive_core::needs::NeedsYouId;
    let item = |number: u16, state: &str, question: Option<&str>| {
        let mut item = json!({
            "item": id::<NeedsYouId>(number), "number": number, "kind": {"kind": "question"},
            "question": format!("sha256:{}", "a".repeat(64)), "options": [], "recommended": null,
            "deadline": null, "raised_at": after(-4), "project": null, "run": null, "agent": null,
            "session": null, "state": state, "answer": null, "aside_until": null, "blocked": 0,
            "cold_at": null, "late_costs": null, "unpriced": false, "way": {"kind": "session"},
            "rule_takes": null,
        });
        if let Some(question) = question {
            item["said"] = json!({"question": {"text": question, "cut": false}, "options": [], "answer": null});
        }
        item
    };
    let lost = [list(1, &[row(17, None)], 0)];
    let read = |inbox: Option<Vec<Value>>, more: bool| {
        let mut stand = Stand::new(&["\n"], &lost, vec![]);
        stand.fake = match inbox {
            Some(items) => {
                let mut page = page(json!(items));
                page["next"] = if more { json!("store.9") } else { Value::Null };
                Fake::new().with("/v1/inbox", page)
            }
            None => Fake::new().refusing("/v1/inbox", 500, "internal"),
        };
        let (code, _, errors, sent) = stand.runs();
        assert_eq!((code, sent), (Code::Failed, vec![]), "{errors}");
        let (before, _) = errors.split_once("Type 4827").expect("a question");
        before.to_owned()
    };
    let none = read(Some(vec![item(1, "answered", None)]), false);
    assert!(!none.contains("inbox"), "{none}");
    let long = format!("Shall it go\n{}", "on and ".repeat(40));
    let one = read(
        Some(vec![item(3, "open", Some(&long)), item(4, "taken", None)]),
        false,
    );
    assert!(
        flat(&one).contains("1 item of the inbox is open, and a yes leaves it to you alone, since your answer may be among what is lost. No standing rule answers it any more: hive inbox shows it, and hive answer answers."),
        "{one}"
    );
    assert!(
        one.contains("\n| 3  question: Shall it go on and on and"),
        "{one}"
    );
    assert!(!one.contains(&"on and ".repeat(20)), "{one}");
    let many = |count: u16| (1..=count).map(|n| item(n, "open", None)).collect();
    for (count, more, are, others) in [
        (5, false, "5 items of the inbox are open", None),
        (
            6,
            false,
            "6 items of the inbox are open",
            Some("And 1 other."),
        ),
        (
            9,
            false,
            "9 items of the inbox are open",
            Some("And 4 others."),
        ),
        (
            9,
            true,
            "9 items of the inbox and more are open",
            Some("And 4 others, and more."),
        ),
    ] {
        let said = read(Some(many(count)), more);
        assert!(flat(&said).contains(are), "{said}");
        assert!(
            said.contains("\n| 5  question\n") && !said.contains("| 6  "),
            "{said}"
        );
        match others {
            Some(others) => assert!(said.contains(others), "{said}"),
            None => assert!(!said.contains("other."), "{said}"),
        }
    }
    let failed = read(None, false);
    assert!(
        flat(&failed).contains("The inbox could not be read now: hive inbox shows them."),
        "{failed}"
    );
    // While steer is off the daemon serves no inbox, and the items stand in it again once it is on.
    let mut installation = crate::cli::look::fake::installation("UTC");
    installation["serves"] = json!([]);
    let mut stand = Stand::new(&["\n"], &lost, vec![]);
    stand.fake = Fake::new().with("/v1/installation", installation);
    let (_, _, errors, _) = stand.runs();
    assert!(
        flat(&errors).contains("hive inbox shows these items once it is on."),
        "{errors}"
    );
    assert!(!stand.fake.asked().contains(&"/v1/inbox".to_owned()));
}

/// Each family of kinds that may hold a word of the person has words of its own, with the command that shows how it stands.
#[test]
fn each_kind_that_is_waited_for_says_what_may_be_lost_with_it() {
    for (kind, command) in [
        ("budget.set", "caps"),
        ("steer.switched", "hive steer on"),
        ("needs_you.answered", "hive inbox"),
        ("timer.cancelled", "hive jobs"),
        ("schedule.fired", "hive events --kind schedule"),
        ("template.confirmed", "hive events --kind template"),
        ("task.updated", "hive tasks"),
        ("workflow.step_finished", "hive events --kind workflow"),
    ] {
        let says = may_have_said(&kind.to_owned().try_into().expect("a kind"));
        assert!(says.contains(command), "{kind}: {says}");
        assert!(!says.starts_with("What it said is gone"), "{kind}: {says}");
    }
}

/// The list is read screen by screen, and no screen ends inside a sentence, whatever the height of the terminal.
#[test]
fn no_screen_of_the_list_ends_inside_a_sentence() {
    use crate::cli::steer::rules::ask::MORE;
    let rows: Vec<Value> = (1..=6)
        .map(|change| row(change, Some("budget.set")))
        .collect();
    let lists = [list(1, &rows, 2)];
    let whole = {
        let (_, _, errors, _) = Stand::new(&["\n"], &lists, vec![]).runs();
        errors
    };
    let last = |text: &str| {
        text.trim_end()
            .lines()
            .last()
            .unwrap_or_default()
            .to_owned()
    };
    for height in 16..=40 {
        let mut stand = Stand::new(&["\n"; 60], &lists, vec![]);
        stand.person.size = Some(Size {
            rows: height,
            ..SIZE
        });
        let (_, _, errors, _) = stand.runs();
        let screens: Vec<&str> = errors.split(MORE).collect();
        assert!(screens.len() > 1, "{height}: {errors}");
        assert_eq!(errors.replace(&format!("{MORE}\n"), ""), whole, "{height}");
        for screen in &screens[..screens.len() - 1] {
            let ends = last(screen);
            let is_whole = ends.starts_with("| ")
                || ends.ends_with(['.', ':', '-'])
                || ends.starts_with("Change ")
                || ends.to_uppercase() == ends
                || [
                    "hive daemon stop",
                    "keep them",
                    "hive.db",
                    "hive daemon start",
                ]
                .iter()
                .any(|step| ends.ends_with(step));
            assert!(is_whole, "{height}: {ends}");
        }
    }
}

/// A database of which a page is lost, and what the next start does with it.
fn broken(does: Does) -> Damaged {
    Damaged {
        problems: vec!["a page is lost".to_owned()],
        does,
    }
}

/// Where the next start tries to make a new database, whatever the daemon lists, the command says that and what the person does, as
/// `hive db check` does, and asks for no word, which would be written into the damaged one. A list in which nothing waits is no
/// reason to look at the database, and a large one is announced before the look.
#[test]
fn over_a_damaged_database_no_word_is_asked_before_the_start_that_tries_to_make_a_new_one() {
    let mut hidden = list(0, &[], 3);
    hidden["hidden"] = json!(3);
    let rows = [row(17, Some("budget.set"))];
    for list in [
        hidden,
        list(0, &[], 1),
        list(1, &rows, 0),
        list(1, &rows, 2),
    ] {
        for is_large in [false, true] {
            let mut stand = Stand::new(&[DIGITS], std::slice::from_ref(&list), vec![took()]);
            stand.person.damaged = Some(Ok(Does::MakesAnew));
            stand.person.is_large = is_large;
            let (code, output, errors, sent) = stand.runs();
            assert_eq!((code, sent), (Code::Failed, vec![]), "{output}{errors}");
            let damaged = broken(Does::MakesAnew);
            let says = format!("{}. {}.", damaged.says(), capital(&damaged.advice()));
            assert!(flat(&output).ends_with(&says), "{output}");
            assert!(output.contains("\n\nThat start may make none"), "{output}");
            let looks = if is_large {
                format!("hive db accept: {LOOKS}\n")
            } else {
                String::new()
            };
            let after = format!("{looks}hive db accept: {AFTER_THE_START}\n");
            assert_eq!(errors, after);
            assert!(!output.contains("WHAT YOUR YES DOES"), "{output}");
        }
    }
    let mut stand = Stand::new(&[], &[list(0, &[], 0)], vec![]);
    stand.person.damaged = Some(Ok(Does::MakesAnew));
    let (code, output, errors, _) = stand.runs();
    assert_eq!((code, errors.as_str()), (Code::Done, ""), "{output}");
}

/// No new database is made where a start fell back or refuses this one, and nobody knows it where the database cannot be looked at.
/// There the command says so first and then asks as over a whole one: the same list, the same question, and the word is sent. Else
/// the asking would never end. Of a reason of the moment it names the start that tries again before a backup, and says that Hive may
/// ask once more.
#[test]
fn where_no_new_database_is_made_the_word_is_asked_as_ever() {
    let rows = [row(17, Some("budget.set"))];
    let lists = [list(1, &rows, 0), list(1, &rows, 0), list(0, &[], 0)];
    let why = |for_now| Why {
        reason: "it lacks a row".to_owned(),
        for_now,
    };
    let mut whole = Stand::new(&[DIGITS], &lists, vec![took()]);
    let (code, output, asks, word) = whole.runs();
    assert_eq!((code, word.len()), (Code::Done, 1), "{output}{asks}");
    let of = |does| format!("{}. {WAY_BACK} {}.", broken(does).says(), takes_back());
    const FOR_NOW: &str = "Do what the reason names, and then run hive daemon restart. Take a backup from before the damage back only where that does not help, since a backup costs each event that came after it. Your word ends the asking until then, and mends nothing. Hive may ask for some of it again once a new one is made.";
    let for_now = |does| format!("{}. {FOR_NOW} {}.", broken(does).says(), takes_back());
    for (damaged, first) in [
        (Ok(Does::GoesOn(why(false))), of(Does::GoesOn(why(false)))),
        (Ok(Does::Refuses(why(false))), of(Does::Refuses(why(false)))),
        (
            Ok(Does::GoesOn(why(true))),
            for_now(Does::GoesOn(why(true))),
        ),
        (
            Ok(Does::Refuses(why(true))),
            for_now(Does::Refuses(why(true))),
        ),
        (
            Err("the disk gives no page"),
            format!("{NO_LOOK} The disk gives no page."),
        ),
    ] {
        whole = Stand::new(&[DIGITS], &lists, vec![took()]);
        whole.person.damaged = Some(damaged);
        let (code, output, errors, sent) = whole.runs();
        assert_eq!((code, &sent), (Code::Done, &word), "{output}{errors}");
        assert_eq!(flat(&errors), format!("{first} {}", flat(&asks)));
    }
}

/// The rows beyond the list wait for the backup, and the command says how to take it back. A start may name one that the
/// daemon found while it ran, so it is named once behind the backup, with the case in which it helps no more.
#[test]
fn what_no_list_names_wants_the_backup() {
    let (code, output, _, sent) = Stand::new(&[], &[list(0, &[], 3)], vec![]).runs();
    assert_eq!((code, sent), (Code::Failed, vec![]));
    for says in [
        "The log lost 3 events that may have been a stop",
        "3 events are lost that the list does not name, since it ends after 1,000 or the log no longer says where they stood. Nobody can accept these",
        "An answer that you gave after the backup is not in it either: the item is open again",
        "1. Stop the daemon with hive daemon stop 2. Move hive.db and the files hive.db-wal and hive.db-shm that may lie beside it out of the home and keep them 3. Copy the backup into the home under the name hive.db 4. Run hive daemon start What came",
        "Look at hive inbox at once. One start may help without a backup: where the daemon has not started since Hive first said this, run hive daemon restart once. It looks at each row once more, and the list may name some of them after that. Where it still does not, no further start does, and the backup is the only way.",
    ] {
        assert!(flat(&output).contains(says), "{says}: {output}");
    }
    assert_eq!(output.matches("hive daemon restart").count(), 1, "{output}");
    assert!(!output.contains("WHAT YOUR YES DOES"), "{output}");
    let (_, output, _, _) = Stand::new(&[], &[list(0, &[], 1)], vec![]).runs();
    let one = "1 event is lost that the list does not name, since it ends after 1,000 or the log no longer says where the event stood. Nobody can accept it, so Hive goes on asking until a backup from before the damage is back. THE WAY BACK TO A BACKUP";
    assert!(flat(&output).contains(one), "{output}");
    assert!(
        flat(&output).contains("the list may name the event after that"),
        "{output}"
    );
    assert!(!flat(&output).contains("so much"), "{output}");
    // Over a damaged database the steps stand there once.
    let mut stand = Stand::new(&[], &[list(0, &[], 1)], vec![]);
    stand.person.damaged = Some(Ok(Does::GoesOn(Why {
        reason: "it lacks a row".to_owned(),
        for_now: false,
    })));
    let (_, output, _, _) = stand.runs();
    assert!(flat(&output).contains(WAY_BACK), "{output}");
    assert_eq!(
        flat(&output).matches("home under the name hive.db").count(),
        1,
        "{output}"
    );

    let lists = [
        list(1, &[row(17, None)], 3),
        list(1, &[row(17, None)], 3),
        list(0, &[], 3),
    ];
    let (code, output, errors, _) = Stand::new(&[DIGITS], &lists, vec![took()]).runs();
    assert_eq!(code, Code::Done, "{errors}");
    assert!(
        output.contains("3 events are still held: the list does not name them"),
        "{output}"
    );
}

/// What a damaged index hides is in the log, so the command names the start that makes the index anew. It names a backup
/// for the others alone.
#[test]
fn what_a_damaged_index_hides_needs_no_backup() {
    let hidden = |mut list: Value, hidden: u64| {
        list["hidden"] = json!(hidden);
        list
    };
    let (code, output, _, sent) = Stand::new(&[], &[hidden(list(0, &[], 3), 3)], vec![]).runs();
    assert_eq!((code, sent), (Code::Failed, vec![]));
    for says in [
        "A damaged index hides 3 events that may have been a stop",
        "3 events are only hidden by a damaged index. Nothing of that is lost",
        "Run hive daemon restart, which makes the index anew. Until then Hive goes on asking.",
        "Where that start cannot make it anew, it says why, and nothing waits for the index any more. No backup is needed for it.",
    ] {
        assert!(flat(&output).contains(says), "{says}: {output}");
    }
    for not in ["The log lost", "hive daemon stop", "hive.db-"] {
        assert!(!flat(&output).contains(not), "{not}: {output}");
    }

    let both = hidden(list(1, &[row(17, None)], 3), 1);
    let (_, _, errors, _) = Stand::new(&["\n"], &[both], vec![]).runs();
    for says in [
        "The log lost 3 events and a damaged index hides 1 event that may have been a stop",
        "1 event is only hidden by a damaged index.",
        "2 events are lost that the list does not name",
        "No start makes that index anew while events are lost that nobody can accept",
        "hive daemon stop",
        "WHAT YOUR YES DOES",
    ] {
        assert!(flat(&errors).contains(says), "{says}: {errors}");
    }
    assert!(!errors.contains("It lets Hive make"), "{errors}");

    // Beside a row that waits for the word, the word lets Hive make the index anew.
    let beside = hidden(list(1, &[row(17, None)], 1), 1);
    let (_, _, errors, _) = Stand::new(&["\n"], &[beside], vec![]).runs();
    for says in [
        "No start makes that index anew while what you read above waits for your word. After your yes Hive makes it anew.",
        "It lets Hive make the index anew from the log, at once.",
    ] {
        assert!(flat(&errors).contains(says), "{says}: {errors}");
    }
    assert!(!errors.contains("hive daemon stop"), "{errors}");
}

/// An index that does not agree with the log is what a loss of power leaves, and mostly nothing is lost with it. So the
/// words say first that every event is served, call nothing lost, and name no backup. Before the digits they say that the
/// daemon takes up nothing while it makes the index anew.
#[test]
fn an_index_that_does_not_agree_is_told_calmly_and_its_yes_makes_it_anew() {
    const KINDS: &str = "the index of the kinds does not agree with the log";
    const RUNS: &str = "SQLite refuses a page of the index of the runs";
    let with = |mut list: Value, indexes: &[(&str, &str)]| {
        let of = |(index, why): &(&str, &str)| json!({ "index": index, "why": why });
        list["indexes"] = indexes.iter().map(of).collect();
        list["held"] = json!(list["held"].as_u64().expect("a number") + indexes.len() as u64);
        list["shown"] = json!(mark(1));
        list
    };
    let one = with(list(1, &[], 0), &[("kinds", KINDS)]);
    let lists = [one.clone(), one, list(0, &[], 0)];
    let (code, output, errors, sent) = Stand::new(&[DIGITS], &lists, vec![took()]).runs();
    assert_eq!((code, sent), (Code::Done, vec![json!(mark(1))]), "{errors}");
    let said = flat(&errors);
    for says in [
        "Every event that the log holds is served. But an index of Hive's store does not agree with the log",
        "The index of the kinds does not agree with the log.",
        "WHAT YOUR YES DOES It lets Hive make the index anew from the log, at once.",
        "The daemon takes up nothing until that is done.",
        "or where an index differs from the log in another way.",
    ] {
        assert!(said.contains(says), "{says}: {said}");
    }
    for not in [
        "The log lost",
        "It brings none of them back",
        "BACKUP",
        "hidden",
    ] {
        assert!(!said.contains(not), "{not}: {said}");
    }
    assert!(output.contains("Hive makes the index anew now"), "{output}");

    // An index of a later daemon has a name that this command does not know. The person reads the words of the daemon, and
    // their yes covers it by the hash.
    const LATER: &str = "the index of the accounts holds an entry that no event of the log has";
    let one = with(list(1, &[], 0), &[("accounts", LATER)]);
    let lists = [one.clone(), one.clone(), list(0, &[], 0)];
    let (code, _, errors, sent) = Stand::new(&[DIGITS], &lists, vec![took()]).runs();
    assert_eq!((code, sent), (Code::Done, vec![json!(mark(1))]), "{errors}");
    let says = "The index of the accounts holds an entry that no event of the log has.";
    assert!(flat(&errors).contains(says), "{errors}");
    let mut other = with(list(1, &[], 0), &[("kinds", KINDS)]);
    other["shown"] = json!(mark(2));
    let (_, _, errors, _) = Stand::new(&[DIGITS, "\n"], &[one, other], vec![]).runs();
    let says = "An index that this hive does not know: the index of the accounts holds an entry that no event of the log has";
    assert!(flat(&errors).contains(says), "{errors}");

    // Beside a lost row, and with a second index while the person reads.
    let rows = [row(17, None)];
    let first = with(list(1, &rows, 0), &[("kinds", KINDS)]);
    let mut second = with(list(1, &rows, 0), &[("kinds", KINDS), ("runs", RUNS)]);
    second["shown"] = json!(mark(2));
    let mut third = second.clone();
    third["shown"] = json!(mark(3));
    let mut last = list(3, &rows, 0);
    last["shown"] = json!(mark(4));
    let lists = [first, second, third, last];
    let digits = [DIGITS, DIGITS, DIGITS, "\n"];
    let (_, _, errors, sent) = Stand::new(&digits, &lists, vec![]).runs();
    assert_eq!(sent, Vec::<Value>::new());
    let said = flat(&errors);
    for says in [
        "The log lost 1 event that may have been a stop",
        "THIS IS NEW, OR LOST MORE SQLite refuses a page of the index of the runs. 2 others stand in it, as you read them above.",
        ONE_DIFFERS_MORE,
        "THESE STAND IN IT NO MORE AS YOU READ THEM The index of the kinds The index of the runs 1 other row stands in it, as you read it above.",
        "It lets Hive make each of these indexes anew",
    ] {
        assert!(said.contains(says), "{says}: {said}");
    }
}

/// Where nothing waits, nothing is asked. A daemon that does not serve the word is said to be one.
#[test]
fn nothing_is_asked_where_nothing_waits_or_nothing_serves_it() {
    let mut none = list(0, &[], 0);
    none["accepted"] = json!(2);
    let (code, output, _, _) = Stand::new(&[], &[none], vec![]).runs();
    assert_eq!(code, Code::Done);
    assert!(
        flat(&output).contains("no event that waits for your word"),
        "{output}"
    );
    assert!(
        flat(&output).contains("2 events are lost, of which"),
        "{output}"
    );

    let mut old = Stand::new(&[], &[], vec![]);
    old.fake = Fake::new().refusing(LIST, 501, "not_built");
    let (code, _, errors, _) = old.runs();
    assert_eq!(code, Code::Version, "{errors}");
    assert!(errors.contains(NOT_YET), "{errors}");
}

/// Where no answer came, the word may stand.
#[test]
fn a_word_without_an_answer_may_stand() {
    let lists = [list(1, &[row(17, None)], 0)];
    let (code, _, errors, sent) = Stand::new(&[DIGITS], &lists, vec![]).runs();
    assert_ne!(code, Code::Done);
    assert_eq!(sent.len(), 1);
    assert!(errors.contains(MAY_STAND), "{errors}");
}
