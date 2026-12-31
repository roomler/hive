//! `hive steer rules`: what it shows and asks before anything is confirmed, what it sends, and what
//! it says of what became of it, against a daemon of a unit test and against the mock of the kit.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hive_api::contract::inbox::DeclaredRules;
use hive_core::clock::{Entropy, NoEntropy};
use hive_core::id::RANDOM_BYTES;
use hive_testkit::runner::home::Home;
use serde_json::{Value, json};

use super::{EVENT, nothing, problem};
use crate::cli::answer::terminal::{Size, Terminal};
use crate::cli::client::{Answered, Api, Client, Commanded};
use crate::cli::code::Code;
use crate::cli::events::testing::{mock, ran};
use crate::cli::look::fake::{Fake, one};
use crate::cli::out::{Out, Style};
use crate::cli::steer::rules::ask::{Asking, MORE, Not, question};
use crate::cli::steer::rules::{
    ANEW, CHANGED, DIFFERS, GONE, Here, MAY_STAND, NO_MORE, NOT_NAMED, NOT_YET, REFUSED, UNREAD,
    WHOLE, act, digits_of,
};
use crate::cli::steer::session::Daemon;
use crate::cli::words::{Asked, Call, engine};

/// The example of the mock, as the daemon of the tests gives it.
const EXAMPLE: &str =
    include_str!("../../../../../hive-testkit/src/mock_api/examples/inbox.rules.declared.json");

pub(super) const DECLARED: &str = "/v1/inbox/rules/declared";

/// The declared rules of the example.
pub(super) fn declared() -> Value {
    let example: Value = serde_json::from_str(EXAMPLE).expect("the example reads");
    example["answer"]["body"]["item"].clone()
}

/// The same rules, once the person confirmed something.
fn confirmed() -> Value {
    let mut item = declared();
    item["confirmed"] = json!({"event": EVENT, "at": "2030-01-07T08:00:00.000Z", "rules": hash()});
    item
}

/// The hash of the rules of the example.
fn hash() -> String {
    declared()["declared"].as_str().expect("a hash").to_owned()
}

/// A daemon that gives `items` one after the other, the last one again and again, and answers every
/// command with `then`.
struct Stub {
    fake: Fake,
    items: RefCell<VecDeque<Value>>,
    then: fn() -> io::Result<Commanded>,
    sent: RefCell<Vec<(String, Value)>>,
    /// A member of the answer beside the rules.
    beside: Option<&'static str>,
}

impl Stub {
    fn new(items: impl IntoIterator<Item = Value>, then: fn() -> io::Result<Commanded>) -> Self {
        Self {
            fake: Fake::new(),
            items: RefCell::new(items.into_iter().collect()),
            then,
            sent: RefCell::default(),
            beside: None,
        }
    }
}

impl Api for Stub {
    fn get(&self, target: &str) -> io::Result<Answered> {
        let mut items = self.items.borrow_mut();
        if target != DECLARED || items.is_empty() {
            return self.fake.get(target);
        }
        let item = if items.len() > 1 {
            items.pop_front()
        } else {
            items.front().cloned()
        };
        let mut answer = one(item.expect("an item"));
        if let Some(beside) = self.beside {
            answer[beside] = json!("a later revision");
        }
        Ok(Answered {
            status: 200,
            body: answer.to_string().into_bytes(),
        })
    }
}

impl Daemon for Stub {
    fn command(&self, target: &str, body: &[u8]) -> io::Result<Commanded> {
        let body = serde_json::from_slice(body).expect("a body of JSON");
        self.sent.borrow_mut().push((target.to_owned(), body));
        (self.then)()
    }
}

/// The random bytes of a test, and the digits that they give.
struct Drawn([u8; RANDOM_BYTES]);

impl Entropy for Drawn {
    fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
        Ok(self.0)
    }
}

const DRAWN: Drawn = Drawn([0, 0, 18, 219, 9, 9, 9, 9, 9, 9]);
const DIGITS: &str = "4827";

/// A terminal of a test and the person at it.
struct Desk {
    /// Whether the standard input is one, and whether the standard error is.
    answers: bool,
    shows: bool,
    size: Cell<Option<Size>>,
    /// Its size from the second question for it on.
    later: Option<Size>,
    /// Its size once everything was typed, where that is another one.
    answered: Option<Size>,
    drops: bool,
    /// What was typed and not read yet.
    typed: RefCell<VecDeque<u8>>,
    /// What the person types at each question, once it stands.
    types: RefCell<VecDeque<&'static str>>,
}

/// A terminal on which the whole example fits one screen.
const LARGE: Size = Size {
    columns: 100,
    rows: 200,
};

impl Desk {
    fn new(size: Size, types: &[&'static str]) -> Self {
        Self {
            answers: true,
            shows: true,
            size: Cell::new(Some(size)),
            later: Some(size),
            answered: None,
            drops: true,
            typed: RefCell::default(),
            types: RefCell::new(types.iter().copied().collect()),
        }
    }

    /// No terminal: a script whose input holds `input`.
    fn script(input: &'static str) -> Self {
        Self {
            answers: false,
            shows: false,
            size: Cell::new(None),
            later: None,
            drops: false,
            ..Self::new(LARGE, &[input])
        }
    }
}

impl Terminal for Desk {
    fn answers(&self) -> bool {
        self.answers
    }

    fn shows(&self) -> bool {
        self.shows
    }

    fn size(&self) -> Option<Size> {
        if self.answered.is_some() && self.types.borrow().is_empty() {
            return self.answered;
        }
        self.size.replace(self.later)
    }

    fn drop_typed(&self) -> io::Result<()> {
        if !self.drops {
            return Err(io::ErrorKind::Unsupported.into());
        }
        self.typed.borrow_mut().clear();
        Ok(())
    }
}

impl Read for &Desk {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut typed = self.typed.borrow_mut();
        if typed.is_empty() {
            typed.extend(self.types.borrow_mut().pop_front().unwrap_or("").bytes());
        }
        typed.read(buffer)
    }
}

