//! A case played by the program `hive-fake-harness`: one process of Claude Code, from its start to
//! its end, through the hooks and the status line of its own settings file.
//!
//! The program plays a case where `HIVE_FAKE_CASE` names one, with `HIVE_FAKE_DIALECT` naming the
//! dialect `claude-code`, and `CLAUDE_CONFIG_DIR` naming the configuration folder whose
//! `settings.json` holds its hooks and its status line (`settings.rs`). `HIVE_FAKE_ORDER` says in
//! which order the points that the harness fires side by side arrive: `harness`, where it is not
//! set, or `reversed` (`case.rs`). A case play reads no installed harness, no script and no
//! conductor, and the variables that carry the surfaces of a script are refused beside it, since
//! its settings file says where its hooks go.
//!
//! The flags of Claude Code say how the case starts: `--session-id` names the session,
//! `--resume` takes one up again, `--fork-session` with it forks it under the new id of
//! `--session-id`, and `-p` makes the session headless. A word that is no flag is the prompt, as
//! Claude Code takes it, and the case plays its own prompts whatever it is. The folder of the
//! session is the folder that the program runs in, and its debug file is
//! `debug/<session>.txt` of the configuration folder (`hooks.rs`).
//!
//! # The question of trust
//!
//! The case `trust` asks on standard output, in an interactive session, whether the person trusts
//! the folder, with "No" chosen. The session goes on after a line `1` or `yes` on its standard
//! input, and ends at once with [`NOT_TRUSTED`] after any other line or the end of its input,
//! without `SessionStart`. A headless session asks nothing.
//!
//! # The exit code
//!
//! 0 where the case ran to its end; [`ENDED_TREE`] where its tree was ended, and
//! [`CLOSED_TERMINAL`] where its terminal was closed, as the system gives each; [`NOT_TRUSTED`]
//! where the person did not trust the folder. The program ends with 2 where the environment or the
//! settings file does not read.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use super::case::{Beat, Case, Order, Run, Start};
use super::hooks::{Hooks, Log};
use super::settings::{self, Settings};
use super::{Claude, HARNESS};
use crate::fake::args;
use crate::fake::dialect::Dialect;

/// The exit code of a process whose tree was ended from outside: what a shell gives for a kill by
/// `SIGKILL`, and what Windows gives a process that `taskkill /F` ended.
pub const ENDED_TREE: i32 = if cfg!(windows) { 1 } else { 137 };

/// The exit code of a process whose terminal was closed: what a shell gives for a hang-up by
/// `SIGHUP`, and on Windows the status of a program whose console is closed,
/// `STATUS_CONTROL_C_EXIT`.
#[allow(
    clippy::cast_possible_wrap,
    reason = "the status of Windows is a 32-bit word that an exit code holds as it is"
)]
pub const CLOSED_TERMINAL: i32 = if cfg!(windows) {
    0xC000_013A_u32 as i32
} else {
    129
};

/// The exit code of an interactive session whose folder the person did not trust.
pub const NOT_TRUSTED: i32 = 1;

/// The question of trust, as the session asks it on its standard output.
pub const QUESTION: &str =
    "Do you trust the files in this folder?\n  1. Yes, I trust this folder\n> 2. No, exit\n";

/// What a case play takes from its flags and its environment.
#[derive(Clone, Debug)]
pub struct Setup {
    /// The case.
    pub case: Case,
    /// The process that plays it.
    pub run: Run,
    /// The settings of its configuration folder.
    pub settings: Settings,
    /// Its debug file.
    pub debug: PathBuf,
}

/// Whether the flags of Claude Code start a headless session: `-p` or `--print`.
pub fn headless(flags: &[String]) -> bool {
    flags.iter().any(|flag| flag == "-p" || flag == "--print")
}

/// Reads the case, the run and the settings from the flags of a start, the variables that `var`
/// gives and the folder of the session, or says why they do not read.
pub fn setup(
    flags: &[String],
    var: &dyn Fn(&str) -> Option<String>,
    folder: &Path,
) -> Result<Setup, String> {
    let name = var(args::CASE).unwrap_or_default();
    let case = Case::named(&name).ok_or_else(|| {
        format!(
            "{} names the case `{name}`, and the cases are: {}",
            args::CASE,
            Case::names()
        )
    })?;
    match var(args::DIALECT).as_deref() {
        Some(HARNESS) => {}
        other => {
            return Err(format!(
                "{} plays a case of the dialect `{HARNESS}`, and {} names {}",
                args::CASE,
                args::DIALECT,
                other.map_or_else(|| "none".to_owned(), |dialect| format!("`{dialect}`"))
            ));
        }
    }
    for refused in [
        args::CONDUCTOR,
        args::HOOK_HTTP,
        args::HOOK_COMMAND,
        args::STATUS_LINE,
        args::TELEMETRY,
        args::TRANSCRIPT,
    ] {
        if var(refused).is_some() {
            return Err(format!(
                "{refused} is set beside {}: a case takes its hooks and its status line from its settings file alone",
                args::CASE
            ));
        }
    }
    let order = match var(args::ORDER) {
        None => Order::Harness,
        Some(word) => Order::named(&word).ok_or_else(|| {
            format!(
                "{} names the order `{word}`, and the orders are `harness` and `reversed`",
                args::ORDER
            )
        })?,
    };
    let config = var(settings::CONFIG_DIR)
        .filter(|config| !config.is_empty())
        .ok_or_else(|| {
            format!(
                "{} plays a case through the settings file of a configuration folder, and {} names none",
                args::CASE,
                settings::CONFIG_DIR
            )
        })?;
    let started = Claude.started(flags)?;
    let session = started.id()?;
    let start = match (&started.resume, started.fork) {
        (None, _) => Start::New,
        (Some(_), false) => Start::Resumed,
        (Some(_), true) => Start::Forked,
    };
    let config = PathBuf::from(config);
    let settings = Settings::of(&config)?;
    let mut run = Run::at(
        &session,
        start,
        headless(flags),
        &folder.display().to_string(),
        &config.display().to_string(),
    );
    run.order = order;
    Ok(Setup {
        case,
        debug: config.join("debug").join(format!("{session}.txt")),
        run,
        settings,
    })
}

