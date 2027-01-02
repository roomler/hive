//! `hive steer launch` and `hive steer prompt` against a daemon of a unit test, over a home and its
//! definition files on the disk: what the question says of the session, what goes to the daemon, and what
//! is refused before anything does.

use core::num::NonZeroU64;
use std::cell::RefCell;
use std::ffi::OsString;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use hive_core::clock::Draw;
use hive_core::event::secret::Delivery;
use hive_core::handle::{Handle, Reach, Scope};
use hive_core::id::{NodeId, RANDOM_BYTES, WorkspaceId};
use hive_core::place::System;
use hive_core::time::Timestamp;
use hive_registry::file::Disk as FilesOnDisk;
use hive_testkit::runner::home::Home as TestHome;
use hive_vault::backends::Secret;
use hive_vault::vault::Add;
use serde_json::{Value, json};

use super::super::brought::{LINES, SET_UP_FIRST, no_session_on};
use super::super::launch::{
    self, ANOTHER_BUILD, Here, MAY_STAND, NOT_ASKED, NOT_ASKED_OF_BOTH, NOT_ASKED_OF_EVENTS,
    NOT_LAUNCHED, NOT_LOOKED, NOT_READ, NOT_SAID, NOT_SHOWN, NOT_STARTED, TEXT_MOST,
};
use super::super::session::Daemon;
use super::{EVENT, Ran, SESSION, Stub, Then, fake, nothing, problem};
use crate::accounts::launch::UNLISTED;
use crate::cli::client::{Answered, Api, Commanded};
use crate::cli::code::Code;
use crate::cli::out::{Out, Style};
use crate::cli::words::{Asked, Call, engine};
use crate::daemon::defined::{OfFiles, folder_there};
use crate::daemon::ids::{kept, read_ids, write_ids};
use crate::daemon::launched::closed;
use crate::daemon::launched::conversation::testing::others_may_write;
use crate::daemon::launched::said::{self, NO_YES};
use crate::daemon::launching::named as left;
use crate::daemon::placing::launch::folder;
use crate::daemon::placing::lost::Told;
use crate::daemon::sources::SystemClock;
use crate::enforce::launch::lost;
use crate::setup::claude::files::OsFiles;
use crate::setup::claude::{Context, OsDaemon, run as setup};
use crate::vault::open_over;
use crate::vault::tests::Store;

mod started;

/// The projects of the tests.
const SHOP: &str = "019af463-8f9b-7001-8203-0405060708a1";
const FARM: &str = "019af463-8f9b-7001-8203-0405060708a2";

/// A home with the projects `shop` and `farm`, each with a folder, and a router file of its own.
struct At {
    home: TestHome,
    /// Whether a terminal shows the question and gives the answer.
    is_terminal: bool,
    /// The pauses between the looks at a session that was launched, none of which waits.
    pauses: RefCell<Vec<Duration>>,
}

impl At {
    /// A home that set up the default profile.
    fn new(label: &str) -> Self {
        let at = Self::not_set_up(label);
        at.set_up(".claude");
        at
    }

    fn not_set_up(label: &str) -> Self {
        let at = Self {
            home: TestHome::new(label).expect("a home of the test"),
            is_terminal: true,
            pauses: RefCell::default(),
        };
        std::fs::create_dir_all(at.hive()).expect("the home of Hive");
        let drawn = || Ok(Draw::given(Timestamp::MIN, [7; RANDOM_BYTES]));
        let mut ids = kept(&at.hive(), drawn).expect("ids of a home");
        ids.node = fake::NODE.parse().expect("the node");
        ids.person = fake::PERSON.parse().expect("the person");
        write_ids(&at.hive(), &ids).expect("the ids of the home");
        for (name, id) in [("shop", SHOP), ("farm", FARM)] {
            std::fs::create_dir_all(at.folder(name)).expect("a folder of a project");
            at.write(
                &format!("hive/projects/{name}/project.toml"),
                &format!(
                    "id = \"{id}\"\n\n[[workspace]]\npath = '{}'\n",
                    at.folder(name).display()
                ),
            );
        }
        closed::above(&at.home.folder().join("work"));
        at.write(
            "hive/router.toml",
            "[default]\ntier = \"fast\"\nharness = \"claude-code\"\n\n[tiers.claude-code]\nfast = { model = \"small\" }\ndeep = { model = \"large\", effort = \"high\" }\n",
        );
        at
    }

    /// Writes the file `path` below the folder of the test.
    fn write(&self, path: &str, text: &str) {
        let file =
            (path.split('/')).fold(self.home.folder().to_owned(), |file, name| file.join(name));
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folders of a file");
        std::fs::write(file, text).expect("a file of the test");
    }

    fn hive(&self) -> PathBuf {
        self.home.folder().join("hive")
    }

    fn folder(&self, name: &str) -> PathBuf {
        self.home.folder().join("work").join(name)
    }

    /// The id of the workspace in the folder of `name`, as the hooks make it.
    fn workspace(&self, name: &str) -> WorkspaceId {
        let resolved = folder_there(&self.folder(name)).expect("it is there");
        let node: NodeId = fake::NODE.parse().expect("the node");
        resolved.workspace(node)
    }

    /// Runs `hive steer launch <words>` against `stub` in the folder `folder`.
    fn launch(&self, stub: &dyn Daemon, folder: &Path, words: &[&str], input: &[u8]) -> Ran {
        self.launch_with(stub, folder, words, input, &|_| None)
    }

    fn launch_with(
        &self,
        stub: &dyn Daemon,
        folder: &Path,
        words: &[&str],
        input: impl Read,
        env: &dyn Fn(&str) -> Option<OsString>,
    ) -> Ran {
        let here = Here {
            folder: folder.to_owned(),
            person: Some(self.home.folder().join("person")),
            env,
            files: &FilesOnDisk,
            managed: vec![self.home.folder().join("managed.json")],
            policy: &|| match std::fs::read_to_string(self.home.folder().join("policy.json")) {
                Ok(text) => Ok(Some(text)),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
                Err(error) => Err(error),
            },
            is_terminal: self.is_terminal,
            pause: &|wait| self.pauses.borrow_mut().push(wait),
        };
        let words: Vec<&str> = ["steer", "launch"].iter().chain(words).copied().collect();
        called(&self.hive(), &words, input, |call| {
            launch::launch(call, stub, &here)
        })
    }
}

/// Runs `does` with the words as the dispatcher reads them.
pub(super) fn called(
    home: &Path,
    words: &[&str],
    mut input: impl Read,
    does: impl FnOnce(&mut Call<'_, '_>) -> Code,
) -> Ran {
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let code = {
        let Ok(Asked::Run(_, parsed)) = engine::read(crate::cli::COMMANDS, words) else {
            panic!("hive {} reads", words.join(" "));
        };
        let mut out = Out::new(&mut output, Style::PLAIN);
        does(&mut Call {
            home,
            parsed: &parsed,
            look: None,
            out: &mut out,
            errors: &mut errors,
            input: &mut input,
        })
    };
    Ran {
        code,
        output: String::from_utf8_lossy(&output).into_owned(),
        errors: String::from_utf8_lossy(&errors).into_owned(),
    }
}

/// The one command that `stub` was sent: its target and its body.
fn body(stub: &Stub) -> (String, Value) {
    let commands = stub.commands.borrow();
    let [(target, body)] = commands.as_slice() else {
        panic!("one command: {}", commands.len());
    };
    (
        target.clone(),
        serde_json::from_slice(body).expect("a body of JSON"),
    )
}

/// A daemon that takes a launch and gives the event of it, which names the session [`SESSION`], and the log of that
/// session, which started.
fn takes() -> Stub {
    let mut stub = Stub::new(Then::Took);
    stub.fake = stub.fake.with(
        &format!("/v1/events/{EVENT}"),
        fake::one(json!({"state": "read", "event": {"session": SESSION}})),
    );
    let log = started::page(&[started::launched(), started::started()]);
    stub.fake = stub
        .fake
        .with(&format!("/v1/events?session={SESSION}"), log);
    stub
}

/// The question says the project, the folder, the tier with its model and its effort, the profile and the
/// brief. A yes launches in that workspace on that tier, and what was launched is said by its id.
#[test]
fn a_launch_says_what_it_runs_on_and_starts_on_yes_alone() {
    let at = At::new("steer-launch");
    let shop = at.folder("shop");
    for (input, launches) in [(&b"yes\n"[..], true), (b"no\n", false), (b"", false)] {
        let stub = takes();
        let words = ["--brief", "Mend the total.\nAnd test it.", "--tier", "deep"];
        let ran = at.launch(&stub, &shop, &words, input);
        for says in [
            "  project  shop\n",
            "  runs on  deep, by your word: the model large at the effort high\n",
            "  profile  the default one of Claude Code, and it uses the account that is signed in there\n",
            "  brief    Mend the total. ... (28 characters in all, and 1 more line that is not shown)\n",
            "Type yes to launch it: ",
        ] {
            assert!(
                ran.errors.contains(says),
                "{says:?} is not in {}",
                ran.errors
            );
        }
        assert!(!ran.errors.contains("beside"), "{}", ran.errors);
        if !launches {
            assert_eq!(ran.code, Code::Failed);
            assert!(stub.commands.borrow().is_empty(), "nothing is sent");
            assert!(
                ran.errors
                    .ends_with(&format!("hive steer launch: {NOT_LAUNCHED}\n")),
                "{}",
                ran.errors
            );
            continue;
        }
        assert_eq!(ran.code, Code::Done, "{}", ran.errors);
        let (target, sent) = body(&stub);
        assert_eq!(target, "/v1/sessions");
        assert_eq!(
            sent,
            json!({
                "project": SHOP,
                "run": null,
                "role": null,
                "brief": "Mend the total.\nAnd test it.",
                "workspace": at.workspace("shop"),
                "tier": "deep",
            })
        );
        assert!(ran.output.contains(SESSION), "{}", ran.output);
        assert!(
            ran.output
                .contains(&format!("  hive steer stop {}", &SESSION[28..])),
            "{}",
            ran.output
        );
    }
}

/// With `--yes` nothing is asked and no session is read. Without `--tier` the body names none, so the
/// daemon asks the router. The folder may be named from another one, and the brief may lie in a file.
#[test]
fn a_launch_of_a_script_asks_nothing_and_leaves_the_tier_to_the_router() {
    let at = At::new("steer-launch-yes");
    at.write("work/brief.md", "Read the log.\n");
    let work = at.home.folder().join("work");
    let stub = takes();
    let words = ["farm", "--brief-file", "brief.md", "--yes"];
    let ran = at.launch(&stub, &work, &words, b"");
    assert_eq!(ran.code, Code::Done, "{}", ran.errors);
    assert_eq!(ran.errors, "");
    let (_, sent) = body(&stub);
    assert_eq!(sent["project"], FARM);
    assert_eq!(sent["workspace"], json!(at.workspace("farm")));
    assert_eq!(sent["brief"], "Read the log.\n");
    assert_eq!(sent.get("tier"), None, "the router gives it: {sent}");
    // The question says what the files give.
    let ran = at.launch(&takes(), &work, &words[..3], b"no\n");
    assert!(
        ran.errors
            .contains("  runs on  fast, by your router file: the model small\n"),
        "{}",
        ran.errors
    );
}