/// The standard error of a test, which does not take a text that holds `breaks_at`.
#[derive(Default)]
struct Errors {
    text: Vec<u8>,
    breaks_at: Option<&'static str>,
}

impl Write for Errors {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let text = String::from_utf8_lossy(bytes);
        if self.breaks_at.is_some_and(|breaks| text.contains(breaks)) {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        self.text.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Runs `hive steer rules <words>` at `desk` against `daemon`: its code, its output and its errors.
fn at(desk: &Desk, daemon: &dyn Daemon, words: &[&str]) -> (Code, String, String) {
    of_home("home", desk, daemon, words, Errors::default(), &DRAWN)
}

/// [`at`], for the Hive of `home`, with the standard error `errors` and the digits of `entropy`.
fn of_home(
    home: &str,
    desk: &Desk,
    daemon: &dyn Daemon,
    words: &[&str],
    mut errors: Errors,
    entropy: &dyn Entropy,
) -> (Code, String, String) {
    let words = [&["steer", "rules"], words].concat();
    let Ok(Asked::Run(_, parsed)) = engine::read(crate::cli::COMMANDS, &words) else {
        panic!("hive {} reads", words.join(" "));
    };
    let mut output = Vec::new();
    let here = Here {
        terminal: desk,
        entropy,
        default_home: Some(PathBuf::from("home")),
    };
    let mut out = Out::new(&mut output, Style::PLAIN);
    let code = act(
        &mut Call {
            home: Path::new(home),
            parsed: &parsed,
            look: None,
            out: &mut out,
            errors: &mut errors,
            input: &mut &*desk,
        },
        daemon,
        &here,
    );
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).expect("a text");
    (code, text(output), text(errors.text))
}

fn took() -> io::Result<Commanded> {
    let accepted = json!({"command": EVENT, "event": EVENT, "cursor": "store.7"});
    Ok(Commanded::Accepted(
        serde_json::from_value(accepted).expect("an answer that took a command"),
    ))
}

#[test]
fn the_rules_are_shown_with_their_hash_and_nothing_is_sent() {
    let stub = Stub::new([declared()], took);
    let (code, output, errors) = at(&Desk::script(""), &stub, &[]);
    assert_eq!((code, errors.as_str()), (Code::Done, ""));
    assert!(stub.sent.borrow().is_empty());
    for said in [
        "Nobody has confirmed any standing rules.\n",
        "\nRule 1\n| tests\nNOT IN FORCE: it is new, and nobody has confirmed it.\n",
        "\n| cargo test*\n",
        "\nWHAT A YES DOES\n",
        "\nTo confirm all of this as it stands: hive steer rules --confirm\n",
        "\nFor a script, which is not asked, the command that names what you read here:\n",
    ] {
        assert!(output.contains(said), "{said}\nis not in\n{output}");
    }
    let last = format!("hive steer rules --confirm --hash {} --seen none", hash());
    assert_eq!(output.lines().last(), Some(last.as_str()));
    assert!(
        output.lines().all(|line| line.len() <= 80 || line == last),
        "a line is wider than 80 columns: {output}"
    );
    // What was confirmed last is named by its event.
    let since = Stub::new([confirmed()], took);
    let (_, shown, _) = at(&Desk::script(""), &since, &[]);
    let last = format!(
        "hive steer rules --confirm --hash {} --seen {EVENT}",
        hash()
    );
    assert_eq!(shown.lines().last(), Some(last.as_str()));
    let (code, output, _) = at(&Desk::script(""), &stub, &["--json"]);
    assert_eq!(code, Code::Done);
    let printed: Value = serde_json::from_str(&output).expect("JSON");
    assert_eq!(printed["item"], declared());
}

#[test]
fn the_digits_of_the_question_confirm_what_was_shown() {
    let stub = Stub::new([declared()], took);
    let (code, output, errors) = at(&Desk::new(LARGE, &["4827\n"]), &stub, &["--confirm"]);
    assert_eq!(code, Code::Done, "{errors}");
    assert!(
        errors.contains("\nWHAT A YES DOES\n")
            && errors.ends_with(&format!("{}\n", question(DIGITS))),
        "{errors}"
    );
    assert!(
        output.contains(&format!("recorded as the event {EVENT}.")),
        "{output}"
    );
    assert_eq!(
        *stub.sent.borrow(),
        [(
            "/v1/inbox/rules/confirm".to_owned(),
            json!({"rules": hash(), "seen": null})
        )]
    );
}

/// The list of the folders says how far a rule answers below them, where the rules are shown and before the
/// question.
#[test]
fn the_reach_of_a_rule_below_a_folder_stands_with_the_folders_and_before_the_question() {
    const BELOW: &str = "THE PROJECTS, in which alone a rule answers Where a rule answers in a listed folder, it covers everything below it, but not a folder that is listed with another project. It covers a project down there that Hive has not read yet as well: once the project file there goes, the rule answers in it. Hive reads a project when a session first starts in it. Project";
    let stub = Stub::new([declared()], took);
    let (_, shown, _) = at(&Desk::script(""), &stub, &[]);
    let (code, _, asked) = at(&Desk::new(LARGE, &["4827\n"]), &stub, &["--confirm"]);
    assert_eq!(code, Code::Done, "{asked}");
    for said in [shown, asked] {
        let line = said.split_whitespace().collect::<Vec<_>>().join(" ");
        let at = line.find(BELOW).expect("the sentence");
        assert!(at < line.find("Its folder:").expect("a folder"), "{said}");
        assert!(
            at < line.find("WHAT A YES DOES").expect("the last lines"),
            "{said}"
        );
    }
}

#[test]
fn nothing_but_the_digits_confirms() {
    let long: &'static str = format!("{DIGITS}{}\n", " ".repeat(300)).leak();
    for types in [
        "y\n",
        "yes\n",
        "\n",
        "",
        "4827",
        "48\n",
        "4828\n",
        "48270\n",
        "\u{1b}[200~4827\n",
        long,
    ] {
        let stub = Stub::new([declared()], took);
        let (code, output, errors) = at(&Desk::new(LARGE, &[types]), &stub, &["--confirm"]);
        assert_eq!((code, output.as_str()), (Code::Failed, ""), "{types:?}");
        assert!(stub.sent.borrow().is_empty(), "{types:?} confirms");
        assert!(
            errors.ends_with("the digits of the question were not typed.\n"),
            "{errors}"
        );
    }
}

/// What lay in the terminal before the question stood answers nothing, not even the digits, and every
/// screen is gone on from.
#[test]
fn the_rules_are_read_to_their_end_and_nothing_that_was_typed_before_counts() {
    let small = Size {
        columns: 60,
        rows: 20,
    };
    let desk = Desk::new(small, &["\n"; 40]);
    desk.typed.borrow_mut().extend("4827\n4827\n".bytes());
    let stub = Stub::new([declared()], took);
    let (code, _, errors) = at(&desk, &stub, &["--confirm"]);
    assert_eq!(code, Code::Failed);
    assert!(stub.sent.borrow().is_empty());
    assert!(errors.matches(MORE).count() >= 3, "{errors}");
    for screen in errors.split(MORE) {
        // The end of the line of the question before stands first.
        assert!(screen.lines().count() <= small.rows + 1, "{screen}");
    }
    let stub = Stub::new([declared()], took);
    // The digits pass no screen, though every question after them would be answered with Enter.
    let desk = Desk::new(small, &[&["\n", "4827\n"][..], &["\n"; 40]].concat());
    let (code, _, errors) = at(&desk, &stub, &["--confirm"]);
    assert_eq!(code, Code::Failed);
    assert_eq!(errors.matches(MORE).count(), 2, "{errors}");
    assert!(
        errors.ends_with("the rules were not read to their end.\n"),
        "{errors}"
    );
    assert!(stub.sent.borrow().is_empty());
}

#[test]
fn a_script_confirms_only_what_it_names_both_parts_of() {
    let stub = Stub::new([declared()], took);
    let (code, _, errors) = at(&Desk::script("4827\n"), &stub, &["--confirm"]);
    assert_eq!(code, Code::Failed);
    assert!(errors.contains("no terminal is here to ask on"), "{errors}");
    let other = format!("sha256:{}", "1".repeat(64));
    let words = ["--confirm", "--hash", &other, "--seen", "none"];
    let (code, _, errors) = at(&Desk::script(""), &stub, &words);
    assert_eq!(code, Code::Failed);
    assert!(
        errors.contains(&format!("have another hash, {}.\n", hash())),
        "{errors}"
    );
    let hash = hash();
    for (words, said) in [
        (
            &["--confirm", "--hash", "4827", "--seen", "none"][..],
            "--hash takes sha256:",
        ),
        (
            &["--confirm", "--hash", &hash, "--seen", "yesterday"],
            "--seen takes the id of an event, or none",
        ),
        (&["--hash", &hash, "--seen", "none"], "go with --confirm"),
        // A hash that a script kept would confirm again what the person took out since.
        (
            &["--confirm", "--hash", &hash],
            "--seen has to name the confirmation that stood then",
        ),
        (&["--confirm", "--seen", "none"], "--seen goes with --hash"),
    ] {
        let (code, _, errors) = at(&Desk::script(""), &stub, words);
        assert_eq!(code, Code::Words, "{errors}");
        assert!(errors.contains(said), "{said}: {errors}");
    }
    // The person confirmed since, or took a confirmation back by another one: the hash is the same.
    let since = Stub::new([confirmed()], took);
    let words = ["--confirm", "--hash", &hash, "--seen", "none"];
    let (code, _, errors) = at(&Desk::script(""), &since, &words);
    assert_eq!(code, Code::Failed);
    assert!(
        errors.contains(&format!("another one than you name, {EVENT}.")),
        "{errors}"
    );
    assert!(stub.sent.borrow().is_empty() && since.sent.borrow().is_empty());
    let words = ["--confirm", "--hash", &hash, "--seen", EVENT];
    let (code, _, errors) = at(&Desk::script(""), &since, &words);
    assert_eq!(code, Code::Done, "{errors}");
    assert_eq!(
        since.sent.borrow()[0].1,
        json!({"rules": hash, "seen": EVENT})
    );
    let words = ["--confirm", "--hash", &hash, "--seen", "none"];
    let (code, _, errors) = at(&Desk::script(""), &stub, &words);
    assert_eq!(code, Code::Done, "{errors}");
    assert!(
        errors.contains("| cargo test*\n"),
        "what is confirmed is shown: {errors}"
    );
    assert_eq!(stub.sent.borrow().len(), 1);
}

#[test]
fn a_terminal_that_does_not_show_the_whole_confirms_nothing() {
    let narrow = Size {
        columns: 39,
        rows: 60,
    };
    let low = Size {
        columns: 100,
        rows: 7,
    };
    let mut unseen = Desk::new(LARGE, &["4827\n"]);
    unseen.shows = false;
    let mut piped = Desk::new(LARGE, &["4827\n"]);
    piped.answers = false;
    let mut unknown = Desk::new(LARGE, &["4827\n"]);
    unknown.size = Cell::new(None);
    let mut keeps = Desk::new(LARGE, &["4827\n"]);
    keeps.drops = false;
    let mut typed = Desk::new(LARGE, &["4827\n"]);
    typed.answered = Some(Size {
        columns: 90,
        rows: 200,
    });
    let becomes = |columns, rows| {
        let mut desk = Desk::new(LARGE, &["4827\n"]);
        desk.later = Some(Size { columns, rows });
        desk
    };
    for (desk, said) in [
        (Desk::new(narrow, &["4827\n"]), "smaller than 40 columns"),
        (Desk::new(low, &["4827\n"]), "smaller than 40 columns"),
        // The digits are asked for on the one and typed on the other.
        (unseen, "no terminal is here to ask on"),
        (piped, "no terminal is here to ask on"),
        (unknown, "does not say how large it is"),
        (keeps, "does not drop what was typed"),
        (becomes(90, 200), "changed its size"),
        (becomes(100, 7), "changed its size"),
        // It changes as the digits are typed, so the question no longer stands where it was read.
        (typed, "changed its size"),
    ] {
        let stub = Stub::new([declared()], took);
        let (code, _, errors) = at(&desk, &stub, &["--confirm"]);
        assert_eq!(code, Code::Failed);
        assert!(errors.contains(said), "{said}: {errors}");
        assert!(stub.sent.borrow().is_empty(), "{said}");
    }
}

/// What was not shown is not confirmed, by the hash neither.
#[test]
fn nothing_is_sent_for_an_answer_that_this_build_does_not_show_whole() {
    let changed = |place: &str, value: Value| {
        let mut item = declared();
        *item.pointer_mut(place).expect("a place") = value;
        item
    };
    let mut later = declared();
    later["rules"][0]["says"]["until"] = json!("2031-01-01");
    let mut earlier = declared();
    earlier.as_object_mut().expect("an answer").remove("falls");
    for (item, said) in [
        (changed("/version", json!(3)), "it is too old for them"),
        (later, "that this build does not know"),
        (earlier, "leaves out something that this build has to show"),
        (
            changed("/rules/0/says/does/patterns/0", json!("*")),
            "is not that of the rules shown here",
        ),
        (
            changed("/refused", json!({"kind": "not_passed"})),
            "The rules cannot be confirmed as they stand",
        ),
    ] {
        let hash = hash();
        for words in [
            &["--confirm"][..],
            &["--confirm", "--hash", &hash, "--seen", "none"],
        ] {
            let stub = Stub::new([item.clone()], took);
            let (code, _, errors) = at(&Desk::new(LARGE, &["4827\n"]), &stub, words);
            assert_eq!(code, Code::Failed, "{errors}");
            assert!(errors.contains(said), "{said}: {errors}");
            assert!(!errors.contains("Type "), "{errors}");
            assert!(stub.sent.borrow().is_empty(), "{said}");
        }
    }
}

/// A conflict shows how the rules stand now, and sends nothing for them.
#[test]
fn a_conflict_shows_the_new_rules_and_sends_nothing_by_itself() {
    let mut now = declared();
    now["rules"][0]["says"]["does"]["patterns"][0] = json!("cargo publish*");
    let stub = Stub::new([declared(), declared(), now], || {
        Ok(Commanded::Conflict(problem("command_conflict")))
    });
    let (code, output, errors) = at(
        &Desk::new(LARGE, &["4827\n", "4827\n"]),
        &stub,
        &["--confirm"],
    );
    assert_eq!((code, output.as_str()), (Code::Failed, ""));
    let asked = errors.find("Type 4827").expect("the question");
    let new = errors.find("| cargo publish*").expect("the new rules");
    assert!(asked < new, "{errors}");
    assert!(
        errors.ends_with(&format!("hive steer rules: {CHANGED}\n")),
        "{errors}"
    );
    assert_eq!(stub.sent.borrow().len(), 1);
}

/// The daemon refuses a sender that is a session and rules that cannot be confirmed any more with one code.
/// The rules tell the two apart.
#[test]
fn a_refusal_is_said_as_that_of_the_sender_only_where_the_rules_can_be_confirmed() {
    let mut unread = declared();
    unread["refused"] = json!({"kind": "unread", "files": ["/srv/hive/inbox.toml"]});
    unread["declared"] = Value::Null;
    let stub = Stub::new([declared(), declared(), unread], || {
        Ok(Commanded::Refused(problem("command_refused")))
    });
    let (code, _, errors) = at(&Desk::new(LARGE, &["4827\n"]), &stub, &["--confirm"]);
    assert_eq!(code, Code::Failed);
    assert!(errors.contains("\n| /srv/hive/inbox.toml\n"), "{errors}");
    assert!(
        errors.ends_with(&format!("hive steer rules: {NO_MORE}\n")),
        "{errors}"
    );
}

/// Where the rules are not read again, or not shown, neither of the two reasons is given.
#[test]
fn a_refusal_whose_reason_cannot_be_told_is_said_as_neither() {
    let mut unread = declared();
    unread["refused"] = json!({"kind": "unread", "files": ["/srv/hive/other.toml"]});
    unread["declared"] = Value::Null;
    for (then, breaks_at) in [(Value::Null, None), (unread, Some("/srv/hive/other.toml"))] {
        let stub = Stub::new([declared(), declared(), then], || {
            Ok(Commanded::Refused(problem("command_refused")))
        });
        let errors = Errors {
            breaks_at,
            ..Errors::default()
        };
        let desk = Desk::new(LARGE, &["4827\n"]);
        let (code, _, errors) = of_home("home", &desk, &stub, &["--confirm"], errors, &DRAWN);
        assert_eq!(code, Code::Failed);
        assert!(
            errors.ends_with("hive steer rules: Nothing was confirmed.\n"),
            "{errors}"
        );
    }
}

/// A member beside the rules may say something of them, and nobody saw it.
#[test]
fn nothing_is_sent_for_an_answer_with_a_member_that_this_build_does_not_know() {
    let mut stub = Stub::new([declared()], took);
    stub.beside = Some("until");
    let hash = hash();
    for words in [
        &["--confirm"][..],
        &["--confirm", "--hash", &hash, "--seen", "none"],
    ] {
        let (code, _, errors) = at(&Desk::new(LARGE, &["4827\n"]), &stub, words);
        assert_eq!(code, Code::Failed, "{errors}");
        assert!(errors.contains("that this build does not know"), "{errors}");
    }
    assert!(stub.sent.borrow().is_empty());
}

/// A question that nobody could read, and digits that nobody drew, confirm nothing.
#[test]
fn nothing_is_sent_where_the_rules_were_not_written_or_no_digits_were_drawn() {
    /// A system that gives no random bytes.
    struct Dry;
    impl Entropy for Dry {
        fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
            Err(NoEntropy)
        }
    }
    let hash = hash();
    let script = ["--confirm", "--hash", &hash, "--seen", "none"];
    let stub = Stub::new([declared()], took);
    for words in [&["--confirm"][..], &script] {
        let errors = Errors {
            breaks_at: Some("WHAT A YES DOES"),
            ..Errors::default()
        };
        let desk = Desk::new(LARGE, &["4827\n"]);
        let (code, _, errors) = of_home("home", &desk, &stub, words, errors, &DRAWN);
        assert_eq!(code, Code::Failed);
        assert!(
            errors.ends_with("the rules could not be shown.\n"),
            "{errors}"
        );
    }
    let desk = Desk::new(LARGE, &["0000\n"]);
    let (code, _, errors) = of_home(
        "home",
        &desk,
        &stub,
        &["--confirm"],
        Errors::default(),
        &Dry,
    );
    assert_eq!(code, Code::Failed);
    assert!(errors.contains("gives no random digits"), "{errors}");
    assert!(stub.sent.borrow().is_empty());
}

