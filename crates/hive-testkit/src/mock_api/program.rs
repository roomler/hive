//! `hive-mock-api`: the mock server of the API as a program, for a page of the web UI or a client
//! under development.
//!
//! ```text
//! hive-mock-api --log <folder> --home <folder> [--hold] [--origin <origin>]...
//!     [--transcripts <lines>] [--answers]
//! ```
//!
//! It serves the golden log of `--log`, writes `api.json` into `--home`, and prints the address
//! and where `api.json` lies. It never prints the token, which a client reads from `api.json`.
//! With `--hold` nothing of the log is released until a line `release <n>` comes on its standard
//! input. The line `stop` stops it and removes `api.json`; at the end of its standard input it
//! serves on until it is stopped. Each `--origin` is an origin of development that the door
//! admits, such as `http://localhost:5173`.
//!
//! With `--transcripts` it serves the conversation of each session, made of invented words, whose
//! transcript has that many lines at the start. Eight more lines of its standard input drive them:
//! `append <n>` writes n lines more, `begin <n>` writes the first n bytes of a line with no end,
//! `again <n>` gives line n again with other words, `replace <n>` puts another file of n lines in
//! their place, `cut <n>` cuts them after line n, `hold-back <n>` holds their first n lines back, and
//! `unread <why>` takes them away with a reason of the contract, such as `gone`, until `unread none`
//! gives them back. `busy <n>` refuses their next n pages.
//!
//! With or without them, the line `busy-on <route> <n>` refuses the next n requests of a route of the
//! contract, such as `inbox.rules.confirm`, with `503 busy`, as a server does that still starts.
//!
//! With `--answers` the inbox holds six items more, each answered and with its answer under way to its
//! session, one for each value of `went` that keeps an answered item in the list. A standing rule
//! answered the one of `rule_over`, and the person the others.
//!
//! A process that is killed removes nothing: `api.json` stays behind and names a port where no
//! server listens, and a client that reads it finds no answer there. The next start in the same
//! home writes `api.json` anew over the stale file. The program has no handler of signals.

use std::io::BufRead;
use std::path::PathBuf;
use std::process::ExitCode;

use hive_api::contract::transcripts::UnreadWhy;
use hive_testkit::mock_api::{MockApi, Options, draw};

/// How the program is called.
const USAGE: &str = "usage: hive-mock-api --log <folder> --home <folder> [--hold] [--origin <origin>]... [--transcripts <lines>] [--answers]";

/// The options of the arguments, with the token drawn here, or what is wrong with them.
fn options(args: impl IntoIterator<Item = String>) -> Result<Options, String> {
    let mut log = None;
    let mut home = None;
    let mut hold = false;
    let mut origins = Vec::new();
    let mut transcripts = None;
    let mut answers = false;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let mut value = |name: &str| {
            args.next()
                .ok_or_else(|| format!("{name} takes a value. {USAGE}"))
        };
        match arg.as_str() {
            "--log" => log = Some(PathBuf::from(value("--log")?)),
            "--home" => home = Some(PathBuf::from(value("--home")?)),
            "--origin" => origins.push(value("--origin")?),
            "--hold" => hold = true,
            "--answers" => answers = true,
            "--transcripts" => {
                let lines = value("--transcripts")?;
                let read = lines.parse().map_err(|_| {
                    format!("{lines:?} is no number of lines for --transcripts. {USAGE}")
                })?;
                transcripts = Some(read);
            }
            other => return Err(format!("{other:?} is no option. {USAGE}")),
        }
    }
    let log = log.ok_or_else(|| format!("--log is needed. {USAGE}"))?;
    let home = home.ok_or_else(|| format!("--home is needed. {USAGE}"))?;
    Ok(Options {
        hold,
        origins,
        transcripts,
        answers,
        ..Options::new(log, home, draw())
    })
}

