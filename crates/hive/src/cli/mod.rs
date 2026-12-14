//! Not built yet. `plan/owners.toml` names the block that fills this module in.
//! The modules named below are folders that `plan/owners.toml` gives to blocks. Their lines stay.

pub mod answer;
pub mod check;
pub mod client;
pub mod db;
pub mod detect;
pub mod hook;
pub mod jobs;
pub mod nodes;
pub mod open;
pub mod plan;
pub mod preflight;
pub mod project;
pub mod rotate;
pub mod route;
pub mod router;
pub mod rules;
pub mod run;
pub mod sanitize;
pub mod schedule;
pub mod search;
pub mod secrets;
pub mod statusline;
pub mod steer;
pub mod tasks;
pub mod templates;
pub mod tree;
pub mod tui;
pub mod why;
pub mod workflow;

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use crate::daemon::home::here;
use crate::daemon::listen::{self, Config};
use crate::daemon::sources::{SystemClock, SystemEntropy};

/// What the command line prints where it does not know its words.
pub const USAGE: &str =
    "usage: hive daemon [--until-stdin-ends] | hive hook <harness> | hive tree [<run>]\n";

/// Runs one command line, given its words after the name of the program. The walking skeleton
/// knows three commands and reads their words itself. Block B15 brings the parser, the flags that
/// every command takes and the other commands.
pub fn run(words: Vec<OsString>) -> ExitCode {
    let words: Vec<String> = words
        .into_iter()
        .map(|word| word.to_string_lossy().into_owned())
        .collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    // The streams are taken unlocked: the daemon reads its standard input on a thread of its own.
    run_with(
        &words,
        here(),
        &mut std::io::stdin(),
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    )
}

/// Runs one command line in the home `home`, or in none, with the streams given ([`run`]).
///
/// Every command line that starts with `hook` goes to the shim, whatever words follow: the shim
/// never fails its harness ([`hook`]), and a harness reads the code 2 as a block of what its hook
/// was about. The shim runs for the first harness named and passes over every word after it.
/// `hook` alone names no harness to post for: it ends with the code 0 and writes nothing, as the
/// shim does where it finds no home.
fn run_with(
    words: &[&str],
    home: Option<PathBuf>,
    input: &mut dyn Read,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    if let ["hook", named @ ..] = words {
        return match (named.first(), home) {
            (Some(harness), Some(home)) => hook::run(harness, &home, input, output),
            _ => ExitCode::SUCCESS,
        };
    }
    let Some(home) = home else {
        let _ = writeln!(errors, "hive: no home: set HIVE_HOME");
        return ExitCode::FAILURE;
    };
    match words {
        ["tree"] | ["tree", _] => tree::run(&home, words.get(1).copied(), output, errors),
        ["db", rest @ ..] => db::run(&home, rest, output, errors),
        // The person's folder comes from where the default home is named, since that folder is
        // never a checkout.
        ["check", rest @ ..] => check::run(
            &home,
            std::env::home_dir().as_deref(),
            rest,
            std::env::current_dir().ok().as_deref(),
            output,
            errors,
        ),
        ["daemon"] | ["daemon", "--until-stdin-ends"] => {
            let config = Config {
                home,
                until_stdin_ends: words.len() == 2,
            };
            match listen::run(&config, Arc::new(SystemClock), Arc::new(SystemEntropy)) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    let _ = writeln!(errors, "hive daemon: {error}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            let _ = errors.write_all(USAGE.as_bytes());
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead as _, BufReader};
    use std::net::{Ipv4Addr, TcpListener};
    use std::path::Path;
    use std::sync::mpsc;
    use std::time::Duration;

    use hive_api::contract::MAJOR;
    use hive_api::contract::door::{ApiFile, Token};
    use hive_api::contract::proof::ProofKey;
    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::daemon::home::write_api_file;

    /// The input of a hook that is well formed: that of `Stop`, which the harness blocks on the
    /// code 2, so that Claude does not stop.
    const STOP: &[u8] =
        br#"{"hook_event_name":"Stop","session_id":"one","cwd":"/work","stop_hook_active":false}"#;

    /// The command lines of a hook that the reviewer saw end with the code 2 and the usage, and
    /// the one that the harness's settings write.
    const HOOKS: [&[&str]; 4] = [
        &["hook"],
        &["hook", "claude-code", "extra"],
        &["hook", "claude-code", "--point", "PreToolUse"],
        &["hook", "claude-code"],
    ];

    /// The most that a test waits for its daemon to hear a request, a channel timeout: far past
    /// what it takes.
    const HEARD_WITHIN: Duration = Duration::from_secs(30);

    /// A command line run in `home` on the input of `Stop`: its exit code, and what it wrote on
    /// its standard output and on its standard error.
    fn ran(words: &[&str], home: Option<&Path>) -> (ExitCode, String, String) {
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = run_with(
            words,
            home.map(Path::to_owned),
            &mut &STOP[..],
            &mut output,
            &mut errors,
        );
        (
            code,
            String::from_utf8_lossy(&output).into_owned(),
            String::from_utf8_lossy(&errors).into_owned(),
        )
    }

    #[test]
    fn a_hook_ends_with_0_and_writes_nothing_whatever_words_follow_it() {
        let nobody = Home::new("cli").expect("a home of the test");
        for words in HOOKS {
            for home in [Some(nobody.folder()), None] {
                assert_eq!(
                    ran(words, home),
                    (ExitCode::SUCCESS, String::new(), String::new()),
                    "hive {} in a home without a daemon, or with no home ({home:?}): every command line that starts with hook goes to the shim, which never fails its harness",
                    words.join(" ")
                );
            }
        }
    }

    #[test]
    fn a_hook_with_more_words_posts_for_its_first_harness() {
        let home = Home::new("cli").expect("a home of the test");
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("the test binds a port");
        let port = listener.local_addr().expect("a bound port").port();
        write_api_file(
            home.folder(),
            &ApiFile {
                api: MAJOR,
                port,
                token: Token::from_bytes([7; 32]),
                proof: ProofKey::from_bytes([8; 32]),
            },
        )
        .expect("api.json is written");
        let (says, heard) = mpsc::channel();
        let serving = std::thread::spawn(move || {
            // It reads the first line of one request, and closes the connection unanswered.
            if let Ok((stream, _)) = listener.accept() {
                let mut line = String::new();
                let _ = BufReader::new(stream).read_line(&mut line);
                let _ = says.send(line);
            }
        });
        assert_eq!(
            ran(
                &["hook", "claude-code", "--point", "PreToolUse"],
                Some(home.folder())
            ),
            (ExitCode::SUCCESS, String::new(), String::new()),
            "a daemon that does not answer lets the harness go on"
        );
        let line = heard
            .recv_timeout(HEARD_WITHIN)
            .unwrap_or_else(|why| panic!("the daemon of the test heard no request: {why}"));
        assert_eq!(
            line, "POST /hooks/claude-code HTTP/1.1\r\n",
            "the shim posts for the first harness named, and passes over the words after it"
        );
        let _ = serving.join();
    }

    #[test]
    fn a_command_line_that_is_not_known_shows_the_usage_and_ends_with_2() {
        let home = Home::new("cli").expect("a home of the test");
        for words in [&["hooks"][..], &["tree", "one", "two"], &[]] {
            assert_eq!(
                ran(words, Some(home.folder())),
                (ExitCode::from(2), String::new(), USAGE.to_owned()),
                "hive {}",
                words.join(" ")
            );
        }
    }
}