/// The rules of another Hive than the person's own are said to be, right before the question.
#[test]
fn another_home_than_the_default_one_is_named_before_the_question() {
    let stub = Stub::new([declared()], took);
    let named = "This is the Hive of another home than your default one:\n| other\n";
    let desk = Desk::new(LARGE, &["4827\n"]);
    let errors = Errors::default();
    let (_, _, errors) = of_home("other", &desk, &stub, &["--confirm"], errors, &DRAWN);
    assert!(
        errors.contains(&format!("{named}{}", question(DIGITS))),
        "{errors}"
    );
    let (_, _, errors) = at(&Desk::new(LARGE, &["4827\n"]), &stub, &["--confirm"]);
    assert!(!errors.contains("another home"), "{errors}");
}

/// The rules, where a project went that was confirmed with the folders `gone`.
fn taken_out(gone: &[&str]) -> Value {
    let mut item = confirmed();
    let mut was = item["projects"][0]["says"].clone();
    was["project"] = json!("019af463-8f9b-700a-8203-04050607080a");
    was["path"] = json!("gone");
    was["parent"] = Value::Null;
    was["others"] = json!([]);
    was["folders"] = (gone.iter())
        .map(|at| json!({"node": null, "folder": at, "stands": true, "repository": null}))
        .collect();
    item["gone_projects"] = json!([{"was": was, "claimed_by": null, "not_loaded": null}]);
    item
}

