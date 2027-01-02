//! The command line: one table of the commands ([`COMMANDS`]), one parser, and the commands of
//! phase 1 that look through the API.
//!
//! The modules named below are folders that `plan/owners.toml` gives to blocks. Their lines stay.
//! Block B15 owns this folder and writes this file but for the lines that name and plug in the
//! module of another block: its `pub mod` line and its line in [`COMMANDS`], which that block adds
//! in its own change.
//!
//! [`run`](fn@run) reads the words in this order:
//!
//! 1. The first word names a shim ([`words::Kind::Shim`]): the shim runs with the raw words, the
//!    home where there is one, and the streams, before any parser is built. A harness runs a shim
//!    many times a minute, and the parser costs it nothing ([`words::engine::BUILT`]).
//! 2. Every other line is read by the engine against the table ([`words::engine::read`]). Wrong
//!    words end with the code 2, the sentence of [`words::Wrong`] and the short usage, on the
//!    standard error.
//! 3. A command that reads its own words gets the words after its name, unread.
//! 4. A command whose words were read gets a [`words::Call`]. For a look ([`words::Kind::Look`])
//!    the look is opened first ([`look`]): no daemon ends it with 3, a daemon of another major
//!    version with 5, before the command asks anything of its own.
//!
//! Every code that a command ends with is one of [`code::Code`].
//!
//! **No command opens the database.** A command reads through the API of the daemon, or reads the
//! files of the home, and never the store: `hive db` of the event store (B08) is the one
//! exception, by name. The scan `no_look_names_the_store` holds it.
//!
//! **A block adds its command in two lines**: its `pub mod` line below, and its line in
//! [`COMMANDS`], a `COMMAND` constant of its own folder. A command that reads its own words keeps
//! its parser, as a [`words::Run::Passed`] entry.

pub mod accounts;
pub mod answer;
pub mod cache;
pub mod check;
pub mod client;
pub mod code;
pub mod completions;
pub mod cost;
pub mod db;
pub mod detect;
pub mod events;
pub mod hook;
pub mod inbox;
pub mod jobs;
pub mod look;
pub mod nodes;
pub mod open;
pub mod out;
pub mod plan;
pub mod preflight;
pub mod project;
pub mod proposals;
pub mod rotate;
pub mod route;
pub mod router;
pub mod rules;
pub mod run;
pub mod runs;
pub mod sanitize;
pub mod schedule;
pub mod search;
pub mod secrets;
pub mod sessions;
pub mod status;
pub mod statusline;
pub mod steer;
pub mod tasks;
pub mod templates;
pub mod transcript;
pub mod tree;
pub mod tui;
pub mod why;
pub mod words;
pub mod workflow;

