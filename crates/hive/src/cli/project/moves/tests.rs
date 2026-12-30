//! `hive project moves`: what it shows and asks before anything is confirmed, what it sends, and what it says
//! of what became of it, against a daemon of a unit test.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io::{self, Read};
use std::path::Path;

use hive_core::clock::NoEntropy;
use hive_core::id::RANDOM_BYTES;
use serde_json::json;

use super::*;
use crate::cli::client::{Answered, Api};
use crate::cli::look::fake::{AT, Fake};
use crate::cli::look::starts;
use crate::cli::out::{Out, Style};
use crate::cli::words::{Asked, engine};

/// The command of the answers of the tests.
const COMMAND: &str = "019af463-8f9b-7009-8203-040506070809";
const CLIENTS: &str = "019af463-8f9b-7001-8203-040506070809";
const SHOP: &str = "019af463-8f9b-7002-8203-040506070809";
const DOCS: &str = "019af463-8f9b-7003-8203-040506070809";
const SHOP_FILE: &str = "/srv/work/shop/.hive/project.toml";

/// An entry with its hash.
fn entry(project: &str, path: &str, now: Value, files: Value) -> Value {
    let entry = json!({
        "project": project,
        "kept": {"path": path, "above": [{
            "project": CLIENTS, "path": "clients", "declared": true,
            "pins": [{
                "rule": "reviews", "tier": "max", "harness": "claude-code",
                "matches": {"role": "reviewer", "kind": "review", "paths": ["src/**"]},
                "ladder": ["deep"],
            }],
        }]},
        "now": now,
        "files": files,
        "shown": format!("sha256:{}", "0".repeat(64)),
    });
    let mut read: ProjectMove = serde_json::from_value(entry).expect("an entry");
    read.shown = read.reference();
    serde_json::to_value(read).expect("an entry")
}

/// The shop, which a session took out of its place.
fn moved() -> Value {
    entry(
        SHOP,
        "clients/shop",
        json!({"kind": "moved", "place": {"path": "shop", "above": []}}),
        json!([{"file": SHOP_FILE, "project": SHOP, "path": "shop"}]),
    )
}

/// The docs, whose file went.
fn gone() -> Value {
    gone_with(json!([{"file": "/srv/work/docs/.hive/project.toml", "project": null, "path": null}]))
}

/// The docs, of which the file in `files` is what Hive knows.
fn gone_with(files: Value) -> Value {
    entry(DOCS, "clients/docs", json!({"kind": "gone"}), files)
}

/// The docs, whose files do not agree.
fn open() -> Value {
    let files =
        json!([{"file": "/srv/work/docs/.hive/project.toml", "project": SHOP, "path": "manuals"}]);
    entry(DOCS, "clients/docs", json!({"kind": "open"}), files)
}

/// The shop, which keeps its place by one file, while each of `others` names the lab.
fn left(now: Value, others: &[&str]) -> Value {
    let mut files = vec![json!({"file": SHOP_FILE, "project": SHOP, "path": "clients/shop"})];
    let others = others.iter().enumerate();
    files.extend(others.map(|(at, path)| {
        let file = format!("/srv/work/tree-{at}/.hive/project.toml");
        json!({"file": file, "project": DOCS, "path": path})
    }));
    entry(SHOP, "clients/shop", now, json!(files))
}

/// A place at the top, or below the clients without their pins.
fn at_place(path: &str) -> Value {
    let above = if path.contains('/') {
        json!([{"project": CLIENTS, "path": "clients", "declared": true, "pins": []}])
    } else {
        json!([])
    };
    json!({"kind": "moved", "place": {"path": path, "above": above}})
}

fn hash(entry: &Value) -> &str {
    entry["shown"].as_str().expect("a hash")
}

/// A daemon where `items` wait, which answers each command with the next of `then`.
struct Stub {
    fake: Fake,
    then: RefCell<VecDeque<io::Result<Commanded>>>,
    sent: RefCell<Vec<(String, Value)>>,
}

impl Stub {
    fn new(items: &[Value], then: impl IntoIterator<Item = io::Result<Commanded>>) -> Self {
        Self {
            fake: Fake::new().with(MOVES, json!({"at": AT, "items": items})),
            then: RefCell::new(then.into_iter().collect()),
            sent: RefCell::default(),
        }
    }

