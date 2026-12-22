//! `hive tui`: the first screen of the cockpit, in this terminal.
//!
//! The command finds the daemon of the home through `api.json`, as every client does, and ends
//! with the code 1 and the sentence of `hive tree` where there is none, or where it does not
//! answer. It ends with the code 2 where its standard output is no terminal, but on Windows, where a
//! person started it without a console, from a shortcut or the Run box, it opens one of its own
//! (`console.rs`). Otherwise it narrows and loads the first page before it takes the terminal, so
//! that Ctrl+C ends the command while a load waits, then takes the terminal ([`hive_tui::term`]) and
//! at once runs the cockpit ([`hive_tui::cockpit::drive`]) on four threads:
//!
//! - this one, which waits on one channel for what comes, and draws;
//! - the keys, which reads the terminal's events and sends keys and sizes;
//! - the loader, which asks the API through the client of the command line ([`api`]), one load at
//!   a time, keeps the last answers and merges the new ones into them;
//! - the stream, which holds one connection of the live stream ([`stream`]) and posts its frames
//!   folded, so that a burst wakes this thread once and `: alive` not at all, a new thread for
//!   each connection.
//!
//! Every wait is on that channel, on a socket with its timeout, or on a terminal's input: no
//! thread waits for time. The real clock is read through [`SystemClock`], and only for the time.
//!
//! The narrowing is `--project <path>,<path>` where it is given, else what the person chose last
//! ([`remember`]), else all. Block B15 brings the parser of the command line: it then makes the
//! [`Options`] in place of [`Options::parse`] and calls [`start`].
//!
//! [`SystemClock`]: crate::daemon::sources::SystemClock

pub mod api;
mod console;
pub mod remember;
pub mod stream;
pub mod wires;

use std::io::{self, IsTerminal as _, Write};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;

use hive_api::contract::query::ProjectSet;
use hive_api::contract::views::ProjectView;
use hive_tui::draw::colour::depth;
use hive_tui::load::Asked;
use hive_tui::narrow::NotAProject;
use hive_tui::term::{self, Guard, Terminal};

use crate::daemon::sources::SystemClock;

/// What the command prints where it does not know its words.
pub const USAGE: &str = "usage: hive tui [--project <path>,<path>]\n";

/// The words of the command.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Options {
    /// The words of `--project`, where it was given.
    pub project: Option<String>,
}

impl Options {
    /// The options of the words after `tui`, or `None` where they are not the command's.
    pub fn parse(words: &[&str]) -> Option<Self> {
        match words {
            [] => Some(Self::default()),
            ["--project", named] => Some(Self {
                project: Some((*named).to_owned()),
            }),
            [word] => word.strip_prefix("--project=").map(|named| Self {
                project: Some(named.to_owned()),
            }),
            _ => None,
        }
    }
}

/// Why the cockpit did not start, or ended with a failure.
#[derive(Debug)]
pub enum Failed {
    /// Its standard output is no terminal.
    NotATerminal,
    /// The daemon gave no answer at the start.
    Asked(Asked),
    /// A word of `--project` names no project.
    NotAProject(String),
    /// The terminal failed.
    Terminal(io::Error),
}

/// Runs `hive tui` with the words after `tui`.
pub fn run(home: &Path, words: &[&str], errors: &mut dyn Write) -> ExitCode {
    match Options::parse(words) {
        Some(options) => start(home, &options, errors),
        None => {
            let _ = errors.write_all(USAGE.as_bytes());
            ExitCode::from(2)
        }
    }
}

/// The narrowing of a start, given the projects of the home: the set that the words of `--project`
/// name, which is remembered in its turn, else the choice remembered ([`remember`]) without the
/// projects that are gone, else all. A word that names no project fails the start.
pub fn narrowing(
    home: &Path,
    options: &Options,
    projects: &[ProjectView],
) -> Result<ProjectSet, Failed> {
    match &options.project {
        Some(words) => {
            let set = hive_tui::narrow::resolve(words, projects)
                .map_err(|NotAProject(word)| Failed::NotAProject(word))?;
            // A home that refuses the file keeps no choice, and the cockpit starts all the same.
            let _ = remember::write(home, &set);
            Ok(set)
        }
        None => {
            let mut set = remember::read(home).unwrap_or_default();
            set.0
                .retain(|id| projects.iter().any(|view| view.project.id == *id));
            Ok(set)
        }
    }
}