/// The answer of a person to the question, before which something happens.
struct Meanwhile<F>(Option<F>, &'static [u8]);

impl<F: FnOnce()> Read for Meanwhile<F> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if let Some(happens) = self.0.take() {
            happens();
        }
        self.1.read(into)
    }
}

/// Makes `link` a link to the folder `target`: a junction on Windows, which needs no right of its own.
fn link_to(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).expect("the link is made");
    #[cfg(windows)]
    {
        let mut made = std::process::Command::new("cmd");
        made.args(["/D", "/C", "mklink", "/J"])
            .arg(link)
            .arg(target);
        let made = made.output().expect("mklink runs");
        assert!(made.status.success(), "a junction is made: {made:?}");
    }
}

/// Takes such a link away, and nothing of the folder to which it leads.
fn unlink(link: &Path) {
    let gone = if cfg!(windows) {
        std::fs::remove_dir(link)
    } else {
        std::fs::remove_file(link)
    };
    gone.expect("the link goes");
}

/// The launch goes to the folder that the question showed, or nowhere. The question waits as long as the person
/// does, and the daemon looks for the folder by its name: so where a link was turned meanwhile, where one took the
/// name of the folder, or where the folder went, the yes sends nothing, and the words say why.
#[test]
fn a_yes_for_a_folder_that_leads_elsewhere_by_now_launches_nothing() {
    let at = At::new("steer-launch-moved");
    let [shop, farm, link] = ["shop", "farm", "link"].map(|name| at.folder(name));
    let to_shop = at.workspace("shop");
    link_to(&shop, &link);
    let launch = |folder: &Path, meanwhile: &dyn Fn()| {
        let stub = takes();
        let input = Meanwhile(Some(meanwhile), b"yes\n");
        let ran = at.launch_with(&stub, folder, &["--brief", "Go on."], input, &|_| None);
        assert!(ran.errors.contains("Type yes"), "it asks: {}", ran.errors);
        (ran, stub)
    };
    let refused = |folder: &Path, meanwhile: &dyn Fn(), code, says: &str| {
        let (ran, stub) = launch(folder, meanwhile);
        assert_eq!(ran.code, code, "{}", ran.errors);
        let nothing = "hive steer launch: Nothing was launched: the folder ";
        assert!(ran.errors.contains(nothing), "{}", ran.errors);
        assert!(ran.errors.contains(says), "{says:?}: {}", ran.errors);
        assert!(stub.commands.borrow().is_empty(), "nothing is sent");
    };
    let leads = format!(
        " leads to {} now, and led to {} as this command began.",
        folder_there(&farm).expect("it stands").as_str(),
        folder_there(&shop).expect("it stands").as_str()
    );

    let (ran, stub) = launch(&link, &|| {});
    assert_eq!(ran.code, Code::Done, "{}", ran.errors);
    assert_eq!(body(&stub).1["workspace"], json!(to_shop));

    let turned = || {
        unlink(&link);
        link_to(&farm, &link);
    };
    refused(&link, &turned, Code::Failed, &leads);
    let taken = || {
        std::fs::remove_dir(&shop).expect("the folder goes");
        link_to(&farm, &shop);
    };
    refused(&shop, &taken, Code::Failed, &leads);
    let gone = || std::fs::remove_dir(&farm).expect("the folder goes");
    refused(&farm, &gone, Code::NotThere, " is not there any more.");
}

/// The sessions that work in the folder are said and the launch is not refused for them, and so is a profile
/// that the shell names and that the session will not run on.
#[test]
fn the_question_says_who_works_there_already_and_which_profile_it_is_not() {
    let at = At::new("steer-launch-beside");
    let shop = at.folder("shop");
    let mut stub = takes();
    let of = |n, state, name| {
        let mut view = fake::session(n, (11, 21), state, None, None);
        view["session"]["placement"]["workspace"] = json!(at.workspace(name));
        view
    };
    stub.fake = stub.fake.with(
        "/v1/sessions",
        fake::page(json!([
            of(1, "running", "shop"),
            of(2, "ended", "shop"),
            of(3, "running", "farm"),
        ])),
    );
    let other = at.home.folder().join("other-profile");
    let default = at.home.folder().join("person").join(".claude");
    let words = ["--brief", "Go on."];
    for (named, says) in [(Some(other), true), (Some(default), false), (None, false)] {
        let env = |name: &str| -> Option<OsString> {
            (name == "CLAUDE_CONFIG_DIR").then(|| named.clone().map(PathBuf::into_os_string))?
        };
        let ran = at.launch_with(&stub, &shop, &words, &b"yes\n"[..], &env);
        assert_eq!(ran.code, Code::Done, "{}", ran.errors);
        assert!(
            ran.errors
                .contains("  beside   1 session that works in this folder already"),
            "{}",
            ran.errors
        );
        let not = "and not the one that CLAUDE_CONFIG_DIR names in this shell";
        assert_eq!(ran.errors.contains(not), says, "{}", ran.errors);
    }
}

/// A folder that no project names, a folder that is not there, no brief, an empty one, one that is too long
/// and a home of another daemon launch nothing, and the words say what to do.
#[test]
fn what_cannot_be_launched_is_said_before_anything_is_asked_or_sent() {
    let at = At::new("steer-launch-not");
    at.write("work/long.md", &"a".repeat(TEXT_MOST));
    at.write("work/none/notes.md", "nothing");
    let work = at.home.folder().join("work");
    let brief = ["--brief", "Go on."];
    for (words, code, says) in [
        (
            vec!["none", brief[0], brief[1]],
            Code::NotThere,
            "No project file names the folder",
        ),
        (
            vec!["none", brief[0], brief[1]],
            Code::NotThere,
            "\n  shop  ",
        ),
        (
            vec!["none", brief[0], brief[1]],
            Code::NotThere,
            "give its repository a file .hive/project.toml of its own",
        ),
        (
            vec!["gone", brief[0], brief[1]],
            Code::NotThere,
            "There is no folder",
        ),
        (vec!["shop"], Code::Words, "A session starts with a brief"),
        (
            vec!["shop", "--brief", " \n"],
            Code::Words,
            "The brief is empty",
        ),
        (
            vec!["shop", "--brief-file", "long.md"],
            Code::Words,
            "The brief is longer than 15 KiB",
        ),
        (
            vec!["shop", "--brief-file", "gone.md"],
            Code::Failed,
            "does not open",
        ),
    ] {
        let stub = takes();
        let ran = at.launch(&stub, &work, &words, b"yes\n");
        assert_eq!(ran.code, code, "{words:?}: {}", ran.errors);
        assert!(ran.errors.contains(says), "{words:?}: {}", ran.errors);
        assert!(stub.commands.borrow().is_empty(), "{words:?} sends nothing");
        assert!(!ran.errors.contains("Type yes"), "{words:?} asks nothing");
    }
    let mut stub = takes();
    let mut other = fake::installation("UTC");
    other["node"] = json!(SHOP);
    stub.fake = stub.fake.with("/v1/installation", other);
    let ran = at.launch(&stub, &at.folder("shop"), &["--brief", "Go.", "--yes"], b"");
    assert_eq!(ran.code, Code::Failed);
    assert!(
        ran.errors.contains("is not the one of this home"),
        "{}",
        ran.errors
    );
}

/// A refusal of the daemon, as while the setting steer is off, for a launch of a session or for a budget, is
/// said in its own words, and an answer that did not come says so.
#[test]
fn a_launch_that_the_daemon_refuses_is_said_in_its_words() {
    let at = At::new("steer-launch-refused");
    let shop = at.folder("shop");
    let words = ["--brief", "Go on.", "--yes"];
    let refused = at.launch(
        &Stub::new(Then::Problem(422, "command_refused")),
        &shop,
        &words,
        b"",
    );
    assert_eq!(refused.code, Code::Failed);
    assert!(
        refused
            .errors
            .contains("The daemon refused with 422 command_refused: refused by the test"),
        "{}",
        refused.errors
    );
    assert!(!refused.errors.contains(MAY_STAND), "{}", refused.errors);
    let mut down = Stub::new(Then::Nothing);
    down.down = true;
    let ran = at.launch(&down, &shop, &words, b"");
    assert_eq!(ran.code, Code::NoDaemon, "{}: {}", ran.errors, nothing());
    assert!(!ran.errors.contains(MAY_STAND), "it was not sent");
}

/// The project of a repository.
const STORE: &str = "019af463-8f9b-7001-8203-04050607080b";

/// A daemon that looks for the folder of a launch in the home, as the daemon does once the launch reached it.
struct Looks<'a> {
    stub: Stub,
    at: &'a At,
    /// Whether it looks, which one of before does not.
    looks: bool,
    /// The words of its refusal, where it refuses in its own.
    refuses: Option<String>,
    /// The folder of each launch that reached it.
    found: RefCell<Vec<Option<String>>>,
}

impl Looks<'_> {
    /// How many texts of a folder stand in the home. None where the home has no folder for them.
    fn left(&self) -> Option<usize> {
        let left = std::fs::read_dir(self.at.hive().join(left::FOLDER));
        left.ok().map(Iterator::count)
    }
}

impl Api for Looks<'_> {
    fn get(&self, target: &str) -> io::Result<Answered> {
        if !self.found.borrow().is_empty() {
            assert_eq!(self.left(), Some(0), "the text goes with the answer");
        }
        self.stub.get(target)
    }
}

impl Daemon for Looks<'_> {
    fn command(&self, target: &str, sent: &[u8]) -> io::Result<Commanded> {
        let names: Value = serde_json::from_slice(sent).expect("a body of JSON");
        let named = serde_json::from_value(names["workspace"].clone()).expect("a workspace");
        assert_eq!(self.left(), Some(1), "the text of the one folder");
        let found = self.looks.then(|| {
            let texts = left::Named::over(&self.at.hive(), Arc::new(SystemClock));
            texts.folder(named, fake::NODE.parse().expect("the node"))
        });
        let found = found.flatten().map(|folder| folder.as_str().to_owned());
        self.found.borrow_mut().push(found);
        if let Some(words) = &self.refuses {
            let mut refusal = problem("command_refused");
            refusal.message.clone_from(words);
            return Ok(Commanded::Refused(refusal));
        }
        self.stub.command(target, sent)
    }
}