/// Plays a case to its end, and gives its exit code. The question of trust is asked on `out`, and
/// its answer read from `input`.
pub fn play(setup: Setup, input: &mut dyn BufRead, out: &mut dyn Write) -> i32 {
    let Setup {
        case,
        run,
        settings,
        debug,
    } = setup;
    let mut hooks = Hooks::new(settings, &run.cwd, run.headless, Log::at(debug));
    for beat in case.beats(&run) {
        match beat {
            Beat::Fire(fired) => hooks.fire(&fired),
            Beat::Together { fired, reversed } => hooks.together(&fired, reversed),
            Beat::Status { input, then } => hooks.status(&input, then),
            Beat::Trust => {
                if !trusted(input, out) {
                    hooks.end();
                    return NOT_TRUSTED;
                }
            }
            Beat::Gone => {
                hooks.gone();
                return ENDED_TREE;
            }
        }
    }
    hooks.end();
    match case {
        Case::TerminalClosed => CLOSED_TERMINAL,
        _ => 0,
    }
}

/// Asks the question of trust and reads its answer: whether the person trusts the folder.
fn trusted(input: &mut dyn BufRead, out: &mut dyn Write) -> bool {
    // The question is a message to the person, and a session whose output is gone reads no
    // answer either.
    let _ = out
        .write_all(QUESTION.as_bytes())
        .and_then(|()| out.flush());
    let mut line = String::new();
    match input.read_line(&mut line) {
        Ok(0) | Err(_) => false,
        Ok(_) => matches!(line.trim(), "1" | "yes"),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn vars(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> + use<> {
        let map: BTreeMap<String, String> = pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        move |name| map.get(name).cloned()
    }

    fn flags(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn a_case_takes_its_start_from_the_flags_and_its_hooks_from_its_folder() {
        let scratch = crate::fake::args::live::Scratch::new();
        let config = scratch.path().display().to_string();
        let given = vars(&[
            (args::CASE, "prompt"),
            (args::DIALECT, HARNESS),
            (args::ORDER, "reversed"),
            (settings::CONFIG_DIR, &config),
        ]);
        let setup = setup(
            &flags(&[
                "--resume",
                "s0",
                "--fork-session",
                "--session-id",
                "s1",
                "-p",
                "Go.",
            ]),
            &given,
            Path::new("work"),
        )
        .unwrap_or_else(|why| panic!("the case was not taken: {why}"));
        assert_eq!(setup.case, Case::Prompt);
        assert_eq!(setup.run.session, "s1");
        assert_eq!(setup.run.start, Start::Forked);
        assert!(setup.run.headless);
        assert_eq!(setup.run.order, Order::Reversed);
        assert_eq!(setup.run.cwd, "work");
        assert_eq!(setup.settings, Settings::default());
        assert_eq!(setup.debug, scratch.path().join("debug").join("s1.txt"));
    }

    #[test]
    fn a_case_without_its_folder_or_beside_the_variables_of_a_script_is_refused() {
        let start = flags(&["--session-id", "s1"]);
        let refused = |pairs: &[(&str, &str)]| setup(&start, &vars(pairs), Path::new("work"));
        let base = [
            (args::CASE, "prompt"),
            (args::DIALECT, HARNESS),
            (settings::CONFIG_DIR, "config"),
        ];
        assert!(
            refused(&base[..2]).is_err(),
            "a case without its folder is taken"
        );
        assert!(refused(&[(args::CASE, "prompt"), (settings::CONFIG_DIR, "c")]).is_err());
        assert!(refused(&[base[0], (args::DIALECT, "native"), base[2]]).is_err());
        assert!(refused(&[(args::CASE, "no-such-case"), base[1], base[2]]).is_err());
        assert!(refused(&[base[0], base[1], base[2], (args::ORDER, "sideways")]).is_err());
        assert!(refused(&[base[0], base[1], base[2], (args::HOOK_COMMAND, "[\"x\"]")]).is_err());
    }

    #[test]
    fn the_question_of_trust_stands_on_no() {
        for (answer, trusts) in [
            ("1\n", true),
            ("yes\n", true),
            ("\n", false),
            ("2\n", false),
            ("", false),
        ] {
            let mut out = Vec::new();
            assert_eq!(
                trusted(&mut answer.as_bytes(), &mut out),
                trusts,
                "the answer {answer:?}"
            );
            assert_eq!(out, QUESTION.as_bytes());
        }
    }
}