/// Each folder stands before the question with the project that it leaves and the one whose rules answer in it
/// from the yes on, also where the rules are shown alone.
#[test]
fn where_each_folder_goes_stands_before_the_question() {
    let mut item = taken_out(&["/srv/gone", "/srv/till"]);
    let from = json!({"project": "019af463-8f9b-700a-8203-04050607080a", "path": "gone"});
    let books = &item["projects"][0]["says"];
    let to = json!({"project": books["project"], "path": books["path"]});
    let goes = format!(
        "It GIVES these folders to another project, whose rules answer in them from then on, also in one that is gone now once it is made again: | /srv/gone They were confirmed with this project, which they leave: | gone The rules of this project answer in them from then on: | {} It takes these folders out of what was confirmed, and as things stand now no rule answers in them after that: | /srv/till They were confirmed with this project, which they leave: | gone ",
        to["path"].as_str().expect("a path")
    );
    item["falls"] = json!([
        {"folder": "/srv/gone", "from": from, "to": to},
        {"folder": "/srv/till", "from": from, "to": null},
    ]);
    let stub = Stub::new([item], took);
    let (_, shown, _) = at(&Desk::script(""), &stub, &[]);
    let (code, _, asked) = at(&Desk::new(LARGE, &["4827\n"]), &stub, &["--confirm"]);
    assert_eq!(code, Code::Done, "{asked}");
    let (before, _) = asked.split_once(&question(DIGITS)).expect("the question");
    for said in [shown.as_str(), before] {
        let line = said.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(line.contains(&goes), "{goes}\nis not in\n{said}");
    }
    assert!(
        before.contains("By a yes what you confirmed of 2 folders ends"),
        "{before}"
    );
}

