//! `hive sanitize --allow` and `--allow-file` as a command that a session runs, over the program and the processes of the system.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use hive::daemon::command::START_IN_SESSION;
use hive::daemon::home::HOME_VAR;
use hive_testkit::runner::home::Home;

/// The program.
fn hive() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_hive"))
}

/// A process that runs the program `claude`, as the harness of a session does, until the test lets go of it: the
/// program of the test under that name, which reads its standard input to the end.
struct Harness(Child);

impl Harness {
    fn start(folder: &Path) -> Self {
        let file = folder.join(format!("claude{}", std::env::consts::EXE_SUFFIX));
        std::fs::hard_link(hive(), &file)
            .or_else(|_| std::fs::copy(hive(), &file).map(drop))
            .expect("the program of the test under another name");
        let started = Command::new(&file)
            .args(["sanitize", "--check", "-"])
            .env(HOME_VAR, folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        Self(started.expect("the harness starts"))
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.wait();
    }
}

/// A command that the harness of a session started allows nothing, and names the process of that harness. The
/// variable by which the tests of Hive start a daemon in a session opens nothing here.
#[test]
fn nothing_is_allowed_by_a_command_of_a_session() {
    let (home, other) = (Home::new("allow"), Home::new("allow-harness"));
    let (home, other) = (home.expect("a home"), other.expect("a home"));
    let notes = home.folder().join("notes.md");
    // It is put together here, so that no search of this repository takes it for a token.
    let planted = format!("ghp_{}", "aB3dE6".repeat(6));
    std::fs::write(&notes, format!("a {planted}\n")).expect("a file");
    let harness = Harness::start(other.folder());
    let names = format!("it belongs to the process {},", harness.0.id());
    let settings = home.folder().join(".env.test");
    std::fs::write(&settings, "PORT=1\n").expect("a file");
    let of_a_text = (&notes, &["--allow", "1:3", "--note", "a test"][..]);
    let words = ["--allow-file", "--project", "shop", "--note", "a test"];
    let of_a_file = (&settings, &words[..]);
    let is_refused = |(file, words): (&PathBuf, &[&str]), let_through: &str| {
        let ran = Command::new(hive())
            .arg("sanitize")
            .arg(file)
            .args(words)
            .env(HOME_VAR, home.folder())
            .env("CLAUDE_PID", harness.0.id().to_string())
            .env(START_IN_SESSION, let_through)
            .stdin(Stdio::null())
            .output()
            .expect("the command runs");
        let words = String::from_utf8_lossy(&ran.stderr).into_owned();
        assert_eq!(ran.status.code(), Some(1), "{words}");
        assert!(!words.contains(&planted), "the text itself is said");
        words.contains(&names)
    };
    // The system may name the program that started the harness until it runs its own.
    assert!((0..100).any(|_| is_refused(of_a_text, "")), "{names}");
    for what in [of_a_text, of_a_file] {
        assert!(is_refused(what, "") && is_refused(what, "1"), "{names}");
    }
    assert!(!home.folder().join("sanitizer.toml").exists());
}

/// The words that allow a file go together. Without the project and the note nothing is allowed, and the file is not searched
/// and printed in the place of that, as the command does without any of these words.
#[test]
fn the_words_that_allow_a_file_go_together() {
    let home = Home::new("allow-words").expect("a home");
    let settings = home.folder().join(".env.test");
    std::fs::write(&settings, "PORT=1\n").expect("a file");
    for words in [
        &["--allow-file"][..],
        &["--allow-file", "--project", "shop"],
        &["--allow-file", "--note", "a test"],
    ] {
        let ran = Command::new(hive())
            .arg("sanitize")
            .arg(&settings)
            .args(words)
            .env(HOME_VAR, home.folder())
            .stdin(Stdio::null())
            .output()
            .expect("the command runs");
        let said = String::from_utf8_lossy(&ran.stderr);
        assert_eq!(ran.status.code(), Some(1), "{words:?}: {said}");
        assert!(ran.stdout.is_empty(), "{words:?}");
        let why = "--allow-file goes with --project and --note";
        assert!(said.contains(why), "{words:?}: {said}");
    }
}
