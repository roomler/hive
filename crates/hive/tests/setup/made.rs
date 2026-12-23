//! The list of what Hive makes in a home (`hive::setup::made`), held to what a daemon of this
//! build and the commands of a person and of a harness leave in one: a name that the list does not
//! hold fails the test, since undo with `--remove-home` would leave it behind.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use hive::cli::client::Client;
use hive::cli::statusline::{self, Around, Hold, Posted};
use hive::cli::{detect, open, tui::remember};
use hive::setup::made;
use hive_analyse::findings::rated::{Rating, Verdict};
use hive_api::contract::query::ProjectSet;
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::time::Timestamp;
use hive_store::blobs::clean::Clean;
use hive_store::contract::{Blobs as _, Passed};
use hive_store::sqlite::SqliteStore;
use hive_store::sqlite::local::Roots;
use hive_store::sqlite::moving::Pause;
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Ended;
use hive_testkit::runner::server::{Daemon, Server as _};

use crate::{said, starts};

/// The most that the test waits for the daemon to serve and to stop, which only a failure reaches.
const WAIT: Duration = Duration::from_secs(90);

/// What stands in the home that Hive did not make: the definitions, which the test wrote as a
/// person does, and the two files into which the test kit has the daemon print.
const THEIRS: [&str; 4] = ["daemon.err", "daemon.out", "export.toml", "vault.toml"];

/// Runs `hive` with `words` in `home` and `input` on its standard input, to its end with 0.
fn hive(home: &Path, words: &[&str], input: &[u8]) {
    let starts = starts();
    let mut child = Command::new(env!("CARGO_BIN_EXE_hive"))
        .args(words)
        .env("HIVE_HOME", home)
        .env_remove("HIVE_VAULT_GRANT")
        .env_remove("CLAUDE_CONFIG_DIR")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary of this build starts");
    drop(starts);
    let mut stdin = child.stdin.take().expect("the input is piped");
    // A command that ends before it reads closes the pipe.
    let _ = stdin.write_all(input);
    drop(stdin);
    let output = child.wait_with_output().expect("it ends");
    assert!(output.status.success(), "{words:?}: {}", said(&output));
}

/// The body of a hook of an invented session.
fn hook(event: &str, more: &str) -> String {
    format!(
        r#"{{"hook_event_name":"{event}","session_id":"10000000-0000-4000-8000-000000000001","transcript_path":"/work/shop/t.jsonl","cwd":"/work/shop"{more}}}"#
    )
}

fn below(paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .map(|path| path.to_string_lossy().replace('\\', "/"))
        .collect()
}

/// Asks the daemon for a key of the hooks of the form `http`, as `hive setup claude --http` does,
/// which itself wants a daemon that starts at logon.
fn key_of_the_hooks(home: &Path) {
    let answer = Client::find(home)
        .expect("the daemon is found")
        .ask("POST", "/daemon/hook-key", b"{}", WAIT)
        .expect("it answers");
    assert_eq!(answer.status, 200);
}

/// Puts a body into the store of the home, as the daemon keeps what a permission asks for.
fn a_body_in_the_store(home: &Path) {
    let made = draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(5))
        .expect("a seeded source never fails");
    let mut store = SqliteStore::open(home, made, &Roots::default(), Pause::none())
        .expect("the store opens")
        .store;
    let body = Passed::through(&Clean, b"an invented body".to_vec()).expect("it passes");
    store.put(body).expect("the store keeps it");
    store.close().expect("the store closes");
}

/// Holds how files are told by their bytes to what this build wrote: each file of `home`, alone in a
/// folder, whole and cut, is known for Hive's, but for those of [`UNTOLD`].
fn known_alone(home: &Path, folder: &Path) {
    let other = folder.join("alone");
    let mut told = 0;
    for (path, bytes) in crate::listed(home) {
        let Some(bytes) = bytes else { continue };
        let name = below(std::slice::from_ref(&path)).remove(0);
        // A daemon that is built to measure coverage leaves its counts.
        if THEIRS.contains(&name.as_str())
            || UNTOLD.iter().any(|begin| name.starts_with(begin))
            || name.ends_with(".profraw")
        {
            continue;
        }
        told += 1;
        // The bodies are moved into their places whole.
        let half = if name.starts_with("blobs/") {
            0
        } else {
            bytes.len() / 2
        };
        for bytes in [&bytes[..], &bytes[..half]] {
            let file = other.join(&path);
            fs::create_dir_all(file.parent().expect("a folder")).expect("its folder is made");
            fs::write(&file, bytes).expect("it is written");
            let found = made::unproven(&other);
            assert_eq!(
                found.strangers,
                Vec::<PathBuf>::new(),
                "the bytes of {name} are not known for Hive's: crates/hive/src/setup/made/told.rs tells them"
            );
            fs::remove_dir_all(&other).expect("the folder goes");
        }
    }
    assert!(told >= 10, "{told} files are told by their bytes");
}

/// The files that are not told by their bytes, by how their paths begin: none of them stands in a
/// home before its proof does, or after it went.
const UNTOLD: [&str; 8] = [
    "daemon.lock",
    "hive.db",
    "ids.json",
    "open.html",
    "ratings.jsonl",
    "setup/claude/",
    "tui.json",
    "vault/",
];