/// The hash of the rules is the same where a folder falls to another project. The command reads once more before it
/// sends, shows what differs and then all of it, and asks again. What it sends names the folders as they were read.
#[test]
fn what_changed_while_the_question_stood_is_shown_and_asked_about_again() {
    let mut item = taken_out(&["/srv/gone"]);
    let books = &item["projects"][0]["says"];
    let to = json!({"project": books["project"], "path": books["path"]});
    let from = json!({"project": "019af463-8f9b-700a-8203-04050607080a", "path": "gone"});
    item["falls"] = json!([{"folder": "/srv/gone", "from": from, "to": null}]);
    let mut later = item.clone();
    later["falls"][0]["to"] = to;
    assert_eq!(item["declared"], later["declared"]);
    let items = || [item.clone(), later.clone()];

    let stub = Stub::new(items(), took);
    let desk = Desk::new(LARGE, &["4827\n", "\n"]);
    let (code, _, errors) = at(&desk, &stub, &["--confirm"]);
    assert_eq!(code, Code::Failed, "{errors}");
    assert!(stub.sent.borrow().is_empty(), "the yes was to the old ones");
    let errors = errors.split_whitespace().collect::<Vec<_>>().join(" ");
    let (old, new) = errors.split_once(DIFFERS).expect("what differs");
    assert!(old.contains("no rule answers in them after that") && !old.contains("GIVES"));
    let heads = [
        ANEW,
        "GIVES",
        GONE,
        "no rule answers in them",
        WHOLE,
        "THE RULES",
        "GIVES",
    ];
    let mut rest = new;
    for head in heads {
        rest = (rest.split_once(head))
            .unwrap_or_else(|| panic!("{head}: {new}"))
            .1;
    }
    assert!(rest.contains("By a yes what you confirmed of one folder ends"));
    assert!(
        !new.split(WHOLE)
            .next()
            .expect("a part")
            .contains("THE RULES"),
        "{new}"
    );
    assert_eq!(errors.matches(question(DIGITS).trim_end()).count(), 2);

    // The second question is of the new ones, and its digits confirm them.
    let stub = Stub::new(items(), took);
    let desk = Desk::new(LARGE, &["4827\n", "4827\n"]);
    let (code, _, errors) = at(&desk, &stub, &["--confirm"]);
    assert_eq!(code, Code::Done, "{errors}");
    let sent = stub.sent.borrow();
    let read: DeclaredRules = serde_json::from_value(later.clone()).expect("an answer");
    let falls = read.confirmation().and_then(|command| command.falls);
    assert!(falls.is_some());
    assert_eq!((sent.len(), &sent[0].1["falls"]), (1, &json!(falls)));
}

