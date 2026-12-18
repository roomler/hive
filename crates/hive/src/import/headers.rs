//! `hive telemetry headers --port <port> [--home <home>]`: the helper of the headers that Claude
//! Code runs before it exports, which prints the header of the token of the daemon as one JSON
//! object, `{"Authorization":"Bearer <token>"}`.
//!
//! It reads `api.json` of the home as every client does, taking it only where it is the user's own,
//! and prints the header only where the file names the port that it was given, the port that setup
//! wrote into the address of the exporter: so the token goes to the daemon of the home and to no
//! program that took another port. Where there is no daemon, or another port, it prints `{}` and
//! ends with the code 0, and the exporter's batch is refused and dropped: the helper never fails
//! the harness. It writes nothing but its one line, and never the token anywhere else.
//!
//! The harness puts the headers of the helper on each exporter of OpenTelemetry that it runs, and
//! sends each to the address that the settings it merged name: those of the person, of a project
//! and of a manager, and the environment of the shell that started it. So the helper reads the
//! environment that it inherits from the harness, and prints the header only where that sends the
//! logs to the daemon on its port, `OTEL_EXPORTER_OTLP_LOGS_ENDPOINT` being exactly the address
//! that setup writes for that port, and sends metrics and traces nowhere, `OTEL_METRICS_EXPORTER`
//! and `OTEL_TRACES_EXPORTER` each unset or `none` (decision D20 of block B13). Otherwise it
//! prints `{}` and says why once, in one line on its error output, by the name of the variable
//! and never by its value, since a value may hold an address with a secret in it.
//!
//! The home is the one that `--home` names, where setup named one, and else the home of the
//! process. Words that are not of this form, a port that is no number from 1 to 65535, or a word
//! that the helper does not know, give `{}` as well.
//!
//! `hive telemetry` is a shim of the table of the commands ([`COMMAND`]): the command line hands
//! it the words after its name before it builds any parser, and the help and the completions do
//! not list it, since a harness runs it and a person never does. Where there is no home and the
//! words name none, it prints `{}` and ends with the code 0 as well.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hive_claude::telemetry::export::endpoint;

use crate::cli::words::{Command, Kind, Run, Streams, Value, Word};
use crate::daemon::home::read_api_file;

/// The header that the helper prints where it finds no daemon on its port.
pub const NONE: &str = "{}";

/// `hive telemetry` in the table of the commands (`crate::cli::COMMANDS`): the shim that Claude
/// Code runs as `hive telemetry headers --port <port> [--home <home>]`.
pub const COMMAND: Command = Command {
    name: "telemetry",
    phase: 1,
    block: "B13",
    kind: Kind::Shim,
    about: "The helper of the headers that a harness runs before it exports.",
    words: &[
        Word {
            name: "<what>",
            value: Value::OneOf(&["headers"]),
            many: false,
            required: true,
            about: "headers, the helper of the header of the token of the daemon.",
        },
        Word {
            name: "--port",
            value: Value::Count {
                least: 1,
                most: 65_535,
            },
            many: false,
            required: true,
            about: "The port of the daemon, as setup wrote it into the exporter.",
        },
        Word {
            name: "--home",
            value: Value::Path,
            many: false,
            required: false,
            about: "The home, where setup named one.",
        },
    ],
    clashes: &[],
    subcommands: &[],
    run: Run::Shim(shim),
};

/// The shim of `hive telemetry`: the helper ([`run`]) with the words after `headers`, in the home
/// that its words name, or else in the home of the process. Other words, or no home, give `{}`:
/// the shim ends with the code 0 always, and never fails the harness.
fn shim(words: &[&str], home: Option<&Path>, streams: &mut Streams<'_>) -> ExitCode {
    let Some((&"headers", rest)) = words.split_first() else {
        return none(streams.output);
    };
    let named = Words::read(rest).and_then(|words| words.home);
    match named.as_deref().or(home) {
        Some(home) => run(home, rest, streams.output, streams.errors),
        None => none(streams.output),
    }
}

/// Prints `{}` alone, as the helper does where it finds no daemon, and ends with the code 0.
fn none(output: &mut dyn Write) -> ExitCode {
    let _ = writeln!(output, "{NONE}");
    let _ = output.flush();
    ExitCode::SUCCESS
}