    /// What was sent, each to the one path.
    fn sent(&self) -> Vec<Value> {
        let sent = self.sent.borrow();
        assert!(sent.iter().all(|(path, _)| path == MOVES));
        sent.iter().map(|(_, body)| body.clone()).collect()
    }
}

impl Api for Stub {
    fn get(&self, target: &str) -> io::Result<Answered> {
        self.fake.get(target)
    }
}

impl Daemon for Stub {
    fn command(&self, target: &str, body: &[u8]) -> io::Result<Commanded> {
        let body = serde_json::from_slice(body).expect("a body of JSON");
        self.sent.borrow_mut().push((target.to_owned(), body));
        (self.then.borrow_mut().pop_front()).expect("an answer of the test")
    }
}

/// The answer that took the confirmation of `project`, which stands at `path` from then on.
#[expect(clippy::unnecessary_wraps, reason = "it is an answer of the stub")]
fn took(project: &str, path: Option<&str>) -> io::Result<Commanded> {
    let body = json!({"command": COMMAND, "project": project, "path": path});
    Ok(Commanded::Other(Answered {
        status: 202,
        body: body.to_string().into_bytes(),
    }))
}

fn problem(error: &str) -> hive_api::contract::error::Problem {
    let problem =
        json!({"error": error, "message": "said by the test", "parameter": null, "cursor": null});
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
    /// Its size once everything was typed.
    later: Option<Size>,
    drops: bool,
    typed: RefCell<VecDeque<u8>>,
    /// What the person types at each question, once it stands.
    types: RefCell<VecDeque<&'static str>>,
    asked: Cell<usize>,
}

const LARGE: Size = Size {
    columns: 100,
    rows: 200,
};