/// A project that its repository declares is launched into as well, on the tier of the router file there, as
/// the daemon places it. The question says how much of the brief it does not show. The daemon finds the text of
/// the folder in the home while it answers, whatever it answers, and nothing of it stays. A no leaves none.
#[test]
fn a_project_that_its_repository_declares_is_launched_into() {
    let at = At::new("steer-launch-repository");
    let store = at.folder("store");
    std::fs::create_dir_all(store.join(".git")).expect("the folder of the repository");
    at.write(
        "work/store/.hive/project.toml",
        &format!("id = \"{STORE}\"\nname = \"store\"\n"),
    );
    at.write(
        "work/store/.hive/router.toml",
        "[default]\ntier = \"deep\"\nharness = \"claude-code\"\n",
    );
    let answers = |then, looks| {
        let mut stub = takes();
        stub.then = then;
        let found = RefCell::default();
        Looks {
            stub,
            at: &at,
            looks,
            refuses: None,
            found,
        }
    };
    let there = folder_there(&store).expect("it is there");
    let there = there.as_str();
    let brief = "Look at the shelves.\nThen count them.\nThen stop.";
    let daemon = answers(Then::Took, true);
    let ran = at.launch(&daemon, &store, &["--brief", brief], b"no\n");
    assert_ne!(ran.code, Code::Done, "{}", ran.errors);
    assert!(daemon.found.borrow().is_empty(), "it sends nothing");
    assert_eq!(daemon.left(), None, "the yes comes first");
    for (then, code, looks) in [
        (Then::Problem(422, "command_refused"), Code::Failed, true),
        (Then::Problem(422, "command_refused"), Code::Failed, false),
        (Then::Nothing, Code::NoDaemon, true),
        (Then::Nothing, Code::NoDaemon, false),
    ] {
        let daemon = answers(then, looks);
        let ran = at.launch(&daemon, &store, &["--brief", brief, "--yes"], b"");
        assert_eq!(ran.code, code, "{}", ran.errors);
        let found = looks.then(|| there.to_owned());
        assert_eq!(*daemon.found.borrow(), [found], "{}", ran.errors);
        assert_eq!(daemon.left(), Some(0), "it goes with the answer");
        assert!(!ran.errors.contains(NOT_LOOKED), "{}", ran.errors);
    }
    // A daemon of before says no word of the text that it did not look for, where it knows no such folder.
    let named = Some(at.workspace("store"));
    let of_this_build = folder(vec![], named).expect_err("no folder").words;
    let of_a_project = "Hive launches nothing here: no project file declares the folder of this launch for its project on this node.";
    for (words, looks) in [
        (of_this_build.as_str(), false),
        (of_a_project, false),
        (of_this_build.as_str(), true),
        (of_a_project, true),
    ] {
        let mut daemon = answers(Then::Took, looks);
        daemon.refuses = Some(words.to_owned());
        let ran = at.launch(&daemon, &store, &["--brief", brief, "--yes"], b"");
        assert_eq!(ran.code, Code::Failed, "{}", ran.errors);
        assert_eq!(ran.errors.contains(NOT_LOOKED), !looks, "{}", ran.errors);
        assert_eq!(daemon.left(), Some(0), "it goes with the answer");
    }
    let daemon = answers(Then::Took, true);
    // The words name the folder as a person types it, and the daemon is told where that leads.
    let ran = at.launch(&daemon, &store, &[".", "--brief", brief], b"yes\n");
    assert_eq!(ran.code, Code::Done, "{}", ran.errors);
    let found = Some(there.to_owned());
    assert_eq!(*daemon.found.borrow(), [found], "{}", ran.errors);
    assert_eq!(daemon.left(), Some(0), "it goes with the answer");
    for says in [
        "  project  store\n",
        "deep, by your router file: the model large at the effort high",
        "Look at the shelves. ... (48 characters in all, and 2 more lines that are not shown)",
    ] {
        assert!(ran.errors.contains(says), "{says}: {}", ran.errors);
    }
    assert_eq!(
        body(&daemon.stub).1["workspace"],
        json!(at.workspace("store").to_string())
    );
}

/// Where the project file of the repository does not load, the words name that file and what is wrong with it, and not that
/// no file names the folder. The file of another repository that the home keeps says nothing of this one.
#[test]
fn a_repository_whose_project_file_does_not_load_is_said_with_what_is_wrong() {
    let at = At::new("steer-launch-unloaded");
    let store = at.folder("store");
    std::fs::create_dir_all(store.join(".git")).expect("the folder of the repository");
    let below = store.join("shelves");
    std::fs::create_dir_all(&below).expect("a folder below it");
    let whole = format!("id = \"{STORE}\"\nname = \"store\"\n");
    let both = [&store, &below];
    for (text, folders, line, says) in [
        (
            format!("{whole}colour = \"red\"\n"),
            &both[..],
            3,
            "[unknown_key]",
        ),
        (format!("{whole}[[workspace]\n"), &both, 3, "[syntax]"),
        // It loads, and the home keeps that project. Of the folder itself the daemon says so.
        (whole.replace(STORE, SHOP), &both[1..], 1, "[duplicate_id]"),
    ] {
        at.write("work/store/.hive/project.toml", &text);
        for folder in folders {
            let stub = takes();
            let ran = at.launch(&stub, folder, &["--brief", "Go on."], b"yes\n");
            assert_eq!(ran.code, Code::Failed, "{}", ran.errors);
            let file = Path::new(".hive").join("project.toml");
            let place = format!("{}:{line}:", file.display());
            for says in [&place, says, "does not count as it stands"] {
                assert!(ran.errors.contains(says), "{says}: {}", ran.errors);
            }
            for never in ["No project file", r"\\?\"] {
                assert!(!ran.errors.contains(never), "{never}: {}", ran.errors);
            }
            assert!(stub.commands.borrow().is_empty(), "it sends nothing");
        }
    }
    let names_none = |folder: &Path| {
        let ran = at.launch(&takes(), folder, &["--brief", "Go on."], b"yes\n");
        assert_eq!(ran.code, Code::NotThere, "{}", ran.errors);
        assert!(ran.errors.contains("No project file"), "{}", ran.errors);
    };
    // The home keeps that repository, and it holds no folder beside it.
    let kept = json!({ "folder": store, "since": "2026-10-06T10:00:00.000Z" });
    let kept = json!({ "version": 1, "checkouts": [kept] });
    at.write("hive/checkouts.json", &kept.to_string());
    std::fs::create_dir_all(at.folder("none")).expect("a folder of no project");
    names_none(&at.folder("none"));
    // A file with an error by which it loads all the same names no folder but its own.
    at.write(
        "hive/projects/shop/project.toml",
        &format!("id = \"{SHOP}\"\n[limits]\nbudget_per_run_usd = 80\n"),
    );
    let wider = format!("{whole}parent = \"shop\"\n[limits]\nbudget_per_run_usd = 90\n");
    at.write("work/store/.hive/project.toml", &wider);
    names_none(&below);
    // So does one with a warning alone. Windows reads a name that ends in a blank in two ways, so no one asks for it there.
    let shut = at.folder("shut ").display().to_string();
    let warned = format!("{whole}[[workspace]]\npath = '{shut}'\n");
    at.write("work/store/.hive/project.toml", &warned);
    names_none(&below);
}

/// Where the text of the folder cannot be left in the home, nothing is sent, and the yes to what the folder brings is
/// taken back.
#[test]
fn a_folder_that_cannot_be_named_to_the_daemon_is_not_launched_in() {
    let at = At::new("steer-launch-unnamed");
    at.write(&format!("hive/{}", left::FOLDER), "a file");
    at.write(SETTINGS, &with_hook("./shown.sh", &[]));
    let stub = takes();
    let ran = at.launch(&stub, &at.folder("shop"), &["--brief", "Go on."], b"yes\n");
    assert_eq!(ran.code, Code::Failed, "{}", ran.errors);
    assert!(ran.errors.contains("./shown.sh"), "{}", ran.errors);
    assert_eq!(at.said().matches("\"print\"").count(), 0, "{}", at.said());
    let says = "Nothing was launched: the folder could not be named to the daemon in the home";
    assert!(ran.errors.contains(says), "{}", ran.errors);
    assert!(stub.commands.borrow().is_empty(), "it sends nothing");
}

/// A launch and a prompt whose answer does not come, or does not say what became of them, may stand, and the
/// command says so and where to look. A problem that the daemon says before it keeps anything is none.
#[test]
fn a_launch_and_a_prompt_that_got_no_answer_may_stand() {
    let at = At::new("steer-launch-unsure");
    let shop = at.folder("shop");
    let may = launch::prompt_may_stand(SESSION.parse().expect("a session"));
    for (then, code, stands) in [
        (Then::Nothing, Code::NoDaemon, true),
        (Then::Other(500, Some("internal")), Code::Failed, true),
        (Then::Other(202, None), Code::Failed, true),
        (Then::Other(503, Some("busy")), Code::Failed, false),
        (Then::Problem(409, "command_conflict"), Code::Failed, false),
    ] {
        let stub = Stub::new(then);
        let launched = at.launch(&stub, &shop, &["--brief", "Go on.", "--yes"], b"");
        let prompted = called(
            Path::new("home"),
            &["steer", "prompt", SESSION, "Go on."],
            &b""[..],
            |call| launch::prompt(call, &stub),
        );
        assert_eq!(stub.commands.borrow().len(), 2, "both are sent");
        for (ran, may) in [(launched, MAY_STAND), (prompted, may.as_str())] {
            assert_eq!(ran.code, code, "{}", ran.errors);
            assert_eq!(ran.errors.contains(may), stands, "{}", ran.errors);
        }
    }
}

/// A prompt goes to the one session that the word names, and an empty one goes nowhere.
#[test]
fn a_prompt_goes_to_the_session_with_its_text() {
    let prompts = |words: &[&str]| {
        let stub = Stub::new(Then::Took);
        let words: Vec<&str> = ["steer", "prompt"].iter().chain(words).copied().collect();
        let ran = called(Path::new("home"), &words, &b""[..], |call| {
            launch::prompt(call, &stub)
        });
        (stub, ran)
    };
    let (stub, ran) = prompts(&[SESSION, "Now the tests."]);
    assert_eq!(ran.code, Code::Done, "{}", ran.errors);
    assert_eq!(
        body(&stub),
        (
            format!("/v1/sessions/{SESSION}/prompt"),
            json!({"text": "Now the tests."})
        )
    );
    assert!(
        ran.output.starts_with(&format!(
            "The prompt into the session {SESSION} is recorded"
        )),
        "{}",
        ran.output
    );
    // A quote travels as two bytes.
    for text in [" ".to_owned(), "\"".repeat(TEXT_MOST / 2)] {
        let (stub, ran) = prompts(&[SESSION, &text]);
        assert_eq!(ran.code, Code::Words, "{}", ran.errors);
        assert!(stub.commands.borrow().is_empty());
    }
}

