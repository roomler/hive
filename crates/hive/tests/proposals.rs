//! A proposal from its pass to its commit, over the program as a person runs it: a session starts in a repository
//! whose instruction file names a file that was renamed, `hive jobs run proposals` has the daemon look through it,
//! `hive proposals` shows what it proposes, and the word of the person makes it one commit.
//!
//! The person of the test has a folder of their own, so no program reads the folder of who runs it, and git takes
//! its settings from there alone.

use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use hive::cli::client::{Api as _, Client};
use hive::daemon::home::HOME_VAR;
use hive_testkit::mock_api::check::{Example, ExampleAnswer, ExampleRequest, held_to_route};
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::{Deadline, Ended};
use hive_testkit::runner::server::{Daemon, Server as _};
use serde_json::{Value, json};

/// The bound of each wait. The scheduler looks for a start by hand every fifteen seconds.
const WAIT: Duration = Duration::from_secs(60);

/// The pause between two looks.
const LOOK: Duration = Duration::from_millis(50);

const PROJECT: &str = "019a3c00-0000-7000-8000-000000000006";

const TEXT: &str =
    "# Shop\n\n- Read `src/list.rs` before you sort the items.\n- Say what you ran.\n";

/// What a program of the test inherits from the one that runs it and must not: who started it, and settings of git.
const NOT_INHERITED: &[&str] = &["CLAUDE", "HIVE_", "GIT_"];

/// `program` for the person whose folder is `user`.
fn command(program: &str, user: &Path) -> Command {
    let mut command = Command::new(program);
    for (name, _) in std::env::vars_os() {
        let said = name.to_string_lossy().to_uppercase();
        if NOT_INHERITED.iter().any(|start| said.starts_with(start)) {
            command.env_remove(&name);
        }
    }
    command
        .env("HOME", user)
        .env("USERPROFILE", user)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .stdin(Stdio::null());
    command
}

/// The person of the test, their repository, and the daemon of their home.
struct Shop {
    daemon: Daemon,
    user: Home,
}

impl Shop {
    fn new() -> Self {
        let user = Home::new("proposals-user").unwrap_or_else(|why| panic!("a folder: {why}"));
        let folder = user.folder();
        let write = |path: &str, text: &str| {
            let at = folder.join(path);
            fs::create_dir_all(at.parent().expect("a folder")).expect("a folder");
            fs::write(at, text).expect("a file");
        };
        write(
            ".gitconfig",
            "[user]\n\tname = Ada\n\temail = ada@example.com\n[core]\n\tautocrlf = false\n",
        );
        write(
            "shop/.hive/project.toml",
            &format!("id = \"{PROJECT}\"\nname = \"shop\"\n"),
        );
        write("shop/AGENTS.md", TEXT);
        write("shop/src/list.rs", "pub fn sort() {}\n");
        let daemon = Daemon::start_with(WAIT, |home| {
            fs::write(home.join("vault.toml"), "system = \"none\"\n").expect("its settings");
            let mut daemon = command(env!("CARGO_BIN_EXE_hive"), folder);
            (daemon.args(["daemon", "--until-stdin-ends"])).env(HOME_VAR, home);
            daemon
        });
        let shop = Self {
            daemon: daemon.unwrap_or_else(|why| panic!("the daemon does not start: {why}")),
            user,
        };
        shop.git(&["init", "-q", "-b", "main"]);
        shop.commits("The shop");
        shop.git(&["mv", "src/list.rs", "src/items.rs"]);
        shop.commits("Name the list by what it holds");
        shop
    }

    fn git(&self, words: &[&str]) -> String {
        let mut git = command("git", self.user.folder());
        let ran = git.args(words).current_dir(self.user.folder().join("shop"));
        said(&ran.output().expect("git starts"), words)
    }

    fn commits(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
    }

    fn hive(&self, words: &[&str]) -> Command {
        let mut hive = command(env!("CARGO_BIN_EXE_hive"), self.user.folder());
        hive.args(words).env(HOME_VAR, self.daemon.home());
        hive
    }

    /// What a command that ends well prints.
    fn done(&self, words: &[&str]) -> String {
        said(&self.hive(words).output().expect("hive runs"), words)
    }

    /// Gives the daemon a hook of a session in the repository, as the harness does.
    fn hook(&self, session: u8, name: &str, more: (&str, &str)) {
        let mut hook = json!({
            "hook_event_name": name, "session_id": format!("5b1e9c2d-7a40-4f3e-9d61-{session:012}"),
            "cwd": self.user.folder().join("shop"),
        });
        hook[more.0] = json!(more.1);
        let mut hive = self.hive(&["hook", "claude-code"]);
        let mut child = (hive.stdin(Stdio::piped()).stdout(Stdio::null()).spawn()).expect("a hook");
        let mut input = child.stdin.take().expect("its input");
        (input.write_all(hook.to_string().as_bytes())).expect("the hook reads");
        drop(input);
        assert!(child.wait().expect("the hook ends").success());
    }

    /// The answer of the daemon.
    fn get(&self, target: &str) -> Value {
        let answered = Client::find(self.daemon.home()).and_then(|client| client.get(target));
        let answered = answered.unwrap_or_else(|why| panic!("{target}: {why}"));
        let answer: Value = serde_json::from_slice(&answered.body).unwrap_or(Value::Null);
        assert_eq!(answered.status, 200, "{target}: {answer}");
        answer
    }

    /// The items of a list of the daemon.
    fn items(&self, target: &str) -> Vec<Value> {
        let page = self.get(target);
        page["items"].as_array().expect("the items").clone()
    }