use std::ffi::OsString;
use std::io::{IsTerminal as _, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use client::Client;
use code::Code;
use look::Look;
use out::{Out, Style};
use words::{Asked, Call, Command, Kind, Run, Streams, Value, Word};

use crate::daemon::command;
use crate::daemon::home::here;

/// Every command of the binary, one line each, in the order of the help. A block that adds a
/// command adds its line here, and its row to the table of the commands in
/// `docs/architecture.md`, section 7, in the same change. The parser, the help, the completions
/// and the check of the docs are all made from this table.
pub const COMMANDS: &[Command] = &[
    status::COMMAND,
    inbox::COMMAND,
    runs::COMMAND,
    tree::COMMAND,
    sessions::COMMAND,
    events::COMMAND,
    cost::COMMAND,
    accounts::COMMAND,
    cache::COMMAND,
    jobs::COMMAND,
    why::COMMAND,
    secrets::COMMAND,
    steer::COMMAND,
    answer::COMMAND,
    rotate::COMMAND,
    transcript::COMMAND,
    tasks::COMMAND,
    proposals::COMMAND,
    DAEMON,
    TUI,
    OPEN,
    ROUTER,
    DETECT,
    rules::COMMAND,
    project::COMMAND,
    CHECK,
    DB,
    crate::import::command::COMMAND,
    completions::COMMAND,
    HOOK,
    statusline::COMMAND,
    sanitize::COMMAND,
    crate::setup::command::COMMAND,
    crate::selftest::COMMAND,
    crate::import::headers::COMMAND,
    crate::doctor::command::COMMAND,
];

/// `hive daemon`, which reads its words in `daemon/command.rs` (B14): its line passes them on.
const DAEMON: Command = Command {
    name: "daemon",
    phase: 1,
    block: "B14",
    kind: Kind::Local,
    about: "Runs the daemon of the home, or starts, stops or asks it.",
    words: &[
        Word {
            name: "--until-stdin-ends",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Stops when the standard input ends.",
        },
        Word {
            name: "--detached",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Writes to the logs of the home and holds no console.",
        },
        Word {
            name: "--dev",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Admits the dev server of the web UI, or the origin named after it.",
        },
        Word {
            name: "--home",
            value: Value::Path,
            many: false,
            required: false,
            about: "The home, in place of HIVE_HOME.",
        },
        Word {
            name: "<what>",
            value: Value::OneOf(&["start", "stop", "restart", "status", "install", "uninstall"]),
            many: false,
            required: false,
            about: "What to do with the daemon of the home, alone; with none it serves here.",
        },
    ],
    clashes: &[],
    subcommands: &[],
    run: Run::Passed(daemon),
};

/// `hive tui`, which reads its words in `tui/mod.rs` (B16): its line passes them on.
const TUI: Command = Command {
    name: "tui",
    phase: 1,
    block: "B16",
    kind: Kind::Local,
    about: "The terminal cockpit.",
    words: &[Word {
        name: "--project",
        value: Value::Projects,
        many: false,
        required: false,
        about: "Narrows to these projects, by path or id; else to those chosen last.",
    }],
    clashes: &[],
    subcommands: &[],
    run: Run::Passed(tui),
};

/// `hive open`, which reads its words in `open/mod.rs` (B17): its line passes them on.
const OPEN: Command = Command {
    name: "open",
    phase: 1,
    block: "B17",
    kind: Kind::Local,
    about: "Opens the web UI in the browser.",
    words: &[Word {
        name: "--print",
        value: Value::Flag,
        many: false,
        required: false,
        about: "Prints the address with its code, and starts no browser.",
    }],
    clashes: &[],
    subcommands: &[],
    run: Run::Passed(open),
};

/// `hive router`, which groups `hive router report` (B19).
const ROUTER: Command = Command {
    name: "router",
    phase: 1,
    block: "B19",
    kind: Kind::Local,
    about: "The router in shadow mode, and its report.",
    words: &[],
    clashes: &[],
    subcommands: &[ROUTER_REPORT],
    run: Run::Group,
};

/// `hive router report`, which reads its words in `router/mod.rs` (B19): its line passes them on.
const ROUTER_REPORT: Command = Command {
    name: "report",
    phase: 1,
    block: "B19",
    kind: Kind::Local,
    about: "What the rules would have chosen, and what it would have cost.",
    words: &[
        Word {
            name: "--by",
            value: Value::OneOf(&["rule", "role", "project", "session"]),
            many: false,
            required: false,
            about: "What a row is: a rule, a role, a project or a session.",
        },
        Word {
            name: "--project",
            value: Value::Id("project"),
            many: false,
            required: false,
            about: "Narrows to these projects, by their ids split at commas.",
        },
        Word {
            name: "--run",
            value: Value::Id("run"),
            many: false,
            required: false,
            about: "Narrows to this run, by its id.",
        },
        Word {
            name: "--json",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Prints each session as the daemon gave it, one to a line.",
        },
    ],
    clashes: &[("--json", "--by")],
    subcommands: &[],
    run: Run::Passed(router_report),
};

/// `hive detect`, which reads its words in `detect/mod.rs` (B20): its line passes them on. Its
/// three forms are those of `detect::USAGE`: `<run> [--all]`, `rate <run> <n> right|wrong` and
/// `ratings`.
const DETECT: Command = Command {
    name: "detect",
    phase: 1,
    block: "B20",
    kind: Kind::Local,
    about: "The findings of the analyser.",
    words: &[
        Word {
            name: "<run>",
            value: Value::Run,
            many: false,
            required: true,
            about: "The run, by its id or its name; rate <run> <n> right|wrong rates a finding, ratings lists the ratings.",
        },
        Word {
            name: "--all",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Lists the findings of every detector, the ones that are off as well.",
        },
    ],
    clashes: &[],
    subcommands: &[],
    run: Run::Passed(detect),
};

/// `hive check`, which reads its words in `check/mod.rs` (B11): its line passes them on.
const CHECK: Command = Command {
    name: "check",
    phase: 1,
    block: "B11",
    kind: Kind::Local,
    about: "Checks the definitions of the home and of a repository.",
    words: &[
        Word {
            name: "--json",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Prints the report as one line of JSON.",
        },
        Word {
            name: "<folder>",
            value: Value::Path,
            many: true,
            required: false,
            about: "A folder in a repository to check, beside the home; the current one where none is named.",
        },
    ],
    clashes: &[],
    subcommands: &[],
    run: Run::Passed(check),
};

/// `hive db`, which reads its words in `db/mod.rs` (B08): its line passes them on.
const DB: Command = Command {
    name: "db",
    phase: 1,
    block: "B08",
    kind: Kind::Local,
    about: "The event store: its backup and its checks.",
    words: &[
        Word {
            name: "<what>",
            value: Value::OneOf(&["check", "backup", "accept"]),
            many: false,
            required: true,
            about: "check says what is wrong; backup copies it into <file>; accept takes your word on lost events.",
        },
        Word {
            name: "<file>",
            value: Value::Path,
            many: false,
            required: false,
            about: "The file of the backup, which is not there yet.",
        },
    ],
    clashes: &[],
    subcommands: &[],
    run: Run::Passed(db),
};

/// `hive hook <harness> [--home <home>] [--launched] [--keep-settings]`, the shim of the hooks (B07, then B12).
const HOOK: Command = Command {
    name: "hook",
    phase: 1,
    block: "B12",
    kind: Kind::Shim,
    about: "The hook that a harness runs: posts its input to the daemon.",
    words: &[
        Word {
            name: "<harness>",
            value: Value::Text("harness"),
            many: false,
            required: true,
            about: "The harness whose hook this is, as claude-code.",
        },
        Word {
            name: "--home",
            value: Value::Path,
            many: false,
            required: false,
            about: "The home, where setup named one: it stands before HIVE_HOME.",
        },
        Word {
            name: "--launched",
            value: Value::Flag,
            many: false,
            required: false,
            about: "The hook is one that a launch of Hive gave its session.",
        },
        Word {
            name: "--keep-settings",
            value: Value::Flag,
            many: false,
            required: false,
            about: "The hook holds its session to the settings of its start.",
        },
    ],
    clashes: &[],
    subcommands: &[],
    run: Run::Shim(hook_shim),
};

/// Every command line that starts with `hook` goes to the shim, whatever words follow: the shim
/// never fails its harness ([`hook`]), and a harness reads the code 2 as a block of what its hook
/// was about. The shim runs for the first harness named and passes over every word after it but
/// `--launched`, the word of the hook that a launch gave its session ([`hook::launched`]),
/// `--keep-settings`, at which it answers by itself ([`hook::settings`]), and a home after `--home` ([`hook::named_home`]), which stands before the home of the
/// environment, as it does for the status line: setup names the home so where it ran under one
/// other than the default (`setup/claude`). `hook` alone names no harness to post for: it ends
/// with the code 0 and writes nothing, as the shim does where it finds no home.
fn hook_shim(words: &[&str], home: Option<&Path>, streams: &mut Streams<'_>) -> ExitCode {
    let home = hook::named_home(words).or_else(|| home.map(Path::to_owned));
    match (words.first(), home) {
        (Some(harness), Some(home)) => {
            hook::run(harness, words, &home, streams.input, streams.output)
        }
        _ => ExitCode::SUCCESS,
    }
}

/// `hive tui` with the words after `tui`.
fn tui(home: &Path, words: &[&str], streams: &mut Streams<'_>) -> ExitCode {
    tui::run(home, words, streams.errors)
}

/// `hive open` with the words after `open`.
fn open(home: &Path, words: &[&str], streams: &mut Streams<'_>) -> ExitCode {
    open::run(home, words, streams.output, streams.errors)
}

/// `hive router report` with the words after `report`.
fn router_report(home: &Path, words: &[&str], streams: &mut Streams<'_>) -> ExitCode {
    router::run(home, words, streams.output, streams.errors)
}

/// `hive detect` with the words after `detect`.
fn detect(home: &Path, words: &[&str], streams: &mut Streams<'_>) -> ExitCode {
    detect::run(home, words, streams.output, streams.errors)
}

/// `hive check` with the words after `check`. The person's folder comes from where the default
/// home is named, since that folder is never a checkout.
fn check(home: &Path, words: &[&str], streams: &mut Streams<'_>) -> ExitCode {
    check::run(
        home,
        std::env::home_dir().as_deref(),
        words,
        std::env::current_dir().ok().as_deref(),
        streams.output,
        streams.errors,
    )
}

/// `hive db` with the words after `db`.
fn db(home: &Path, words: &[&str], streams: &mut Streams<'_>) -> ExitCode {
    db::run(home, words, streams)
}

/// `hive daemon` with the words after `daemon`.
fn daemon(home: &Path, words: &[&str], streams: &mut Streams<'_>) -> ExitCode {
    command::run(home, words, streams.output, streams.errors)
}

/// Runs one command line, given its words after the name of the program.
pub fn run(words: Vec<OsString>) -> ExitCode {
    let words: Vec<String> = words
        .into_iter()
        .map(|word| word.to_string_lossy().into_owned())
        .collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    // The streams are taken unlocked: the daemon reads its standard input on a thread of its own.
    run_with(
        COMMANDS,
        &words,
        here(),
        &|| {
            Style::of(
                std::io::stdout().is_terminal(),
                std::env::var_os("NO_COLOR").as_deref(),
                std::env::var_os("TERM").as_deref(),
            )
        },
        &mut Streams {
            input: &mut std::io::stdin(),
            output: &mut std::io::stdout(),
            errors: &mut std::io::stderr(),
        },
    )
}

/// Runs one command line of `table` in the home `home`, or in none, with the streams given
/// ([`run()`]). The style of the output is asked of `style` only once the line names no shim. The
/// tests of the stored output run every command through it, in their own process.
pub fn run_with(
    table: &'static [Command],
    words: &[&str],
    home: Option<PathBuf>,
    style: &dyn Fn() -> Style,
    streams: &mut Streams<'_>,
) -> ExitCode {
    // The path of a shim: a scan of a slice of constants, and nothing built, read or asked.
    if let Some((first, rest)) = words.split_first()
        && let Some(command) = words::find(table, first)
        && let Run::Shim(shim) = command.run
    {
        return shim(rest, home.as_deref(), streams);
    }
    client::says_a_wait((!words.contains(&"--json")).then_some(waits));
    let asked = match words::engine::read(table, words) {
        Ok(asked) => asked,
        Err(wrong) => {
            let _ = writeln!(streams.errors, "{}: {wrong}", wrong.command());
            let _ = streams.errors.write_all(words::usage(table).as_bytes());
            return Code::Words.into();
        }
    };
    let mut out = Out::new(&mut *streams.output, style());
    let shown = match asked {
        Asked::Help(path) => match path.last() {
            None => out.text(&words::help::of_all(table)),
            Some(command) => out.text(&words::help::of_one(
                &words::shown(&path)["hive ".len()..],
                command,
            )),
        },
        Asked::Version => out.text(&format!("hive {}\n", env!("CARGO_PKG_VERSION"))),
        Asked::Passed(command, rest) => {
            let Some(home) = home else {
                return no_home(streams.errors);
            };
            let Run::Passed(passed) = command.run else {
                return Code::Failed.into();
            };
            let rest: Vec<&str> = rest.iter().map(String::as_str).collect();
            return passed(&home, &rest, streams);
        }
        Asked::Run(command, parsed) => {
            let Run::Parsed(parsed_fn) = command.run else {
                return Code::Failed.into();
            };
            let home = match (home, command.kind) {
                (Some(home), _) => home,
                (None, Kind::Local | Kind::Hidden) => PathBuf::new(),
                (None, _) => return no_home(streams.errors),
            };
            let mut call = Call {
                home: &home,
                parsed: &parsed,
                look: None,
                out: &mut out,
                errors: &mut *streams.errors,
                input: &mut *streams.input,
            };
            if command.kind != Kind::Look {
                return parsed_fn(&mut call).into();
            }
            // A look: the daemon found and its installation read before the command asks
            // anything of its own (the module doc of `look`).
            let client = match Client::find_started(&home) {
                Ok(client) => client,
                Err(error) => return call.fault(&look::found(&home, &error)).into(),
            };
            let opened = match Look::open(&client, parsed.one("--project")) {
                Ok(opened) => opened,
                Err(fault) => return call.fault(&fault).into(),
            };
            if let Some(newer) = opened.newer() {
                let _ = writeln!(call.errors, "{}: {newer}", call.command());
            }
            call.look = Some(&opened);
            return parsed_fn(&mut call).into();
        }
    };
    out::shown(shown).into()
}

/// Writes the line of a command that waits for a daemon that starts (`client::says_a_wait`). It comes while the
/// command may hold the streams that it was given, so it goes to the standard error itself.
fn waits(line: &str) {
    let _ = writeln!(std::io::stderr(), "{line}");
}

/// Says that there is no home, and ends with the code 1.
fn no_home(errors: &mut dyn Write) -> ExitCode {
    let _ = writeln!(errors, "hive: no home: set HIVE_HOME");
    Code::Failed.into()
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
    pub(crate) fn ran(words: &[&str], home: Option<&Path>) -> (ExitCode, String, String) {
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = run_with(
            COMMANDS,
            words,
            home.map(Path::to_owned),
            &|| Style::PLAIN,
            &mut Streams {
                input: &mut &STOP[..],
                output: &mut output,
                errors: &mut errors,
            },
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
            let (code, output, errors) = ran(words, Some(home.folder()));
            assert_eq!(code, ExitCode::from(2), "hive {}", words.join(" "));
            assert_eq!(output, "", "hive {}", words.join(" "));
            assert!(
                errors.ends_with(&words::usage(COMMANDS)),
                "hive {}: {errors}",
                words.join(" ")
            );
        }
    }

    #[test]
    fn a_shim_runs_before_any_parser_is_built() {
        let nobody = Home::new("cli").expect("a home of the test");
        let before = words::engine::BUILT.with(std::cell::Cell::get);
        for words in HOOKS {
            let _ = ran(words, Some(nobody.folder()));
        }
        assert_eq!(
            words::engine::BUILT.with(std::cell::Cell::get),
            before,
            "a hook built a parser: the parser would cost every hook of a harness its start"
        );
        let _ = ran(&["status", "--json"], Some(nobody.folder()));
        assert_eq!(
            words::engine::BUILT.with(std::cell::Cell::get),
            before + 1,
            "every other command line is read by the one parser"
        );
    }

    #[test]
    fn no_look_names_the_store() {
        let cli = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/cli");
        // The daemon makes the items of router.sessions with this module of B19, from the
        // projection of cost, and B19 keeps it under the command line: it waits for B19 to move it
        // to the daemon. The test fails once it names the store no more, so that this line goes.
        let daemon_side = cli.join("router").join("view.rs");
        let mut folders = vec![cli.clone()];
        let mut named = Vec::new();
        let mut daemon_side_names = false;
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).expect("a folder of the sources") {
                let path = entry.expect("an entry").path();
                // `hive db` of the event store is the one command that opens it (B08).
                if path.is_dir() && path != cli.join("db") {
                    folders.push(path);
                } else if path.extension().is_some_and(|ending| ending == "rs") {
                    let text = std::fs::read_to_string(&path).expect("a source");
                    if [
                        concat!("hive", "_store"),
                        concat!("hive", "-store"),
                        concat!("rus", "qlite"),
                    ]
                    .iter()
                    .any(|store| text.contains(store))
                    {
                        if path == daemon_side {
                            daemon_side_names = true;
                        } else {
                            named.push(path.display().to_string());
                        }
                    }
                }
            }
        }
        assert_eq!(
            named,
            Vec::<String>::new(),
            "a command reads through the API, and never the store"
        );
        assert!(
            daemon_side_names,
            "router/view.rs names the store no more: its exception goes"
        );
    }

    #[test]
    fn a_closed_pipe_ends_with_0_and_says_nothing() {
        /// A pipe whose reader has gone.
        struct Closed;

        impl std::io::Write for Closed {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::BrokenPipe.into())
            }

            fn flush(&mut self) -> std::io::Result<()> {
                Err(std::io::ErrorKind::BrokenPipe.into())
            }
        }

        let home = Home::new("cli").expect("a home of the test");
        for words in [&["help"][..], &["--version"], &["help", "runs"]] {
            let mut errors = Vec::new();
            let code = run_with(
                COMMANDS,
                words,
                Some(home.folder().to_owned()),
                &|| Style::PLAIN,
                &mut Streams {
                    input: &mut &STOP[..],
                    output: &mut Closed,
                    errors: &mut errors,
                },
            );
            assert_eq!(code, ExitCode::SUCCESS, "hive {}", words.join(" "));
            assert!(
                errors.is_empty(),
                "hive {}: {}",
                words.join(" "),
                String::from_utf8_lossy(&errors)
            );
        }
    }

    #[test]
    fn a_shim_asks_nothing_of_the_style_of_the_output() {
        let nobody = Home::new("cli").expect("a home of the test");
        for words in HOOKS {
            let (mut output, mut errors) = (Vec::new(), Vec::new());
            let _ = run_with(
                COMMANDS,
                words,
                Some(nobody.folder().to_owned()),
                &|| panic!("a shim asked for the style of the output, which asks the console"),
                &mut Streams {
                    input: &mut &STOP[..],
                    output: &mut output,
                    errors: &mut errors,
                },
            );
        }
    }

    #[test]
    fn a_look_without_a_daemon_ends_with_3_and_says_so_once() {
        let nobody = Home::new("cli").expect("a home of the test");
        for command in COMMANDS.iter().filter(|command| command.kind == Kind::Look) {
            let (code, output, errors) = ran(&[command.name], Some(nobody.folder()));
            assert_eq!(code, ExitCode::from(3), "hive {}: {errors}", command.name);
            assert_eq!(output, "", "hive {}", command.name);
            assert_eq!(errors.lines().count(), 1, "hive {}: {errors}", command.name);
            assert!(
                errors.starts_with(&format!(
                    "hive {}: No daemon runs in the home ",
                    command.name
                )),
                "{errors}"
            );
        }
    }

    #[test]
    fn a_look_at_a_port_where_nothing_listens_ends_with_3() {
        let home = Home::new("cli").expect("a home of the test");
        let (_held, port) = client::testing::quiet();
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
        let (code, output, errors) = ran(&["runs"], Some(home.folder()));
        assert_eq!(code, ExitCode::from(3), "{errors}");
        assert_eq!(output, "");
        assert_eq!(
            errors,
            "hive runs: No daemon answers at the port of the api.json of this home: start it with hive daemon start.\n"
        );
    }

    #[test]
    fn a_look_whose_api_json_is_not_the_users_own_ends_with_1() {
        use hive_api::contract::door::API_FILE;

        use crate::daemon::home::testing::let_others_write;

        let home = Home::new("cli").expect("a home of the test");
        write_api_file(
            home.folder(),
            &ApiFile {
                api: MAJOR,
                port: 9,
                token: Token::from_bytes([7; 32]),
                proof: ProofKey::from_bytes([8; 32]),
            },
        )
        .expect("api.json is written");
        let_others_write(&home.folder().join(API_FILE));
        let (code, _, errors) = ran(&["status"], Some(home.folder()));
        assert_eq!(code, ExitCode::from(1), "{errors}");
        assert!(errors.contains("is not this user's own"), "{errors}");
    }

    #[test]
    fn a_wrong_word_on_the_command_line_ends_with_2_and_is_said_printable() {
        let home = Home::new("cli").expect("a home of the test");
        let (code, output, errors) = ran(&["runs", "--li\u{1b}[2Jve"], Some(home.folder()));
        assert_eq!(code, ExitCode::from(2));
        assert_eq!(output, "");
        assert!(!errors.contains('\u{1b}'), "{errors:?}");
        assert!(
            errors.starts_with("hive runs: \"--li\\u{1b}[2Jve\" is no word of this command."),
            "{errors:?}"
        );
    }

    /// The hidden command of a test table: it says that it ran.
    fn selftest(call: &mut Call<'_, '_>) -> Code {
        out::shown(call.out.text("selftest ran\n"))
    }

    /// A hidden command, as B25's `hive selftest` joins the table.
    const SELFTEST: Command = Command {
        name: "selftest",
        phase: 1,
        block: "B25",
        kind: Kind::Hidden,
        about: "Tests this binary on this system.",
        words: &[],
        clashes: &[],
        subcommands: &[],
        run: Run::Parsed(selftest),
    };

    /// Commands of the binary, and a hidden one beside them.
    static WITH_HIDDEN: [Command; 3] = [runs::COMMAND, completions::COMMAND, SELFTEST];

    #[test]
    fn a_hidden_command_runs_and_is_listed_nowhere() {
        let table: &'static [Command] = &WITH_HIDDEN;
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = run_with(
            table,
            &["selftest"],
            None,
            &|| Style::PLAIN,
            &mut Streams {
                input: &mut std::io::empty(),
                output: &mut output,
                errors: &mut errors,
            },
        );
        assert_eq!(
            code,
            ExitCode::SUCCESS,
            "{}",
            String::from_utf8_lossy(&errors)
        );
        assert_eq!(String::from_utf8_lossy(&output), "selftest ran\n");
        let mut listings = vec![
            ("the help", words::help::of_all(table)),
            ("the usage", words::usage(table)),
        ];
        for shell in words::complete::Shell::ALL {
            listings.push((shell.name(), words::complete::script(table, shell)));
        }
        for (listing, text) in listings {
            assert!(
                text.contains("runs"),
                "{listing} lists the commands:\n{text}"
            );
            assert!(
                !text.contains("selftest"),
                "{listing} names no hidden command:\n{text}"
            );
        }
        assert!(
            matches!(
                words::engine::read(table, &["selftes"]),
                Err(words::Wrong::UnknownCommand { near: None, .. })
            ),
            "a word near a hidden command names no near command"
        );
    }

    #[test]
    fn the_completions_offer_no_shim_as_the_help_lists_none() {
        let shims: Vec<&str> = COMMANDS
            .iter()
            .filter(|command| command.kind == Kind::Shim)
            .map(|command| command.name)
            .collect();
        assert!(shims.contains(&"hook"), "the table holds the shim hook");
        for shell in words::complete::Shell::ALL {
            let script = words::complete::script(COMMANDS, shell);
            assert!(script.contains("runs"), "{}: {script}", shell.name());
            // A word of the script is what a shell may offer: a value such as
            // harness.claude-code.hooks holds the name of a shim and is no offer of it.
            let words: Vec<&str> = script
                .split(|c: char| !(c.is_ascii_alphanumeric() || "_.-".contains(c)))
                .collect();
            for shim in &shims {
                assert!(
                    !words.contains(shim),
                    "the completions of {} offer the shim {shim}, which the help does not list",
                    shell.name()
                );
            }
        }
    }
}