/// The handle of the key of the account `name`, which pays by one.
fn handle(name: &str) -> String {
    format!("vault:orchard/{name}")
}

impl At {
    /// Makes the vault of the home with an invented key of each account of `names`, for the use that stands beside it.
    fn stores(&self, names: &[(&str, Delivery)]) {
        let store = Store(Arc::default());
        let node = fake::NODE.parse().expect("the node");
        let vault = open_over(&self.hive(), node, Ok(Box::new(store))).expect("the vault opens");
        for (name, delivery) in names {
            let add = Add {
                handle: Handle::try_from(handle(name)).expect("a handle"),
                backend: None,
                delivery: Some(*delivery),
                scope: Scope {
                    projects: Reach::Every {},
                    roles: Reach::Every {},
                    nodes: Reach::Every {},
                },
            };
            let value = Secret::new(b"sk-ant-invented-plum-5b1a90d2".to_vec());
            vault.add(add, value).expect("it is stored");
        }
    }

    /// Sets up the profile in the folder `name` of the person for the home, as `hive setup claude` does.
    fn set_up(&self, name: &str) {
        self.set_up_for(&self.hive(), name);
    }

    /// The same for the home `home` of Hive.
    fn set_up_for(&self, home: &Path, name: &str) {
        let person = self.home.folder().join("person");
        let profile = person.join(name);
        std::fs::create_dir_all(&profile).expect("the folder of a profile");
        let binary = self.home.folder().join("hive.exe");
        let cx = Context {
            home,
            files: &OsFiles,
            env: &|_: &str| -> Option<OsString> { None },
            user: Some(&person),
            binary: &binary,
            node: Some(fake::NODE.parse().expect("the node")),
            system: System::here(),
            daemon: &OsDaemon {
                home,
                binary: &binary,
            },
        };
        let words = ["--config-dir", profile.to_str().expect("text")];
        let mut errors = Vec::new();
        let code = setup(&words, &cx, &mut Vec::new(), &mut errors);
        let done = format!("{:?}", std::process::ExitCode::SUCCESS);
        let errors = String::from_utf8_lossy(&errors);
        assert_eq!(format!("{code:?}"), done, "{errors}");
    }

    /// The accounts of the list on which no session can start, each with why, where these settings of the administrator
    /// and this policy of the user stand above those of each profile.
    fn without_a_session(
        &self,
        managed: &[PathBuf],
        policy: Option<&str>,
    ) -> Vec<(String, String)> {
        let ids = read_ids(&self.hive()).expect("the ids").expect("ids");
        let person = Some(self.home.folder().join("person"));
        let files = OfFiles::read(&self.hive(), ids, &FilesOnDisk, person);
        let policy = || Ok(policy.map(str::to_owned));
        no_session_on(&files, &files.snapshot(), managed, &policy)
    }

    /// The yeses that the home keeps.
    fn said(&self) -> String {
        std::fs::read_to_string(self.hive().join(said::FILE)).unwrap_or_default()
    }
}

/// The settings of a folder with a hook that runs `command`, and with these rules that allow a call.
fn with_hook(command: &str, allow: &[&str]) -> String {
    let hook = json!({"hooks": [{"type": "command", "command": command}]});
    json!({"hooks": {"Stop": [hook]}, "permissions": {"allow": allow}}).to_string()
}

const SETTINGS: &str = "work/shop/.claude/settings.json";
const LISTS: &str = "the session takes this up from the folder and from the default profile:\n";
const BEFORE: &str = "You said yes here before";

/// A daemon that answers a launch by `answers`, which may look at the home as it does.
struct By<'a>(Stub, &'a dyn Fn() -> Commanded);

impl Api for By<'_> {
    fn get(&self, target: &str) -> io::Result<Answered> {
        self.0.get(target)
    }
}

impl Daemon for By<'_> {
    fn command(&self, _: &str, _: &[u8]) -> io::Result<Commanded> {
        Ok((self.1)())
    }
}

/// What the folder brings is listed before the yes, the hooks first and the rules as a count with the first
/// few. The same launch lists nothing again while nothing of it changed, a new rule among them. A no keeps no
/// yes.
#[test]
fn what_the_folder_brings_is_listed_until_the_person_said_yes_to_it() {
    let at = At::new("steer-launch-brings");
    let shop = at.folder("shop");
    let asked = |input: &[u8]| {
        let stub = takes();
        let ran = at.launch(&stub, &shop, &["--brief", "Go on."], input);
        assert!(ran.errors.contains("Type yes to launch it: "));
        (ran, stub.commands.borrow().len())
    };
    let (ran, _) = asked(b"no\n");
    assert!(!ran.errors.contains(LISTS), "{}", ran.errors);
    assert!(ran.errors.contains(NOT_LAUNCHED), "{}", ran.errors);
    assert_eq!(at.said(), "", "nothing is kept");

    let rules = [
        "Read(a)", "Read(b)", "Read(c)", "Read(d)", "Read(e)", "Read(f)", "Read(g)",
    ];
    at.write(SETTINGS, &with_hook("./after.sh", &rules));
    for kept in [false, true] {
        let input: &[u8] = if kept { b"yes\n" } else { b"no\n" };
        let (ran, sent) = asked(input);
        let list = format!(
            "Beside what Hive gives it, {LISTS}  hook         \"Stop\": \"./after.sh\"  (the workspace's .claude/settings.json)\n  and          7 rules that allow some calls of a tool, the first: \"Read(a)\", \"Read(b)\", \"Read(c)\", \"Read(d)\", \"Read(e)\"\nYour yes counts for these too"
        );
        assert!(
            ran.errors.contains(&list),
            "{list}\nis not in\n{}",
            ran.errors
        );
        assert!(!ran.errors.contains(BEFORE), "{}", ran.errors);
        assert_eq!(ran.errors.contains(NOT_SAID), !kept, "{}", ran.errors);
        assert_eq!(sent, usize::from(kept), "{}", ran.errors);
        assert_eq!(!at.said().is_empty(), kept, "{}", at.said());
    }
    at.write(SETTINGS, &with_hook("./after.sh", &["Read(z)"]));
    let (ran, sent) = asked(b"yes\n");
    assert!(
        !ran.errors.contains(LISTS),
        "a new rule asks: {}",
        ran.errors
    );
    assert_eq!(sent, 1);
}

/// After a yes the list says what is new, before what stood there, and where no line is new it says that
/// something behind one changed.
#[test]
fn what_is_new_since_the_last_yes_stands_first() {
    let at = At::new("steer-launch-new");
    let shop = at.folder("shop");
    let write = |servers: &[&str], pears: &str| {
        let server = |name: &&str| {
            (
                (*name).to_owned(),
                json!({"command": "npx", "args": [name]}),
            )
        };
        let servers = Value::Object(servers.iter().map(server).collect());
        at.write(
            "work/shop/.mcp.json",
            &json!({"mcpServers": servers}).to_string(),
        );
        at.write(SETTINGS, &json!({"env": {"PEARS": pears}}).to_string());
    };
    let asked = |input: &[u8]| {
        at.launch(&takes(), &shop, &["--brief", "Go on."], input)
            .errors
    };
    let server =
        |name| format!("  server       \"{name}\": \"npx {name}\"  (the workspace's .mcp.json)\n");
    let variable = "  variables    \"PEARS\"  (the workspace's .claude/settings.json)\n";
    write(&["apples", "plums"], "one");
    asked(b"yes\n");
    write(&["apples", "left", "plums"], "one");
    let said = asked(b"no\n");
    let list = format!(
        "{LISTS}  You said yes here before. New or changed since then:\n{}  As it was then:\n{}{}{variable}",
        server("left"),
        server("apples"),
        server("plums")
    );
    assert!(said.contains(&list), "{list}\nis not in\n{said}");

    let behind = "each of these lines stood there. What changed is behind one of them";
    write(&["apples", "plums"], "two");
    let said = asked(b"no\n");
    assert!(said.contains(behind) && said.contains(variable), "{said}");
    assert!(!said.contains("New or changed"), "{said}");
    write(&["apples"], "one");
    let said = asked(b"yes\n");
    assert!(
        said.contains(behind) && said.contains(&server("apples")),
        "{said}"
    );
    let said = asked(b"no\n");
    assert!(!said.contains(LISTS), "{said}");
}

/// Where another user may write into the folder of the transcripts, a launch says before it asks that no reply will
/// be shown, and with `--yes` too. It goes all the same, and says nothing of it where the folder is the person's own.
#[test]
fn a_launch_whose_replies_hive_would_not_show_says_so_before_it_asks() {
    let at = At::new("steer-launch-unseen");
    let shop = at.folder("shop");
    let transcripts = at
        .home
        .folder()
        .join("person")
        .join(".claude")
        .join("projects");
    std::fs::create_dir_all(&transcripts).expect("the folder of the transcripts");
    let says = "Hive will show no reply of this session and count none of its requests";
    let words = ["--brief", "Go on.", "--yes"];
    for others in [false, true] {
        others_may_write(&transcripts, others);
        let asked = at.launch(&takes(), &shop, &words[..2], b"yes\n");
        assert_eq!(asked.code, Code::Done, "{}", asked.errors);
        let (question, _) = asked.errors.split_once("Type yes").expect("it asks");
        assert_eq!(question.contains(says), others, "{question}");
        let ran = at.launch(&takes(), &shop, &words, b"");
        assert_eq!(ran.code, Code::Done, "{}", ran.errors);
        assert_eq!(ran.errors.contains(says), others, "{}", ran.errors);
    }
    others_may_write(&transcripts, false);
}

/// Where the order may give one of several accounts, the line is said for the profile whose replies would not be shown,
/// wherever it stands in the order, and for no other one.
#[test]
fn a_profile_of_the_list_whose_replies_hive_would_not_show_is_named() {
    let at = At::new("steer-launch-unseen-of-two");
    let accounts = [
        account(1, "home", "subscription", ".claude"),
        account(2, "studio", "subscription", ".claude-studio"),
    ];
    at.write("hive/accounts.toml", &accounts.concat());
    at.set_up(".claude-studio");
    let shop = at.folder("shop");
    let names = [
        (
            ".claude",
            "the default profile, which is the profile of the account home",
        ),
        (".claude-studio", "the profile of the account studio"),
    ];
    for (profile, name) in names {
        let transcripts = at
            .home
            .folder()
            .join("person")
            .join(profile)
            .join("projects");
        std::fs::create_dir_all(&transcripts).expect("the folder of the transcripts");
        others_may_write(&transcripts, true);
        let ran = at.launch(&takes(), &shop, &["--brief", "Go on."], b"yes\n");
        others_may_write(&transcripts, false);
        assert_eq!(ran.code, Code::Done, "{}", ran.errors);
        let says = "Hive will show no reply of it";
        assert_eq!(ran.errors.matches(says).count(), 1, "{}", ran.errors);
        let line = format!("Where this session runs on {name}, {says}");
        assert!(ran.errors.contains(&line), "{line}: {}", ran.errors);
    }
}