impl Desk {
    fn new(size: Option<Size>, types: &[&'static str]) -> Self {
        Self {
            size,
            later: size,
            drops: true,
            typed: RefCell::default(),
            types: RefCell::new(types.iter().copied().collect()),
            asked: Cell::new(0),
        }
    }

    fn typing(types: &[&'static str]) -> Self {
        Self::new(Some(LARGE), types)
    }

    fn script() -> Self {
        Self::new(None, &[DIGITS])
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
        if self.types.borrow().is_empty() {
            self.later
        } else {
            self.size
        }
    }

    fn drop_typed(&self) -> io::Result<()> {
        if !self.drops {
            return Err(io::ErrorKind::Unsupported.into());
        }
        self.typed.borrow_mut().clear();
        self.asked.set(self.asked.get() + 1);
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

/// Runs `hive project moves <words>` at `desk` against `daemon`: its code, its output and its errors.
fn at(desk: &Desk, daemon: &dyn Daemon, words: &[&str]) -> (Code, String, String) {
    let words = [&["project", "moves"], words].concat();
    let Ok(Asked::Run(_, parsed)) = engine::read(crate::cli::COMMANDS, &words) else {
        panic!("hive {} reads", words.join(" "));
    };
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let here = Here {
        terminal: desk,
        entropy: &Drawn,
        default_home: Some(PathBuf::from("home")),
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
fn the_projects_are_shown_whole_and_nothing_is_sent() {
    let (one, other, unfit) = (moved(), gone(), open());
    let stub = Stub::new(&[one.clone(), other.clone(), unfit], []);
    let (code, output, errors) = at(&Desk::script(), &stub, &[]);
    assert_eq!((code, errors.as_str()), (Code::Done, ""));
    let command = |entry: &Value| {
        let name = entry["project"].as_str().expect("an id");
        (name.to_owned(), hash(entry).to_owned())
    };
    let ((shop, of_shop), (docs, of_docs)) = (command(&one), command(&other));
    holds(
        &output,
        &[
            "Project 1\n| clients/shop\n",
            "IT MOVED.",
            "THE PLACE THAT IT HAD\n| clients/shop\nBelow the project\n| clients\n",
            "Its pin\n| reviews\nasks for the tier max, then deep after a failed check\n",
            "on the harness\n| claude-code\n",
            "of the role\n| reviewer\n",
            "of the kind\n| review\n",
            "fits one of\n| src/**\n",
            "THE PLACE THAT THE FILES GIVE IT NOW\n| shop\nIt stands below no other project.\n",
            "THESE PINS HOLD NO MORE for its work:\n| reviews\n",
            &format!("THE FILES\n| {SHOP_FILE}\ndeclares the project, at\n| shop\n"),
            &shop,
            "Project 2\n| clients/docs\n",
            "NO FILE THAT HIVE READS NOW DECLARES IT: it is gone, or",
            "is not there or does not load now.\n",
            &docs,
            "Project 3\n",
            "ITS FILES DO NOT AGREE",
            "declares another one now",
        ],
    );
    let joined = output.replace("\n: ", "").replace("\n| ", " ");
    for hash in [of_shop, of_docs] {
        assert_eq!(joined.matches(&hash).count(), 1, "{joined}");
    }
    assert_eq!(output.matches("--shown").count(), 2, "{output}");
    assert!(output.lines().all(|line| line.len() <= 80), "{output}");
    assert_eq!(stub.sent(), Vec::<Value>::new());

    // One of them alone, by its path and by its id.
    for name in ["clients/docs", DOCS] {
        let (_, output, _) = at(&Desk::script(), &stub, &[name]);
        holds(&output, &["Project 1\n| clients/docs\n"]);
        assert!(!output.contains("clients/shop"), "{output}");
    }
    let (code, _, errors) = at(&Desk::script(), &stub, &["lab"]);
    assert_eq!(code, Code::NotThere, "{errors}");
    let (code, output, _) = at(&Desk::script(), &stub, &["--json"]);
    assert_eq!(code, Code::Done);
    let printed: Value = serde_json::from_str(&output).expect("JSON");
    assert_eq!(printed["items"][0], one);
    let (code, output, _) = at(&Desk::script(), &Stub::new(&[], []), &[]);
    assert_eq!((code, output.trim_end()), (Code::Done, NONE));
}

/// What becomes of the work of a project that is gone hangs on what stands in its folders now.
#[test]
fn a_project_that_is_gone_says_what_places_the_work_in_its_folders() {
    const PLAIN: &str = "as in any folder without a project file";
    const ANOTHER: &str = "as of that one";
    let another =
        json!([{"file": "/srv/work/docs/.hive/project.toml", "project": SHOP, "path": "manuals"}]);
    let none = "No file that Hive knows declared it last.";
    for (entry, says, says_not) in [
        (gone(), [PLAIN, "THE FILES"], [ANOTHER, none]),
        (gone_with(another), [ANOTHER, "THE FILES"], [PLAIN, none]),
        (gone_with(json!([])), [PLAIN, none], [ANOTHER, "| /srv"]),
    ] {
        let (_, output, _) = at(&Desk::script(), &Stub::new(&[entry], []), &[]);
        let joined = output.replace('\n', " ");
        holds(&joined, &says);
        holds(&joined, &["starts no more work until it ends"]);
        for one in says_not {
            assert!(!joined.contains(one), "{one} in {joined}");
        }
    }
}

/// A checkout of a project names another one, and the project keeps its place by another file. The person reads that,
/// before their word and after it, and never that the project moved: also where the other one has the same path, where
/// a file of the home gives it its place and not the checkout that took its id, and where a project above it is
/// declared by no file.
#[test]
fn a_checkout_that_names_another_project_is_not_said_to_be_a_project_that_moved() {
    const NAMES: &str = "A CHECKOUT OF IT NAMES ANOTHER PROJECT NOW.";
    const STAYS: &str = "The project itself has not moved.";
    const ONE_PATH: &str = "Both projects stand at one path now";
    for (path, others) in [
        ("lab", &["lab"][..]),
        ("clients/shop", &["clients/shop"]),
        ("lab", &["further", "lab"]),
        ("lab", &["clients/shop"]),
    ] {
        let one = left(at_place(path), others);
        let stub = Stub::new(&[one], [took(SHOP, Some("clients/shop"))]);
        let (code, output, errors) = at(&Desk::typing(&[DIGITS]), &stub, &["--confirm"]);
        assert_eq!((code, stub.sent().len()), (Code::Done, 1), "{errors}");
        let shown = errors.replace('\n', " ");
        holds(
            &shown,
            &[
                NAMES,
                STAYS,
                "waits until you say that this is right.",
                "THE PLACE OF THE PROJECT, WHICH IT KEEPS | clients/shop",
                &format!("THE PLACE OF THAT OTHER PROJECT | {path}"),
                "THESE PINS HOLD NO MORE for new work there: | reviews",
                "declares the project, at | clients/shop",
                &format!(
                    "declares another one now, of the id {DOCS}, at | {}",
                    others[0]
                ),
            ],
        );
        let said = output.replace('\n', " ");
        holds(
            &said,
            &[
                "belongs to that one",
                SHOP,
                "keeps its place, at | clients/shop",
            ],
        );
        assert_eq!(said.contains(ONE_PATH), path == "clients/shop", "{said}");
        for words in [&shown, &said] {
            assert!(!words.contains("MOVED"), "{words}");
            assert!(!words.contains(" moved, and its work"), "{words}");
            assert!(!words.contains("THE FILES GIVE IT NOW"), "{words}");
        }
    }

    // What is to be mended is the other project.
    let one = left(json!({"kind": "open"}), &["nobody/lab"]);
    let (_, output, _) = at(&Desk::script(), &Stub::new(&[one], []), &[]);
    let shown = output.replace('\n', " ");
    holds(&shown, &[NAMES, STAYS, "nothing to confirm before"]);
    assert!(!shown.contains("ITS FILES DO NOT AGREE"), "{shown}");
}

/// A project that moved is said to have moved, whatever another checkout of it names besides, and a worktree whose
/// file still gives the old place changes nothing of that. So is one below a project that has another id now.
#[test]
fn a_project_that_moved_is_said_to_have_moved_beside_a_checkout_that_names_another() {
    let old = json!({"file": "/srv/work/tree/.hive/project.toml", "project": SHOP, "path": "clients/shop"});
    let other = |path: &str| json!({"file": "/srv/work/lab/.hive/project.toml", "project": DOCS, "path": path});
    let own = |path: &str| json!({"file": SHOP_FILE, "project": SHOP, "path": path});
    let elsewhere = json!({"kind": "moved", "place": {"path": "clients/shop", "above": [
        {"project": DOCS, "path": "clients", "declared": true, "pins": []}
    ]}});
    for (now, files) in [
        (at_place("shop"), json!([own("shop"), old, other("lab")])),
        (at_place("shop"), json!([own("shop"), other("shop")])),
        (
            elsewhere,
            json!([own("clients/shop"), other("clients/shop")]),
        ),
        // Where no file tells which of the two it is.
        (at_place("shop"), json!([])),
    ] {
        let one = entry(SHOP, "clients/shop", now, files);
        let (_, output, _) = at(&Desk::script(), &Stub::new(&[one], []), &[]);
        let shown = output.replace('\n', " ");
        holds(
            &shown,
            &["IT MOVED.", "THE PLACE THAT THE FILES GIVE IT NOW"],
        );
        assert!(!shown.contains("ANOTHER PROJECT"), "{shown}");
    }
    // Its files name its place, and a project above it is declared by none any more.
    let mut one = left(json!({"kind": "open"}), &["lab"]);
    one["kept"]["above"][0]["declared"] = json!(false);
    let (_, output, _) = at(&Desk::script(), &Stub::new(&[one], []), &[]);
    holds(&output, &["ITS FILES DO NOT AGREE"]);
}

/// One question confirms what stands on the screens, each project by its own hash and with the word that its
/// files say, and one that cannot be confirmed is said to wait on.
#[test]
fn the_digits_of_the_question_confirm_each_project_as_it_was_shown() {
    let (one, other) = (moved(), gone());
    let stub = Stub::new(
        &[one.clone(), other.clone()],
        [took(SHOP, Some("shop")), took(DOCS, None)],
    );
    let (code, output, errors) = at(&Desk::typing(&[DIGITS]), &stub, &["--confirm"]);
    assert_eq!(code, Code::Done, "{errors}");
    assert_eq!(
        stub.sent(),
        [
            json!({"project": SHOP, "shown": hash(&one), "said": "moved"}),
            json!({"project": DOCS, "shown": hash(&other), "said": "gone"}),
        ]
    );
    holds(&output, &[SHOP, "| shop\n", DOCS, "is gone.\n"]);

    let stub = Stub::new(&[one, open()], [took(SHOP, Some("shop"))]);
    let (code, _, errors) = at(&Desk::typing(&[DIGITS]), &stub, &["--confirm"]);
    assert_eq!((code, stub.sent().len()), (Code::Done, 1), "{errors}");
    assert!(errors.contains("1 of these projects cannot be"), "{errors}");
}

#[test]
fn nothing_but_the_digits_confirms() {
    for types in ["y\n", "yes\n", "\n", "", "4827", "4828\n"] {
        let stub = Stub::new(&[moved()], []);
        let (code, _, errors) = at(&Desk::typing(&[types]), &stub, &["--confirm"]);
        assert_eq!(code, Code::Failed, "{types:?}: {errors}");
        assert_eq!(stub.sent(), Vec::<Value>::new(), "{types:?}");
    }
    // What was typed before the question answers nothing, and the projects are read to their end.
    let small = Size {
        columns: 60,
        rows: 12,
    };
    let desk = Desk::new(Some(small), &["\n"; 40]);
    desk.typed.borrow_mut().extend("4827\n4827\n".bytes());
    let stub = Stub::new(&[moved()], []);
    let (code, _, errors) = at(&desk, &stub, &["--confirm"]);
    assert_eq!(code, Code::Failed, "{errors}");
    assert!(desk.asked.get() >= 3, "{errors}");
    let mut smaller = Desk::typing(&[DIGITS]);
    smaller.later = Some(small);
    let mut keeps = Desk::typing(&[DIGITS]);
    keeps.drops = false;
    let tiny = Desk::new(Some(Size { rows: 3, ..LARGE }), &[DIGITS]);
    let cases = [
        (
            Desk::new(Some(small), &["no\n", DIGITS]),
            "read to their end",
        ),
        (smaller, "changed its size"),
        (keeps, "does not drop what was typed"),
        (tiny, "too small"),
        (Desk::script(), "no terminal is here to ask on"),
    ];
    for (desk, says) in cases {
        let (code, _, errors) = at(&desk, &stub, &["--confirm"]);
        assert_eq!(code, Code::Failed, "{errors}");
        assert!(errors.contains(says), "{says}: {errors}");
    }
    assert_eq!(stub.sent(), Vec::<Value>::new());
}

/// The command waits for a daemon that starts before it shows a project, and the confirmation goes out once after that.
#[test]
fn the_moves_wait_for_a_daemon_that_starts_and_are_confirmed_once() {
    let one = moved();
    let shown = hash(&one).to_owned();
    let daemon = || Fake::new().with(MOVES, json!({"at": AT, "items": [one.clone()]}));
    let sent = |words: &[&str]| {
        let ran = starts::waits(daemon, words, Code::NoDaemon);
        let sent = ran.asked.iter().filter(|line| line.starts_with("POST "));
        (sent.cloned().collect::<Vec<_>>(), ran)
    };
    let (posts, ran) = sent(&["project", "moves"]);
    assert_eq!((posts.len(), ran.code), (0, Code::Done.into()), "{ran:?}");
    assert!(ran.output.contains("clients/shop"), "{ran:?}");
    let script = ["clients/shop", "--confirm", "--shown", &shown];
    let (posts, _) = sent(&[&["project", "moves"], &script[..]].concat());
    assert_eq!(posts, [format!("POST {MOVES}")]);
}

/// What this build did not read whole is not confirmed by anyone: a hash that is not that of what it shows, as
/// that of an entry with a member of a later revision, and a state that it does not know.
#[test]
fn what_was_not_shown_is_not_confirmed() {
    let mut other = moved();
    other["shown"] = json!(format!("sha256:{}", "1".repeat(64)));
    let later = entry(SHOP, "clients/shop", json!({"kind": "split"}), json!([]));
    for item in [other, later, open()] {
        let shown = hash(&item).to_owned();
        let stub = Stub::new(&[item], []);
        let script = ["clients/shop", "--confirm", "--shown", &shown];
        let docs = ["clients/docs", "--confirm", "--shown", &shown];
        for words in [&["--confirm"][..], &script, &docs] {
            let (code, _, errors) = at(&Desk::typing(&[DIGITS]), &stub, words);
            assert_ne!(code, Code::Done, "{errors}");
        }
        let (_, output, _) = at(&Desk::script(), &stub, &[]);
        assert!(!output.contains("--shown"), "{output}");
        assert_eq!(stub.sent(), Vec::<Value>::new());
    }
}

#[test]
fn a_script_confirms_the_one_project_whose_hash_it_names() {
    let one = moved();
    let stub = Stub::new(&[one.clone(), gone()], [took(SHOP, Some("shop"))]);
    let shown = hash(&one).to_owned();
    let another = gone();
    for (words, code, says) in [
        (
            &["clients/shop", "--confirm", "--shown", hash(&another)][..],
            Code::Failed,
            "another hash",
        ),
        (
            &["--confirm", "--shown", &shown],
            Code::Words,
            "name the project",
        ),
        (
            &["clients/shop", "--shown", &shown],
            Code::Words,
            "goes with --confirm",
        ),
    ] {
        let (ended, _, errors) = at(&Desk::script(), &stub, words);
        assert_eq!(ended, code, "{errors}");
        assert!(errors.contains(says), "{says}: {errors}");
    }
    assert_eq!(stub.sent(), Vec::<Value>::new());
    let words = ["clients/shop", "--confirm", "--shown", &shown, "--json"];
    let (code, output, errors) = at(&Desk::script(), &stub, &words);
    assert_eq!(code, Code::Done, "{errors}");
    let printed: Value = serde_json::from_str(&output).expect("JSON");
    assert_eq!(printed[0]["path"], "shop");
    assert_eq!(stub.sent().len(), 1);
}

/// The first confirmation that is not taken ends the command, which says how many were.
#[test]
fn what_became_of_the_confirmations_is_said() {
    let other = |status: u16, body: &[u8]| {
        let body = body.to_vec();
        Ok(Commanded::Other(Answered { status, body }))
    };
    let not_built = json!({"error": "not_built", "message": "said by the test", "parameter": null, "cursor": null});
    for (then, code, says) in [
        (
            Ok(Commanded::Conflict(problem("command_conflict"))),
            Code::Failed,
            CHANGED,
        ),
        (
            Ok(Commanded::Refused(problem("command_refused"))),
            Code::Failed,
            REFUSED,
        ),
        (other(202, b"{}"), Code::Failed, MAY_STAND),
        (other(500, b"no"), Code::Failed, MAY_STAND),
        (
            other(501, not_built.to_string().as_bytes()),
            Code::Version,
            MAY_STAND,
        ),
        (Err(io::Error::other("broken")), Code::Failed, MAY_STAND),
    ] {
        let stub = Stub::new(&[moved(), gone()], [took(SHOP, Some("shop")), then]);
        let (ended, output, errors) = at(&Desk::typing(&[DIGITS]), &stub, &["--confirm"]);
        assert_eq!(ended, code, "{errors}");
        assert!(
            errors.contains("1 of 2 projects were confirmed."),
            "{errors}"
        );
        assert!(errors.contains(says), "{says}: {errors}");
        holds(&output, &[SHOP, "| shop\n"]);
        assert_eq!(stub.sent().len(), 2);
    }
    // What stands after the first that was not taken is not sent.
    let changed = Ok(Commanded::Conflict(problem("command_conflict")));
    let stub = Stub::new(&[moved(), gone()], [changed, took(DOCS, None)]);
    let (ended, _, errors) = at(&Desk::typing(&[DIGITS]), &stub, &["--confirm"]);
    assert_eq!((ended, stub.sent().len()), (Code::Failed, 1), "{errors}");
    // A daemon that does not serve the routes, as one without the setting steer.
    let fake = Fake::new().refusing(MOVES, 501, "not_built");
    let stub = Stub {
        fake,
        ..Stub::new(&[], [])
    };
    let (code, _, errors) = at(&Desk::script(), &stub, &[]);
    assert_eq!(code, Code::Version, "{errors}");
    assert!(errors.contains(NOT_YET), "{errors}");
}