#[test]
fn a_daemon_and_the_commands_leave_no_name_in_a_home_that_the_list_does_not_hold() {
    let test = Home::new("setup-made-real").expect("a folder of the test");
    let mut daemon = Daemon::start_with(WAIT, |home| {
        fs::write(home.join("vault.toml"), "system = \"none\"\n").expect("vault.toml is written");
        // No collector listens there: the export keeps its state all the same.
        fs::write(
            home.join("export.toml"),
            "endpoint = \"http://127.0.0.1:9\"\nsettle = 1\ninterval = 1\nlate = 1\n",
        )
        .expect("export.toml is written");
        let mut command = Command::new(env!("CARGO_BIN_EXE_hive"));
        command
            .args(["daemon", "--until-stdin-ends"])
            .env("HIVE_HOME", home);
        command
    })
    .expect("the daemon of the test serves");
    let home = daemon.home().to_path_buf();
    let home = home.as_path();

    let profile = test.folder().join("profile");
    fs::create_dir_all(&profile).expect("a profile");
    fs::write(profile.join("settings.json"), "{\"model\": \"a model\"}\n").expect("its settings");
    let profile = profile.to_str().expect("a path of the test is text");
    hive(home, &["setup", "claude", "--config-dir", profile], b"");
    let prompt = hook("UserPromptSubmit", r#","prompt":"Look at the shop.""#);
    let started = hook("SessionStart", r#","source":"startup","model":"a model""#);
    for body in [&started, &prompt] {
        hive(home, &["hook", "claude-code"], body.as_bytes());
    }
    // By its function, with a wait that a loaded machine keeps to: the command gives up early.
    let status = br#"{"session_id":"10000000-0000-4000-8000-000000000001","cwd":"/work/shop","model":{"id":"a-model","display_name":"A model"},"version":"2.1.0"}"#;
    let shown = statusline::show(
        "0123456789abcdef",
        Some(home),
        &mut status.as_slice(),
        &mut Vec::new(),
        &Around {
            wait: WAIT,
            hold: Hold::OnceMade,
            ..Around::here()
        },
    );
    assert_eq!(shown.posted, Posted::Taken);
    hive(
        home,
        &["secrets", "add", "vault:acme/early", "--everywhere"],
        b"an invented value of a test",
    );
    let transcripts = test.folder().join("projects");
    fs::create_dir_all(transcripts.join("p-one")).expect("a folder of transcripts");
    fs::write(
        transcripts
            .join("p-one")
            .join("20000000-0000-4000-8000-000000000002.jsonl"),
        "{\"type\":\"user\",\"uuid\":\"30000000-0000-4000-8000-000000000003\",\"parentUuid\":null,\"isSidechain\":false,\"sessionId\":\"20000000-0000-4000-8000-000000000002\",\"cwd\":\"/work/shop\",\"version\":\"2.1.0\",\"timestamp\":\"2030-01-01T00:00:00.000Z\",\"message\":{\"role\":\"user\",\"content\":\"Look at the shop.\"}}\n",
    )
    .expect("a transcript is written");
    let transcripts = transcripts.to_str().expect("a path of the test is text");
    hive(home, &["import", "transcripts", transcripts], b"");
    // What a person does at a terminal or in a browser, by the functions that the commands call.
    open::write_page(home, "a page").expect("the page of hive open");
    let project = "019af463-8f9b-7005-8203-040506070809"
        .parse()
        .expect("an id");
    remember::write(home, &ProjectSet([project].into())).expect("the choice of the terminal UI");
    detect::rate(
        home,
        &Rating {
            finding: "a finding".to_owned(),
            detector: "a-detector".parse().expect("a name"),
            run: "a run".to_owned(),
            verdict: Verdict::Right,
        },
    )
    .expect("a rating");

    key_of_the_hooks(home);

    let running = made::look(home, Path::new(""));
    let stopped = daemon.stop(WAIT).expect("the daemon stops");
    assert_eq!(stopped.ended, Ended::Exit(0), "{}", stopped.errors);
    // While no daemon runs, the shim keeps a hook in the spool, and counts one that it drops.
    hive(home, &["hook", "claude-code"], prompt.as_bytes());
    let large = hook(
        "UserPromptSubmit",
        &format!(r#","prompt":"{}""#, "a".repeat(9 * 1024 * 1024)),
    );
    hive(home, &["hook", "claude-code"], large.as_bytes());

    a_body_in_the_store(home);

    let made = [
        "blobs/sha256",
        "daemon.lock",
        "export/state.json",
        "hive.db",
        "hive.db.lock",
        "hook-key.json",
        "ids.json",
        "import/claude-code",
        "import/claude-code.memory",
        "open.html",
        "ratings.jsonl",
        "rules/list.json",
        "setup/claude",
        "spool/claude-code.dropped",
        "spool/claude-code/open.log",
        "statusline/claude-code",
        "taken/ends",
        "tui.json",
        "vault/files",
        "vault/vault.json",
    ];
    let missing: Vec<&str> = made
        .into_iter()
        .filter(|name| !home.join(name).exists())
        .collect();
    assert!(
        missing.is_empty(),
        "the test left no {missing:?} in the home"
    );
    known_alone(home, test.folder());
    let unlisted = "a part of Hive makes a name in the home that the list of crates/hive/src/setup/made.rs does not hold";
    assert_eq!(below(&running.stays), THEIRS, "{unlisted}");
    let taken = made::take(home, Path::new("")).expect("nothing holds it up");
    assert_eq!(below(&taken.stays), THEIRS, "{unlisted}");
    assert_eq!(taken.links, Vec::<PathBuf>::new());
    let left: Vec<String> = crate::listed(home)
        .keys()
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    assert_eq!(left, THEIRS, "and nothing else is left");
}