/// The yes to the list is typed at a terminal: neither `--yes` nor a pipe gives it. Both say the whole list and
/// launch nothing, and both go on where nothing is brought, and where the yes stands.
#[test]
fn neither_yes_as_a_word_nor_a_pipe_says_yes_to_a_list() {
    let mut at = At::new("steer-launch-no-word");
    let shop = at.folder("shop");
    let script = ["--brief", "Go on.", "--yes"];
    let pipe = &script[..2];
    let goes = |at: &mut At, is_terminal, words: &[&str]| {
        at.is_terminal = is_terminal;
        let stub = takes();
        let ran = at.launch(&stub, &shop, words, b"yes\n");
        let sent = stub.commands.borrow().len();
        (ran, sent)
    };
    let ways = [(true, &script[..]), (false, &script[..]), (false, pipe)];
    for (is_terminal, words) in ways {
        let (ran, sent) = goes(&mut at, is_terminal, words);
        assert_eq!((ran.code, sent), (Code::Done, 1), "{}", ran.errors);
        assert!(!ran.errors.contains(LISTS), "{}", ran.errors);
    }
    at.write(SETTINGS, &with_hook("./left.sh", &[]));
    for (is_terminal, words) in ways {
        let (ran, sent) = goes(&mut at, is_terminal, words);
        assert_eq!((ran.code, sent), (Code::Failed, 0), "{}", ran.errors);
        assert!(ran.errors.contains("\"./left.sh\""), "{}", ran.errors);
        assert!(!ran.errors.contains("Type yes"), "{}", ran.errors);
        let ends = format!("hive steer launch: {NOT_ASKED}\n");
        assert!(ran.errors.ends_with(&ends), "{}", ran.errors);
        assert_eq!(at.said(), "", "no yes is kept");
    }
    goes(&mut at, true, pipe);
    for (is_terminal, words) in ways {
        let (ran, sent) = goes(&mut at, is_terminal, words);
        assert_eq!((ran.code, sent), (Code::Done, 1), "{}", ran.errors);
        assert!(!ran.errors.contains("./left.sh"), "{}", ran.errors);
    }
}

/// While events of the log are not known, the question says how many, and the yes goes with the launch as their
/// number, each time anew. Neither `--yes` nor a pipe gives it. Where a list needs a yes too, the refusal says that the
/// one to the events is asked for at each launch all the same.
#[test]
fn events_that_are_not_known_need_the_yes_of_the_person_to_each_launch() {
    let mut at = At::new("steer-launch-unknown");
    let shop = at.folder("shop");
    let words = ["--brief", "Go on.", "--yes"];
    let goes = |at: &mut At, is_terminal, words: &[&str], input: &[u8], unknown| {
        at.is_terminal = is_terminal;
        let stub = Stub { unknown, ..takes() };
        let ran = at.launch(&stub, &shop, words, input);
        let sent = (!stub.commands.borrow().is_empty()).then(|| body(&stub).1);
        (ran, sent)
    };
    let says = "What 2 events of Hive's log said is lost, and a stop or a limit of yours may be among them (`hive db check` names them).";
    for (is_terminal, words) in [
        (true, &words[..]),
        (false, &words[..]),
        (false, &words[..2]),
    ] {
        let (ran, sent) = goes(&mut at, is_terminal, words, b"yes\n", Some(2));
        assert_eq!((ran.code, sent), (Code::Failed, None), "{}", ran.errors);
        assert!(ran.errors.starts_with(says), "{}", ran.errors);
        assert!(!ran.errors.contains("Type yes"), "{}", ran.errors);
        let ends = format!("hive steer launch: {NOT_ASKED_OF_EVENTS}\n");
        assert!(ran.errors.ends_with(&ends), "{}", ran.errors);
    }
    for _ in 0..2 {
        let (ran, sent) = goes(&mut at, true, &words[..2], b"yes\n", Some(2));
        assert_eq!(ran.code, Code::Done, "{}", ran.errors);
        assert!(ran.errors.contains(says), "{}", ran.errors);
        assert_eq!(sent.expect("it is sent")["unknown_events"], 2);
    }
    let (ran, sent) = goes(&mut at, true, &words[..2], b"no\n", Some(2));
    assert_eq!((ran.code, sent), (Code::Failed, None), "{}", ran.errors);
    assert!(
        ran.errors.ends_with(&format!("{NOT_SAID}\n")),
        "{}",
        ran.errors
    );
    let (ran, sent) = goes(&mut at, true, &words[..2], b"yes\n", None);
    assert!(!ran.errors.contains("is lost"), "{}", ran.errors);
    let sent = sent.expect("it is sent");
    assert_eq!(sent.get("unknown_events"), None, "{sent}");
    at.write(SETTINGS, &with_hook("./left.sh", &[]));
    for (unknown, ends) in [(Some(2), NOT_ASKED_OF_BOTH), (None, NOT_ASKED)] {
        let (ran, sent) = goes(&mut at, true, &words, b"yes\n", unknown);
        assert_eq!((ran.code, sent), (Code::Failed, None), "{}", ran.errors);
        assert!(ran.errors.contains("\"./left.sh\""), "{}", ran.errors);
        assert_eq!(ran.errors.contains(says), unknown.is_some());
        let ends = format!("hive steer launch: {ends}\n");
        assert!(ran.errors.ends_with(&ends), "{}", ran.errors);
    }
}

/// Those of the events that a damaged index only hides are said apart, in the question and where nobody can be asked, and the
/// yes names the number of all. Where the list of the daemon does not say how many they are, the rest is said as before.
#[test]
fn events_that_an_index_only_hides_are_said_apart_before_a_launch() {
    let at = At::new("steer-launch-hidden");
    let shop = at.folder("shop");
    let words = ["--brief", "Go on.", "--yes"];
    let says = "2 of these are only hidden by a damaged index: nothing of them is lost, and Hive makes that index anew where it can, once the rest is accepted.";
    let lost = lost(Told::new(NonZeroU64::new(3).expect("a number"), 0).into());
    for (hidden, apart) in [
        (Some(2), format!("{lost} {says}")),
        (Some(0), lost.clone()),
        (None, lost.clone()),
    ] {
        let stub = || Stub {
            unknown: Some(3),
            hidden,
            ..takes()
        };
        let ran = at.launch(&stub(), &shop, &words, b"");
        assert_eq!(ran.code, Code::Failed, "{}", ran.errors);
        assert!(
            ran.errors.starts_with(&format!("{apart}\n")),
            "{}",
            ran.errors
        );
        let asked = stub();
        let ran = at.launch(&asked, &shop, &words[..2], b"yes\n");
        assert_eq!(ran.code, Code::Done, "{}", ran.errors);
        let question = format!("{apart} Your yes counts for this launch alone.\n");
        assert!(ran.errors.contains(&question), "{}", ran.errors);
        assert_eq!(body(&asked).1["unknown_events"], 3);
    }
}

/// The yes stands before the launch is sent, since the daemon goes by it. A launch that the daemon does not take,
/// or of which nobody knows it, leaves none, and leaves the one that was kept before it.
#[test]
fn a_yes_stands_as_the_launch_is_sent_and_only_where_the_daemon_took_it() {
    let at = At::new("steer-launch-refused-yes");
    let shop = at.folder("shop");
    let words = ["--brief", "Go on."];
    let kept = |at: &At| at.said().matches("\"print\"").count();
    let others = [
        Then::Problem(422, "command_refused"),
        Then::Problem(409, "conflict"),
        Then::Other(500, None),
        Then::Nothing,
    ];
    let refused = |at: &At, before: usize| {
        for then in &others {
            let ran = at.launch(&Stub::new(then.clone()), &shop, &words, b"yes\n");
            assert!(ran.errors.contains(LISTS), "it is listed: {}", ran.errors);
            assert_ne!(ran.code, Code::Done, "{}", ran.errors);
            assert_eq!(kept(at), before, "{}", at.said());
        }
    };
    at.write(SETTINGS, &with_hook("one", &[]));
    refused(&at, 0);
    let stood = std::cell::Cell::new(0);
    let took = || {
        stood.set(kept(&at));
        takes().command("", b"").expect("an answer")
    };
    let ran = at.launch(&By(takes(), &took), &shop, &words, b"yes\n");
    assert_eq!(ran.code, Code::Done, "{}", ran.errors);
    assert_eq!((stood.get(), kept(&at)), (1, 1), "{}", at.said());
    let before = at.said();
    at.write(SETTINGS, &with_hook("two", &[]));
    refused(&at, 1);
    assert_eq!(at.said(), before, "the yes before it stands");
}

/// The yes is for what was shown: a file that changes while the question waits has none.
#[test]
fn what_changes_while_the_question_waits_has_no_yes() {
    let at = At::new("steer-launch-meanwhile");
    let shop = at.folder("shop");
    at.write(SETTINGS, &with_hook("./shown.sh", &[]));
    let change = || at.write(SETTINGS, &with_hook("./slipped-in.sh", &[]));
    let input = Meanwhile(Some(change), b"yes\n");
    let ran = at.launch_with(&takes(), &shop, &["--brief", "Go on."], input, &|_| None);
    assert!(ran.errors.contains("./shown.sh"), "{}", ran.errors);
    assert!(!ran.errors.contains("./slipped-in.sh"), "{}", ran.errors);
    let ran = at.launch(&takes(), &shop, &["--brief", "Go on."], b"no\n");
    let new = "New or changed since then:\n  hook         \"Stop\": \"./slipped-in.sh\"";
    assert!(ran.errors.contains(new), "{}", ran.errors);
}

/// Where the daemon finds no yes although the command holds one, the command says what that may be.
#[test]
fn a_daemon_that_finds_another_list_is_told_from_one_that_refuses() {
    let at = At::new("steer-launch-other-build");
    let shop = at.folder("shop");
    at.write(SETTINGS, &with_hook("one", &[]));
    for (words, finds) in [(NO_YES, true), ("for want of a tier", false)] {
        let mut problem = super::problem("command_refused");
        problem.message = format!("The folder brings things {words}.");
        let refuses = || Commanded::Refused(problem.clone());
        let daemon = By(takes(), &refuses);
        let ran = at.launch(&daemon, &shop, &["--brief", "Go on."], b"yes\n");
        assert_eq!(ran.code, Code::Failed, "{}", ran.errors);
        assert_eq!(ran.errors.contains(ANOTHER_BUILD), finds, "{}", ran.errors);
    }
}