/// The words of the helper after `telemetry headers`: the port, and the home where setup named one.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Words {
    /// The port that setup wrote into the address of the exporter.
    pub port: u16,
    /// The home that setup named, where it named one.
    pub home: Option<PathBuf>,
}

impl Words {
    /// The words of the helper, or `None` where they are not `--port <port>` and at most one
    /// `--home <home>` after it.
    pub fn read(words: &[&str]) -> Option<Self> {
        let (port, home) = match words {
            ["--port", port] => (port, None),
            ["--port", port, "--home", home] if !home.is_empty() => (port, Some(*home)),
            _ => return None,
        };
        let digits =
            !port.is_empty() && port.len() <= 5 && port.bytes().all(|b| b.is_ascii_digit());
        let port = port
            .parse::<u16>()
            .ok()
            .filter(|port| digits && *port > 0)?;
        Some(Self {
            port,
            home: home.map(PathBuf::from),
        })
    }
}

/// The variable that names where the harness sends its logs.
pub const LOGS_ENDPOINT: &str = "OTEL_EXPORTER_OTLP_LOGS_ENDPOINT";

/// The variable that names the exporters of metrics of the harness.
pub const METRICS_EXPORTER: &str = "OTEL_METRICS_EXPORTER";

/// The variable that names the exporters of traces of the harness.
pub const TRACES_EXPORTER: &str = "OTEL_TRACES_EXPORTER";

/// Why the environment of the harness would send the header elsewhere than to the daemon.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Elsewhere {
    /// The logs go to no address, or to another than the daemon's on the port given.
    Logs,
    /// Metrics are exported, to an address that is no daemon's.
    Metrics,
    /// Traces are exported, to an address that is no daemon's.
    Traces,
}

impl Elsewhere {
    /// The line that the helper says of it on its error output, which names a variable and no
    /// value.
    pub fn line(self) -> String {
        let why = match self {
            Self::Logs => {
                format!("{LOGS_ENDPOINT} is not the address of the daemon on the port given")
            }
            Self::Metrics => format!("{METRICS_EXPORTER} exports metrics"),
            Self::Traces => format!("{TRACES_EXPORTER} exports traces"),
        };
        format!("hive telemetry headers: no header, since {why}")
    }
}

/// Whether the environment that `var` reads sends the logs of the harness to the daemon on `port`
/// and sends no metric and no trace: the first variable that sends the header elsewhere where it
/// does not.
pub fn sends_to_the_daemon(
    port: u16,
    var: &dyn Fn(&str) -> Option<String>,
) -> Result<(), Elsewhere> {
    if var(LOGS_ENDPOINT).as_deref() != Some(endpoint(port).as_str()) {
        return Err(Elsewhere::Logs);
    }
    for (key, elsewhere) in [
        (METRICS_EXPORTER, Elsewhere::Metrics),
        (TRACES_EXPORTER, Elsewhere::Traces),
    ] {
        if var(key).is_some_and(|exporters| exporters != "none") {
            return Err(elsewhere);
        }
    }
    Ok(())
}

/// The header for the home `home` and the port given: the token of `api.json` where the file is
/// the user's own and names that port, and [`NONE`] otherwise.
pub fn header(home: &Path, port: u16) -> String {
    match read_api_file(home) {
        Ok(file) if file.port == port => {
            serde_json::json!({ "Authorization": format!("Bearer {}", file.token.as_str()) })
                .to_string()
        }
        _ => NONE.to_owned(),
    }
}

/// Runs the helper for the home `home` and the words after `telemetry headers`, in the
/// environment that it inherits from the harness.
pub fn run(
    home: &Path,
    words: &[&str],
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    let var = |name: &str| std::env::var_os(name).map(|value| value.to_string_lossy().into_owned());
    run_in(home, words, &var, output, errors)
}

