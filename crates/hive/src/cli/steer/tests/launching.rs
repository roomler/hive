//! `hive steer launch` and `hive steer prompt` against a daemon of a unit test, over a home and its
//! definition files on the disk: what the question says of the session, what goes to the daemon, and what
//! is refused before anything does.

use std::ffi::OsString;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use hive_core::clock::Draw;
use hive_core::id::{NodeId, RANDOM_BYTES, WorkspaceId};
use hive_core::time::Timestamp;
use hive_registry::file::Disk as FilesOnDisk;
use hive_testkit::runner::home::Home as TestHome;
use serde_json::{Value, json};

use super::super::launch::{self, Here, MAY_STAND, NOT_LAUNCHED, TEXT_MOST};
use super::{EVENT, Ran, SESSION, Stub, Then, fake, nothing};
use crate::cli::code::Code;
use crate::cli::out::{Out, Style};
use crate::cli::words::{Asked, Call, engine};
use crate::daemon::defined::folder_there;
use crate::daemon::ids::{kept, write_ids};

/// The projects of the tests.
const SHOP: &str = "019af463-8f9b-7001-8203-0405060708a1";
const FARM: &str = "019af463-8f9b-7001-8203-0405060708a2";

/// A home with the projects `shop` and `farm`, each with a folder, and a router file of its own.
struct At {
    home: TestHome,
}

impl At {
    fn new(label: &str) -> Self {
        let at = Self {
            home: TestHome::new(label).expect("a home of the test"),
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
    fn launch(&self, stub: &Stub, folder: &Path, words: &[&str], input: &[u8]) -> Ran {
        self.launch_with(stub, folder, words, input, &|_| None)
    }

    fn launch_with(
        &self,
        stub: &Stub,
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
        };
        let words: Vec<&str> = ["steer", "launch"].iter().chain(words).copied().collect();
        called(&self.hive(), &words, input, |call| {
            launch::launch(call, stub, &here)
        })
    }
}

/// Runs `does` with the words as the dispatcher reads them.
fn called(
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

/// A daemon that takes a launch and gives the event of it, which names the session [`SESSION`].
fn takes() -> Stub {
    let mut stub = Stub::new(Then::Took);
    stub.fake = stub.fake.with(
        &format!("/v1/events/{EVENT}"),
        fake::one(json!({"state": "read", "event": {"session": SESSION}})),
    );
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
    assert!(!refused.errors.contains(UNSEEN), "the home names the shop");
    let mut down = Stub::new(Then::Nothing);
    down.down = true;
    let ran = at.launch(&down, &shop, &words, b"");
    assert_eq!(ran.code, Code::NoDaemon, "{}: {}", ran.errors, nothing());
    assert!(!ran.errors.contains(MAY_STAND), "it was not sent");
}

/// The project of a repository.
const STORE: &str = "019af463-8f9b-7001-8203-04050607080b";

/// What says that the daemon did not read the file of the repository.
const UNSEEN: &str = "the daemon goes by that file once a session that Hive follows started there";

/// A project that its repository declares is launched into as well, on the tier of the router file there, as
/// the daemon places it. The question says how much of the brief it does not show.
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
    let listed = |then| {
        let mut stub = takes();
        stub.then = then;
        let project = json!({"id": STORE, "name": "store", "parent": null, "sealed": false});
        let one = json!({"project": project, "path": "store"});
        stub.fake = stub.fake.with("/v1/projects", fake::page(json!([one])));
        stub
    };
    let brief = "Look at the shelves.\nThen count them.\nThen stop.";
    // The daemon lists no such project, so it did not read the file of the repository yet.
    let stub = takes();
    let ran = at.launch(&stub, &store, &["--brief", brief], b"yes\n");
    assert_eq!(ran.code, Code::NotThere, "{}", ran.errors);
    assert!(ran.errors.contains(UNSEEN), "{}", ran.errors);
    assert!(!ran.errors.contains("Type yes"), "it asks nothing");
    assert!(stub.commands.borrow().is_empty(), "it sends nothing");
    // It lists the project, maybe by another checkout, and refuses the launch.
    let stub = listed(Then::Problem(422, "command_refused"));
    let ran = at.launch(&stub, &store, &["--brief", brief, "--yes"], b"");
    assert_eq!(ran.code, Code::Failed, "{}", ran.errors);
    assert!(ran.errors.contains(UNSEEN), "{}", ran.errors);
    let stub = listed(Then::Took);
    let ran = at.launch(&stub, &store, &["--brief", brief], b"yes\n");
    assert_eq!(ran.code, Code::Done, "{}", ran.errors);
    for says in [
        "  project  store\n",
        "deep, by your router file: the model large at the effort high",
        "Look at the shelves. ... (48 characters in all, and 2 more lines that are not shown)",
    ] {
        assert!(ran.errors.contains(says), "{says}: {}", ran.errors);
    }
    assert_eq!(
        body(&stub).1["workspace"],
        json!(at.workspace("store").to_string())
    );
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
