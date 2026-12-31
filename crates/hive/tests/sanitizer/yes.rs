//! What `hive sanitize` says of a text and of a file that `sanitizer.toml` allows and to which the person did not say yes:
//! with the daemon of the home, which knows each yes, and without one.

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use hive::cli::client::Client;
use hive::daemon::home::HOME_VAR;
use hive_api::contract::views::ProjectPage;
use hive_testkit::runner::server::{Daemon, Server as _};

/// The most that the test waits for the daemon, which only a failure reaches.
const WAIT: Duration = Duration::from_secs(90);

/// A text in which nobody finds a secret.
const TEXT: &str = "nothing to hide\n";

/// The program with these words, over `home`.
fn hive(home: &Path, words: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_hive"));
    command.args(words).env(HOME_VAR, home);
    command
}

/// What `hive sanitize` says of the file `notes` beside the text.
fn said(home: &Path, notes: &str) -> String {
    let ran = hive(home, &["sanitize", notes])
        .stdin(Stdio::null())
        .output();
    let ran = ran.expect("the command runs");
    assert_eq!(ran.stdout, TEXT.as_bytes());
    String::from_utf8_lossy(&ran.stderr).into_owned()
}

/// The project that the home keeps for the sessions that are in none, as its daemon names it.
fn unfiled(home: &Path) -> String {
    let client = Client::find(home).expect("the daemon is found");
    let answered = client.ask("GET", "/v1/projects", b"", WAIT);
    let answered = answered.expect("the daemon answers");
    let page: ProjectPage = serde_json::from_slice(&answered.body).expect("a page of projects");
    let mut projects = page.items.iter();
    let one = projects.find(|view| view.path == "unfiled");
    one.expect("a home keeps it").project.id.to_string()
}

#[test]
fn an_allowed_text_and_an_allowed_file_without_a_yes_are_named_with_their_lines() {
    let mut daemon = Daemon::start_with(WAIT, |home| hive(home, &["daemon", "--until-stdin-ends"]))
        .expect("the daemon of the test serves");
    let home = daemon.home().to_path_buf();
    let notes = home.join("notes.md");
    std::fs::write(&notes, TEXT).expect("a file");
    let notes = notes.to_str().expect("a path in words");
    assert_eq!(said(&home, notes), "");

    let entry = format!(
        "# mine\n\n[[allow]]\npattern = \"github-token\"\nprint = \"{}\"\nat = \"2030-01-01T00:00:00.000Z\"\nnote = \"a test\"\n\n[[allow_file]]\npath = \"/srv/shop/.env.test\"\nproject = \"019af463-8f9b-7000-8000-000000000061\"\nat = \"2030-01-01T00:00:00.000Z\"\nnote = \"a test\"\n",
        "0".repeat(64)
    );
    std::fs::write(home.join("sanitizer.toml"), &entry).expect("a file");
    let with = said(&home, notes);
    for named in [
        "what `sanitizer.toml` allows at line 3",
        "the file that `sanitizer.toml` allows at line 9",
    ] {
        assert!(
            with.contains(&format!("{named} has no yes of the person in the inbox")),
            "{named}: {with}"
        );
    }
    // An entry that somebody wrote for the sessions of no project is named as one.
    let for_none = "allows at line 9 is for `unfiled`";
    assert!(!with.contains(for_none), "{with}");
    let of_none = entry.replace("019af463-8f9b-7000-8000-000000000061", &unfiled(&home));
    std::fs::write(home.join("sanitizer.toml"), of_none).expect("a file");
    let with = said(&home, notes);
    assert!(with.contains(for_none), "{with}");

    daemon.stop(WAIT).expect("the daemon stops");
    let without = said(&home, notes);
    let named = "nobody can say now whether what `sanitizer.toml` allows at lines 3, 9 has";
    assert!(without.contains(named), "{without}");
}