/// Runs the cockpit of `home` in this terminal: 0 where the person quit, 1 with a sentence where
/// it could not start or its terminal failed, 2 where the standard output is no terminal and it opens
/// no console of its own (`console.rs`). A failure in a console of its own waits there until it is
/// read.
pub fn start(home: &Path, options: &Options, errors: &mut dyn Write) -> ExitCode {
    let mut own = None;
    if !io::stdout().is_terminal() {
        own = console::open();
        if own.is_none() {
            let _ = writeln!(
                errors,
                "hive tui: {}",
                sentence(&Failed::NotATerminal, home)
            );
            return ExitCode::from(2);
        }
    }
    go_on(own, home, options, errors, console::hold)
}

/// Runs the cockpit in the terminal that the command was started in, or in a console of its own
/// (`own`, what [`console::open`] gave), where a failure is held with `hold`. A console whose
/// streams did not open starts no cockpit: that is the failure.
fn go_on(
    own: Option<io::Result<()>>,
    home: &Path,
    options: &Options,
    errors: &mut dyn Write,
    hold: fn(&mut dyn Write),
) -> ExitCode {
    let waits = own.is_some();
    let ran = own
        .unwrap_or(Ok(()))
        .map_err(Failed::Terminal)
        .and_then(|()| on_terminal(home, options));
    // The terminal is restored before a failure is written, so the sentence stands on the
    // terminal as it was found.
    match ran {
        Ok(()) => ExitCode::SUCCESS,
        Err(failed) => {
            let _ = writeln!(errors, "hive tui: {}", sentence(&failed, home));
            if waits {
                hold(errors);
            }
            ExitCode::FAILURE
        }
    }
}

/// Starts the cockpit, then takes the terminal and runs the cockpit on it with the keys' thread
/// beside it, and restores the terminal at every way out: a return, a failure, and a panic.
///
/// The start (the narrowing and the first load) waits on the daemon before the terminal is taken:
/// Ctrl+C is then the terminal's own, and ends the command. Once the terminal is taken, Ctrl+C is a
/// key, and the keys' thread reads it from the start of the loop, which waits on no load.
fn on_terminal(home: &Path, options: &Options) -> Result<(), Failed> {
    let depth = depth(
        std::env::var("NO_COLOR").ok().as_deref(),
        std::env::var("TERM").ok().as_deref(),
    );
    term::hook();
    let (inputs, received) = hive_tui::cockpit::inputs::channel();
    let started = wires::start(home, options, Arc::new(SystemClock), inputs.clone())?;
    let guard = Guard::enter().map_err(Failed::Terminal)?;
    let mut screen = Terminal::new(depth).map_err(Failed::Terminal)?;
    let keys = inputs;
    // The keys' thread waits on the terminal's input. It ends when the cockpit is gone, or with
    // the process: a read of the terminal cannot be woken.
    thread::Builder::new()
        .name("hive-tui-keys".to_owned())
        .spawn(move || {
            while let Ok(came) = term::read() {
                if let Some(input) = came
                    && keys.send(input).is_err()
                {
                    break;
                }
            }
        })
        .map_err(Failed::Terminal)?;
    let ran = started.run(&mut screen, &received);
    drop(screen);
    drop(guard);
    ran
}