/// The two names of a script do not say where a folder goes, so it is sent to a terminal, also where the folder goes to
/// no project or the daemon does not say to which.
#[test]
fn a_script_confirms_nothing_where_a_folder_falls() {
    let mut item = taken_out(&["/srv/gone"]);
    let hash = item["declared"].as_str().expect("a hash").to_owned();
    let seen = item["confirmed"]["event"]
        .as_str()
        .unwrap_or("none")
        .to_owned();
    let unsaid = item.clone();
    let from = json!({"project": "019af463-8f9b-700a-8203-04050607080a", "path": "gone"});
    item["falls"] = json!([{"folder": "/srv/gone", "from": from, "to": null}]);
    for item in [item, unsaid] {
        let stub = Stub::new([item], took);
        let words = ["--confirm", "--hash", &hash, "--seen", &seen];
        let (code, _, errors) = at(&Desk::script(""), &stub, &words);
        assert_eq!(code, Code::Failed, "{errors}");
        assert!(errors.contains("| /srv/gone\n"), "it is shown: {errors}");
        assert!(
            errors.ends_with(&format!("Nothing was confirmed. {NOT_NAMED}\n")),
            "{errors}"
        );
        assert!(stub.sent.borrow().is_empty());
        let (_, shown, _) = at(&Desk::script(""), &stub, &[]);
        assert!(
            !shown.contains("--confirm --hash"),
            "no command is offered: {shown}"
        );
        let shown = shown.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(shown.contains(NOT_NAMED), "{shown}");
    }
}

/// Where no script confirms the rules, the command does not send the person to one that it does not print.
#[test]
fn without_a_terminal_no_command_is_named_that_is_not_printed() {
    let falls = taken_out(&["/srv/gone"]);
    for (item, printed) in [(declared(), true), (falls, false)] {
        let desk = Desk::script("4827\n");
        let (code, _, errors) = at(&desk, &Stub::new([item.clone()], took), &["--confirm"]);
        assert_eq!(code, Code::Failed);
        assert_eq!(errors.contains("the whole command"), printed, "{errors}");
        let (_, shown, _) = at(&Desk::script(""), &Stub::new([item], took), &[]);
        assert_eq!(shown.contains("--confirm --hash"), printed, "{shown}");
    }
}

/// The hash of the rules does not say that a file from elsewhere claims a project no more, and a rule answers there
/// from then on. The digits of the first question do not answer the second.
#[test]
fn a_claim_that_goes_while_the_question_stands_is_read_and_asked_about_with_other_digits() {
    use std::sync::atomic::{AtomicU8, Ordering};
    struct Turns(AtomicU8);
    impl Entropy for Turns {
        fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
            let turn = self.0.fetch_add(1, Ordering::Relaxed) + 1;
            Ok([0, 0, 0, turn, 9, 9, 9, 9, 9, 9])
        }
    }
    let mut claimed = declared();
    claimed["projects"][0]["claimed_by"] = json!("/srv/work/elsewhere/.hive/project.toml");
    for (types, code) in [
        (["0001\n", "0001\n"], Code::Failed),
        (["0001\n", "0002\n"], Code::Done),
    ] {
        let stub = Stub::new([claimed.clone(), declared()], took);
        let desk = Desk::new(LARGE, &types);
        let turns = Turns(AtomicU8::new(0));
        let (ended, _, errors) = of_home(
            "home",
            &desk,
            &stub,
            &["--confirm"],
            Errors::default(),
            &turns,
        );
        assert_eq!(ended, code, "{errors}");
        assert!(errors.contains(DIFFERS), "{errors}");
        assert_eq!(stub.sent.borrow().len(), usize::from(code == Code::Done));
    }
}

/// Rules that cannot be confirmed any more, or not be read, once the digits are typed are not sent.
#[test]
fn nothing_is_sent_where_the_second_reading_gives_nothing_to_confirm() {
    let mut unread = declared();
    unread["refused"] = json!({"kind": "unread", "files": ["/srv/hive/other.toml"]});
    unread["declared"] = Value::Null;
    for (then, said) in [
        (unread, "The rules cannot be confirmed as they stand"),
        (Value::Null, UNREAD),
    ] {
        let stub = Stub::new([declared(), then], took);
        let desk = Desk::new(LARGE, &["4827\n", "4827\n"]);
        let (code, _, errors) = at(&desk, &stub, &["--confirm"]);
        assert_ne!(code, Code::Done, "{errors}");
        assert!(errors.contains(said), "{errors}");
        assert!(stub.sent.borrow().is_empty(), "{said}");
    }
}

/// A text of a file stands whole, however many rows it takes: what was cut off nobody read.
#[test]
fn a_long_text_of_a_file_is_shown_to_its_end() {
    let long: String = (0..1500).map(|n| format!("/{n}")).collect();
    let stub = Stub::new([taken_out(&[&long])], took);
    let (_, shown, _) = at(&Desk::script(""), &stub, &[]);
    let desk = Desk::new(LARGE, &["\n"; 50]);
    let (_, _, asked) = at(&desk, &stub, &["--confirm"]);
    for said in [shown, asked.replace(MORE, "")] {
        let unmarked = |row: &str| {
            let row = row.strip_prefix("| ").or_else(|| row.strip_prefix(": "));
            row.unwrap_or_default().to_owned()
        };
        let whole: String = said.lines().map(unmarked).collect();
        assert!(whole.contains(&long), "{said}");
    }
}