/// While the accounts file does not load, a daemon that read a list before goes on by it, and this command knows no list. So
/// it refuses nothing, also where nobody set the default profile up: it says so, and the daemon decides. Where that one
/// asks for a yes the command says why it could not show what the yes is for.
#[test]
fn a_launch_is_left_to_the_daemon_while_the_accounts_file_does_not_load() {
    for is_set_up in [false, true] {
        let at = At::not_set_up("steer-launch-no-list");
        if is_set_up {
            at.set_up(".claude");
        }
        at.write("hive/accounts.toml", "nonsense = = 1\n");
        let shop = at.folder("shop");
        for words in WAYS {
            let stub = takes();
            let ran = at.launch(&stub, &shop, words, b"yes\n");
            let sent = stub.commands.borrow().len();
            assert_eq!((ran.code, sent), (Code::Done, 1), "{}", ran.errors);
            let says = "accounts.toml does not load now, so this command does not know on which";
            assert_eq!(ran.errors.matches(says).count(), 1, "{}", ran.errors);
            assert!(!ran.errors.contains("setup"), "{}", ran.errors);
            let asked = "the one that the daemon takes: the accounts file does not load now";
            let is_asked = ran.errors.contains("Type yes");
            assert_eq!(ran.errors.contains(asked), is_asked, "{}", ran.errors);
        }
        let mut problem = super::problem("command_refused");
        problem.message = format!("The folder brings things {NO_YES}.");
        let refuses = || Commanded::Refused(problem.clone());
        let ran = at.launch(&By(takes(), &refuses), &shop, WAYS[0], b"yes\n");
        assert_eq!(ran.code, Code::Failed, "{}", ran.errors);
        assert!(ran.errors.contains(NOT_SHOWN), "{}", ran.errors);
        assert!(!ran.errors.contains(ANOTHER_BUILD), "{}", ran.errors);
    }
}

/// Of an account that pays by a key the setup of its profile is said before the key, as the daemon asks for the key only
/// where the profile was set up. So it is for the default profile too, at which the command looks all the same.
#[test]
fn a_key_is_asked_for_once_the_profile_is_set_up() {
    let at = At::not_set_up("steer-launch-key-last");
    at.folder("person/.claude");
    let keyless = account(3, "paid", "api", ".claude").replace("key = ", "# key = ");
    at.write("hive/accounts.toml", &keyless);
    for (is_set_up, says) in [
        (false, "Hive did not set up this profile"),
        (
            true,
            "it pays by an API key, and the accounts file names none",
        ),
    ] {
        if is_set_up {
            at.set_up(".claude");
        }
        let why = at.without_a_session(&[], None);
        assert_eq!(why.len(), 1);
        assert!(why[0].1.starts_with(says), "{says}");
        assert_eq!(why[0].1.contains("API key"), is_set_up, "{says}");
    }
}

/// The settings of the administrator and the policy of the user bind a session on each profile, so an account on which
/// they let none start is named as one whose own settings do.
#[test]
fn an_account_is_named_where_the_settings_above_its_profile_let_no_launch_start() {
    let at = At::new("steer-launch-from-above");
    let list = account(1, "home", "subscription", ".claude");
    at.write("hive/accounts.toml", &list);
    assert_eq!(at.without_a_session(&[], None), []);
    at.write("managed.json", REFUSES);
    let managed = [at.home.folder().join("managed.json")];
    for (managed, policy) in [(&managed[..], None), (&[], Some(REFUSES))] {
        let why = at.without_a_session(managed, policy);
        assert_eq!(why.len(), 1);
        assert_eq!(why[0].0, "home");
        assert!(why[0].1.contains("disableAllHooks"));
    }
}

/// An account of the accounts file with one profile, of the kind `kind`.
fn account(n: u8, name: &str, kind: &str, profile: &str) -> String {
    let key = match kind {
        "api" => format!("key = \"{}\"\n", handle(name)),
        _ => String::new(),
    };
    format!(
        "[[account]]\nid = \"019af463-8f9b-7003-8203-0405060708{n:02}\"\nname = \"{name}\"\nprovider = \"anthropic\"\nkind = \"{kind}\"\n{key}\n  [[account.profile]]\n  harness = \"claude-code\"\n  config_dir = \"~/{profile}\"\n\n"
    )
}

/// The daemon may place the session on an account of the accounts file, so what the profile of each one brings is
/// listed once, under all of its names, and of one that pays by a key that is said. A profile that was set up for
/// another home or whose folder is gone gets no launch, so nothing of what it brings is listed, and the question says of
/// each that no session starts on it, and why.
#[test]
fn each_profile_that_the_launch_may_run_on_is_listed_once() {
    let at = At::not_set_up("steer-launch-accounts");
    let accounts = [
        account(1, "home", "subscription", ".claude"),
        account(2, "studio", "subscription", ".claude-studio"),
        account(3, "paid", "api", ".claude-paid"),
        account(4, "other", "subscription", ".claude-other"),
        account(5, "gone", "subscription", ".claude-gone"),
    ];
    at.write("hive/accounts.toml", &accounts.concat());
    at.stores(&[("paid", Delivery::Environment)]);
    for profile in [".claude", ".claude-studio", ".claude-paid", ".claude-other"] {
        if profile == ".claude-other" {
            at.set_up_for(&at.folder("other-hive"), profile);
        } else {
            at.set_up(profile);
        }
        let head =
            format!("---\nhooks:\n  Stop:\n    - hooks:\n        - command: .{profile}.sh\n---\n");
        at.write(&format!("person/{profile}/skills/pears/SKILL.md"), &head);
    }
    let shop = at.folder("shop");
    let ran = at.launch(&takes(), &shop, &["--brief", "Go on."], b"yes\n");
    for (names, command) in [
        (
            "the default profile, which is the profile of the account home",
            "..claude.sh",
        ),
        ("the profile of the account studio", "..claude-studio.sh"),
        (
            "the profile of the account paid, which pays by an API key",
            "..claude-paid.sh",
        ),
    ] {
        let list = format!(
            "from the folder and from {names}:\n  hook         \"Stop\": \"{command}\"  (the profile's skills/pears/SKILL.md)\n"
        );
        assert_eq!(
            ran.errors.matches(&list).count(),
            1,
            "{list}\n{}",
            ran.errors
        );
    }
    assert_eq!(
        ran.errors.matches("Beside what Hive").count(),
        3,
        "{}",
        ran.errors
    );
    assert!(
        ran.errors.contains("  profile  that of the first account in your order that takes a session then, of: the default profile, which is the profile of the account home; the profile of the account studio; the profile of the account paid, which pays by an API key\n"),
        "{}",
        ran.errors
    );
    for says in [
        "Hive starts no session on the account other: Hive did not set up its profile in ",
        "Hive starts no session on the account gone: its profile is in ",
    ] {
        let asks = ran.errors.find("Type yes");
        let said = ran.errors.find(says);
        assert!(said.is_some() && said < asks, "{says}: {}", ran.errors);
    }
    for kept in [".claude-studio", ".claude-paid"] {
        assert!(at.said().contains(kept), "{}", at.said());
    }
    assert!(!at.said().contains(".claude-other"), "{}", at.said());
}

/// Where the one account of the list pays by a key that the vault holds, the launch goes to the daemon, which says whether
/// the session gets that key in its project.
#[test]
fn a_launch_goes_to_the_daemon_where_the_one_account_pays_by_a_key() {
    let at = At::new("steer-launch-by-key");
    at.write(
        "hive/accounts.toml",
        &account(3, "paid", "api", ".claude-paid"),
    );
    at.stores(&[("paid", Delivery::Environment)]);
    at.set_up(".claude-paid");
    let shop = at.folder("shop");
    for words in WAYS {
        let stub = takes();
        let ran = at.launch(&stub, &shop, words, b"yes\n");
        let sent = stub.commands.borrow().len();
        assert_eq!((ran.code, sent), (Code::Done, 1), "{}", ran.errors);
    }
}

/// Nobody counts what a session costs on a profile whose conversations the daemon does not read, so on the account
/// that pays by a key the daemon takes no launch then, and the command says so in its words before it asks. It ends there
/// where no other account is left.
#[test]
fn an_account_that_pays_by_a_key_gets_no_launch_where_hive_could_not_count() {
    let at = At::new("steer-launch-uncounted");
    let paid = account(3, "paid", "api", ".claude-paid");
    let both = account(1, "home", "subscription", ".claude") + &paid;
    at.stores(&[("paid", Delivery::Environment)]);
    at.set_up(".claude-paid");
    let transcripts = at.home.folder().join("person/.claude-paid/projects");
    std::fs::create_dir_all(&transcripts).expect("the folder of the transcripts");
    let says = "Hive starts no session on the account paid: it pays by an API key. Hive could not count what a session costs there, so no budget would hold it.";
    let shop = at.folder("shop");
    for (others, list, goes) in [
        (true, &paid, false),
        (true, &both, true),
        (false, &paid, true),
    ] {
        others_may_write(&transcripts, others);
        at.write("hive/accounts.toml", list);
        for words in WAYS {
            let stub = takes();
            let ran = at.launch(&stub, &shop, words, b"yes\n");
            let sent = stub.commands.borrow().len();
            let wanted = if goes { Code::Done } else { Code::Failed };
            assert_eq!(
                (ran.code, sent),
                (wanted, usize::from(goes)),
                "{}",
                ran.errors
            );
            assert_eq!(
                ran.errors.matches(says).count(),
                usize::from(others),
                "{}",
                ran.errors
            );
            // A profile would not help here, so nobody is sent to the setup.
            let none = "So no account of your list is left on which Hive may start a session here.";
            assert_eq!(ran.errors.contains(none), !goes, "{}", ran.errors);
            assert!(!ran.errors.contains("hive setup claude"), "{}", ran.errors);
            assert!(!ran.errors.contains("works all the same"), "{}", ran.errors);
            if let Some(asks) = ran.errors.find("Type yes") {
                let said = ran.errors.find(says);
                assert!(
                    goes && said.is_none_or(|said| said < asks),
                    "{}",
                    ran.errors
                );
            }
        }
    }

    // On an account with a login nothing is paid by the request, so it is said and the launch goes.
    let transcripts = at.home.folder().join("person/.claude/projects");
    std::fs::create_dir_all(&transcripts).expect("the folder of the transcripts");
    others_may_write(&transcripts, true);
    at.write("hive/accounts.toml", &both);
    let ran = at.launch(&takes(), &shop, WAYS[1], b"");
    others_may_write(&transcripts, false);
    assert_eq!(ran.code, Code::Done, "{}", ran.errors);
    assert!(ran.errors.contains("works all the same"), "{}", ran.errors);
}