/// The sentence of a failure, for standard error.
pub fn sentence(failed: &Failed, home: &Path) -> String {
    match failed {
        Failed::NotATerminal => {
            "its standard output is no terminal: the cockpit draws on a terminal, and `hive tree` writes text."
                .to_owned()
        }
        Failed::Asked(asked) => api::sentence(asked, home),
        Failed::NotAProject(word) => format!("{word:?} names no project of this home."),
        Failed::Terminal(error) => format!("the terminal failed: {error}."),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use hive_core::id::ProjectId;
    use hive_core::spine::{Project, ProjectFields};
    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home;

    use super::*;

    /// The project numbered `n`.
    fn id(n: u8) -> ProjectId {
        let made = Timestamp::from_unix_millis(1_765_000_000_000).unwrap();
        ProjectId::new(made, [4, n, 0, 0, 0, 0, 0, 0, 0, 0])
    }

    /// The projects `media` (1), `media/clips` (2) and `books` (3).
    fn projects() -> Vec<ProjectView> {
        [
            (1, "media", None, "media"),
            (2, "clips", Some(1), "media/clips"),
            (3, "books", None, "books"),
        ]
        .into_iter()
        .map(|(n, name, parent, path)| ProjectView {
            project: Project::new(ProjectFields {
                id: id(n),
                name: name.parse().unwrap(),
                parent: parent.map(id),
                sealed: false,
            })
            .unwrap(),
            path: path.to_owned(),
        })
        .collect()
    }

    /// The options of these words.
    fn options(words: &[&str]) -> Options {
        Options::parse(words).unwrap()
    }

    #[test]
    fn the_words_of_project_override_the_choice_and_are_remembered() {
        let home = Home::new("tui-narrowing").unwrap();
        let projects = projects();
        remember::write(home.folder(), &ProjectSet(BTreeSet::from([id(3)]))).unwrap();

        let set = narrowing(
            home.folder(),
            &options(&["--project", "media,books"]),
            &projects,
        );
        let both = ProjectSet(BTreeSet::from([id(1), id(3)]));
        assert_eq!(set.unwrap(), both);
        assert_eq!(remember::read(home.folder()), Some(both.clone()));

        // The next start without the words takes the choice remembered.
        assert_eq!(
            narrowing(home.folder(), &options(&[]), &projects).unwrap(),
            both
        );

        // Words that name nothing fail the start, and the choice stays.
        let refused = narrowing(
            home.folder(),
            &options(&["--project=media,films"]),
            &projects,
        );
        assert!(matches!(refused, Err(Failed::NotAProject(word)) if word == "films"));
        assert_eq!(remember::read(home.folder()), Some(both));

        // Empty words choose all, which is remembered as no file.
        let all = narrowing(home.folder(), &options(&["--project="]), &projects).unwrap();
        assert_eq!(all, ProjectSet::default());
        assert_eq!(remember::read(home.folder()), None);
    }

    /// A console of its own whose streams do not open is there to be read: the failure is written
    /// and held, and the code is 1, not the 2 of a start without a terminal.
    #[test]
    fn a_console_whose_streams_do_not_open_says_so_and_is_held() {
        let home = Home::new("tui-streams").unwrap();
        let mut errors = Vec::new();
        let code = go_on(
            Some(Err(io::Error::other("no input"))),
            home.folder(),
            &options(&[]),
            &mut errors,
            |errors| writeln!(errors, "held").unwrap(),
        );
        assert_eq!(
            String::from_utf8(errors).unwrap(),
            "hive tui: the terminal failed: no input.\nheld\n"
        );
        assert_eq!(format!("{code:?}"), format!("{:?}", ExitCode::FAILURE));
    }

    #[test]
    fn a_remembered_project_that_is_gone_is_dropped_at_the_start() {
        let home = Home::new("tui-narrowing-gone").unwrap();
        let gone = ProjectId::new(
            Timestamp::from_unix_millis(1_765_000_000_000).unwrap(),
            [9; 10],
        );
        remember::write(home.folder(), &ProjectSet(BTreeSet::from([id(2), gone]))).unwrap();
        let set = narrowing(home.folder(), &options(&[]), &projects()).unwrap();
        assert_eq!(set, ProjectSet(BTreeSet::from([id(2)])));
    }
}