/// The question counts the folders of which a yes ends what was confirmed, and says nothing of none. The
/// count stands on the screen of the question, whatever its height.
#[test]
fn the_folders_that_a_yes_takes_out_are_counted_on_the_screen_of_the_question() {
    for (gone, says) in [
        (&[] as &[&str], None),
        (&["/srv/gone"], Some(("one folder", "There"))),
        (
            &["/srv/gone", "/srv/till"],
            Some(("2 folders", "In at least one of them")),
        ),
    ] {
        for rows in 8..=60 {
            let size = Size { columns: 40, rows };
            let stub = Stub::new([taken_out(gone)], took);
            let (_, _, errors) = at(&Desk::new(size, &["\n"; 200]), &stub, &["--confirm"]);
            let (shown, _) = errors.split_once(&question(DIGITS)).expect("the question");
            let last = shown.rsplit(MORE).next().unwrap_or_default();
            let last = last.split_whitespace().collect::<Vec<_>>().join(" ");
            assert_eq!(
                shown.matches("By a yes ").count(),
                usize::from(says.is_some())
            );
            if let Some((folders, there)) = says {
                let says = format!(
                    "By a yes what you confirmed of {folders} ends, as you read. {there} a rule may then answer for you what was kept from it until now."
                );
                assert!(last.ends_with(&says), "{rows} rows: {last}");
            }
            let taken: usize = (shown
                .rsplit(MORE)
                .next()
                .unwrap_or_default()
                .trim_start_matches('\n')
                .lines())
            .map(|line| line.chars().count() / size.columns + 1)
            .sum();
            assert!(
                taken + question(DIGITS).len() / size.columns < rows,
                "{rows} rows: {shown}"
            );
        }
    }
}

/// After a conflict the rules are said to stand above only where they do.
#[test]
fn rules_that_could_not_be_shown_after_a_conflict_are_not_said_to_stand_above() {
    let mut now = declared();
    now["rules"][0]["says"]["does"]["patterns"][0] = json!("cargo publish*");
    for (then, breaks_at) in [(now, Some("cargo publish*")), (Value::Null, None)] {
        let stub = Stub::new([declared(), declared(), then], || {
            Ok(Commanded::Conflict(problem("command_conflict")))
        });
        let errors = Errors {
            breaks_at,
            ..Errors::default()
        };
        let desk = Desk::new(LARGE, &["4827\n"]);
        let (code, _, errors) = of_home("home", &desk, &stub, &["--confirm"], errors, &DRAWN);
        assert_eq!(code, Code::Failed);
        assert!(
            errors.ends_with("changed since they were read. hive steer rules shows them.\n"),
            "{errors}"
        );
    }
}

/// Whatever the height, the last lines of the rules and the whole question stand on one screen.
#[test]
fn no_screen_is_higher_than_the_terminal() {
    for rows in 8..=40 {
        let size = Size { columns: 40, rows };
        let stub = Stub::new([declared()], took);
        let (code, _, errors) = at(&Desk::new(size, &["\n"; 200]), &stub, &["--confirm"]);
        assert_eq!(code, Code::Failed);
        let (shown, _) = errors.split_once("Type 4827").expect("the question");
        for (n, screen) in format!("{shown}{}", question(DIGITS))
            .split(MORE)
            .enumerate()
        {
            // The end of the line of the question before stands first.
            let screen = if n == 0 { screen } else { &screen[1..] };
            let last = n == errors.matches(MORE).count();
            let taken: usize = (screen.lines())
                .map(|line| line.chars().count() / size.columns + 1)
                .sum();
            assert!(taken + usize::from(!last) <= rows, "{rows} rows: {screen}");
        }
    }
}

/// Hive says each sentence on one screen, whatever the height, and nothing of the text is lost or stands twice for it. The rows
/// of one that no screen holds stand on more than one.
#[test]
fn a_screen_ends_between_two_sentences() {
    let asks = |parts: &[String], rows: usize| {
        let columns = 40;
        let desk = Desk::new(Size { columns, rows }, &["\n"; 200]);
        let mut errors = Vec::new();
        let mut asking = Asking {
            errors: &mut errors,
            input: &mut std::io::repeat(b'\n'),
            terminal: &desk,
        };
        let not = asking.confirms_parts(parts, "", DIGITS, columns);
        assert_eq!(not, Err(Not::Digits), "{rows} rows");
        let errors = String::from_utf8(errors).expect("text");
        let shown = errors.strip_suffix(&format!("{}\n", question(DIGITS)));
        shown.expect("the question").to_owned()
    };
    let sentence = |n: usize, rows: usize| -> String {
        (0..rows).map(|row| format!("{n}: row {row}\n")).collect()
    };
    let parts: Vec<String> = (0..30)
        .map(|n| match n % 4 {
            3 => "\n".to_owned(),
            rows => sentence(n, rows + 1),
        })
        .collect();
    let between = format!("{MORE}\n");
    for rows in 8..=40 {
        let shown = asks(&parts, rows);
        assert_eq!(shown.replace(&between, ""), parts.concat(), "{rows} rows");
        let mut ends = Vec::new();
        for part in &parts {
            ends.push(ends.last().copied().unwrap_or(0) + part.len());
        }
        let mut read = 0;
        for screen in shown.split(&between) {
            assert!(screen.lines().count() < rows, "{rows} rows: {screen}");
            read += screen.len();
            assert!(ends.contains(&read), "{rows} rows: {screen}");
        }
        assert_eq!(
            shown.contains(MORE),
            parts.concat().lines().count() + 2 > rows
        );
    }
    // Twelve rows have no room on a screen of eight, and what comes before them stays on the first screen.
    let shown = asks(&[sentence(0, 2), sentence(1, 12), sentence(2, 1)], 8);
    let whole = [sentence(0, 2), sentence(1, 12), sentence(2, 1)].concat();
    assert_eq!(shown.replace(&between, ""), whole);
    let counts: Vec<usize> = (shown.split(&between))
        .map(|one| one.lines().count())
        .collect();
    assert_eq!(counts, [7, 7, 1], "{shown}");
}