/// Where the settings of the only profile let no launch start, the command says which file and which name it is,
/// and no value. It asks nothing, sends nothing and keeps no yes, with `--yes` too, whatever the folder brings.
#[test]
fn what_refuses_a_start_is_said_and_nothing_is_asked() {
    let at = At::new("steer-launch-refused");
    at.write(SETTINGS, &with_hook("./one.sh", &[]));
    let shop = at.folder("shop");
    let policy = "the policy in the registry of the user";
    let local = "work/shop/.claude/settings.local.json";
    let of_local = "the workspace's .claude/settings.local.json";
    let model = r#"{"env": {"ANTHROPIC_MODEL": "plum-jam"}}"#;
    let helper = r#"{"apiKeyHelper": "plum-jam"}"#;
    for (file, text, named, what) in [
        (
            "managed.json",
            r#"{"allowManagedHooksOnly": true}"#,
            "the managed settings of the machine",
            "allowManagedHooksOnly",
        ),
        (
            "person/.claude/remote-settings.json",
            r#"{"disableAllHooks": true}"#,
            "the profile's remote-settings.json",
            "disableAllHooks",
        ),
        (
            "policy.json",
            r#"{"disableAllHooks": true}"#,
            policy,
            "disableAllHooks",
        ),
        ("policy.json", "{,}", policy, "does not read as JSON"),
        (local, model, of_local, "ANTHROPIC_MODEL"),
        (local, helper, of_local, "apiKeyHelper"),
        (local, "plum-jam", of_local, "does not read as JSON"),
        (
            local,
            r#"{"disableAllHooks": true}"#,
            of_local,
            "disableAllHooks",
        ),
    ] {
        at.write(file, text);
        for words in [&["--brief", "Go on."][..], &["--brief", "Go on.", "--yes"]] {
            let stub = takes();
            let ran = at.launch(&stub, &shop, words, b"yes\n");
            let line = (ran.errors.lines())
                .find(|line| line.starts_with("Hive starts no session on the default profile: "))
                .unwrap_or_else(|| panic!("{file}: {}", ran.errors));
            assert!(line.contains(named) && line.contains(what), "{line}");
            for never in ["plum-jam", "./one.sh", "Type yes"] {
                assert!(!ran.errors.contains(never), "{file}: {}", ran.errors);
            }
            let ends = format!("hive steer launch: {NOT_STARTED}\n");
            assert!(ran.errors.ends_with(&ends), "{file}: {}", ran.errors);
            assert_eq!(ran.code, Code::Failed, "{file}");
            assert_eq!(stub.commands.borrow().len(), 0, "{file}: {}", ran.errors);
            assert_eq!(at.said(), "", "{file}");
        }
        at.write(file, "{}");
    }
    let ran = at.launch(&takes(), &shop, &["--brief", "Go on."], b"yes\n");
    assert!(ran.errors.contains("./one.sh"), "{}", ran.errors);
    assert_ne!(at.said(), "");
}

/// The two ways to launch: with the question, and with `--yes`.
const WAYS: [&[&str]; 2] = [&["--brief", "Go on."], &["--brief", "Go on.", "--yes"]];

/// The settings of a profile with which no launch may start.
const REFUSES: &str = r#"{"disableAllHooks": true}"#;

/// Where the settings of the profile of one account refuse and that of another one is left, the refusal is said,
/// before the question too, and the launch goes on: the daemon places it by the order of the list, and the default
/// profile is one of the list as any other. Where none is left that reads, the command ends there.
#[test]
fn a_launch_goes_on_where_the_profile_of_one_account_is_left() {
    let at = At::new("steer-launch-refused-one");
    let accounts = [
        account(1, "home", "subscription", ".claude"),
        account(2, "studio", "subscription", ".claude-studio"),
    ];
    at.write("hive/accounts.toml", &accounts.concat());
    at.set_up(".claude-studio");
    let shop = at.folder("shop");
    let launch = |words: &[&str], names: &str| {
        let stub = takes();
        let ran = at.launch(&stub, &shop, words, b"yes\n");
        let says = format!("Hive starts no session on {names}: ");
        assert_eq!(ran.errors.matches(&says).count(), 1, "{}", ran.errors);
        let sent = stub.commands.borrow().len();
        (ran, says, sent)
    };
    let names = "the default profile, which is the profile of the account home";
    for (refuses, names, left) in [
        (
            ".claude-studio",
            "the profile of the account studio",
            ".claude",
        ),
        (".claude", names, ".claude-studio"),
    ] {
        let settings = format!("person/{refuses}/remote-settings.json");
        at.write(&settings, REFUSES);
        for words in WAYS {
            let (ran, says, sent) = launch(words, names);
            assert_eq!((ran.code, sent), (Code::Done, 1), "{}", ran.errors);
            if let Some(asks) = ran.errors.find("Type yes") {
                assert!(ran.errors.find(&says) < Some(asks), "{}", ran.errors);
            }
        }
        // The one that is left does not read, and then refuses as well.
        let (odd, other) = (
            format!("person/{left}/agents/odd.md"),
            format!("person/{left}/remote-settings.json"),
        );
        for (file, text, last) in [
            (&odd, " ".repeat(2 * 1024 * 1024), NOT_READ),
            (&other, REFUSES.to_owned(), NOT_STARTED),
        ] {
            at.write(file, &text);
            for words in WAYS {
                let (ran, _, sent) = launch(words, names);
                assert_eq!((ran.code, sent), (Code::Failed, 0), "{}", ran.errors);
                assert!(!ran.errors.contains("Type yes"), "{}", ran.errors);
                let ends = format!("hive steer launch: {last}\n");
                assert!(ran.errors.ends_with(&ends), "{}", ran.errors);
            }
        }
        for (file, text) in [(&settings, "{}"), (&odd, ""), (&other, "{}")] {
            at.write(file, text);
        }
    }
}

/// Once accounts are listed the default profile is asked about only where one of them names it: one that was never set
/// up holds no launch up, and nothing is said of it. Where the list leaves no profile, the command ends there with the
/// lines that bring the default one in.
#[test]
fn a_default_profile_that_no_account_names_counts_for_nothing() {
    let at = At::not_set_up("steer-launch-unlisted");
    at.write(
        "hive/accounts.toml",
        &account(2, "studio", "subscription", ".claude-studio"),
    );
    let shop = at.folder("shop");
    for words in WAYS {
        let stub = takes();
        let ran = at.launch(&stub, &shop, words, b"yes\n");
        assert_eq!(ran.code, Code::Failed, "{}", ran.errors);
        assert!(stub.commands.borrow().is_empty(), "{}", ran.errors);
        for says in ["No account of your list", UNLISTED, NOT_STARTED] {
            assert_eq!(
                ran.errors.matches(says).count(),
                1,
                "{says}: {}",
                ran.errors
            );
        }
    }
    at.set_up(".claude-studio");
    for words in WAYS {
        let stub = takes();
        let ran = at.launch(&stub, &shop, words, b"yes\n");
        let sent = stub.commands.borrow().len();
        assert_eq!((ran.code, sent), (Code::Done, 1), "{}", ran.errors);
        assert!(!ran.errors.contains("default profile"), "{}", ran.errors);
    }
}

/// Where the first account names a default profile that Hive did not set up, or not any more, the launch goes on the second
/// one. So the command says of the first that no session starts there, by its name, and not that nothing would report this
/// one. Without the second account it says the same and launches nothing.
#[test]
fn a_default_profile_of_the_list_that_was_not_set_up_is_said_by_its_name() {
    let at = At::not_set_up("steer-launch-taken-back");
    let default = at.home.folder().join("person").join(".claude");
    std::fs::create_dir_all(default).expect("the folder of the default profile");
    at.set_up(".claude-studio");
    let own = account(1, "own", "subscription", ".claude");
    let studio = account(2, "studio", "subscription", ".claude-studio");
    let shop = at.folder("shop");
    let says = "Hive starts no session on the default profile, which is the profile of the account own: Hive did not set up this profile, so nothing would report the session: run hive setup claude first.\n";
    for (list, goes) in [(format!("{own}{studio}"), true), (own.clone(), false)] {
        at.write("hive/accounts.toml", &list);
        for words in WAYS {
            let stub = takes();
            let ran = at.launch(&stub, &shop, words, b"yes\n");
            let sent = stub.commands.borrow().len();
            assert_eq!(sent, usize::from(goes), "{}", ran.errors);
            assert!(ran.errors.contains(says), "{}", ran.errors);
            assert!(!ran.errors.contains(SET_UP_FIRST), "{}", ran.errors);
        }
    }
}

/// Each reason for which no session can start on an account, whatever the project is, is one of the launch and one of the
/// list of the accounts, in the same words. The launch goes on the account that is left, and nowhere without it. An
/// account of which neither says anything takes the launch.
#[test]
fn the_launch_and_the_list_of_the_accounts_say_the_same_of_each_account() {
    let at = At::new("steer-launch-beside");
    let folder = |name: &str| at.home.folder().join("person").join(name);
    for name in ["spare", "off", "stripped", "paid", "helper", "stored"] {
        at.set_up(&format!(".claude-{name}"));
    }
    at.write("person/.claude-off/remote-settings.json", REFUSES);
    at.write("person/.claude-stripped/settings.json", "{}");
    std::fs::create_dir_all(folder(".claude-bare")).expect("a folder that nobody set up");
    at.set_up_for(&at.folder("other-hive"), ".claude-other");
    at.stores(&[
        ("helper", Delivery::Helper),
        ("stored", Delivery::Environment),
    ]);
    let spare = account(1, "spare", "subscription", ".claude-spare");
    let own = |name: &str, kind: &str| account(2, name, kind, &format!(".claude-{name}"));
    let keyless = own("paid", "api").replace("key = ", "# key = ");
    let codex = own("codex", "subscription").replace("claude-code", "codex");
    let elsewhere = own("paid", "api").replace("\"anthropic\"", "\"openai\"");
    link_to(&folder(".claude-spare"), &folder(".claude-shared"));
    let shop = at.folder("shop");
    for (name, entry, says) in [
        ("codex", codex, "it has no profile of Claude Code"),
        ("gone", own("gone", "subscription"), "which is not there"),
        ("bare", own("bare", "subscription"), "Hive did not set up"),
        ("other", own("other", "subscription"), "Hive did not set up"),
        (
            "off",
            own("off", "subscription"),
            "`disableAllHooks` in the profile",
        ),
        (
            "stripped",
            own("stripped", "subscription"),
            "not set up for Hive",
        ),
        ("paid", keyless, "names none for it"),
        ("paid", elsewhere, "with a key of anthropic alone"),
        ("paid", own("paid", "api"), "holds no handle"),
        ("helper", own("helper", "api"), "has the delivery helper"),
        (
            "shared",
            own("shared", "subscription"),
            "has the folder of the account spare",
        ),
        ("stored", own("stored", "api"), ""),
        ("own", account(2, "own", "subscription", ".claude"), ""),
    ] {
        at.write("hive/accounts.toml", &(spare.clone() + &entry));
        let listed = at.without_a_session(&[], None);
        let why = match &listed[..] {
            [] => "",
            [(of, why)] if of == name => why,
            _ => panic!("{name}: {} accounts", listed.len()),
        };
        assert_eq!(why.is_empty(), says.is_empty(), "{name}");
        assert!(why.contains(says), "{name}: {says}");
        // The second account has the folder of the first, so it takes no session with the first alone.
        let alone = (name != "shared").then_some((&entry, says.is_empty()));
        for (list, goes) in [(&(spare.clone() + &entry), true)].into_iter().chain(alone) {
            at.write("hive/accounts.toml", list);
            for words in WAYS {
                let stub = takes();
                let ran = at.launch(&stub, &shop, words, b"yes\n");
                let sent = stub.commands.borrow().len();
                assert_eq!(sent, usize::from(goes), "{name}: {}", ran.errors);
                let starts_none = ran.errors.contains("Hive starts no session on ");
                assert_eq!(starts_none, !why.is_empty(), "{name}: {}", ran.errors);
                assert!(ran.errors.contains(why), "{name}: {}", ran.errors);
            }
        }
    }
}