/// [`run`] in an environment whose variables `var` gives, as a test gives them, since a test
/// cannot set the variables of its own process.
pub fn run_in(
    home: &Path,
    words: &[&str],
    var: &dyn Fn(&str) -> Option<String>,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    let line = match Words::read(words) {
        None => NONE.to_owned(),
        Some(words) => match sends_to_the_daemon(words.port, var) {
            Ok(()) => header(words.home.as_deref().unwrap_or(home), words.port),
            Err(elsewhere) => {
                let _ = writeln!(errors, "{}", elsewhere.line());
                let _ = errors.flush();
                NONE.to_owned()
            }
        },
    };
    let _ = writeln!(output, "{line}");
    let _ = output.flush();
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    /// D62. `hive telemetry` is a shim of the table of the commands: the command line hands it its
    /// words before any parser, and it prints `{}` and ends with the code 0, writing nothing else,
    /// where there is no home and its words name none, and for words that are not those of the
    /// helper, `--help` among them.
    #[test]
    fn hive_telemetry_is_a_shim_that_never_fails_the_harness() {
        use crate::cli::out::Style;

        let home = || Some(PathBuf::from("home"));
        for (words, home) in [
            (&["telemetry", "headers", "--port", "51234"][..], None),
            (&["telemetry"][..], home()),
            (&["telemetry", "--help"][..], home()),
            (&["telemetry", "headers", "--port", "0"][..], home()),
            (
                &["telemetry", "headers", "--port", "51234", "--home"][..],
                None,
            ),
        ] {
            let (mut output, mut errors) = (Vec::new(), Vec::new());
            let code = crate::cli::run_with(
                crate::cli::COMMANDS,
                words,
                home,
                &|| Style::PLAIN,
                &mut Streams {
                    input: &mut std::io::empty(),
                    output: &mut output,
                    errors: &mut errors,
                },
            );
            assert_eq!(
                (
                    code,
                    String::from_utf8(output).unwrap(),
                    String::from_utf8(errors).unwrap()
                ),
                (ExitCode::SUCCESS, format!("{NONE}\n"), String::new()),
                "{words:?}"
            );
        }
    }

    #[test]
    fn the_words_are_a_port_and_at_most_a_home() {
        assert_eq!(
            Words::read(&["--port", "51234"]),
            Some(Words {
                port: 51_234,
                home: None
            })
        );
        assert_eq!(
            Words::read(&["--port", "1", "--home", "/srv/hive-home"]),
            Some(Words {
                port: 1,
                home: Some(PathBuf::from("/srv/hive-home"))
            })
        );
        for words in [
            &[][..],
            &["--port"],
            &["--port", "0"],
            &["--port", "65536"],
            &["--port", "051234"],
            &["--port", "+80"],
            &["--port", "80", "--home"],
            &["--port", "80", "--home", ""],
            &["--port", "80", "--verbose"],
            &["--home", "/srv/hive-home", "--port", "80"],
            &["80"],
        ] {
            assert_eq!(Words::read(words), None, "{words:?}");
        }
    }

    #[test]
    fn words_that_do_not_read_print_none_and_succeed() {
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = run(
            Path::new("/nowhere"),
            &["--port", "x"],
            &mut output,
            &mut errors,
        );
        assert_eq!(code, ExitCode::SUCCESS);
        assert_eq!(output, b"{}\n");
    }

    /// An `api.json` that others may change names no daemon of the user's own (the module doc of
    /// `daemon/home.rs`, The readers), so the helper gives its token to no port.
    #[test]
    fn the_helper_gives_no_token_of_an_api_json_that_is_not_the_users_own() {
        use hive_api::contract::MAJOR;
        use hive_api::contract::door::{API_FILE, ApiFile, Token};
        use hive_api::contract::proof::ProofKey;
        use hive_testkit::runner::home::Home;

        use crate::daemon::home::testing::let_others_write;
        use crate::daemon::home::write_api_file;

        let home = Home::new("headers-own").unwrap_or_else(|error| panic!("a home: {error}"));
        let file = ApiFile {
            api: MAJOR,
            port: 51_234,
            token: Token::from_bytes([7; 32]),
            proof: ProofKey::from_bytes([8; 32]),
        };
        write_api_file(home.folder(), &file).unwrap_or_else(|error| panic!("api.json: {error}"));
        assert_ne!(
            header(home.folder(), 51_234),
            NONE,
            "the user's own file gives the token"
        );
        let_others_write(&home.folder().join(API_FILE));
        assert_eq!(header(home.folder(), 51_234), NONE);
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let harness = |name: &str| (name == LOGS_ENDPOINT).then(|| endpoint(51_234));
        assert_eq!(
            run_in(
                home.folder(),
                &["--port", "51234"],
                &harness,
                &mut output,
                &mut errors
            ),
            ExitCode::SUCCESS
        );
        assert_eq!(output, b"{}\n");
        assert!(errors.is_empty(), "the environment sends to the daemon");
    }
}