    /// Holds what the daemon answers of a proposal to the type that the contract gives each route. The mock of
    /// the test kit has no proposal, so its check comes to no such answer.
    fn answers_as_the_contract_says(&self, id: &str) {
        for (route, target) in [
            ("proposals.list", "/v1/proposals".to_owned()),
            ("proposals.sets", "/v1/proposals/sets".to_owned()),
            ("proposals.get", format!("/v1/proposals/{id}")),
        ] {
            let answer = Example {
                route: route.to_owned(),
                log: String::new(),
                answer: ExampleAnswer {
                    status: 200,
                    body: self.get(&target),
                },
                request: ExampleRequest {
                    method: "GET".to_owned(),
                    target,
                    body: None,
                },
            };
            held_to_route(&answer).unwrap_or_else(|why| panic!("{route}: {why}"));
        }
    }

    /// The items of a list once it holds one.
    fn once(&self, target: &str) -> Vec<Value> {
        let deadline = Deadline::after(WAIT);
        loop {
            let items = self.items(target);
            if !items.is_empty() {
                return items;
            }
            assert!(!deadline.passed(), "nothing at {target} within {WAIT:?}");
            let (_sends, nothing) = mpsc::channel::<()>();
            let _ = nothing.recv_timeout(LOOK);
        }
    }
}

/// What a program that ended well printed.
fn said(ran: &Output, words: &[&str]) -> String {
    let output = String::from_utf8_lossy(&ran.stdout).into_owned();
    let errors = String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success(), "{words:?}: {output}\n{errors}");
    output
}

#[test]
fn a_person_accepts_what_the_daemon_proposes_and_it_is_one_commit() {
    let mut shop = Shop::new();
    // The registry reads a repository from the first session in it on.
    shop.hook(1, "SessionStart", ("source", "startup"));
    shop.once("/v1/projects");
    shop.hook(1, "SessionEnd", ("reason", "other"));

    let jobs = shop.daemon.home().join("jobs.toml");
    fs::write(jobs, "[proposals]\non = true\n").expect("the file of the jobs");
    shop.done(&["jobs", "run", "proposals"]);
    let items = shop.once("/v1/proposals?decided=false");
    let [one] = items.as_slice() else {
        panic!("one proposal: {items:?}");
    };
    assert_eq!(
        (&one["project"], &one["file"]),
        (&json!(PROJECT), &json!("AGENTS.md"))
    );
    let (id, diff) = (
        one["proposal"].as_str().expect("an id"),
        one["diff"].as_str().expect("a reference"),
    );
    shop.answers_as_the_contract_says(id);
    assert!(shop.done(&["proposals", "list"]).contains(id));
    let shown = shop.done(&["proposals", "show", id]);
    for part in [
        "| -- Read `src/list.rs` before you sort the items.\n",
        "| +- Read `src/items.rs` before you sort the items.\n",
        "one commit on the branch\n| main\n",
        &format!("hive proposals accept {id}\n"),
    ] {
        assert!(shown.contains(part), "{part}\nis not in\n{shown}");
    }

    // Without a terminal and without the diff that is meant nothing is sent.
    let head = shop.git(&["rev-parse", "HEAD"]);
    let ran = shop
        .hive(&["proposals", "accept", id])
        .output()
        .expect("it runs");
    assert!(!ran.status.success());
    assert_eq!(shop.git(&["rev-parse", "HEAD"]), head);

    let accepted = shop.done(&["proposals", "accept", id, "--shown", diff]);
    let commit = shop.git(&["rev-parse", "HEAD"]);
    assert!(accepted.contains(commit.trim()), "{accepted}");
    assert_eq!(shop.git(&["rev-parse", "HEAD~1"]), head, "one commit");
    assert_eq!(
        shop.git(&["show", "--format=%an", "--name-only"]),
        "Ada\n\nAGENTS.md\n"
    );
    assert_eq!(shop.git(&["status", "--porcelain"]), "");
    let text = fs::read_to_string(shop.user.folder().join("shop/AGENTS.md")).expect("the file");
    assert_eq!(text, TEXT.replace("src/list.rs", "src/items.rs"));
    // The diff that was shown is the change that the commit holds.
    let whole: Value = serde_json::from_str(&shop.done(&["proposals", "show", id, "--json"]))
        .expect("the answer of the daemon");
    let of_commit = shop.git(&["diff", "HEAD~1", "HEAD"]);
    let lines = |text: &str| -> Vec<String> {
        let changed = text.lines().skip_while(|line| !line.starts_with("--- "));
        changed.map(str::to_owned).collect()
    };
    let text = whole["item"]["diff"]["text"].as_str().expect("the diff");
    assert_eq!(lines(text), lines(&of_commit));
    shop.answers_as_the_contract_says(id);
    let decisions = shop.items("/v1/events?kind=analysis.proposal_decided");
    assert_eq!(decisions.len(), 1, "{decisions:?}");
    assert_eq!(
        shop.items("/v1/proposals?decided=false"),
        Vec::<Value>::new()
    );

    // The next session is said to have started with the new text.
    shop.hook(2, "SessionStart", ("source", "startup"));
    let told = shop.once("/v1/events?kind=session.instructed");
    let [told] = told.as_slice() else {
        panic!("one report: {told:?}");
    };
    let changes = &told["event"]["data"]["on"]["changes"];
    assert_eq!(changes[0]["proposal"], json!(id), "{told}");
    assert_eq!(changes[0]["held"]["stands"], json!("after"), "{told}");
    shop.hook(2, "SessionEnd", ("reason", "other"));

    let stopped = shop.daemon.stop(WAIT).expect("it stops");
    assert_eq!(stopped.ended, Ended::Exit(0), "{}", stopped.errors);
}