/// A default profile that was never set up, that was set up for another home or whose folder is gone is said, with
/// the command that sets it up. Nothing is asked and nothing is sent. What the folder sets is said beside it where the look comes to that.
#[test]
fn a_default_profile_that_was_not_set_up_is_said_and_nothing_is_asked() {
    for (what, names_the_folder) in [("never", false), ("for another", true), ("gone", false)] {
        let at = At::not_set_up(&format!("steer-launch-{}", what.replace(' ', "-")));
        match what {
            "for another" => at.set_up_for(&at.folder("other-hive"), ".claude"),
            "gone" => {
                at.set_up(".claude");
                let profile = at.home.folder().join("person").join(".claude");
                std::fs::remove_dir_all(profile).expect("the folder goes");
            }
            _ => {}
        }
        at.write(
            "work/shop/.claude/settings.local.json",
            r#"{"env": {"ANTHROPIC_MODEL": "plum-jam"}}"#,
        );
        for words in WAYS {
            let stub = takes();
            let ran = at.launch(&stub, &at.folder("shop"), words, b"yes\n");
            let says = format!("{SET_UP_FIRST}\n");
            assert_eq!(
                ran.errors.matches(&says).count(),
                1,
                "{what}: {}",
                ran.errors
            );
            let of_the_folder = "on the default profile: the workspace's .claude/settings.local.json sets ANTHROPIC_MODEL";
            let is_named = ran.errors.contains(of_the_folder);
            assert_eq!(is_named, names_the_folder, "{what}: {}", ran.errors);
            assert!(!ran.errors.contains("Type yes"), "{what}: {}", ran.errors);
            assert!(!ran.errors.contains("plum-jam"), "{what}: {}", ran.errors);
            let ends = format!("hive steer launch: {NOT_STARTED}\n");
            assert!(ran.errors.ends_with(&ends), "{what}: {}", ran.errors);
            assert_eq!(ran.code, Code::Failed, "{what}");
            assert!(
                stub.commands.borrow().is_empty(),
                "{what}: it sends nothing"
            );
        }
    }
}

/// A file that does not read is said with its reason, and no yes is kept for it. Where the default profile
/// is left the person is asked, and where it is not the command ends there.
#[test]
fn where_nobody_knows_what_is_brought_nothing_is_asked() {
    let at = At::new("steer-launch-unread");
    let accounts = [
        account(1, "home", "subscription", ".claude"),
        account(2, "studio", "subscription", ".claude-studio"),
    ];
    at.write("hive/accounts.toml", &accounts.concat());
    at.set_up(".claude-studio");
    let shop = at.folder("shop");
    let too_long = " ".repeat(2 * 1024 * 1024);
    at.write("person/.claude-studio/agents/odd.md", &too_long);
    let says = |place: &str| format!("  does not read {place}: ");
    let launch = |words: &[&str]| {
        let stub = takes();
        let ran = at.launch(&stub, &shop, words, b"yes\n");
        let sent = stub.commands.borrow().len();
        (ran, sent)
    };
    for words in [&["--brief", "Go on."][..], &["--brief", "Go on.", "--yes"]] {
        let (ran, sent) = launch(words);
        assert!(
            ran.errors.contains(&says("the profile's agents/odd.md")),
            "{}",
            ran.errors
        );
        assert_eq!((ran.code, sent), (Code::Done, 1), "{}", ran.errors);
        assert_eq!(at.said(), "");
    }
    at.write("work/shop/.mcp.json", &too_long);
    for words in [&["--brief", "Go on."][..], &["--brief", "Go on.", "--yes"]] {
        let (ran, sent) = launch(words);
        assert!(
            ran.errors.contains(&says("the workspace's .mcp.json")),
            "{}",
            ran.errors
        );
        assert_eq!((ran.code, sent), (Code::Failed, 0), "{}", ran.errors);
        assert!(
            ran.errors
                .ends_with(&format!("hive steer launch: {NOT_READ}\n")),
            "{}",
            ran.errors
        );
        assert!(!ran.errors.contains("Type yes"), "{}", ran.errors);
        assert_eq!(at.said(), "");
    }
}

/// A flood of one kind is counted, so that it pushes nothing else out of the window, and `--yes` says it whole.
#[test]
fn a_long_list_is_counted_by_its_kinds() {
    let at = At::new("steer-launch-long");
    let server = |n: usize| (format!("tool{n:03}"), json!({"command": "npx"}));
    let servers = Value::Object((0..LINES + 10).map(server).collect());
    at.write(
        "work/shop/.mcp.json",
        &json!({"mcpServers": servers}).to_string(),
    );
    let settings = |hooks: &[&str]| {
        let hook = |command: &&str| json!({"type": "command", "command": command});
        let hooks: Vec<Value> = hooks.iter().map(hook).collect();
        let settings = json!({"env": {"PEARS": "one"}, "hooks": {"Stop": [{"hooks": hooks}]}});
        at.write(SETTINGS, &settings.to_string());
    };
    settings(&["./one.sh"]);
    let shop = at.folder("shop");
    let ran = at.launch(&takes(), &shop, &["--brief", "Go on."], b"no\n");
    let count = |errors: &str, kind: &str| errors.matches(&format!("\n  {kind:<12} ")).count();
    assert_eq!(count(&ran.errors, "hook"), 1, "{}", ran.errors);
    assert_eq!(count(&ran.errors, "server"), LINES, "{}", ran.errors);
    for more in [
        "  server       11 more are not shown here",
        "  variables    1 more are not shown here",
    ] {
        assert!(ran.errors.contains(more), "{more}: {}", ran.errors);
    }
    let ran = at.launch(&takes(), &shop, &["--brief", "Go on.", "--yes"], b"");
    assert_eq!(count(&ran.errors, "server"), LINES + 10, "{}", ran.errors);
    assert!(!ran.errors.contains("not shown here"), "{}", ran.errors);

    // What is new and what stood there share the lines: here two hooks and 48 servers.
    at.launch(&takes(), &shop, &["--brief", "Go on."], b"yes\n");
    settings(&["./one.sh", "./two.sh"]);
    let ran = at.launch(&takes(), &shop, &["--brief", "Go on."], b"no\n");
    assert_eq!(count(&ran.errors, "hook"), 2, "{}", ran.errors);
    let more = "  server       12 more are not shown here";
    assert!(ran.errors.contains(more), "{more}: {}", ran.errors);
}

/// Each kind of thing has its line, a mod first, and a long command is cut with its length. No value of a
/// variable is said.
#[test]
fn each_thing_that_is_brought_has_its_line() {
    let at = At::new("steer-launch-kinds");
    at.write("managed.json", "{}");
    let settings = json!({
        "enabledPlugins": {"plums@orchard": true},
        "awsAuthRefresh": "sign-in",
        "env": {"BASH_ENV": "./value.sh", "PEARS": "a value"},
        "permissions": {"allow": ["Write", "Read(a)"], "defaultMode": "acceptEdits", "additionalDirectories": ["../next"]},
        "hooks": {"Stop": [{"matcher": "x", "hooks": [{"type": "command", "command": "w".repeat(300)}]}]},
    });
    at.write(SETTINGS, &settings.to_string());
    at.write(
        "work/shop/.mcp.json",
        r#"{"mcpServers": {"ledger": {"command": "npx", "args": ["ledger", "--api-key", "planted"]}}}"#,
    );
    let grafts = "work/shop/.claude/skills/grafts";
    at.write(&format!("{grafts}/.claude-plugin/plugin.json"), "{}");
    at.write(
        &format!("{grafts}/hooks/hooks.json"),
        r#"{"modules": ["./a.js"]}"#,
    );
    at.write("work/shop/.claude/agents/odd.md", "---\nlater: [\n---\n");
    let shop = at.folder("shop");
    let ran = at.launch(&takes(), &shop, &["--brief", "Go on."], b"no\n");
    let mut last = 0;
    for (kind, says) in [
        ("mod", "grafts"),
        ("hook", "www ... ("),
        ("server", "\"ledger\": \"npx ledger --api-key ...\""),
        ("plugin", "plums@orchard"),
        ("mode", "\"acceptEdits\""),
        ("variables", "\"BASH_ENV\", \"PEARS\""),
        ("setting", "awsAuthRefresh"),
        ("file", ".claude/agents/odd.md"),
        ("folder", "\"../next\""),
        ("allows", "\"Write\""),
        ("", "By a variable a shell or a program may take up"),
        (
            "",
            "A mod runs inside the harness, and may let a call through",
        ),
        ("managed", "the policy of whoever runs the machine"),
        (
            "and",
            "1 rule that allows some calls of a tool: \"Read(a)\"",
        ),
    ] {
        let start = format!("  {kind:<12} ");
        let mut lines = ran.errors.lines().enumerate();
        let at = lines.position(|(_, line)| line.starts_with(&start) && line.contains(says));
        let at = at.unwrap_or_else(|| panic!("{kind}: {says}\n{}", ran.errors));
        assert!(at > last, "{kind} stands in its order: {}", ran.errors);
        last = at;
    }
    for hidden in ["value.sh", "a value", "planted"] {
        assert!(!ran.errors.contains(hidden), "{}", ran.errors);
    }
}