/// What stands beside the question stands whole on its screen, also where it is higher than the terminal: no question for the
/// next screen comes inside it.
#[test]
fn what_stands_beside_the_question_is_not_broken_whatever_its_height() {
    let (columns, rows) = (40, 8);
    let sentence = "It is read first.\n";
    let beside: String = (0..12).map(|row| format!("beside {row}\n")).collect();
    let desk = Desk::new(Size { columns, rows }, &["\n"; 40]);
    let mut errors = Vec::new();
    let mut asking = Asking {
        errors: &mut errors,
        input: &mut std::io::repeat(b'\n'),
        terminal: &desk,
    };
    let not = asking.confirms_parts(&[sentence], &beside, DIGITS, columns);
    assert_eq!(not, Err(Not::Digits));
    assert_eq!(
        String::from_utf8(errors).expect("text"),
        format!("{sentence}{MORE}\n{beside}{}\n", question(DIGITS))
    );
}

/// The command asks so: no sentence of Hive's own goes on behind the question for the next screen.
#[test]
fn the_rules_are_asked_with_each_sentence_on_one_screen() {
    let mut between = 0;
    for rows in 12..=40 {
        let desk = Desk::new(Size { rows, ..LARGE }, &["\n"; 200]);
        let (code, _, errors) = at(&desk, &Stub::new([declared()], took), &["--confirm"]);
        assert_eq!(code, Code::Failed);
        let screens: Vec<&str> = errors.split(&format!("{MORE}\n")).collect();
        for two in screens.windows(2) {
            let last = two[0].lines().last().expect("a row");
            let next = two[1].lines().next().expect("a row");
            // A row with which a sentence goes on begins with a small letter somewhere among so many heights.
            assert!(
                last.is_empty()
                    || last.ends_with(['.', ':'])
                    || !next.starts_with(char::is_lowercase),
                "{rows} rows: {last:?} ends a screen, and {next:?} begins one"
            );
            between += 1;
        }
    }
    assert!(between > 29, "{between} screens end before another");
}

/// A terminal that got lower as the rules are read gets lower screens.
#[test]
fn each_screen_is_made_for_the_height_that_the_terminal_has_then() {
    let mut desk = Desk::new(LARGE, &["\n"; 60]);
    desk.later = Some(Size {
        columns: 100,
        rows: 10,
    });
    let stub = Stub::new([declared()], took);
    let (code, _, errors) = at(&desk, &stub, &["--confirm"]);
    assert_eq!(code, Code::Failed);
    assert!(errors.matches(MORE).count() >= 5, "{errors}");
    // The end of the line of the question before stands first.
    assert!(
        errors
            .split(MORE)
            .all(|screen| screen.lines().count() <= 11),
        "{errors}"
    );
}

#[test]
fn every_other_answer_is_said_as_what_it_is() {
    type Answers = fn() -> io::Result<Commanded>;
    let cases: [(Answers, Code, &str); 4] = [
        (
            || Ok(Commanded::Refused(problem("command_refused"))),
            Code::Failed,
            REFUSED,
        ),
        (
            || {
                Ok(Commanded::Other(Answered {
                    status: 501,
                    body: serde_json::to_vec(&problem("not_built")).expect("a problem writes"),
                }))
            },
            Code::Version,
            NOT_YET,
        ),
        (
            || {
                Ok(Commanded::Other(Answered {
                    status: 500,
                    body: serde_json::to_vec(&problem("internal")).expect("a problem writes"),
                }))
            },
            Code::Failed,
            MAY_STAND,
        ),
        (|| Err(nothing()), Code::NoDaemon, MAY_STAND),
    ];
    for (then, code, said) in cases {
        let stub = Stub::new([declared()], then);
        let (got, output, errors) = at(&Desk::new(LARGE, &["4827\n"]), &stub, &["--confirm"]);
        assert_eq!((got, output.as_str()), (code, ""), "{errors}");
        assert!(
            errors.ends_with(&format!("hive steer rules: {said}\n")),
            "{errors}"
        );
    }
}

#[test]
fn a_daemon_that_does_not_serve_the_rules_is_said_to_be_one() {
    for (status, error) in [(501, "not_built"), (404, "not_found")] {
        let mut stub = Stub::new([], took);
        stub.fake = Fake::new().refusing(DECLARED, status, error);
        for words in [&[][..], &["--confirm"]] {
            let (code, output, errors) = at(&Desk::new(LARGE, &["4827\n"]), &stub, words);
            assert_eq!((code, output.as_str()), (Code::Version, ""));
            assert_eq!(errors, format!("hive steer rules: {NOT_YET}\n"));
        }
        assert!(stub.sent.borrow().is_empty());
    }
}

#[test]
fn the_digits_are_four_and_come_from_what_was_drawn() {
    assert_eq!(digits_of(DRAWN.0), DIGITS);
    assert_eq!(digits_of([0; RANDOM_BYTES]), "0000");
    assert_eq!(digits_of([0, 0, 0, 42, 1, 1, 1, 1, 1, 1]), "0042");
    assert_ne!(digits_of([1, 0, 0, 0, 0, 0, 0, 0, 0, 0]), "0000");
}

/// Over the socket, against the mock: the whole way of a person and of a script.
#[test]
fn the_mock_takes_the_confirmation_of_a_person_and_of_a_script() {
    let home = Home::new("steer-rules").expect("a home");
    let _api = mock("seed", home.folder());
    let client = Client::find(home.folder()).expect("the mock is found");
    let (code, output, errors) = at(&Desk::new(LARGE, &["4827\n"]), &client, &["--confirm"]);
    assert_eq!(code, Code::Done, "{errors}");
    assert!(
        output.starts_with("The standing rules are confirmed"),
        "{output}"
    );
    let (code, shown, errors) = ran(&["steer", "rules"], home.folder());
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    let last = shown.lines().last().expect("the command of a script");
    let words: Vec<&str> = last.split(' ').skip(1).collect();
    let (code, output, errors) = ran(&words, home.folder());
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert!(
        output.starts_with("The standing rules are confirmed"),
        "{output}"
    );
}
