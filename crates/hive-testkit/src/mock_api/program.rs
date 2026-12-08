//! `hive-mock-api`: the mock server of the API as a program, for a page of the web UI or a client
//! under development.
//!
//! ```text
//! hive-mock-api --log <folder> --home <folder> [--hold] [--origin <origin>]...
//! ```
//!
//! It serves the golden log of `--log`, writes `api.json` into `--home`, and prints the address
//! and where `api.json` lies. It never prints the token, which a client reads from `api.json`.
//! With `--hold` nothing of the log is released until a line `release <n>` comes on its standard
//! input. The line `stop` stops it and removes `api.json`; at the end of its standard input it
//! serves on until it is stopped. Each `--origin` is an origin of development that the door
//! admits, such as `http://localhost:5173`.
//!
//! A process that is killed removes nothing: `api.json` stays behind and names a port where no
//! server listens, and a client that reads it finds no answer there. The next start in the same
//! home writes `api.json` anew over the stale file. The program has no handler of signals.

use std::io::BufRead;
use std::path::PathBuf;
use std::process::ExitCode;

use hive_testkit::mock_api::{MockApi, Options, draw};

/// How the program is called.
const USAGE: &str =
    "usage: hive-mock-api --log <folder> --home <folder> [--hold] [--origin <origin>]...";

/// The options of the arguments, with the token drawn here, or what is wrong with them.
fn options(args: impl IntoIterator<Item = String>) -> Result<Options, String> {
    let mut log = None;
    let mut home = None;
    let mut hold = false;
    let mut origins = Vec::new();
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
            other => return Err(format!("{other:?} is no option. {USAGE}")),
        }
    }
    let log = log.ok_or_else(|| format!("--log is needed. {USAGE}"))?;
    let home = home.ok_or_else(|| format!("--home is needed. {USAGE}"))?;
    Ok(Options {
        hold,
        origins,
        ..Options::new(log, home, draw())
    })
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
            ["stop"] => return ExitCode::SUCCESS,
            [] => {}
            _ => eprintln!("the lines it reads are release <n> and stop"),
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
        for wrong in ["--log", "--home h", "--log l --home h --port 1"] {
            let why = options(args(wrong)).expect_err(wrong);
            assert!(why.contains("usage: hive-mock-api"), "{why}");
        }
    }
}