/// The reason that a line `unread` names, `Some(None)` for `none`, which gives the conversations
/// back, and `None` for a word that is neither.
fn reason(word: &str) -> Option<Option<UnreadWhy>> {
    if word == "none" {
        return Some(None);
    }
    serde_json::from_value(serde_json::Value::from(word))
        .ok()
        .filter(|why| *why != UnreadWhy::Other || word == "other")
        .map(Some)
}

fn main() -> ExitCode {
    let options = match options(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(why) => {
            eprintln!("{why}");
            return ExitCode::from(2);
        }
    };
    let api = match MockApi::start(options) {
        Ok(api) => api,
        Err(why) => {
            eprintln!("hive-mock-api did not start: {why}");
            return ExitCode::FAILURE;
        }
    };
    println!("listening on http://{}", api.address());
    println!("api.json at {}", api.api_file().display());
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else {
            break;
        };
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            ["release", n] => match n.parse() {
                Ok(n) => {
                    api.release(n);
                    println!("released {}", api.released());
                }
                Err(_) => eprintln!("{n:?} is no number of events"),
            },
            [
                what @ ("append" | "begin" | "again" | "replace" | "cut" | "hold-back" | "busy"),
                n,
            ] => match n.parse() {
                Ok(n) => {
                    match *what {
                        "append" => api.append(n),
                        "begin" => api.begin(n),
                        "again" => api.again(n),
                        "replace" => api.replace(n),
                        "cut" => api.cut(n),
                        "busy" => api.busy(n),
                        _ => api.hold_back(n),
                    }
                    println!("{what} {n}");
                }
                Err(_) => eprintln!("{n:?} is no number of lines, of bytes or of pages"),
            },
            ["busy-on", route, n] => match n.parse() {
                Ok(n) if api.busy_on(route, n) => println!("busy-on {route} {n}"),
                Ok(_) => eprintln!("{route:?} is no route of the contract"),
                Err(_) => eprintln!("{n:?} is no number of requests"),
            },
            ["unread", why] => match reason(why) {
                Some(reason) => {
                    api.unread(reason);
                    println!("unread {why}");
                }
                None => eprintln!("{why:?} is no reason of the contract, and is not none"),
            },
            ["stop"] => return ExitCode::SUCCESS,
            [] => {}
            _ => eprintln!(
                "the lines it reads are release <n>, append <n>, begin <n>, again <n>, replace <n>, cut <n>, hold-back <n>, busy <n>, unread <why>, busy-on <route> <n> and stop"
            ),
        }
    }
    loop {
        std::thread::park();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn the_arguments_read_into_the_options() {
        let read = options(args(
            "--log l --home h --hold --origin http://localhost:5173",
        ))
        .expect("options");
        assert_eq!(read.log, PathBuf::from("l"));
        assert_eq!(read.home, PathBuf::from("h"));
        assert!(read.hold, "the option --hold holds the log");
        assert_eq!(read.origins, ["http://localhost:5173"]);
        assert_eq!(read.transcripts, None, "it serves no conversation unasked");
        assert!(!read.answers, "it makes no item unasked");
        let read = options(args("--log l --home h --transcripts 130 --answers")).expect("options");
        assert_eq!(read.transcripts, Some(130));
        assert!(read.answers, "the option --answers makes the items");
        for wrong in [
            "--log",
            "--home h",
            "--log l --home h --port 1",
            "--log l --home h --transcripts",
            "--log l --home h --transcripts many",
        ] {
            let why = options(args(wrong)).expect_err(wrong);
            assert!(why.contains("usage: hive-mock-api"), "{why}");
        }
    }

    #[test]
    fn a_reason_is_one_of_the_contract_or_none() {
        assert_eq!(reason("none"), Some(None));
        assert_eq!(reason("gone"), Some(Some(UnreadWhy::Gone)));
        assert_eq!(reason("none_listed"), Some(Some(UnreadWhy::NoneListed)));
        assert_eq!(reason("other"), Some(Some(UnreadWhy::Other)));
        assert_eq!(reason("asleep"), None);
    }
}
