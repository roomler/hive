//! The plan of setup and of undo, as a list of steps, and the one runner of a step.
//!
//! [`plan`] turns the options and what is found on the machine into the steps and the record that
//! the run starts from, and does nothing; `--dry-run` prints them. [`run`] does them in order,
//! writes the record of the home before each step that changes the machine and after each step,
//! and stops at the first that fails, saying which steps ran. [`carry_out`] refuses an elevated
//! process before it plans anything. A test runs the plan with a [`Doer`] of its own that writes
//! into a folder of the test, so the order and the record are tested without the registry, the
//! system's start at logon or a child process.
//!
//! **Setup**, in this order: the guard against a newer database; the stop of the daemon through
//! the installed program, where one other than this program is installed; the binary; the path;
//! `hive daemon install`, or `hive daemon start` where `--no-logon` is given or the session
//! reaches no start at logon, since `hive setup claude` needs the node of the home, which the
//! daemon makes at its first start; `hive setup claude` for each profile; the record.
//!
//! A setup that stopped a daemon that ran, and whose later step fails before the daemon runs
//! again, starts one again ([`Step::StartAgain`]) through the program that is in place then: the new
//! one where it was placed, and else the one before, or this program where none was installed. Where
//! the daemon was one of another program, that program is asked too: first where no step had tried to
//! start the new daemon, so that a setup which failed early leaves the home as it was, also the schema
//! of its database, and else where the new one does not come up. Where no daemon runs after all of
//! it, the command ends with how to start one ([`start_by_hand`]). Undo stops the daemon because it is
//! asked to, and starts none.
//!
//! An entry of the start at logon that this user may not change stops neither setup nor undo: `hive
//! daemon install` and `uninstall` do the rest, and say so in the last line of their errors
//! ([`REST_DONE`]), and the run goes on. The step is [`State::Left`], and the command says at the
//! end what is left, and how it is taken away or whose it is where it is one of another user.
//!
//! **Undo**, in the other order: a refusal where a profile's status line cannot be put back
//! ([`Step::Stands`]), before anything is taken back; `hive setup claude --undo` for each profile;
//! `hive daemon uninstall`, or `hive daemon stop` where the daemon was started once; the last look;
//! the path; what block B12 still keeps of profiles that are not its own any more; the record; the
//! home, with `--remove-home` alone, of which only what Hive makes in one goes ([`made`]), and the
//! record with it; the last look again, and the binary, last of all: where a step before it fails,
//! the program is there to run undo again. Where the home holds a record, the record decides
//! what is taken back, and a word that differs from it is said and passed over. Where it holds
//! none, each part takes back what it finds of setup's.
//!
//! What stops the daemon and what undo runs is asked of the installed program first, and of this one
//! where the system does not start that ([`Real::child_or_this`]).
//!
//! The last look ([`Look`]) reads every profile that anything knows of again, right before the
//! binary goes, since what undo did says less than the files do. The binary goes only where each was
//! read and none runs it. A profile that does not read, and one that still runs it for this home, stop
//! undo there. One that runs it for another home that stands keeps the binary and the path, and undo
//! ends well: the record stays then, with the profile in a part of its own
//! ([`Record::looked_at`]), so that a second undo keeps the binary as well. With `--no-harness` undo
//! changes the profiles of the record alone, and still looks at each. Where `--remove-home`
//! takes the home, that record is all that stays of it, until an undo that nothing holds up.

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use hive_claude::adapter::HARNESS;

use super::binary::{self, Placed};
use super::guard::{self, Guarded};
use super::harness::{self, Again, Call, Look, Profile, Seen};
use super::joins::{HomeLock, pause};
use super::layout::Layout;
use super::made::{self, Taken, Unproven};
use super::past::{self, Past};
use super::path::{self, Added, Note};
use super::record::{self, FileDone, HarnessDone, LogonDone, PathDone, Record};
use super::serving::Serving;
use crate::cli::out::text::printable;
use crate::daemon::command::REST_DONE;
use crate::import::folders;

/// One step of setup or undo.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Step {
    /// Refuse where the home's database is newer than this build ([`super::guard`]).
    Guard,
    /// Stop the daemon of the home through the program that is installed, before it is replaced.
    StopDaemon {
        /// The installed program, or this one where none is installed.
        program: PathBuf,
        /// The file that the daemon runs, where that is another program or another version than the one
        /// at setup's place.
        other: Option<PathBuf>,
    },
    /// Start the daemon that [`Step::StopDaemon`] stopped again, after a later step of setup
    /// failed. No plan holds it: the runner adds it ([`run`]).
    StartAgain {
        /// The program in the place of the installed one.
        program: PathBuf,
        /// Whether the system starts it, by the start at logon that is set up for it: in the shell of a
        /// session, where `hive daemon start` is refused.
        by_logon: bool,
    },
    /// Put the binary in place ([`super::binary`]).
    PlaceBinary {
        /// This program.
        source: PathBuf,
        /// The installed program.
        target: PathBuf,
    },
    /// Put the folder on the user's path ([`super::path`]).
    AddPath {
        /// The folder of the binary.
        folder: PathBuf,
    },
    /// Run the installed program with these words, as a child with `HIVE_HOME` set: `daemon
    /// install`, `daemon start`, `daemon uninstall`, `daemon stop`, `setup claude ...`.
    Child {
        /// The installed program.
        program: PathBuf,
        /// The words after it.
        words: Vec<OsString>,
    },
    /// Take the path back.
    RemovePath {
        /// The folder of the binary.
        folder: PathBuf,
        /// What setup did.
        done: PathDone,
    },
    /// Put the folder of the projects of a profile on the list of the import ([`past`]).
    List {
        /// The folder.
        folder: PathBuf,
        /// The conversations in it.
        conversations: u64,
        /// Their bytes.
        bytes: u64,
    },
    /// Take the folders that setup listed for the import off the list.
    Unlist {
        /// The folders.
        folders: Vec<PathBuf>,
    },
    /// Remove the binary, its leftovers and the folders that setup made.
    RemoveBinary {
        /// The installed program.
        target: PathBuf,
        /// The folders that setup made.
        made: Vec<PathBuf>,
        /// The last look before it, which may keep the binary.
        look: Box<Look>,
    },
    /// Remove what block B12 keeps in the home of profiles that are not its own any more
    /// ([`harness::stale`]).
    Forget {
        /// The folders of its records.
        folders: Vec<PathBuf>,
        /// The status lines of the person that those records keep ([`harness::line_before`]).
        lines: Vec<String>,
    },
    /// Remove what Hive made in the home, with its database and logs (`--remove-home`), the home
    /// where it is empty then, and the folders that setup made for the binary where they are empty,
    /// as a prefix that held the home.
    RemoveHome {
        /// The installed program, which may lie in the home, and whose removal is no part of this.
        program: PathBuf,
        /// The folders that setup made.
        made: Vec<PathBuf>,
    },
    /// Write the record, or remove it at the end of undo.
    Record,
    /// Refuse, before a profile is changed, to take Hive's entries out of it: what stands in the
    /// way, and what the person does first ([`harness::standing`]). The runner stops at it.
    Stands {
        /// What it says.
        says: String,
    },
    /// A part that has nothing to do, or a word that the record passes over: said, and not done.
    Skip {
        /// The name of the part, as [`Ran::step`] names it.
        step: &'static str,
        /// Why.
        says: String,
    },
}

impl Step {
    /// The name of the step in the [`Outcome`].
    pub fn name(&self) -> &'static str {
        match self {
            Self::Guard => "guard",
            Self::StopDaemon { .. } => "stop_daemon",
            Self::StartAgain { .. } => "start_again",
            Self::PlaceBinary { .. } => "place_binary",
            Self::AddPath { .. } => "add_path",
            Self::Child { words, .. } => {
                if words.first().is_some_and(|word| word == "daemon") {
                    "logon"
                } else {
                    "harness"
                }
            }
            Self::RemovePath { .. } => "remove_path",
            Self::RemoveBinary { .. } => "remove_binary",
            Self::RemoveHome { .. } => "remove_home",
            Self::Record => "record",
            Self::List { .. } | Self::Unlist { .. } => "import",
            Self::Stands { .. } | Self::Forget { .. } => "harness",
            Self::Skip { step, .. } => step,
        }
    }

    /// The step in a line, as `--dry-run` prints it.
    pub fn line(&self, layout: &Layout, undo: bool) -> String {
        match self {
            Self::Guard => format!(
                "refuse a database of a newer Hive in {}",
                layout.home.display()
            ),
            Self::StopDaemon { program, other } => {
                let stop = Call::of(layout, program).line("daemon stop", &[]);
                let runs = other
                    .as_ref()
                    .map(|other| format!(", which runs {},", other.display()))
                    .unwrap_or_default();
                format!("stop the daemon of the home{runs} with {stop}")
            }
            Self::StartAgain { program, by_logon } => format!(
                "start a daemon of the home again: run {} with HIVE_HOME={}",
                harness::typed(program, &in_a_line(&again_by(*by_logon))),
                harness::quoted(&layout.home.to_string_lossy())
            ),
            Self::PlaceBinary { source, target } => format!(
                "write the bytes of {} as {}",
                source.display(),
                target.display()
            ),
            Self::AddPath { folder } => format!("put {} on the user's path", folder.display()),
            Self::Child { program, words } => {
                format!(
                    "run {} with HIVE_HOME={}",
                    harness::typed(program, &in_a_line(words)),
                    harness::quoted(&layout.home.to_string_lossy())
                )
            }
            Self::RemovePath { folder, .. } => {
                format!("take {} off the user's path", folder.display())
            }
            Self::RemoveBinary { target, .. } => format!(
                "remove {}, the files .old and .new beside it, and the folders that setup made where they are empty",
                target.display()
            ),
            Self::RemoveHome { program, .. } => {
                made::look(&layout.home, program).said(&layout.home, false)
            }
            Self::Forget { folders, .. } => format!(
                "remove what the home still keeps of profiles that are not its own any more, in {}",
                listed(folders)
            ),
            Self::List {
                folder,
                conversations,
                bytes,
            } => format!(
                "list {} for the import: {}",
                folder.display(),
                past::says(&Call::of(layout, &layout.program()), *conversations, *bytes)
            ),
            Self::Unlist { folders } => format!(
                "take what setup listed for the import off the list, {}, whose sessions that Hive read stay in the home",
                listed(folders)
            ),
            Self::Record if undo => {
                format!("remove the record {}", record::file(&layout.home).display())
            }
            Self::Record => format!("write the record {}", record::file(&layout.home).display()),
            Self::Stands { says } | Self::Skip { says, .. } => says.clone(),
        }
    }
}

/// The options of setup and undo, as the words gave them.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Options {
    /// `--undo`.
    pub undo: bool,
    /// `--prefix <folder>`.
    pub prefix: Option<PathBuf>,
    /// `--home <folder>`, the home where it is not the one of the command line.
    pub home: Option<PathBuf>,
    /// `--config-dir <folder>`, each time it is given.
    pub profiles: Vec<PathBuf>,
    /// `--no-path`.
    pub no_path: bool,
    /// `--no-logon`.
    pub no_logon: bool,
    /// `--no-harness`.
    pub no_harness: bool,
    /// `--gone <folder>`, each time it is given, with `--undo` alone: a profile that the person says is
    /// deleted for good.
    pub gone: Vec<PathBuf>,
    /// `--no-import`.
    pub no_import: bool,
    /// `--remove-home`, with `--undo` alone.
    pub remove_home: bool,
    /// `--dry-run`.
    pub dry_run: bool,
    /// `--json`: the [`Outcome`] on the standard output, and nothing else there.
    pub json: bool,
}

/// The version of the JSON of [`Outcome`].
pub const FORMAT: u32 = 1;

/// What `--json` prints:
/// `{"setup":1,"undo":false,"steps":[{"step","state","says"}],"record":{..}}`. The format stays
/// outside the frozen contract in phase 1 (decision D10 of block B22): its fields only grow, and a
/// reader passes over a field and a name of a step that it does not know.
#[derive(Clone, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub struct Outcome {
    /// The version of the format, [`FORMAT`].
    pub setup: u32,
    /// Whether it was undo.
    pub undo: bool,
    /// Each step, in order, with what it did.
    pub steps: Vec<Ran>,
    /// The record as setup left it, or `None` after undo.
    pub record: Option<Record>,
}

impl Outcome {
    /// Whether every step that ran was done or passed over.
    pub fn done(&self) -> bool {
        self.steps
            .iter()
            .all(|ran| !matches!(ran.state, State::Failed | State::Left))
    }
}

/// What became of a step.
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// The step did its work.
    Done,
    /// The step had nothing to do.
    Skipped,
    /// The step failed, and the run stopped. Where setup had stopped a daemon, `start_again`
    /// follows, and may have failed as well.
    Failed,
    /// The step did all but change an entry of the start at logon that this user may not change,
    /// and the run went on.
    Left,
    /// `--dry-run`: the step would run.
    Planned,
}

/// One step of an [`Outcome`].
#[derive(Clone, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub struct Ran {
    /// The step, by its name: `guard`, `stop_daemon`, `start_again`, `place_binary`, `add_path`,
    /// `logon`, `harness`, `import`, `remove_path`, `remove_binary`, `remove_home`, `record`, or `words` for
    /// a word of undo that the record passes over.
    pub step: String,
    /// `done`, `skipped`, `failed`, `left`, or `planned` in a dry run.
    pub state: State,
    /// What it did, in a line.
    pub says: String,
}

/// What [`plan`] knows of the machine.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Found {
    /// The layout.
    pub layout: Layout,
    /// This program.
    pub this: PathBuf,
    /// Whether a program is installed in the layout already.
    pub installed: bool,
    /// Whether this program is the installed one, as setup run again from the installed binary.
    pub this_is_installed: bool,
    /// Whether the system has a start at logon that this session reaches
    /// ([`super::session::logon`]).
    pub logon: bool,
    /// Whether the process runs as root, as SYSTEM, or with an elevated token of Windows: setup
    /// refuses then, before any step, and says to run it as the user.
    pub elevated: bool,
    /// Whether the home is there.
    pub home_exists: bool,
    /// Whether the home holds the database of Hive, or what an undo that ended halfway left
    /// ([`made::holds_hive`]). Undo with `--remove-home` takes only from a home that does, or that
    /// holds a record: any other folder is kept.
    pub database: bool,
    /// What the folder of the home holds under names that Hive gives its files, where it is no home
    /// of Hive ([`made::unproven`]): setup refuses it where a person or another program put it there,
    /// and says what an earlier Hive left.
    pub unproven: Unproven,
    /// The folders of the binary, of the home and of the entry of the start at logon that are not
    /// there, with those above them that are not there either: setup and the start at logon make
    /// them, the record names them, and undo removes each that is empty ([`missing`]).
    pub missing: Vec<PathBuf>,
    /// The record of the home, where there is one.
    pub record: Option<Record>,
    /// Each profile that the words or the environment name, with what it holds of Hive.
    pub profiles: Vec<(PathBuf, Profile)>,
    /// Each profile of the record, with what it holds of Hive.
    pub recorded: Vec<(PathBuf, Profile)>,
    /// The profiles of both whose status line this home cannot put back, with what it says
    /// ([`harness::standing`]).
    pub standing: Vec<(PathBuf, String)>,
    /// Those of `profiles` in which Hive's hook at the end of a session has no limit of its own
    /// ([`harness::ends_with_no_limit`]).
    pub no_limit: Vec<PathBuf>,
    /// For undo, the records of profiles in the home whose folder nothing names
    /// ([`harness::unnamed`]).
    pub unnamed: Vec<PathBuf>,
    /// For setup, what the look at the past sessions of each profile found ([`past::looked`]): none
    /// where the person leaves them out.
    pub past: Vec<(PathBuf, past::Past)>,
    /// The profiles of the records whose folder is not there, but for those of `gone`
    /// ([`harness::away`]).
    pub away: Vec<PathBuf>,
    /// For undo, the folders of `--gone` that are not there and that a record knows. No other field
    /// holds a profile of them, but for the record itself.
    pub gone: Vec<PathBuf>,
    /// For undo, what is wrong with a folder of `--gone` or of `--config-dir`, for which it stops.
    pub wrong: Vec<String>,
    /// For setup, the daemon of the home as setup begins.
    pub serving: Serving,
    /// For setup in the shell of a session, the process of its harness
    /// ([`refused_for`](crate::daemon::command::refused_for)). `logon` holds there only where the system
    /// answers, too.
    pub in_a_session: Option<u32>,
    /// Whether `hive daemon start` of the program would be refused in that shell, since the home has no
    /// start at logon for it, or starts none by it now
    /// ([`start_refused_for`](crate::daemon::command::start_refused_for)).
    pub start_refused: bool,
    /// Whether the entry of the start at logon can start a daemon now
    /// ([`at_the_desktop`](super::session::at_the_desktop)).
    pub at_the_desktop: bool,
    /// For setup, another `hive` that a terminal finds before the one of setup.
    pub first: Option<PathBuf>,
    /// For undo of a record that names no entry of the start at logon: the program that the entry of
    /// this home runs, where the system has one all the same ([`entry_of`]).
    pub entry: Option<PathBuf>,
    /// For undo, the records of profiles in the home that are not its own any more
    /// ([`harness::stale`]).
    pub stale: Vec<PathBuf>,
    /// For undo, the profiles that are not its own any more and whose settings do not hold the
    /// status line that the person had before setup, with that line: the home keeps their records
    /// ([`harness::lines_kept`]).
    pub lines_kept: Vec<(PathBuf, String)>,
    /// For undo, every profile that anything knows of beside the record, for the last look, also
    /// where `--no-harness` leaves them.
    pub looked: Vec<PathBuf>,
    /// The default home, where the user's folder is known.
    pub default_home: Option<PathBuf>,
    /// What the path holds of setup's, found without a record: for undo of a home without one, and
    /// for a setup that writes the first one, whose part it is from then on.
    pub path: PathDone,
}

/// The steps of setup or undo, and the record that the run starts from: the record of setup, or
/// the record of the home for undo, which `None` leaves unwritten.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Plan {
    /// Whether it is undo.
    pub undo: bool,
    /// The steps, in order.
    pub steps: Vec<Step>,
    /// The record that the run starts from.
    pub record: Option<Record>,
    /// Whether it runs in the shell of a session ([`Found::in_a_session`]).
    pub in_a_session: bool,
}

/// Why setup or undo is refused before any step.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refused {
    /// The process is elevated ([`super::session::elevated`]).
    Elevated,
    /// Setup alone: the folder of the home is no home of Hive, and holds files under names that Hive
    /// gives its own ([`made::unproven`]).
    NoHome {
        /// The folder.
        home: PathBuf,
        /// The files, by their paths in it.
        strangers: Vec<PathBuf>,
    },
    /// Setup alone: it would start the daemon in the shell of a session, whose end would end it
    /// ([`Found::in_a_session`]).
    InASession {
        /// The process of the harness of that session.
        harness: u32,
        /// Whether this session reaches the start at logon.
        logon: bool,
        /// Whether that starts a daemon now ([`Found::at_the_desktop`]).
        desktop: bool,
    },
}

/// Whether setup or undo is refused before any step, in the dry run as in the run.
pub fn refused(options: &Options, found: &Found) -> Option<Refused> {
    if found.elevated {
        Some(Refused::Elevated)
    } else if !options.undo && !found.unproven.strangers.is_empty() {
        Some(Refused::NoHome {
            home: found.layout.home.clone(),
            strangers: found.unproven.strangers.clone(),
        })
    } else {
        (found.in_a_session)
            .filter(|_| !options.undo && found.start_refused)
            .filter(|_| starts_the_daemon(&plan_setup(options, found), found))
            .map(|harness| Refused::InASession {
                harness,
                logon: found.logon,
                desktop: found.at_the_desktop,
            })
    }
}

/// Whether the steps of the setup `plan` start a daemon by `hive daemon start`: not where one serves
/// the home and goes on, beside which that command starts none. Where the entry of the start at logon
/// waits for a logon at the desktop, that command brings back the daemon that setup stopped ([`run`]).
fn starts_the_daemon(plan: &Plan, found: &Found) -> bool {
    let has = |is: &dyn Fn(&Step) -> bool| plan.steps.iter().any(is);
    let child = |word: &str| {
        let asked = words(&["daemon", word]);
        has(&|step| matches!(step, Step::Child { words: said, .. } if *said == asked))
    };
    let none = matches!(found.serving, Serving::Not { .. });
    let stops = !none && has(&|step| matches!(step, Step::StopDaemon { .. }));
    child("start") && (none || stops) || child("install") && stops && !found.at_the_desktop
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Elevated => f.write_str(
                "this process runs as root, as SYSTEM or elevated as an administrator, so the binary, the path, the start at logon and the profiles would be another user's or of rights the user cannot change. Run it as yourself: it needs no rights of an administrator",
            ),
            Self::NoHome { home, strangers } => write!(
                f,
                "the folder {} is no home of Hive, and holds {} under names that Hive gives its own files: {}. Hive would write over them, and undo would take them away, so setup changes nothing. Choose another folder, or move them to another place first. Where Hive ran here before and its hooks are still in the settings of Claude Code, close Claude Code first",
                home.display(),
                if strangers.len() == 1 {
                    "an entry".to_owned()
                } else {
                    format!("{} entries", strangers.len())
                },
                made::first_of(strangers)
            ),
            Self::InASession {
                harness,
                logon,
                desktop,
            } => write!(
                f,
                "this command comes from a process of a session: it belongs to the process {harness}, which runs the session. The daemon that setup starts would end with that session, and so would every session that Hive launches, so setup changes nothing. {}",
                match (logon, desktop) {
                    (true, true) =>
                        "Leave --no-logon out, so that the system starts the daemon now and at each logon, or type the same command in a terminal that no session started",
                    (true, false) =>
                        "The system starts the daemon at the desktop alone, and no session of yours is there now, so type the same command in a terminal that no session started",
                    (false, _) =>
                        "Nothing starts the daemon at logon here, so type the same command in a terminal that no session started",
                }
            ),
        }
    }
}

/// The words of a child in a line that a person types.
fn in_a_line(words: &[OsString]) -> String {
    let words: Vec<String> = words
        .iter()
        .map(|word| harness::quoted(&word.to_string_lossy()))
        .collect();
    words.join(" ")
}

/// Prints one line of setup or undo. The name of a folder may hold what moves the text of a terminal
/// or ends a line: it is shown as its escape ([`printable`]).
pub(super) fn tell(output: &mut dyn Write, begins: &str, says: &str) {
    let _ = writeln!(output, "{begins}: {}", printable(says));
}

/// The words of the children.
fn words(words: &[&str]) -> Vec<OsString> {
    words.iter().map(OsString::from).collect()
}

/// The folders of the binary and of the home in `layout`, and the folder `logon` of the entry of
/// the start at logon where setup installs one (`super::session::logon_folder`), that are not
/// there, with those above them that are not there either, the outermost first. `made` are those that
/// the lock of this run made (`super::alone`), which were not there before it.
pub fn missing(layout: &Layout, logon: Option<&Path>, made: &[PathBuf]) -> Vec<PathBuf> {
    let mut missing: Vec<PathBuf> = [
        Some(layout.bin.as_path()),
        Some(layout.home.as_path()),
        logon,
    ]
    .into_iter()
    .flatten()
    .flat_map(|folder| {
        folder
            .ancestors()
            .take_while(|above| !above.as_os_str().is_empty() && !above.exists())
            .map(Path::to_path_buf)
            .collect::<Vec<_>>()
    })
    .chain(made.iter().cloned())
    .collect();
    missing.sort_by(|one, other| {
        (one.components().count(), one).cmp(&(other.components().count(), other))
    });
    missing.dedup();
    missing
}

/// The steps of setup or undo, in order (the module doc).
pub fn plan(options: &Options, found: &Found) -> Plan {
    if options.undo {
        plan_undo(options, found)
    } else {
        plan_setup(options, found)
    }
}

/// The steps of setup.
fn plan_setup(options: &Options, found: &Found) -> Plan {
    let layout = &found.layout;
    let program = layout.program();
    let mut record = found
        .record
        .clone()
        .unwrap_or_else(|| Record::new(layout.prefix.clone(), program.clone()));
    record.setup = record::FORMAT;
    env!("CARGO_PKG_VERSION").clone_into(&mut record.hive);
    record.prefix.clone_from(&layout.prefix);
    record.program.clone_from(&program);
    record.harness_asked = Some(!options.no_harness);
    if found.record.is_none() && !options.no_path {
        record.path = found.path.clone();
    }
    record.made_home |= !found.home_exists;
    for folder in &found.missing {
        if !record.made.contains(folder) {
            record.made.push(folder.clone());
        }
    }
    let mut steps = Vec::new();
    if !found.unproven.left.is_empty() {
        steps.push(Step::Skip {
            step: "home",
            says: format!(
                "the folder {} holds what an earlier Hive or its hooks left there, and setup goes on in it: {}",
                layout.home.display(),
                made::first_of(&found.unproven.left)
            ),
        });
    }
    steps.push(Step::Guard);
    // `daemon start` and `daemon install` start none beside a daemon that answers.
    let other = match &found.serving {
        Serving::Other(file) => Some(file.clone()),
        _ => None,
    };
    let stays = !found.installed && found.serving == Serving::Unknown;
    if found.installed && !found.this_is_installed || other.is_some() || stays {
        steps.push(Step::StopDaemon {
            program: if found.installed {
                program.clone()
            } else {
                found.this.clone()
            },
            other,
        });
    }
    steps.push(Step::PlaceBinary {
        source: found.this.clone(),
        target: program.clone(),
    });
    if options.no_path {
        steps.push(Step::Skip {
            step: "add_path",
            says: "--no-path: the path is left as it is".to_owned(),
        });
    } else {
        steps.push(Step::AddPath {
            folder: layout.bin.clone(),
        });
    }
    if !options.no_logon && !found.logon {
        steps.push(Step::Skip {
            step: "logon",
            says: format!(
                "this session reaches no start at logon of the system (no manager of the user on Linux, no graphical session on macOS): the daemon is started once, and {} from a session that reaches it installs the start at logon",
                Call::of(layout, &program)
                    .after(&Again::of(options))
                    .again("setup", &[], "")
            ),
        });
    }
    let logon = if options.no_logon || !found.logon {
        ["daemon", "start"]
    } else {
        ["daemon", "install"]
    };
    steps.push(Step::Child {
        program: program.clone(),
        words: words(&logon),
    });
    if options.no_harness {
        steps.push(Step::Skip {
            step: "harness",
            says: "--no-harness: no profile of Claude Code is set up".to_owned(),
        });
    } else {
        let mut stands = Vec::new();
        for (profile, state) in &found.profiles {
            match state {
                Profile::NoFolder => steps.push(Step::Skip {
                    step: "harness",
                    says: format!(
                        "{} is no folder of a profile of Claude Code, which setup leaves to Claude Code to make: no hook of Hive is set yet",
                        profile.display()
                    ),
                }),
                Profile::Set
                    if !found.no_limit.contains(profile) || found.standing(profile).is_some() =>
                {
                    // An entry of before serves on, so what stands in the way of a new one stops no setup.
                    let more = found
                        .standing(profile)
                        .filter(|_| found.no_limit.contains(profile))
                        .map_or_else(String::new, |why| {
                            format!(". Its hook at the end of a session has no time limit of its own, and setup gives it one once it can write the entries again: {why}")
                        });
                    steps.push(Step::Skip {
                        step: "harness",
                        says: format!(
                            "{} holds Hive's hooks and status line for this program already{more}",
                            profile.display()
                        ),
                    });
                    add_profile(&mut record, profile);
                }
                Profile::Set | Profile::Other(_) | Profile::Part(_) => {
                    if let Some(why) = found.standing(profile) {
                        stands.push(why);
                        continue;
                    }
                    steps.push(Step::Child {
                        program: program.clone(),
                        words: harness::words(profile, true),
                    });
                    steps.push(Step::Child {
                        program: program.clone(),
                        words: harness::words(profile, false),
                    });
                }
                Profile::Clear | Profile::Unreadable(_) => {
                    // An undo before kept it, and the record of this setup takes its place.
                    if let Some(line) = harness::line_not_back(&layout.home, profile, false) {
                        steps.push(Step::Skip {
                            step: "harness",
                            says: format!(
                                "the home kept the status line that stood in {} before an earlier setup, which was {line}: it is not in the settings, and what this setup keeps takes its place",
                                profile.display()
                            ),
                        });
                    }
                    steps.push(Step::Child {
                        program: program.clone(),
                        words: harness::words(profile, false),
                    });
                }
            }
        }
        if !stands.is_empty() {
            steps.push(Step::Stands {
                says: format!(
                    "{}, and then run {} again. The profile is left as it is until then",
                    stands.join("; "),
                    Call::of(layout, &found.this)
                        .after(&Again::of(options))
                        .again("setup", &[], "")
                ),
            });
        }
    }
    list_the_past(options, found, &mut record, &mut steps);
    steps.push(Step::Record);
    Plan {
        undo: false,
        steps,
        record: Some(record),
        in_a_session: found.in_a_session.is_some(),
    }
}

/// The steps that list the past sessions of the profiles that this setup sets up, or that say why a
/// folder is not listed; and with `--no-import` the one that takes off what an earlier setup listed.
fn list_the_past(options: &Options, found: &Found, record: &mut Record, steps: &mut Vec<Step>) {
    let skip = |says: String| Step::Skip {
        step: "import",
        says,
    };
    let call = Call::of(&found.layout, &found.layout.program());
    let later = call.line("import transcripts \"its folder\"", &[]);
    if options.no_import {
        record.import_asked = Some(false);
        steps.push(skip(format!(
            "--no-import: the past sessions are left out, also at a later setup. {later} lists a folder of them"
        )));
        if !record.listed.is_empty() {
            steps.push(Step::Unlist {
                folders: record.listed.clone(),
            });
        }
        return;
    }
    if record.import_asked == Some(false) && !options.no_harness {
        steps.push(skip(format!(
            "the past sessions are left out, as an earlier setup was asked with --no-import. {later} lists a folder of them"
        )));
        return;
    }
    for (profile, looked) in &found.past {
        // Setup stops for it before it changes anything of the profile.
        if found.standing(profile).is_some() {
            continue;
        }
        record.import_asked = Some(true);
        let folder = past::projects(profile);
        steps.push(match looked {
            Past::Taken {
                conversations,
                bytes,
            } => Step::List {
                folder,
                conversations: *conversations,
                bytes: *bytes,
            },
            Past::Listed => skip(format!(
                "{} is on the list of the import already",
                folder.display()
            )),
            Past::Left(why) => skip(past::left(&call, &folder, why)),
        });
    }
}

/// The steps of undo.
fn plan_undo(options: &Options, found: &Found) -> Plan {
    let layout = &found.layout;
    let again = found.again(options);
    let program = found
        .record
        .as_ref()
        .map_or_else(|| layout.program(), |record| record.program.clone());
    let installed = program.clone();
    // The children run from the installed program where it is there, and else from this one.
    let child = if found.installed {
        program.clone()
    } else {
        found.this.clone()
    };
    let mut steps = Vec::new();
    let (of_others, undone_of, last);
    match &found.record {
        Some(record) => {
            steps.extend(
                differences(options, record)
                    .into_iter()
                    .map(|says| Step::Skip {
                        step: "words",
                        says,
                    }),
            );
            let undone = undo_profiles(options, found, &child, &mut steps);
            of_others = undone.of_others;
            undone_of = undone.look.taken.clone();
            // A setup that ended before it could note the entry left one that the system still names.
            let logon = match (record.logon, found.entry.as_deref()) {
                (Some(LogonDone::Installed), _) => ["daemon", "uninstall"],
                (_, Some(runs)) if harness::same_profile(runs, &program) => ["daemon", "uninstall"],
                (_, Some(runs)) => {
                    steps.push(Step::Skip {
                        step: "logon",
                        says: format!(
                            "the start at logon of this home runs another program, {}, and is left",
                            runs.display()
                        ),
                    });
                    ["daemon", "stop"]
                }
                _ => ["daemon", "stop"],
            };
            steps.push(Step::Child {
                program: child.clone(),
                words: words(&logon),
            });
            if !record.listed.is_empty() {
                steps.push(Step::Unlist {
                    folders: record.listed.clone(),
                });
            }
            if matches!(
                record.path,
                PathDone::Registry { .. } | PathDone::Files { .. }
            ) {
                steps.push(Step::RemovePath {
                    folder: program.parent().unwrap_or(&layout.bin).to_path_buf(),
                    done: record.path.clone(),
                });
            }
            last = Step::RemoveBinary {
                target: program,
                made: with_the_home(options, found, &installed, record.made.clone()),
                look: Box::new(undone.look),
            };
        }
        None => {
            if found.installed && !options.no_harness {
                steps.push(Step::Skip {
                    step: "harness",
                    says: format!(
                        "the home {} holds no record of setup, so undo knows of no profile of Claude Code but those of the words, the environment and your own folder: name any other with --config-dir, since its hooks run the program that goes",
                        layout.home.display()
                    ),
                });
            }
            let undone = undo_profiles(options, found, &child, &mut steps);
            of_others = undone.of_others;
            undone_of = undone.look.taken.clone();
            // A session that reaches no start at logon cannot remove an entry of it either.
            let logon = if options.no_logon || !found.logon {
                ["daemon", "stop"]
            } else {
                ["daemon", "uninstall"]
            };
            steps.push(Step::Child {
                program: child,
                words: words(&logon),
            });
            if !options.no_path
                && matches!(
                    found.path,
                    PathDone::Registry { .. } | PathDone::Files { .. }
                )
            {
                steps.push(Step::RemovePath {
                    folder: layout.bin.clone(),
                    done: found.path.clone(),
                });
            }
            last = if found.installed {
                Step::RemoveBinary {
                    target: program,
                    made: with_the_home(options, found, &installed, of_the_prefix(layout)),
                    look: Box::new(undone.look),
                }
            } else {
                Step::Skip {
                    step: "remove_binary",
                    says: format!(
                        "no program is installed at {}, and nothing is removed",
                        program.display()
                    ),
                }
            };
        }
    }
    if !found.stale.is_empty() {
        steps.push(Step::Forget {
            folders: found.stale.clone(),
            lines: found
                .stale
                .iter()
                .filter_map(|folder| harness::line_before(folder))
                .collect(),
        });
    }
    steps.extend(
        lines_said(options, found, &undone_of)
            .into_iter()
            .map(|says| Step::Skip {
                step: "harness",
                says,
            }),
    );
    steps.push(Step::Record);
    let holds_hive = found.record.is_some() || found.database;
    if options.remove_home && !holds_hive {
        steps.push(Step::Skip {
            step: "remove_home",
            says: is_away(&layout.home).unwrap_or_else(|| holds_no_hive(&layout.home)),
        });
    } else if options.remove_home {
        steps.push(Step::RemoveHome {
            program: within(&installed, &layout.home).unwrap_or_else(|| installed.clone()),
            made: found
                .record
                .as_ref()
                .map_or_else(|| of_the_prefix(layout), |record| record.made.clone()),
        });
    }
    // Said once the program is gone: where that fails, the home is needed still.
    let kept = if options.remove_home {
        None
    } else {
        // Undo comes to its end then, and what `--gone` names is forgotten: a command with it is refused.
        let ends = !options.dry_run && looked_at(&last, layout, true).is_none();
        let goes = ends && found.installed && binary::same_file(&found.this, &installed);
        let mut again = again.clone();
        if ends {
            again.gone.clear();
        }
        home_is_kept(found, &again, &installed, &undone_of, ends, goes)
    };
    steps.push(last);
    steps.extend(kept.map(|says| Step::Skip {
        step: "remove_home",
        says,
    }));
    let (path, folder) = found.record.as_ref().map_or_else(
        || (&found.path, layout.bin.as_path()),
        |record| (&record.path, record.program.parent().unwrap_or(&layout.bin)),
    );
    if *path == PathDone::WasThere && !options.no_path {
        steps.push(Step::Skip {
            step: "remove_path",
            says: format!(
                "an entry for {} on your Path is left as it is, since nothing shows that setup put it there: take it out by hand where you want it gone",
                folder.display()
            ),
        });
    }
    Plan {
        undo: true,
        in_a_session: false,
        steps,
        record: found.record.clone().map(|mut record| {
            for profile in of_others {
                remove_profile(&mut record, profile);
            }
            record
        }),
    }
}

/// What undo says of a folder in which nothing shows a Hive.
fn holds_no_hive(home: &Path) -> String {
    format!(
        "the folder {} holds no Hive, neither its database nor a record of setup, and is kept",
        home.display()
    )
}

/// What undo says of a home that is not there now since it is a link to what is not there, or lies
/// below one, as on a disk that is away. `None` where no such link is on the way to it.
fn is_away(home: &Path) -> Option<String> {
    let leads_nowhere = |path: &&Path| {
        std::fs::symlink_metadata(path).is_ok_and(|at| at.is_symlink())
            && matches!(path.try_exists(), Ok(false))
    };
    let link = home.ancestors().find(leads_nowhere)?;
    let to = std::fs::read_link(link).unwrap_or_default();
    let named = home.display();
    let is = if link == home {
        format!("the home {named} is a link")
    } else {
        format!("the home {named} lies below {}, a link", link.display())
    };
    Some(format!(
        "{is} to {}, which is not there now, as on a disk that is away: the home is left as it is",
        to.display()
    ))
}

/// What undo says of the home that it keeps, and how it goes. Where the program that runs undo goes
/// with it (`goes`), a line that names that program could not be followed afterwards. So it names the
/// folder, where all in it is shown to be Hive's, and else the program of an unpacked archive, which
/// takes what Hive made and no more. That program is named too where the home still holds the record of
/// a profile that undo took nothing out of (`taken` are the others), since it may be the only copy of
/// the person's status line, which that program says before it goes. It says none of a record that does
/// not read, so the folder of that one is named, to be looked into first. A home that undo would not
/// remove either is named with no way. So is a folder in which nothing shows a Hive, or would once undo
/// came to its end (`ends`) and took the record of setup with it. `None` where there is no home.
fn home_is_kept(
    found: &Found,
    again: &Again,
    installed: &Path,
    taken: &[PathBuf],
    ends: bool,
    goes: bool,
) -> Option<String> {
    let home = &found.layout.home;
    if matches!(home.try_exists(), Ok(false)) {
        return is_away(home);
    }
    // The folders that setup made go with the program, or with the record, where they are empty then.
    let by_setup =
        |record: &Record| record.made.contains(home) && made::holds_the_record_alone(home);
    if ends && found.record.as_ref().is_some_and(by_setup) {
        return None;
    }
    if found.record.is_none() && !(found.database && made::shows_hive(home)) {
        return Some(holds_no_hive(home));
    }
    let with = match made::worth(home).as_slice() {
        [] => String::new(),
        [one] => format!(", with its {one}"),
        [all @ .., last] => format!(", with its {} and {last}", all.join(", ")),
    };
    let kept = format!("the home {} is kept{with}", home.display());
    let user = found.default_home.as_deref().and_then(Path::parent);
    if may_go(home, user).is_err() {
        return Some(kept);
    }
    let line = |program: &Path| {
        Call::of(&found.layout, program)
            .after(again)
            .again("setup --undo --remove-home", &[], "")
    };
    let taken: Vec<&Path> = taken.iter().map(PathBuf::as_path).collect();
    let records = harness::records_left(home, &taken, &found.stale);
    let unread: Vec<PathBuf> = records
        .iter()
        .filter(|(_, reads)| !reads)
        .map(|(folder, _)| folder.clone())
        .collect();
    let first = format!(
        "{kept}. It still holds the record of a profile of Claude Code in {}, which does not read, so nothing says which status line stood in that profile before setup: look into it first",
        listed(&unread)
    );
    if ends && !made::holds_hive_without_setup(home, installed) {
        let said = if unread.is_empty() { &kept } else { &first };
        return Some(format!(
            "{said}. Nothing in it proves that it is a home of Hive, so undo may keep it from now on: look through it before you remove anything"
        ));
    }
    if !goes {
        let line = line(&found.this);
        return Some(if unread.is_empty() {
            format!("{kept}: {line} removes it")
        } else {
            format!("{first}. {line} removes the home, and that record with it")
        });
    }
    let (why, more) = if !unread.is_empty() {
        (format!("{first}. In"), "that record with it")
    } else if records.is_empty() {
        let why = match made::holds(home, installed) {
            made::Holds::Hives => {
                return Some(format!(
                    "{kept}: remove that folder where you do not want to keep it"
                ));
            }
            made::Holds::More => "Not all of it is shown to be Hive's",
            made::Holds::Unread => "Not all of it could be looked at",
        };
        (format!("{kept}. {why}: in"), "nothing else")
    } else {
        (
            format!(
                "{kept}. It still keeps what stood in the settings of a profile of Claude Code before setup: in"
            ),
            "names each status line that goes with it",
        )
    };
    let unpacked = if cfg!(windows) {
        r".\hive.exe"
    } else {
        "./hive"
    };
    Some(format!(
        "{why} the folder of an unpacked archive of Hive, {} removes what Hive made and {more}",
        line(Path::new(unpacked))
    ))
}

impl Found {
    /// The words of the run that a command which goes on from it repeats: of `--gone`, those that undo
    /// takes.
    pub fn again(&self, options: &Options) -> Again {
        Again {
            gone: self.gone.clone(),
            ..Again::of(options)
        }
    }

    /// What stands in the way of taking Hive's entries out of a profile.
    fn standing(&self, profile: &Path) -> Option<&str> {
        self.standing
            .iter()
            .find(|(named, _)| named == profile)
            .map(|(_, why)| why.as_str())
    }
}

/// What undo says of the status lines that the person had before setup and that it does not put back:
/// of each profile that it takes Hive's entries out of (`taken`) and where another line stands now, of
/// each whose record the home keeps, and, where the home goes, of all that go with it.
fn lines_said(options: &Options, found: &Found, taken: &[PathBuf]) -> Vec<String> {
    let home = &found.layout.home;
    let replaced = taken.iter().filter_map(|profile| {
        let line = harness::line_not_back(home, profile, true)?;
        let name = profile.display();
        Some(if harness::has_line(profile) {
            format!("the status line of {name} is another than Hive's now, and undo leaves it: it does not put back the one that stood there before setup, which was {line}")
        } else {
            format!("Hive's status line is not in {name} any more, so undo puts none in its place: the one that stood there before setup was {line}")
        })
    });
    let mut says: Vec<String> = replaced.collect();
    if options.remove_home {
        let taken: Vec<&Path> = taken.iter().map(PathBuf::as_path).collect();
        let lost = harness::lines_with_the_home(home, &taken, &found.stale);
        says.extend(lost.into_iter().map(|(folder, line)| {
            format!(
                "what the home keeps in {} goes with the home; the status line that stood in that profile before setup was {line}",
                folder.display()
            )
        }));
    } else {
        says.extend(found.lines_kept.iter().map(|(profile, line)| {
            format!(
                "the settings of {} do not hold the status line that stood there before setup, which was {line}: the home {} keeps it until they do",
                profile.display(),
                home.display()
            )
        }));
    }
    says
}

/// What undo says of a profile whose entries are of another install.
fn of_another(profile: &Path, others: &[String]) -> String {
    let whose = if others.is_empty() {
        "hooks over HTTP".to_owned()
    } else {
        others.join(", ")
    };
    format!(
        "{} belongs to another Hive ({whose}), and is left to it",
        profile.display()
    )
}

/// What [`undo_profiles`] leaves to the rest of the plan.
struct Undone<'f> {
    /// The profiles of the record that belong to another Hive now: they leave the record.
    of_others: Vec<&'f PathBuf>,
    /// The last look before the program goes.
    look: Look,
}

/// The steps of undo for every profile that anything knows of: the record of setup, and those that
/// the words, the environment, the user's folder and the records of block B12 name
/// ([`Found::profiles`]). It takes back those whose entries are of this Hive
/// ([`harness::owned`]). Without the program that undo removes, each of their hooks would fail. A
/// profile that belongs to another Hive is said and left, also where the record names it, as after
/// it was handed over, and leaves the record. Each folder is taken once, however it is spelled,
/// and one of the record that holds nothing of Hive's any more has nothing to take back.
///
/// Where a status line cannot be put back, or the home keeps the record of a profile whose folder
/// nothing names, undo says so and stops before it changes anything. What a settings file that does
/// not read holds is for the last look to say, once all else is taken back.
fn undo_profiles<'f>(
    options: &Options,
    found: &'f Found,
    child: &Path,
    steps: &mut Vec<Step>,
) -> Undone<'f> {
    let again = found.again(options);
    let recorded = found.record.as_ref().map_or(&[][..], Record::profiles);
    let state_of = |profile: &Path| {
        found
            .recorded
            .iter()
            .find(|(named, _)| named == profile)
            .map(|(_, state)| state)
    };
    // One that the person names is said, also where it holds nothing.
    let named = |profile: &Path| {
        let mut by_hand = options.profiles.iter();
        by_hand.any(|named| harness::same_profile(named, profile))
    };
    let mut seen: Vec<&PathBuf> = Vec::new();
    let (mut taken, mut of_others, mut left) = (Vec::new(), Vec::new(), Vec::new());
    // A profile of the record whose state was not read is taken: the record names it.
    let of_record = recorded
        .iter()
        .map(|profile| (profile, state_of(profile), true));
    let beside = found
        .profiles
        .iter()
        .filter(|_| !options.no_harness)
        .map(|(profile, state)| (profile, Some(state), false));
    for (profile, state, of_record) in of_record.chain(beside) {
        if seen
            .iter()
            .any(|known| harness::same_profile(known, profile))
        {
            continue;
        }
        // The last look has nothing to read there.
        let mut gone = found.gone.iter();
        if gone.any(|gone| harness::same_folder(gone, profile)) {
            continue;
        }
        seen.push(profile);
        match state {
            None | Some(Profile::Set | Profile::Part(_)) => taken.push(profile),
            Some(Profile::Other(others)) => {
                left.push(of_another(profile, others));
                if of_record {
                    of_others.push(profile);
                }
            }
            // Where no program is there, no look follows that would say it.
            Some(Profile::Unreadable(why)) if found.record.is_none() && !found.installed => {
                left.push(format!("{why}, and nothing is taken out of it"));
            }
            Some(Profile::Unreadable(_)) => {}
            // The last look says that it is not there, and keeps the program.
            Some(Profile::NoFolder) if found.away.contains(profile) => {}
            Some(Profile::NoFolder) if of_record => left.push(format!(
                "the folder {} is not there any more, and nothing is taken out of it",
                profile.display()
            )),
            Some(Profile::Clear) if of_record => {
                let mut says = format!(
                    "{} holds nothing of Hive's any more, and nothing is taken out of it",
                    profile.display()
                );
                // Its hooks went by another way than Hive's own, or they are where it went.
                if harness::holds_record(&found.layout.home, profile) {
                    says.push_str(&format!(
                        ". Where this folder is a new one in the place of one that was renamed, that one runs the program still: {} takes the hooks out of it",
                        Call::of(&found.layout, &found.this).after(&again).again(
                            "setup --undo",
                            &[],
                            harness::ITS_FOLDER
                        )
                    ));
                }
                left.push(says);
            }
            Some(Profile::Clear) if named(profile) => left.push(format!(
                "{} holds nothing of Hive's, and nothing is taken out of it",
                profile.display()
            )),
            Some(Profile::Clear | Profile::NoFolder) => {}
        }
    }
    left.extend(found.gone.iter().map(|folder| {
        format!(
            "the profile {} is said to be gone, and nothing is taken out of it",
            folder.display()
        )
    }));
    let standing = taken.iter().filter_map(|profile| found.standing(profile));
    let stands: Vec<String> = standing.map(str::to_owned).collect();
    let mut nameless = None;
    if !found.unnamed.is_empty() {
        let records: Vec<String> = found
            .unnamed
            .iter()
            .map(|folder| folder.display().to_string())
            .collect();
        let more = format!(
            "the home keeps the record of a profile of Claude Code in {}, which does not name the folder of the profile, and its hooks run the program that undo removes",
            records.join(" and in ")
        );
        if !found.installed {
            left.push(format!("{more}: it is gone already, and they are left"));
        } else if !options.no_harness {
            let gone = found.unnamed.iter().chain(&found.away);
            let gone: Vec<&Path> = gone.map(PathBuf::as_path).collect();
            let gone =
                Call::of(&found.layout, child)
                    .after(&again)
                    .again("setup --undo", &gone, "");
            // Such a profile may be there still, so the way that keeps it whole comes first.
            nameless = Some(format!(
                "{more}. Look for the folder whose settings.json names {}: {} takes them out, with that folder where \"its folder\" stands. With --no-harness they are left, and the program with them. {}. Only where that folder was deleted, {gone} takes the rest back",
                found.layout.program().display(),
                Call::of(&found.layout, child).after(&again).again(
                    "setup --undo",
                    &[],
                    harness::ITS_FOLDER
                ),
                harness::NOT_SEEN
            ));
        }
    }
    if !found.wrong.is_empty() {
        steps.push(Step::Stands {
            says: format!(
                "{}. Nothing is taken back. Without it the command is {}",
                found.wrong.join("; "),
                Call::of(&found.layout, child)
                    .after(&again)
                    .again("setup --undo", &[], "")
            ),
        });
    } else if !stands.is_empty() || nameless.is_some() {
        let mut says = Vec::new();
        if !stands.is_empty() {
            says.push(format!(
                "{}, and then run {} again",
                stands.join("; "),
                Call::of(&found.layout, child)
                    .after(&again)
                    .again("setup --undo", &[], "")
            ));
        }
        says.extend(nameless);
        steps.push(Step::Stands {
            says: format!("{}. Nothing is taken back until then", says.join("; ")),
        });
    }
    steps.extend(left.into_iter().map(|says| Step::Skip {
        step: "harness",
        says,
    }));
    steps.extend(taken.iter().map(|profile| Step::Child {
        program: child.to_path_buf(),
        words: harness::words(profile, true),
    }));
    for profile in &found.looked {
        if !seen
            .iter()
            .any(|known| harness::same_profile(known, profile))
        {
            seen.push(profile);
        }
    }
    let paths = |of: &[&PathBuf]| of.iter().map(|profile| (*profile).clone()).collect();
    let look = Look {
        profiles: paths(&seen),
        taken: paths(&taken),
        home: found.layout.home.clone(),
        default_home: found.default_home.clone(),
        unnamed: if options.no_harness {
            found.unnamed.clone()
        } else {
            Vec::new()
        },
        away: found.away.clone(),
        leaves: options.no_harness,
        again,
    };
    Undone { of_others, look }
}

/// How a person calls the Hive of `program`: by this program, where that one is gone already.
fn calls(layout: &Layout, program: &Path) -> Call {
    let this = std::env::current_exe().ok().filter(|_| !program.is_file());
    Call::of(layout, this.as_deref().unwrap_or(program))
}

/// What undo says of a program that its last look keeps, and whether it stops there: `None` where the
/// program goes.
fn keeps(seen: &Seen, program: &Path, call: &Call) -> Option<(bool, String)> {
    let all = |of: &[(PathBuf, String)]| {
        let says: Vec<&str> = of.iter().map(|(_, says)| says.as_str()).collect();
        says.join("; ")
    };
    if !seen.held.is_empty() {
        let stays = if program.is_file() {
            "is kept"
        } else {
            "is gone, and not all that runs it"
        };
        let mut says = format!("{} {stays}: {}", program.display(), all(&seen.held));
        if !seen.ends {
            let undo = call.again("setup --undo", &[], "");
            says.push_str(&format!(". Then run {undo}"));
        }
        return Some((true, says));
    }
    (!seen.shared.is_empty() && program.is_file()).then(|| {
        (
            false,
            format!("{} is kept: {}", program.display(), all(&seen.shared)),
        )
    })
}

/// Paths in a line.
fn listed(paths: &[PathBuf]) -> String {
    let paths: Vec<String> = paths
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    paths.join(" and in ")
}

/// The words of undo that differ from the record, each said once: the record decides.
fn differences(options: &Options, record: &Record) -> Vec<String> {
    let mut said = Vec::new();
    let path_done = matches!(
        record.path,
        PathDone::Registry { .. } | PathDone::Files { .. }
    );
    if options.no_path && path_done {
        said.push("--no-path differs from the record, which put the folder on the path: the record decides, and the path is taken back".to_owned());
    }
    if options.no_logon && record.logon == Some(LogonDone::Installed) {
        said.push("--no-logon differs from the record, which installed the start at logon: the record decides, and the entry is removed".to_owned());
    }
    if options.no_harness && !record.profiles().is_empty() {
        said.push("--no-harness differs from the record, which set up profiles: the record decides, and they are taken back".to_owned());
    }
    if !options.profiles.is_empty() && options.profiles != record.profiles() {
        said.push("--config-dir differs from the profiles of the record: the record decides, and its profiles are taken back, with each named that holds the entries of this program".to_owned());
    }
    said
}

/// What the person does next after a setup that asked for the harness and set up none of its
/// profiles, since Claude Code has made none of their folders: `None` where a profile is set up, now
/// or by an earlier setup of the record, and where setup was not asked for one. `hive doctor` says the same.
pub fn next_of_the_harness(options: &Options, found: &Found) -> Option<String> {
    let none = !options.undo
        && !options.no_harness
        && !found.profiles.is_empty()
        && found
            .record
            .as_ref()
            .is_none_or(|record| record.profiles().is_empty())
        && found
            .profiles
            .iter()
            .all(|(_, state)| *state == Profile::NoFolder);
    none.then(|| {
        format!(
            "Hive sees no session of Claude Code yet: {}",
            harness::first(
                &options.profiles,
                Some(&Call::of(&found.layout, &found.layout.program()))
            )
        )
    })
}

/// What the person does next after a setup that ended well: the command that says whether all is in
/// order, and the one that shows the cockpit, which needs the daemon (`runs`). They are named as
/// `hive` where a new terminal finds this one by that name and it finds this home, and else by the
/// program itself and with the home.
pub fn next(options: &Options, outcome: &Outcome, found: &Found, runs: bool) -> String {
    let on_no_path = options.no_path
        || matches!(
            outcome.record.as_ref().map(|record| &record.path),
            Some(PathDone::Files { files }) if files.is_empty()
        );
    let by_name = !on_no_path && found.first.is_none() && found.layout.default_home;
    let (place, call) = if by_name {
        (", in a new terminal", Path::new("hive").to_path_buf())
    } else {
        ("", found.layout.program())
    };
    let call = Call::of(&found.layout, &call);
    format!(
        "Hive is set up. Next{place}: {} says whether everything is in order, and {}{} shows the cockpit in the browser",
        call.line("doctor", &[]),
        if runs { "" } else { "once the daemon runs " },
        call.line("open", &[])
    )
}

/// All that is said after the last step of a run that ended well, in order: what to run next, asked of
/// `doer` whether the daemon runs by then, and what a person has to know.
pub fn all_last_words(
    options: &Options,
    outcome: &Outcome,
    found: &Found,
    doer: &dyn Doer,
) -> Vec<String> {
    let mut says = Vec::new();
    if !options.undo {
        says.push(next(options, outcome, found, doer.daemon_runs()));
    }
    says.extend(last_words(options, found));
    says.extend(next_of_the_harness(options, found));
    says
}

/// What a person has to know once setup is done, and no step says: that a terminal finds another
/// `hive` first, and that a page of Hive which was open before asks for a new code, since its
/// credential ended with the daemon of before.
pub fn last_words(options: &Options, found: &Found) -> Vec<String> {
    if options.undo {
        return Vec::new();
    }
    let program = found.layout.program();
    let mut says = Vec::new();
    if let Some(first) = &found.first {
        says.push(format!(
            "another hive stands first on the path, {}: a terminal runs that one, and the hooks run {}. Take it away, or put {} before its folder on the path",
            first.display(),
            program.display(),
            found.layout.bin.display()
        ));
    }
    let stops = plan(options, found)
        .steps
        .iter()
        .any(|step| matches!(step, Step::StopDaemon { .. }));
    let anew = match found.serving {
        Serving::Not { before } => before,
        _ => stops,
    };
    if anew {
        let with = if found.layout.default_home {
            String::new()
        } else {
            format!(", with HIVE_HOME set to {}", found.layout.home.display())
        };
        says.push(format!(
            "a page of Hive that was open before asks for a new code, which this gives{with}: {}",
            harness::typed(&program, "open")
        ));
    }
    says
}

/// Where a command is typed that is refused in the shell of a session.
const IN_A_TERMINAL: &str = "in a terminal that no session started";

/// How the person starts the daemon after a setup that failed, where none runs in the home though one
/// did before or a step was to start one. `now` is the daemon of the home after the run. A run that
/// stopped at the guard changed nothing, and what ran before starts as it did. In the shell of a session
/// that command is refused, and the line says where to type it.
pub fn start_by_hand(outcome: &Outcome, found: &Found, now: &Serving) -> Option<String> {
    let Serving::Not { before } = now else {
        return None;
    };
    let failed = |name: &str| {
        let mut steps = outcome.steps.iter();
        steps.any(|ran| ran.state == State::Failed && ran.step == name)
    };
    if outcome.undo || outcome.done() || failed("guard") || !(*before || failed("logon")) {
        return None;
    }
    let program = Some(found.layout.program()).filter(|program| program.is_file());
    let program = program.unwrap_or_else(|| found.this.clone());
    let with = if found.layout.default_home {
        "This"
    } else {
        "With HIVE_HOME set to it, this"
    };
    let at = if found.in_a_session.is_some() {
        format!(" {IN_A_TERMINAL}")
    } else {
        String::new()
    };
    Some(format!(
        "no daemon runs in {} now. {with} starts one{at}: {}",
        found.layout.home.display(),
        harness::typed(&program, "daemon start")
    ))
}

/// Adds a profile to the record, where it is not there.
pub(super) fn add_profile(record: &mut Record, profile: &Path) {
    match &mut record.harness {
        HarnessDone::Claude { profiles } => {
            if !profiles
                .iter()
                .any(|named| harness::same_profile(named, profile))
            {
                profiles.push(profile.to_path_buf());
            }
        }
        HarnessDone::NotAsked => {
            record.harness = HarnessDone::Claude {
                profiles: vec![profile.to_path_buf()],
            };
        }
    }
}

/// Takes a profile out of the record.
pub(super) fn remove_profile(record: &mut Record, profile: &Path) {
    if let HarnessDone::Claude { profiles } = &mut record.harness {
        profiles.retain(|named| !harness::same_profile(named, profile));
        if profiles.is_empty() {
            record.harness = HarnessDone::NotAsked;
        }
    }
}

/// What runs a step. The program's own is [`Real`]; a test has its own.
pub trait Doer {
    /// Does one step, and says what it did for the record. [`Step::Record`], [`Step::Stands`],
    /// [`Step::Forget`] and [`Step::Skip`] are the runner's own, and never reach a doer. The step of the path calls
    /// `note` before each thing that it writes, and the runner writes the record then, so that the
    /// record names what was written also where the step fails or the process ends inside it.
    fn step(
        &mut self,
        step: &Step,
        output: &mut dyn Write,
        note: &mut Note<'_>,
    ) -> io::Result<Done>;

    /// Whether a daemon of the home runs now: asked before [`Step::StopDaemon`], so that a setup
    /// that fails later starts again what it stopped, and nothing that did not run.
    fn daemon_runs(&self) -> bool;
}

/// What a step did, for the record and the outcome.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Done {
    /// The step did its work, and the record holds nothing of it but the step itself.
    Nothing,
    /// The home holds no database.
    NoDatabase,
    /// The binary's step.
    Placed(Placed),
    /// The path's step.
    Path(Added),
    /// The path is taken back: the start files in which another line stands between the marks of
    /// Hive's block, which stays there.
    OffPath(Vec<PathBuf>),
    /// Windows: the binary is removed by a copy of this program once it ends (`super::remove`):
    /// the path of the copy.
    HandedOver(PathBuf),
    /// The child did all but change the entry of the start at logon, which this user may not
    /// change: what it said, with the command that takes the entry away.
    Locked(String),
    /// Windows: the entry of the start at logon is registered and right, and its daemon does not run,
    /// since no session of the user is at the desktop, in which alone the entry starts it.
    AtTheDesktop,
    /// Somebody listed the folder for the import since setup looked, so the entry is not setup's.
    ListedBefore,
    /// The record goes with the home, as the last of it, so that an undo that ends before that is
    /// gone on with by the next.
    WithTheHome,
    /// What Hive made in the home is removed, and what stays.
    Home(Taken),
}

/// Refuses an elevated process, and a folder that is no home ([`refused`]), before any step, and else plans and runs (the module doc).
pub fn carry_out(
    options: &Options,
    found: &Found,
    doer: &mut dyn Doer,
    output: &mut dyn Write,
) -> Result<Outcome, Refused> {
    if let Some(refused) = refused(options, found) {
        return Err(refused);
    }
    let plan = plan(options, found);
    Ok(run(&plan, &found.layout, doer, output))
}

/// The outcome of a dry run: each step planned, and nothing done. The last look of undo is made, as
/// if undo had taken out what it would. The removal of a home that the run would refuse ([`may_go`])
/// is said as failed, with why, and ends the dry run as it ends the run. `user` is the user's folder.
pub fn planned(plan: &Plan, layout: &Layout, user: Option<&Path>) -> Outcome {
    let mut steps = Vec::new();
    let recorded = was_a_home(plan, layout);
    let kept = last_look(plan, layout, true);
    for step in &plan.steps {
        let mut ran = |step: &Step, state, says| {
            steps.push(Ran {
                step: step.name().to_owned(),
                state,
                says,
            });
        };
        if let Some(kept) = kept.as_ref().filter(|kept| kept.stops && looks_first(step)) {
            ran(kept.step, State::Planned, kept.says.clone());
            break;
        }
        match kept
            .as_ref()
            .and_then(|kept| stays(step, kept, layout, recorded))
        {
            Some(says) => ran(step, State::Skipped, says),
            None if matches!(step, Step::Skip { .. }) => {
                ran(step, State::Skipped, step.line(layout, plan.undo));
            }
            None if plan.undo && plan.record.is_none() && matches!(step, Step::Record) => {
                ran(step, State::Skipped, no_record(layout));
            }
            None => {
                let mut says = step.line(layout, plan.undo);
                if matches!(step, Step::RemoveHome { .. })
                    && let Err(error) = may_go(&layout.home, user)
                {
                    ran(step, State::Failed, format!("{says}: {error}"));
                    break;
                }
                if kept.is_some() && recorded && matches!(step, Step::RemoveHome { .. }) {
                    says.push_str(BUT_THE_RECORD);
                }
                ran(step, State::Planned, says);
            }
        }
    }
    Outcome {
        setup: FORMAT,
        undo: plan.undo,
        steps,
        record: plan.record.clone(),
    }
}

/// What stays of a home that goes while the program is kept.
const BUT_THE_RECORD: &str = ", but for the record of what keeps the program";

/// Whether the home had a record before the run, or is one by what lies in it: only then is a record written into
/// it, or an undo would make a home of Hive of a folder of the person.
fn was_a_home(plan: &Plan, layout: &Layout) -> bool {
    plan.record.is_some() || made::is_home(&layout.home)
}

/// A program that the last look of undo keeps.
struct Kept<'p> {
    /// The step that would remove it.
    step: &'p Step,
    /// The program.
    program: &'p Path,
    /// What the look found.
    seen: Seen,
    /// Whether undo stops there.
    stops: bool,
    /// What undo says of it.
    says: String,
}

/// Whether the last look comes before the step: what goes with the program goes only where it goes,
/// so the look comes before the first of them, and again right before the program goes.
fn looks_first(step: &Step) -> bool {
    matches!(
        step,
        Step::RemovePath { .. }
            | Step::Forget { .. }
            | Step::Record
            | Step::RemoveHome { .. }
            | Step::RemoveBinary { .. }
    )
}

/// The folders that go with the binary where they are empty then: those that setup made, and the home
/// where undo takes it and the program lies in it. A home that is a link stays.
fn with_the_home(
    options: &Options,
    found: &Found,
    program: &Path,
    mut made: Vec<PathBuf>,
) -> Vec<PathBuf> {
    let home = &found.layout.home;
    let link = std::fs::symlink_metadata(home).is_ok_and(|home| home.is_symlink());
    if options.remove_home && !link && lies_in(program, home) && !made.contains(home) {
        made.push(home.clone());
    }
    made
}

/// The folders of a prefix, for an undo without a record, as the second of two of which the first
/// took the record away: each goes only where it is empty.
fn of_the_prefix(layout: &Layout) -> Vec<PathBuf> {
    layout.prefix.iter().fold(Vec::new(), |mut made, prefix| {
        made.extend([layout.bin.clone(), prefix.clone()]);
        made
    })
}

/// The last look of undo: `None` where the program may go, or the plan removes none. `dry` is a dry
/// run, which has taken nothing out.
fn last_look<'p>(plan: &'p Plan, layout: &Layout, dry: bool) -> Option<Kept<'p>> {
    plan.steps
        .iter()
        .find_map(|step| looked_at(step, layout, dry))
}

/// [`last_look`] for one step: `None` for every other than the removal of the program.
fn looked_at<'p>(step: &'p Step, layout: &Layout, dry: bool) -> Option<Kept<'p>> {
    let Step::RemoveBinary { target, look, .. } = step else {
        return None;
    };
    let call = calls(layout, target).after(&look.again);
    let seen = look.sees(target, &call, dry);
    let (stops, says) = keeps(&seen, target, &call)?;
    Some(Kept {
        step,
        program: target,
        seen,
        stops,
        says,
    })
}

impl Kept<'_> {
    /// The records of the profiles that nothing names, for which the program is kept.
    fn unnamed(&self) -> &[PathBuf] {
        match self.step {
            Step::RemoveBinary { look, .. } => &look.unnamed,
            _ => &[],
        }
    }

    /// Whether the home keeps the record of a profile that no look reads.
    fn unread(&self) -> bool {
        matches!(self.step, Step::RemoveBinary { look, .. } if !(look.unnamed.is_empty() && look.away.is_empty()))
    }
}

/// What undo says of a step that it passes over since the program is kept for another home: `None`
/// for a step that runs all the same. `recorded` is whether there is a record to keep.
fn stays(step: &Step, kept: &Kept<'_>, layout: &Layout, recorded: bool) -> Option<String> {
    match step {
        Step::RemoveBinary { .. } => Some(kept.says.clone()),
        Step::RemovePath { folder, .. } => Some(format!(
            "{} stays on the user's path, with the program that is kept",
            folder.display()
        )),
        Step::RemoveHome { .. } if lies_in(kept.program, &layout.home) => Some(format!(
            "the home {} stays, since the program that is kept lies in it",
            layout.home.display()
        )),
        Step::RemoveHome { .. } if kept.unread() => Some(format!(
            "the home {} stays, since it keeps the record of a profile that was not found",
            layout.home.display()
        )),
        Step::Record if recorded => Some(format!(
            "the record {} stays, since it names the program that is kept",
            record::file(&layout.home).display()
        )),
        _ => None,
    }
}

/// A file by its path in `folder` as `folder` is spelled, where it lies there: the two are compared as
/// the system resolves them, so a folder in another case on Windows, or through a link, is the same.
fn within(file: &Path, folder: &Path) -> Option<PathBuf> {
    if file.starts_with(folder) {
        return Some(file.to_path_buf());
    }
    let (file, resolved) = (
        std::fs::canonicalize(file).ok()?,
        std::fs::canonicalize(folder).ok()?,
    );
    let below = file.strip_prefix(resolved).ok()?;
    Some(folder.join(below))
}

/// Whether a file lies in a folder ([`within`]).
fn lies_in(file: &Path, folder: &Path) -> bool {
    within(file, folder).is_some()
}

/// Notes in the record the profiles that a last look kept the program for, and writes it. Where
/// the home is one without a record, this makes one, so that the next undo finds them
/// ([`was_a_home`]).
fn note_looked(
    record: &mut Option<Record>,
    kept: &Kept<'_>,
    plan: &Plan,
    layout: &Layout,
    had: bool,
) -> io::Result<()> {
    if record.is_none() && had {
        let mut made = Record::new(layout.prefix.clone(), kept.program.to_path_buf());
        for step in &plan.steps {
            if let Step::RemovePath { done, .. } = step {
                made.path = done.clone();
            }
        }
        *record = Some(made);
    }
    let Some(record) = record else {
        return Ok(());
    };
    // The record of a profile that nothing names is no profile to look at.
    let unnamed = kept.unnamed();
    let kept_for = kept.seen.held.iter().chain(&kept.seen.shared);
    for (profile, _) in kept_for.filter(|(profile, _)| !unnamed.contains(profile)) {
        let mut known = record.profiles().iter().chain(&record.looked_at);
        if !known.any(|known| harness::same_profile(known, profile)) {
            record.looked_at.push(profile.clone());
        }
    }
    record::write(&layout.home, record)
}

/// Runs the steps of a plan in order with a doer (the module doc), saying each on `output` as it
/// ends. Stops at the first step that fails, which it does not say there: the outcome holds why,
/// and the command says it once, with what to run next. Where a daemon that ran was stopped and
/// does not run again by then, [`Step::StartAgain`] follows the step that failed. Where that daemon ran
/// another program there are two to ask, and the second is asked where the first does not start one:
/// the other program comes first where no step had tried to start the new daemon. In the shell of a
/// session `hive daemon start` is refused, so there a setup that sets up the start at logon has the
/// system start the daemon again by it, which the record names then.
pub fn run(plan: &Plan, layout: &Layout, doer: &mut dyn Doer, output: &mut dyn Write) -> Outcome {
    let home = &layout.home;
    let mut record = plan.record.clone();
    let mut ran = Vec::new();
    // The program that stopped the daemon and the other one that it ran, until a daemon runs again.
    let mut stopped = None;
    // Whether a step tried to start the new daemon.
    let mut tried = false;
    let had = was_a_home(plan, layout);
    // The program, where it is kept for another home.
    let mut shared = None;
    let mut looked = false;
    // The record that undo removed, which comes back where the program does not go after it.
    let mut removed = None;
    // Whether the entry of the start at logon stands, and waits for a logon at the desktop.
    let mut waits = false;
    for step in &plan.steps {
        if let Step::Skip { says, .. } = step {
            said(&mut ran, output, step, State::Skipped, says.clone());
            continue;
        }
        if plan.undo
            && looks_first(step)
            && shared.is_none()
            && (!looked || matches!(step, Step::RemoveBinary { .. }))
            && let Some(kept) = last_look(plan, layout, false)
        {
            record = record.or(removed.take());
            if let Err(error) = note_looked(&mut record, &kept, plan, layout, had) {
                let says = format!("{}. {}", kept.says, not_written(home, &error));
                said(&mut ran, output, kept.step, State::Failed, says);
                break;
            }
            if kept.stops {
                said(&mut ran, output, kept.step, State::Failed, kept.says);
                break;
            }
            shared = Some(kept);
        }
        looked |= looks_first(step);
        let recorded = record.is_some();
        if let Some(says) = shared
            .as_ref()
            .and_then(|kept| stays(step, kept, layout, recorded))
        {
            said(&mut ran, output, step, State::Skipped, says);
            continue;
        }
        if waits
            && let Step::Child { program, words } = step
            && let [.., profile] = words.as_slice()
            && matches!(crate::daemon::ids::read_ids(home), Ok(None))
        {
            let says = format!(
                "the hooks of {} are set once the daemon has started in this home: {} sets them then",
                Path::new(profile).display(),
                Call::of(layout, program).line("setup claude", &[Path::new(profile)])
            );
            said(&mut ran, output, step, State::Skipped, says);
            continue;
        }
        if let Step::Child { words: child, .. } = step
            && *child == words(&["daemon", "install"])
            && let Some(record) = record.as_mut()
        {
            // Before the entry is registered: a start that fails after it leaves the entry, and
            // undo takes out what the record names.
            record.logon = Some(LogonDone::Installed);
        }
        if let Step::List { folder, .. } = step
            && let Some(record) = record.as_mut()
            && !record.listed.contains(folder)
        {
            // Before it is listed: a setup that ends right after leaves no entry that undo does not
            // know.
            record.listed.push(folder.clone());
        }
        if let Step::StopDaemon { program, other } = step
            && doer.daemon_runs()
        {
            stopped = Some((program, other.as_ref()));
        }
        tried |= matches!(step, Step::Child { words, .. } if starts(words));
        let before = if plan.undo || matches!(step, Step::Guard) {
            Ok(())
        } else {
            record
                .as_ref()
                .map_or(Ok(()), |record| record::write(home, record))
        };
        if let Err(error) = before {
            let says = not_written(home, &error);
            said(&mut ran, output, &Step::Record, State::Failed, says);
            break;
        }
        let done = match step {
            Step::Record if plan.undo && takes_home(plan) => Ok(Done::WithTheHome),
            Step::Record if plan.undo => record::remove(home).map(|()| Done::Nothing),
            Step::Record => Ok(Done::Nothing),
            Step::Forget { folders, .. } => harness::forget(folders).map(|()| Done::Nothing),
            Step::Stands { .. } => Err(io::Error::other(step.line(layout, plan.undo))),
            _ => doer.step(step, output, &mut |path| {
                record.as_mut().map_or(Ok(()), |record| {
                    record.path = merged(&record.path, path);
                    record::write(home, record)
                })
            }),
        };
        let done = match done {
            Ok(done) => done,
            Err(error) => {
                let mut says = if matches!(step, Step::Stands { .. }) {
                    error.to_string()
                } else {
                    format!("{}: {error}", step.line(layout, plan.undo))
                };
                if let Some(record) = &removed
                    && let Err(error) = record::write(home, record)
                {
                    says.push_str(&format!(", and {}", not_written(home, &error)));
                }
                said(&mut ran, output, step, State::Failed, says);
                break;
            }
        };
        waits |= done == Done::AtTheDesktop;
        if matches!(step, Step::Child { words, .. } if starts(words)) && !waits {
            stopped = None;
        }
        if let Some(record) = record.as_mut() {
            note(record, step, &done, plan.undo);
        }
        let after = match step {
            Step::Guard => Ok(()),
            // The record of a program that is kept is all that stays of the home.
            Step::RemoveHome { .. } if shared.is_none() => Ok(()),
            Step::Record if plan.undo => Ok(()),
            _ => record
                .as_ref()
                .map_or(Ok(()), |record| record::write(home, record)),
        };
        let (state, mut says) = none_to_take_back(step, &done, layout, plan)
            .unwrap_or_else(|| told(step, &done, layout, plan));
        if shared.is_some() && record.is_some() && matches!(step, Step::RemoveHome { .. }) {
            says.push_str(BUT_THE_RECORD);
        }
        if let Err(error) = after {
            said(
                &mut ran,
                output,
                step,
                State::Failed,
                format!("{says}, and {}", not_written(home, &error)),
            );
            break;
        }
        said(&mut ran, output, step, state, says);
        if plan.undo && matches!(step, Step::Record) {
            removed = record.take();
        }
    }
    let failed = ran.last().is_some_and(|ran| ran.state == State::Failed);
    let placed = Some(layout.program()).filter(|program| program.is_file());
    let again = stopped.filter(|_| failed || waits).map(|(program, other)| {
        // From setup's own place, once it stands there: a download may go.
        let program = placed.as_ref().unwrap_or(program);
        let other = other.filter(|other| !binary::same_file(other, program));
        let (first, second) = match other {
            Some(other) if !tried => (other, Some(program)),
            other => (program, other),
        };
        std::iter::once(first).chain(second)
    });
    let asked = words(&["daemon", "install"]);
    let is_asked = |step: &Step| matches!(step, Step::Child { words, .. } if *words == asked);
    let by_logon = plan.in_a_session && plan.steps.iter().any(is_asked);
    for program in again.into_iter().flatten() {
        if by_logon && let Some(record) = record.as_mut() {
            record.logon = Some(LogonDone::Installed);
            // Where it does not write, undo finds the entry by the name of the home.
            let _ = record::write(home, record);
        }
        let step = Step::StartAgain {
            program: program.clone(),
            by_logon,
        };
        let (state, says) = match doer.step(&step, output, &mut |_| Ok(())) {
            Ok(done) => told(&step, &done, layout, plan),
            Err(error) => (
                State::Failed,
                format!("{}: {error}", step.line(layout, plan.undo)),
            ),
        };
        said(&mut ran, output, &step, state, says);
        if state == State::Done {
            break;
        }
    }
    Outcome {
        setup: FORMAT,
        undo: plan.undo,
        steps: ran,
        record: if plan.undo { None } else { record },
    }
}

/// What is said of a record that does not write.
fn not_written(home: &Path, error: &io::Error) -> String {
    format!(
        "the record {} is not written: {error}",
        record::file(home).display()
    )
}

/// Whether a plan takes the home, and the record with it.
fn takes_home(plan: &Plan) -> bool {
    plan.steps
        .iter()
        .any(|step| matches!(step, Step::RemoveHome { .. }))
}

/// Says how a step ended on `output`, but for one that failed ([`run`]) or left an entry, which the
/// command says at the end, and keeps it for the outcome.
fn said(ran: &mut Vec<Ran>, output: &mut dyn Write, step: &Step, state: State, says: String) {
    if !matches!(state, State::Failed | State::Left) {
        tell(output, "hive setup", &says);
    }
    ran.push(Ran {
        step: step.name().to_owned(),
        state,
        says,
    });
}

/// Notes in the record what a step did. A part that a setup finds done already keeps what the
/// record of an earlier setup says of it.
fn note(record: &mut Record, step: &Step, done: &Done, undo: bool) {
    match (step, done) {
        (Step::PlaceBinary { .. }, Done::Placed(Placed::Written { made })) => {
            for folder in made {
                if !record.made.contains(folder) {
                    record.made.push(folder.clone());
                }
            }
        }
        (Step::AddPath { .. }, Done::Path(added)) => {
            record.path = merged(&record.path, &added.done);
        }
        (Step::Child { words, .. }, _) => {
            let words: Vec<&str> = words.iter().filter_map(|word| word.to_str()).collect();
            match words.as_slice() {
                // Also where the entry is locked: one of this home stands, and undo asks for it.
                ["daemon", "install"] => record.logon = Some(LogonDone::Installed),
                ["daemon", "start"] => {
                    if record.logon.is_none() {
                        record.logon = Some(LogonDone::Started);
                    }
                }
                // An entry that is locked still stands. Where undo leaves something else as well
                // and keeps the record, the next undo asks for the entry and names it again.
                ["daemon", "uninstall" | "stop"] if undo => {
                    if !matches!(done, Done::Locked(_)) {
                        record.logon = None;
                    }
                }
                ["setup", "claude", "--undo", "--config-dir", profile] if undo => {
                    remove_profile(record, Path::new(profile));
                }
                ["setup", "claude", "--config-dir", profile] => {
                    add_profile(record, Path::new(profile));
                }
                _ => {}
            }
        }
        (Step::List { folder, .. }, Done::ListedBefore) => {
            record.listed.retain(|listed| listed != folder);
        }
        (Step::Unlist { .. }, _) => record.listed.clear(),
        (Step::RemovePath { .. }, _) => record.path = PathDone::NotAsked,
        (Step::RemoveBinary { .. }, _) => record.made.retain(|folder| folder.exists()),
        _ => {}
    }
}

/// The path's part of the record after a setup that found `found`: what it wrote, or what an
/// earlier setup wrote where it found the folder there already.
fn merged(earlier: &PathDone, found: &PathDone) -> PathDone {
    match (earlier, found) {
        (PathDone::Registry { .. } | PathDone::Files { .. }, PathDone::WasThere) => earlier.clone(),
        (PathDone::Files { files: earlier }, PathDone::Files { files }) => {
            let mut all: Vec<FileDone> = earlier.clone();
            for file in files {
                if !all.iter().any(|known| known.file == file.file) {
                    all.push(file.clone());
                }
            }
            PathDone::Files { files: all }
        }
        _ => found.clone(),
    }
}

/// What undo says of the record where there is none to remove.
fn no_record(layout: &Layout) -> String {
    format!(
        "the home {} holds no record of setup",
        layout.home.display()
    )
}

/// What a step of undo that ended well says in a home without a record of setup, as in a second undo: how
/// things are after it. Nothing here tells whether the step found a daemon or a start at logon to take
/// back. The command that it ran says on a line of its own where it stopped a daemon, which the outcome
/// of `--json` does not hold. `None` for every
/// other step, and for an entry of the start at logon that is locked and stays.
fn none_to_take_back(
    step: &Step,
    done: &Done,
    layout: &Layout,
    plan: &Plan,
) -> Option<(State, String)> {
    if !plan.undo || plan.record.is_some() || matches!(done, Done::Locked(_)) {
        return None;
    }
    match step {
        Step::Record => Some((State::Skipped, no_record(layout))),
        Step::Child { words, .. } if stops(words) => {
            let words: Vec<String> = words
                .iter()
                .map(|word| word.to_string_lossy().into_owned())
                .collect();
            let says = if words.iter().any(|word| word == "uninstall") {
                "the home has no start at logon, and no daemon of it runs"
            } else {
                "no daemon of the home runs"
            };
            Some((State::Done, format!("{says} (hive {})", words.join(" "))))
        }
        _ => None,
    }
}

/// What a step that ended says, and its state.
fn told(step: &Step, done: &Done, layout: &Layout, plan: &Plan) -> (State, String) {
    let undo = plan.undo;
    let done_with = |says: String| (State::Done, says);
    match (step, done) {
        (Step::Guard, Done::NoDatabase) => done_with(format!(
            "the home {} holds no database yet",
            layout.home.display()
        )),
        (Step::Guard, _) => done_with(format!(
            "the database of {} is of a schema that this build knows",
            layout.home.display()
        )),
        (
            Step::StopDaemon {
                other: Some(other), ..
            },
            _,
        ) => done_with(format!(
            "the daemon of the home ran {} and is stopped: from now on it runs the program of setup",
            other.display()
        )),
        (Step::StopDaemon { program, .. }, _) => done_with(format!(
            "the daemon of the home is stopped through {}, so that its binary can be replaced",
            program.display()
        )),
        (
            Step::StartAgain {
                program,
                by_logon: true,
            },
            Done::Nothing,
        ) => done_with(format!(
            "a daemon of the home runs again, started by the start at logon, which runs {}",
            program.display()
        )),
        (Step::StartAgain { program, .. }, _) => done_with(format!(
            "a daemon of the home runs again, started through {}",
            program.display()
        )),
        (Step::PlaceBinary { target, .. }, Done::Placed(placed)) => match placed {
            Placed::Written { .. } => done_with(format!("{} is written", target.display())),
            Placed::Replaced { left: None } => {
                done_with(format!("{} is replaced", target.display()))
            }
            Placed::Replaced { left: Some(old) } => done_with(format!(
                "{} is replaced, and {} is still held, as by a hook that runs it: the next setup or undo removes it",
                target.display(),
                old.display()
            )),
            Placed::Same => (
                State::Skipped,
                format!("{} is this program: nothing is written", target.display()),
            ),
        },
        (Step::List { folder, .. }, Done::ListedBefore) => (
            State::Skipped,
            format!("{} is on the list of the import already", folder.display()),
        ),
        (
            Step::List {
                folder,
                conversations,
                bytes,
            },
            _,
        ) => done_with(format!(
            "{} is listed for the import: {}",
            folder.display(),
            past::says(&Call::of(layout, &layout.program()), *conversations, *bytes)
        )),
        (Step::Unlist { folders }, _) => done_with(format!(
            "what setup listed for the import is off the list, {}. The sessions that Hive read stay in the home",
            listed(folders)
        )),
        (Step::AddPath { folder }, Done::Path(added)) => match &added.done {
            PathDone::WasThere | PathDone::NotAsked => (
                State::Skipped,
                format!("{} is on the path already", folder.display()),
            ),
            PathDone::Registry { .. } => done_with(format!(
                "{} is added to the user's Path: a terminal started from now on finds hive",
                folder.display()
            )),
            PathDone::Files { files } if files.is_empty() => (
                State::Skipped,
                format!(
                    "no start file of a shell can be written, and {} is not put on PATH: put it there by hand",
                    folder.display()
                ),
            ),
            PathDone::Files { files } => {
                let files: Vec<String> = files
                    .iter()
                    .map(|file| file.file.display().to_string())
                    .collect();
                let files = files.join(", ");
                if added.wrote {
                    done_with(format!(
                        "{} is put on PATH in {files}: a shell started from now on finds hive",
                        folder.display()
                    ))
                } else {
                    (
                        State::Skipped,
                        format!(
                            "{} is put on PATH in {files} already, and nothing is written: a shell started from now on finds hive",
                            folder.display()
                        ),
                    )
                }
            }
        },
        (Step::Child { program, .. }, Done::AtTheDesktop) => done_with(format!(
            "the start at logon is registered, and no session of yours is at the desktop now: the daemon starts at your next logon there, and {}{} starts it now",
            if plan.in_a_session {
                format!("{IN_A_TERMINAL} ")
            } else {
                String::new()
            },
            Call::of(layout, program).line("daemon start", &[])
        )),
        (Step::Child { words, .. }, Done::Locked(why)) => (
            State::Left,
            if stops(words) {
                format!("the daemon is stopped, and its start at logon is not removed: {why}")
            } else {
                format!("the daemon runs, and its start at logon is not set up: {why}")
            },
        ),
        (Step::Child { words, .. }, _) => {
            let line = in_a_line(words);
            let words: Vec<String> = words
                .iter()
                .map(|word| word.to_string_lossy().into_owned())
                .collect();
            let says = match words
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .as_slice()
            {
                ["daemon", "install"] => {
                    "the daemon starts at each logon of the user, and runs now".to_owned()
                }
                ["daemon", "start"] => "the daemon is started once".to_owned(),
                ["daemon", "uninstall"] => {
                    "the start at logon is removed, and the daemon stopped".to_owned()
                }
                ["daemon", "stop"] => "the daemon is stopped".to_owned(),
                ["setup", "claude", "--undo", "--config-dir", profile] => {
                    format!("Hive's hooks and status line are taken out of {profile}")
                }
                ["setup", "claude", "--config-dir", profile] => {
                    format!("Hive's hooks and status line are set up in {profile}")
                }
                _ => "it ended with 0".to_owned(),
            };
            done_with(format!("{says} (hive {line})"))
        }
        (Step::RemovePath { folder, .. }, Done::OffPath(kept)) if !kept.is_empty() => {
            let kept: Vec<String> = kept.iter().map(|file| file.display().to_string()).collect();
            done_with(format!(
                "{} is taken off the user's path, and what else stands between the marks of Hive's block is not Hive's and stays, in {}",
                folder.display(),
                kept.join(", ")
            ))
        }
        (Step::RemovePath { folder, .. }, _) => {
            done_with(format!("{} is taken off the user's path", folder.display()))
        }
        (Step::RemoveBinary { target, .. }, Done::HandedOver(copy)) => done_with(format!(
            "{} is this program, and is removed once it ends, by its copy {}",
            target.display(),
            copy.display()
        )),
        (Step::RemoveBinary { target, .. }, _) => {
            done_with(format!("{} is removed", target.display()))
        }
        (Step::Forget { folders, lines }, _) => {
            let mut says = format!(
                "what the home kept of profiles that are not its own any more is removed, in {}",
                listed(folders)
            );
            for line in lines {
                says.push_str(&format!(
                    "; the status line that stood there before setup was {line}"
                ));
            }
            done_with(says)
        }
        (Step::RemoveHome { .. }, Done::Home(taken)) => done_with(taken.said(&layout.home, true)),
        (Step::Record, Done::WithTheHome) => done_with(format!(
            "the record {} goes with the home, last of all",
            record::file(&layout.home).display()
        )),
        (Step::Record, _) if undo => done_with(format!(
            "the record {} is removed",
            record::file(&layout.home).display()
        )),
        (Step::Record, _) => done_with(format!(
            "the record is written: {}",
            record::file(&layout.home).display()
        )),
        (step, _) => done_with(step.line(layout, undo)),
    }
}

/// The doer of the program: the files, the registry and the children of this machine.
#[derive(Debug)]
pub struct Real {
    /// The home, which the children get as `HIVE_HOME`.
    pub home: PathBuf,
    /// The user's folder, which holds the start files of the shells.
    pub user: Option<PathBuf>,
    /// This program.
    pub this: PathBuf,
}

impl Doer for Real {
    fn step(
        &mut self,
        step: &Step,
        output: &mut dyn Write,
        note: &mut Note<'_>,
    ) -> io::Result<Done> {
        match step {
            Step::Guard => match guard::judge(&self.home) {
                Guarded::Pass
                    if !std::fs::metadata(self.home.join(hive_store::sqlite::FILE))
                        .is_ok_and(|file| file.is_file())
                        || guard::holds_nothing(&self.home.join(hive_store::sqlite::FILE)) =>
                {
                    Ok(Done::NoDatabase)
                }
                Guarded::Pass => Ok(Done::Nothing),
                Guarded::Newer(newer) => Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{newer}. Setup changes nothing"),
                )),
                Guarded::Unread(why) => Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "{why}. Setup changes nothing, since nothing shows that no newer Hive \
                         wrote the file"
                    ),
                )),
            },
            Step::StopDaemon { program, .. } => self.stop(
                program,
                &words(&["daemon", "stop"]),
                output,
                STOP_MOST,
                false,
            ),
            Step::StartAgain { program, by_logon } => {
                self.child(program, &again_by(*by_logon), output)
            }
            Step::PlaceBinary { source, target } => {
                binary::place(source, target, &pause).map(Done::Placed)
            }
            Step::AddPath { folder } => {
                let user = self.user.as_deref().ok_or_else(|| {
                    io::Error::new(io::ErrorKind::NotFound, "the user's folder is not known")
                })?;
                path::add(folder, &|name| std::env::var_os(name), user, note).map(Done::Path)
            }
            // Only undo stops the daemon through a child: setup stops it with its own step.
            Step::Child { program, words } if stops(words) => {
                // The stop looks at the lock of the home, and makes its file where there is none:
                // in a folder that holds no Hive, undo leaves none behind.
                let lock = self.home.join(crate::daemon::lock::LOCK_FILE);
                let was_there = lock.exists();
                let done = self.stop(program, words, output, STOP_MOST, true)?;
                // Only while no daemon holds it, which may have started since.
                if !was_there && let Ok(_held) = HomeLock::take(&self.home) {
                    let _ = std::fs::remove_file(lock);
                }
                Ok(done)
            }
            Step::Child { program, words } if words.iter().any(|word| word == "--undo") => {
                self.child_or_this(program, words, output)
            }
            Step::Child { program, words } if harness::set_up_by(words).is_some() => self
                .child(program, words, output)
                .or_else(|error| self.set_up_meanwhile(program, words, error)),
            Step::Child {
                program,
                words: child,
            } => match self.child(program, child, output) {
                Err(_)
                    if *child == words(&["daemon", "install"])
                        && !super::session::at_the_desktop()
                        && entry_of(program, &self.home)
                            .is_some_and(|runs| harness::same_profile(&runs, program)) =>
                {
                    Ok(Done::AtTheDesktop)
                }
                done => done,
            },
            Step::List { folder, .. } => folders::add(&self.home, HARNESS, folder).map(|added| {
                if added {
                    Done::Nothing
                } else {
                    Done::ListedBefore
                }
            }),
            Step::Unlist { folders } => folders
                .iter()
                .try_for_each(|folder| folders::remove(&self.home, HARNESS, folder).map(drop))
                .map(|()| Done::Nothing)
                .map_err(|error| {
                    let list = folders::list_file(&self.home, HARNESS);
                    io::Error::new(error.kind(), format!("{}: {error}", list.display()))
                }),
            Step::RemovePath { folder, done } => {
                // Without the user's folder, Hive's line is told by its form alone.
                let user = self.user.as_deref().unwrap_or(Path::new(""));
                path::undo(folder, done, user).map(Done::OffPath)
            }
            Step::RemoveBinary { target, made, .. } => {
                #[cfg(windows)]
                if binary::same_file(&self.this, target) {
                    return super::remove::hand_over(target, made, &self.home)
                        .map(Done::HandedOver);
                }
                binary::remove(target, &pause)?;
                binary::remove_folders(made);
                Ok(Done::Nothing)
            }
            Step::RemoveHome { program, made } => {
                let taken = remove_home(&self.home, self.user.as_deref(), program)?;
                binary::remove_folders(made);
                Ok(Done::Home(taken))
            }
            Step::Record | Step::Skip { .. } | Step::Stands { .. } | Step::Forget { .. } => {
                Ok(Done::Nothing)
            }
        }
    }

    /// By the lock of the home, which a daemon holds as long as it runs. A lock that does not read
    /// counts for none: the stop fails for it then, and stops nothing.
    fn daemon_runs(&self) -> bool {
        self.home.is_dir() && HomeLock::probe(&self.home).unwrap_or(false)
    }
}

/// The words that start a daemon again ([`Step::StartAgain`]).
fn again_by(logon: bool) -> Vec<OsString> {
    words(&["daemon", if logon { "install" } else { "start" }])
}

/// Whether `words` start the daemon: `daemon start` and `daemon install`.
fn starts(words: &[OsString]) -> bool {
    words.first().is_some_and(|word| word == "daemon")
        && words
            .get(1)
            .is_some_and(|word| word == "start" || word == "install")
}

/// Whether `words` stop the daemon: `daemon stop` and `daemon uninstall`.
fn stops(words: &[OsString]) -> bool {
    words.first().is_some_and(|word| word == "daemon")
        && words
            .get(1)
            .is_some_and(|word| word == "stop" || word == "uninstall")
}

/// What a child with `words` that failed with `errors` said of an entry of the start at logon that
/// this user may not change, where it is `daemon install` or `daemon uninstall` and its last line
/// says that all else is done.
fn locked<'a>(words: &[OsString], errors: &'a str) -> Option<&'a str> {
    let [daemon, word] = words else {
        return None;
    };
    let word = ["install", "uninstall"]
        .into_iter()
        .find(|known| daemon == "daemon" && word == known)?;
    let said = errors
        .trim_end()
        .strip_suffix(&format!("hive daemon {word}: {REST_DONE}"))?;
    Some(said.trim())
}

/// How long the stop of the daemon waits for its process to end. Only Windows waits
/// ([`Real::stop`]), since only Windows holds a binary while it runs.
#[cfg(windows)]
const STOP_MOST: std::time::Duration = super::remove::STOPPED_MOST;
#[cfg(not(windows))]
const STOP_MOST: std::time::Duration = std::time::Duration::ZERO;

/// Waits at most `most` for the process of a daemon that was told to stop, where there is one,
/// and is the error where it still runs then: the binary that it holds cannot be replaced or
/// removed, and setup, or its undo where `undo` is set, ends before it tries.
#[cfg(windows)]
fn stopped(
    daemon: Option<super::remove::Running>,
    most: std::time::Duration,
    undo: bool,
) -> io::Result<()> {
    let Some(daemon) = daemon else {
        return Ok(());
    };
    let process = daemon.process();
    if daemon.ended(most) {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!(
                "the daemon's process {process} did not end within {} s; end it and run {} again",
                most.as_secs(),
                if undo { "undo" } else { "setup" }
            ),
        ))
    }
}

impl Real {
    /// What a `setup claude` that failed with `error` comes to. The plan read the profile before, and
    /// where a setup was killed, its own `setup claude` may run on and write the entries after that
    /// look. Entries that are whole, name this program and this home and have their record in it are
    /// what the step was to make, so it is done. What to do with any others, setup finds when it is run again. That
    /// is said in the place of the words of the child, which send the person to undo.
    fn set_up_meanwhile(
        &self,
        program: &Path,
        words: &[OsString],
        error: io::Error,
    ) -> io::Result<Done> {
        let Some(profile) = harness::set_up_by(words) else {
            return Err(error);
        };
        let default = self.user.as_ref().map(|user| user.join(".hive"));
        let named = (default.as_ref() != Some(&self.home)).then_some(self.home.as_path());
        let known = harness::Known::of(&self.home, profile, program);
        match harness::read(profile, program, named, &known) {
            // Without its record an undo could not give the person's status line back.
            harness::Profile::Set if harness::keeps(&self.home, profile) => Ok(Done::Nothing),
            harness::Profile::Other(_) | harness::Profile::Part(_) => {
                Err(io::Error::other(format!(
                    "{} came to hold entries of Hive while setup ran, as from an earlier setup that was ended: setup run again is safe, and puts them right or says what comes first",
                    profile.display()
                )))
            }
            _ => Err(error),
        }
    }

    /// Runs `program` with `words` that stop the daemon, as [`Real::child_or_this`] does. Windows
    /// holds the binary until the process of the daemon has ended, which follows the stop that the
    /// child waits for, so there it then waits at most `most` for that process too
    /// (`super::remove::daemon_of`), and a process that outlives it stops setup, or its undo where
    /// `undo` is set, before the binary is touched ([`stopped`]). The program passes
    /// [`STOP_MOST`].
    fn stop(
        &self,
        program: &Path,
        words: &[OsString],
        output: &mut dyn Write,
        most: std::time::Duration,
        undo: bool,
    ) -> io::Result<Done> {
        #[cfg(windows)]
        let daemon = super::remove::daemon_of(&self.home, program);
        let done = self.child_or_this(program, words, output)?;
        #[cfg(windows)]
        stopped(daemon, most, undo)?;
        #[cfg(not(windows))]
        let _ = (most, undo);
        Ok(done)
    }

    /// Runs the installed `program` with `words`, as [`Real::child`] does, or this program where
    /// that one does not start, as where a policy of the node forbids it or its file is damaged.
    /// What stops the daemon and what undo takes back are of the home and of the profile, so each
    /// build does them. What setup starts after the program is in place is no such step: it shows
    /// that the installed program starts.
    fn child_or_this(
        &self,
        program: &Path,
        words: &[OsString],
        output: &mut dyn Write,
    ) -> io::Result<Done> {
        let ran = self.ran(program, words, output);
        if program == self.this || !never_started(&ran) {
            return ended(&ran?, words, output);
        }
        let why = match ran {
            Err(error) => error.to_string(),
            Ok(_) => format!("the system ended {} as it started", program.display()),
        };
        let says = format!("{why}; {} does this step in its place", self.this.display());
        tell(output, "hive setup", &says);
        ended(&self.ran(&self.this, words, output)?, words, output)
    }

    /// Runs `program` with `words` and `HIVE_HOME` set to the home, and gives what it prints to
    /// `output` as it comes ([`followed`]). A child that ends with another code than 0 is the error,
    /// with what it wrote on its standard error, which `output` does not get then, so that it is said
    /// once. A child that left an entry of the start at logon which this user may not change is none
    /// ([`Done::Locked`]).
    fn child(
        &self,
        program: &Path,
        words: &[OsString],
        output: &mut dyn Write,
    ) -> io::Result<Done> {
        ended(&self.ran(program, words, output)?, words, output)
    }

    /// Runs `program` to its end, with `words` and `HIVE_HOME` set to the home.
    fn ran(
        &self,
        program: &Path,
        words: &[OsString],
        output: &mut dyn Write,
    ) -> io::Result<std::process::Output> {
        let mut child = std::process::Command::new(program);
        child
            .args(words)
            .env(crate::daemon::home::HOME_VAR, &self.home);
        followed(&mut child, output).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("{} did not start: {error}", program.display()),
            )
        })
    }
}

/// Runs `child` to its end with no input, and gives what it prints on its standard output to
/// `output` as it comes: a daemon with a long log takes minutes to start, and the command that
/// started it says meanwhile how far it is. What it writes on its standard error is kept for the end.
fn followed(
    child: &mut std::process::Command,
    output: &mut dyn Write,
) -> io::Result<std::process::Output> {
    use std::process::Stdio;
    let mut child = child
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let (from, errors) = (child.stdout.take(), child.stderr.take());
    let mut stdout = Vec::new();
    // Both are read at once, since a child waits for room in a pipe that nobody reads.
    let stderr = std::thread::scope(|scope| {
        let errors = scope.spawn(move || {
            let mut stderr = Vec::new();
            if let Some(mut errors) = errors {
                let _ = io::Read::read_to_end(&mut errors, &mut stderr);
            }
            stderr
        });
        if let Some(mut from) = from {
            let mut piece = [0; 4096];
            let mut lines = Vec::new();
            loop {
                match io::Read::read(&mut from, &mut piece) {
                    Ok(0) => break,
                    Ok(read) => {
                        lines.extend_from_slice(&piece[..read]);
                        if let Some(end) = lines.iter().rposition(|byte| *byte == b'\n') {
                            let rest = lines.split_off(end + 1);
                            pass_on(&std::mem::replace(&mut lines, rest), output);
                        }
                        stdout.extend_from_slice(&piece[..read]);
                    }
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
            pass_on(&lines, output);
        }
        errors.join().unwrap_or_default()
    });
    Ok(std::process::Output {
        status: child.wait()?,
        stdout,
        stderr,
    })
}

/// Gives whole lines that a child wrote to `output`, each as [`tell`] prints one.
fn pass_on(lines: &[u8], output: &mut dyn Write) {
    for line in String::from_utf8_lossy(lines).split_inclusive('\n') {
        let end = line.trim_end_matches(['\r', '\n']).len();
        let _ = write!(output, "{}{}", printable(&line[..end]), &line[end..]);
    }
    let _ = output.flush();
}

/// Whether a program did not come to run: the system did not start it, or killed it before it said
/// a word, as macOS does with a program that its policy forbids.
fn never_started(ran: &io::Result<std::process::Output>) -> bool {
    let Ok(ran) = ran else {
        return true;
    };
    #[cfg(unix)]
    let killed = std::os::unix::process::ExitStatusExt::signal(&ran.status) == Some(libc::SIGKILL);
    #[cfg(not(unix))]
    let killed = false;
    killed && ran.stdout.is_empty() && ran.stderr.is_empty()
}

/// The program that the entry of the start at logon of `home` runs, where the system has one. A home
/// that is not there has none, and is not made for the question. What the system does not say is not
/// known, and so is no entry to take out.
pub fn entry_of(program: &Path, home: &Path) -> Option<PathBuf> {
    use crate::daemon::install::{Entry, Installed, installed};
    if !home.is_dir() {
        return None;
    }
    match Entry::of(program, home).and_then(|entry| installed(&entry)) {
        Ok(Installed::Yes { program }) => Some(program),
        Ok(Installed::No) | Err(_) => None,
    }
}

/// Gives what a child wrote on its standard error to `output`, and is the error of one that ended
/// with another code than 0 ([`Real::child`]), but where all that a child with `words` left is an
/// entry that is locked ([`locked`]). What it printed is there already ([`followed`]).
fn ended(
    ran: &std::process::Output,
    words: &[OsString],
    output: &mut dyn Write,
) -> io::Result<Done> {
    if ran.status.success() {
        pass_on(&ran.stderr, output);
        return Ok(Done::Nothing);
    }
    let errors = String::from_utf8_lossy(&ran.stderr);
    let errors = errors.trim();
    if let Some(said) = locked(words, errors) {
        return Ok(Done::Locked(said.to_owned()));
    }
    let code = ran
        .status
        .code()
        .map_or_else(|| "no code".to_owned(), |code| format!("the code {code}"));
    Err(io::Error::other(if errors.is_empty() {
        format!("it ended with {code}")
    } else {
        // One line, since the end of a line is shown as its escape.
        let errors: Vec<&str> = errors.lines().map(str::trim).collect();
        format!("it ended with {code}: {}", errors.join(" "))
    }))
}

/// Removes what Hive made in the home, and the home where it is empty then ([`made::take`]), where
/// it may go ([`may_go`]).
fn remove_home(home: &Path, user: Option<&Path>, program: &Path) -> io::Result<Taken> {
    may_go(home, user)?;
    made::take(home, program)
}

/// Whether undo may take the home away, or why not. The home must not be a root, the user's folder or a folder above it. The two
/// folders are compared as the system resolves them, so a home named with `..`, through a link,
/// or on Windows in another case, is held to the same rule. A home that is not there is no error,
/// since nothing is removed; a user's folder that is not known or does not resolve is, and the
/// home is kept.
fn may_go(home: &Path, user: Option<&Path>) -> io::Result<()> {
    let resolved = match std::fs::canonicalize(home) {
        Ok(resolved) => resolved,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(io::Error::new(
                error.kind(),
                format!("the home {} does not resolve: {error}", home.display()),
            ));
        }
    };
    let user = user.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "the user's folder is not known, so the home {} is kept",
                home.display()
            ),
        )
    })?;
    let user = std::fs::canonicalize(user).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!(
                "the user's folder {} does not resolve ({error}), so the home {} is kept",
                user.display(),
                home.display()
            ),
        )
    })?;
    if resolved.parent().is_none() || user.starts_with(&resolved) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "{} is a root, the user's folder or a folder above it, and is no home that setup removes",
                home.display()
            ),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use hive_core::place::System;
    use hive_testkit::runner::home::Home;

    use super::*;

    /// The variable that names to [`says_a_line_and_waits`] the port that lets it go on.
    const GOES_ON: &str = "HIVE_TEST_STEPS_GOES_ON";

    #[test]
    #[ignore = "a helper program that the test below starts; it does nothing without its variable"]
    fn says_a_line_and_waits() {
        use std::io::Read as _;
        let Ok(port) = std::env::var(GOES_ON) else {
            return;
        };
        let mut goes_on = std::net::TcpStream::connect(port).expect("the test listens");
        goes_on
            .set_read_timeout(Some(std::time::Duration::from_secs(60)))
            .expect("a bound");
        println!("the first line");
        let mut word = [0];
        match goes_on.read(&mut word) {
            Ok(1) => eprintln!("the last line"),
            other => eprintln!("nobody read the first line: {other:?}"),
        }
    }

    /// Lets the helper go on once the first line has come.
    struct LetsGo {
        listener: std::net::TcpListener,
        said: Vec<u8>,
        helper: Option<std::net::TcpStream>,
    }

    impl Write for LetsGo {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.said.extend(bytes);
            if self.helper.is_none() && String::from_utf8_lossy(&self.said).contains("first line") {
                let (mut helper, _) = self.listener.accept()?;
                helper.write_all(b"1")?;
                self.helper = Some(helper);
            }
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn what_a_child_prints_is_said_while_it_runs() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let port = listener.local_addr().expect("its address").to_string();
        let mut output = LetsGo {
            listener,
            said: Vec::new(),
            helper: None,
        };
        let ran = followed(
            std::process::Command::new(std::env::current_exe().expect("this program"))
                .args([
                    "--exact",
                    "setup::steps::tests::says_a_line_and_waits",
                    "--ignored",
                    "--nocapture",
                ])
                .env(GOES_ON, port),
            &mut output,
        )
        .expect("the helper runs");
        assert!(ran.status.success(), "{ran:?}");
        let errors = String::from_utf8_lossy(&ran.stderr);
        assert!(errors.contains("the last line"), "{errors}");
        assert!(String::from_utf8_lossy(&ran.stdout).contains("the first line"));
        let mut rest = Vec::new();
        ended(&ran, &[], &mut rest).expect("it ended with 0");
        assert_eq!(rest, ran.stderr, "what it printed is not said again");
    }

    #[test]
    fn the_words_that_stop_the_daemon_are_stop_and_uninstall() {
        assert!(stops(&words(&["daemon", "stop"])));
        assert!(stops(&words(&["daemon", "uninstall"])));
        assert!(!stops(&words(&["daemon", "start"])));
        assert!(!stops(&words(&["daemon", "install"])));
        assert!(!stops(&words(&["setup", "claude", "--undo"])));
        assert!(!stops(&words(&["stop"])));
    }

    #[cfg(windows)]
    #[test]
    fn a_daemon_that_outlives_its_stop_stops_setup() {
        use std::process::{Command, Stdio};
        use std::time::Duration;

        use hive_testkit::runner::home::Home;

        let home = Home::new("setup-steps-outlived").expect("a folder of the test");
        assert!(
            stopped(None, Duration::ZERO, false).is_ok(),
            "no daemon, nothing to wait for"
        );
        let shell =
            PathBuf::from(std::env::var_os("SystemRoot").expect("Windows names its folder"))
                .join("System32")
                .join("cmd.exe");
        // The shell reads its input until it ends, and stands for a daemon that does not end.
        let mut child = Command::new(&shell)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("the shell starts");
        let kept = crate::daemon::kept::Kept {
            port: 1,
            process: child.id(),
            started_at: hive_core::time::Timestamp::from_unix_millis(1_893_456_000_000)
                .expect("a time"),
        };
        crate::daemon::kept::write_kept(home.folder(), &kept).expect("the file is written");
        let daemon = super::super::remove::daemon_of(home.folder(), &shell);
        assert!(daemon.is_some(), "the process of the program");
        // A wait of no time reads no clock and waits for nothing.
        let error =
            stopped(daemon, Duration::ZERO, false).expect_err("a process that runs stops setup");
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert_eq!(
            error.to_string(),
            format!(
                "the daemon's process {} did not end within 0 s; end it and run setup again",
                child.id()
            )
        );
        drop(child.stdin.take());
        let daemon = super::super::remove::daemon_of(home.folder(), &shell);
        let ended = stopped(daemon, super::super::remove::WAIT_MOST, false);
        let _ = child.wait();
        ended.expect("a process that ends lets setup go on");
    }

    #[cfg(windows)]
    #[test]
    fn the_stop_of_the_doer_ends_the_step_while_the_daemon_runs() {
        use std::process::{Command, Stdio};
        use std::time::Duration;

        let home = Home::new("setup-steps-stop").expect("a folder of the test");
        let shell =
            PathBuf::from(std::env::var_os("SystemRoot").expect("Windows names its folder"))
                .join("System32")
                .join("cmd.exe");
        // The shell reads its input until it ends, and stands for a daemon that does not end. A
        // panic drops the input, and the shell ends with it.
        let mut child = Command::new(&shell)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("the shell starts");
        let kept = crate::daemon::kept::Kept {
            port: 1,
            process: child.id(),
            started_at: hive_core::time::Timestamp::from_unix_millis(1_893_456_000_000)
                .expect("a time"),
        };
        crate::daemon::kept::write_kept(home.folder(), &kept).expect("the file is written");
        let real = Real {
            home: home.folder().to_owned(),
            user: None,
            this: shell.clone(),
        };
        // `cmd.exe /c rem` stands for `hive daemon stop`: it ends with 0 and stops nothing.
        // A wait of no time reads no clock and waits for nothing.
        let error = real
            .stop(
                &shell,
                &words(&["/c", "rem"]),
                &mut io::sink(),
                Duration::ZERO,
                true,
            )
            .expect_err("a daemon that runs on ends the step");
        drop(child.stdin.take());
        let _ = child.wait();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert_eq!(
            error.to_string(),
            format!(
                "the daemon's process {} did not end within 0 s; end it and run undo again",
                kept.process
            ),
            "undo names itself"
        );
    }

    /// A doer of the test: it writes down each step, reads the record as each step begins, and
    /// fails the step that it is told to.
    struct Seen {
        home: PathBuf,
        steps: Vec<Step>,
        records: Vec<Option<Record>>,
        fail: Option<&'static str>,
        runs: bool,
        starts_again: bool,
        /// The program that starts the daemon again where another does not.
        starts_through: Option<PathBuf>,
        locked: bool,
        /// Whether the entry of the start at logon waits for the desktop.
        waits: bool,
        /// Whether the record reads between the steps.
        reads: bool,
        /// A file that somebody writes while the entry of the path is taken out, and its text.
        meanwhile: Option<(PathBuf, String)>,
    }

    impl Doer for Seen {
        fn daemon_runs(&self) -> bool {
            self.runs
        }

        fn step(
            &mut self,
            step: &Step,
            _: &mut dyn Write,
            note: &mut Note<'_>,
        ) -> io::Result<Done> {
            self.steps.push(step.clone());
            if self.reads {
                self.records
                    .push(record::read(&self.home).expect("the record reads"));
            }
            if self.waits
                && matches!(step, Step::Child { words: child, .. } if *child == words(&["daemon", "install"]))
            {
                return Ok(Done::AtTheDesktop);
            }
            let path = PathDone::Files {
                files: vec![FileDone {
                    file: self.home.join(".profile"),
                    made: true,
                }],
            };
            if matches!(step, Step::AddPath { .. }) {
                note(&path)?;
            }
            if let Some((file, text)) = &self.meanwhile
                && matches!(step, Step::RemovePath { .. })
            {
                fs::create_dir_all(file.parent().expect("a folder"))?;
                fs::write(file, text)?;
            }
            if self.fail == Some(step.name()) {
                return Err(io::Error::other("the test fails it"));
            }
            if !self.starts_again
                && matches!(step, Step::StartAgain { program, .. } if self.starts_through.as_ref() != Some(program))
            {
                return Err(io::Error::other("it does not start"));
            }
            Ok(match step {
                Step::PlaceBinary { target, .. } => Done::Placed(Placed::Written {
                    made: vec![target.parent().expect("a folder").to_path_buf()],
                }),
                Step::AddPath { .. } => Done::Path(Added {
                    done: path,
                    wrote: true,
                }),
                Step::Child { words, .. }
                    if self.locked
                        && words.first().is_some_and(|word| word == "daemon")
                        && words
                            .get(1)
                            .is_some_and(|word| word == "install" || word == "uninstall") =>
                {
                    Done::Locked("the way out".to_owned())
                }
                _ => Done::Nothing,
            })
        }
    }

    /// What setup finds in a home of the test, on Linux, with one profile.
    fn found(home: &Home) -> Found {
        let layout =
            Layout::under(System::Linux, &home.folder().join("prefix"), None).expect("a full path");
        Found {
            this: home.folder().join("download").join("hive"),
            installed: false,
            this_is_installed: false,
            logon: true,
            elevated: false,
            home_exists: false,
            database: false,
            unproven: Unproven::default(),
            missing: Vec::new(),
            record: None,
            profiles: vec![(home.folder().join("profile"), Profile::Clear)],
            recorded: Vec::new(),
            standing: Vec::new(),
            no_limit: Vec::new(),
            unnamed: Vec::new(),
            away: Vec::new(),
            gone: Vec::new(),
            wrong: Vec::new(),
            serving: Serving::Not { before: false },
            in_a_session: None,
            start_refused: false,
            at_the_desktop: true,
            first: None,
            past: Vec::new(),
            entry: None,
            stale: Vec::new(),
            lines_kept: Vec::new(),
            looked: Vec::new(),
            default_home: None,
            path: PathDone::NotAsked,
            layout,
        }
    }

    /// A doer of the test in the home of a layout.
    fn seen(found: &Found, fail: Option<&'static str>) -> Seen {
        Seen {
            home: found.layout.home.clone(),
            steps: Vec::new(),
            records: Vec::new(),
            fail,
            runs: true,
            starts_again: true,
            starts_through: None,
            locked: false,
            waits: false,
            reads: true,
            meanwhile: None,
        }
    }

    /// A plan of no step, for the words of one.
    fn none_of(undo: bool) -> Plan {
        Plan {
            undo,
            steps: Vec::new(),
            record: None,
            in_a_session: false,
        }
    }

    /// The steps of an outcome, by name and state.
    fn states(outcome: &Outcome) -> Vec<(&str, State)> {
        outcome
            .steps
            .iter()
            .map(|ran| (ran.step.as_str(), ran.state))
            .collect()
    }

    /// A profile that an earlier build set up, whose hook at the end of a session names no limit, is written again. Where
    /// its status line cannot be put back it is left, that is said, and the setup goes on.
    #[test]
    fn a_profile_whose_end_has_no_limit_is_written_again() {
        let home = Home::new("setup-steps-no-limit").expect("a folder of the test");
        let mut found = found(&home);
        let profile = home.folder().join("profile");
        found.profiles = vec![(profile.clone(), Profile::Set)];
        let of_the_harness = |found: &Found| -> (Vec<Vec<OsString>>, String, bool) {
            let steps = plan(&Options::default(), found).steps;
            let words = (steps.iter()).filter_map(|step| match step {
                Step::Child { words, .. } if words.first().is_some_and(|word| word == "setup") => {
                    Some(words.clone())
                }
                _ => None,
            });
            let says = steps.iter().find_map(|step| match step {
                Step::Skip { step, says } if *step == "harness" => Some(says.clone()),
                _ => None,
            });
            let stands = (steps.iter()).any(|step| matches!(step, Step::Stands { .. }));
            (words.collect(), says.unwrap_or_default(), stands)
        };
        let (words, says, _) = of_the_harness(&found);
        assert_eq!(words, Vec::<Vec<OsString>>::new());
        assert!(says.ends_with("for this program already"), "{says}");

        found.no_limit = vec![profile.clone()];
        let both = [
            harness::words(&profile, true),
            harness::words(&profile, false),
        ];
        assert_eq!(
            of_the_harness(&found),
            (both.to_vec(), String::new(), false)
        );

        found.standing = vec![(profile, "the line first".to_owned())];
        let (words, says, stands) = of_the_harness(&found);
        assert_eq!((words, stands), (Vec::new(), false));
        assert!(says.contains("no time limit of its own"), "{says}");
        assert!(says.ends_with("the line first"), "{says}");
    }

    /// What undo says of a program that its last look keeps: the home only where the next undo needs
    /// it named, and no word of a program that is gone where only another home would run it.
    #[test]
    fn a_program_that_is_kept_says_what_to_run_next() {
        let home = Home::new("setup-steps-keeps").expect("a folder of the test");
        let mut layout = found(&home).layout;
        let program = layout.program();
        let of = |says: &str| vec![(home.folder().join("profile"), says.to_owned())];
        let held = harness::Seen {
            held: of("it is held"),
            ..harness::Seen::default()
        };
        let shared = harness::Seen {
            shared: of("it is shared"),
            ..harness::Seen::default()
        };
        assert_eq!(
            keeps(
                &harness::Seen::default(),
                &program,
                &calls(&layout, &program)
            ),
            None
        );
        let (stops, says) = keeps(&held, &program, &calls(&layout, &program)).expect("it is held");
        assert!(
            stops && says.contains("is gone, and not all that runs it"),
            "{says}"
        );
        assert_eq!(
            keeps(&shared, &program, &calls(&layout, &program)),
            None,
            "it is gone already"
        );
        fs::create_dir_all(&layout.bin).expect("the folder of the program");
        fs::write(&program, "a program").expect("the program");
        let named = Call::of(&layout, &program);
        let named = Call {
            home: Some(layout.home.clone()),
            ..named
        };
        let named = format!("Then run {}", named.line("setup --undo", &[]));
        layout.default_home = false;
        let (stops, says) = keeps(&held, &program, &calls(&layout, &program)).expect("it is held");
        assert!(stops && says.contains("is kept: it is held"), "{says}");
        assert!(says.ends_with(&named), "{says}");
        layout.default_home = true;
        let (_, says) = keeps(&held, &program, &calls(&layout, &program)).expect("it is held");
        assert!(!says.contains("--home"), "{says}");
        let (stops, says) =
            keeps(&shared, &program, &calls(&layout, &program)).expect("it is shared");
        assert!(!stops && says.ends_with("is kept: it is shared"), "{says}");
    }

    /// The commands in the lines of the steps are read by a shell as they are meant: the program, the
    /// words and the home, whatever their names hold, and nothing of a name runs.
    #[cfg(unix)]
    #[test]
    fn the_commands_of_the_steps_run_nothing_of_a_name() {
        let test = Home::new("setup-steps-names").expect("a folder of the test");
        // A shell that took a sign of the line for one of its own would read this file and make another.
        fs::write(test.folder().join("the"), "").expect("a file");
        let files = || {
            let read = fs::read_dir(test.folder()).expect("the folder");
            let names = read.map(|entry| entry.expect("an entry").file_name());
            names.collect::<std::collections::BTreeSet<_>>()
        };
        for (name, shown) in [
            ("a plain name", "a plain name"),
            ("a$(touch ran)'b", "a$(touch ran)'b"),
            ("a`touch ran`;touch ran", "a`touch ran`;touch ran"),
            ("a\n$(touch ran)\u{1b}[2J", r"a\u{a}$(touch ran)\u{1b}[2J"),
        ] {
            let folder = test.folder().join(name);
            let mut layout = found(&test).layout;
            layout.home = folder.join("home");
            let program = folder.join("hive");
            let before = files();
            let child = Step::Child {
                program: program.clone(),
                words: harness::words(&folder, true),
            };
            let again = Step::StartAgain {
                program,
                by_logon: false,
            };
            for step in [again, child] {
                let mut output = Vec::new();
                tell(&mut output, "hive setup", &step.line(&layout, true));
                let text = String::from_utf8(output).expect("text");
                assert_eq!(
                    text.matches(char::is_control).count(),
                    1,
                    "{name:?}: {text:?}"
                );
                let (_, line) = text.trim_end().split_once("run ").expect("a command");
                let (command, home) = line.split_once(" with HIVE_HOME=").expect("the home");
                let sh = |line: &str| {
                    std::process::Command::new("sh")
                        .args(["-c", line])
                        .current_dir(test.folder())
                        .output()
                        .expect("the shell runs")
                };
                // The program is not there, so the line as it is runs nothing, and neither does a name.
                assert!(!sh(command).status.success(), "{name:?}: {text}");
                let ran = sh(&format!("printf '%s\\n' {home} {command}"));
                assert_eq!(files(), before, "{name:?}: {text}");
                let read = String::from_utf8(ran.stdout).expect("text");
                let read: Vec<&str> = read.lines().collect();
                let at = format!("{}/{shown}", test.folder().display());
                // Words that are no program stand in the place of a path that no line can hold.
                let the = if name.contains('\n') {
                    "the program "
                } else {
                    ""
                };
                assert_eq!(
                    read.first(),
                    Some(&format!("{at}/home").as_str()),
                    "{name:?}: {text}"
                );
                assert_eq!(
                    read.get(1),
                    Some(&format!("{the}{at}/hive").as_str()),
                    "{name:?}: {text}"
                );
                if matches!(step, Step::Child { .. }) {
                    assert_eq!(read.last(), Some(&at.as_str()), "{name:?}: {text}");
                }
            }
        }
    }

    /// With a program that another home runs, its folder stays on the path. The record stays too,
    /// and the home where it holds the program.
    #[test]
    fn what_goes_with_a_program_that_is_kept() {
        let home = Home::new("setup-steps-stays").expect("a folder of the test");
        let layout = found(&home).layout;
        let path = Step::RemovePath {
            folder: layout.bin.clone(),
            done: PathDone::NotAsked,
        };
        let binary = Step::RemoveBinary {
            target: PathBuf::new(),
            made: Vec::new(),
            look: Box::new(Look {
                profiles: Vec::new(),
                taken: Vec::new(),
                home: PathBuf::new(),
                default_home: None,
                unnamed: Vec::new(),
                away: Vec::new(),
                leaves: false,
                again: Again::default(),
            }),
        };
        let kept = |program| Kept {
            step: &binary,
            program,
            seen: harness::Seen::default(),
            stops: false,
            says: String::new(),
        };
        let steps = [
            path,
            Step::Record,
            Step::RemoveHome {
                program: PathBuf::new(),
                made: Vec::new(),
            },
            binary.clone(),
        ];
        let elsewhere = home.folder().join("elsewhere").join("hive");
        let within = layout.home.join("bin").join("hive");
        for (program, stay) in [
            (&elsewhere, vec!["remove_path", "record", "remove_binary"]),
            (
                &within,
                vec!["remove_path", "record", "remove_home", "remove_binary"],
            ),
        ] {
            let stayed: Vec<&str> = steps
                .iter()
                .filter(|step| stays(step, &kept(program), &layout, true).is_some())
                .map(Step::name)
                .collect();
            assert_eq!(stayed, stay, "{}", program.display());
        }
        assert_eq!(
            stays(&Step::Record, &kept(&elsewhere), &layout, false),
            None,
            "no record, none to keep"
        );
    }

    /// Undo names its own program for the home that it keeps only where that program is still there
    /// after it, and the folder only where all in it is Hive's. A home that no undo removes, as the
    /// user's own folder, is named with no way.
    #[test]
    fn the_way_to_a_home_that_is_kept_can_be_gone_after_undo() {
        let home = Home::new("setup-steps-way").expect("a folder of the test");
        let mut found = found(&home);
        let (layout, user) = (found.layout.clone(), home.folder().join("user"));
        for folder in [&layout.home, &layout.bin, &user] {
            fs::create_dir_all(folder).expect("a folder");
        }
        let program = layout.program();
        for program in [&program, &found.this.clone()] {
            fs::create_dir_all(program.parent().expect("a folder")).expect("a folder");
            fs::write(program, "a program").expect("a program");
        }
        found.installed = true;
        found.default_home = Some(user.join(".hive"));
        found.record = Some(Record::new(layout.prefix.clone(), program.clone()));
        let way = |found: &Found, dry_run: bool| {
            let undo = Options {
                undo: true,
                dry_run,
                ..Options::default()
            };
            let steps = plan(&undo, found).steps;
            let says = steps.into_iter().find_map(|step| match step {
                Step::Skip {
                    step: "remove_home",
                    says,
                } => Some(says),
                _ => None,
            });
            let Some(says) = says else {
                return "not a word";
            };
            // Without its quotes, and what the line says of a shell behind its words.
            let this = found.this.to_str().expect("text");
            let line = says.replace(['"', '\''], "");
            match (
                line.contains(&format!("{this} setup --undo --remove-home")),
                says.contains("remove that folder"),
                says.contains("an unpacked archive"),
            ) {
                (true, false, false) => "this program",
                (false, true, false) => "the folder",
                (false, false, true) => "an archive",
                (false, false, false) => "no way",
                _ => panic!("more than one way: {says}"),
            }
        };
        assert_eq!(way(&found, false), "this program", "it is a download");
        found.this = program.clone();
        assert_eq!(way(&found, true), "this program", "a dry run takes nothing");
        assert_eq!(way(&found, false), "the folder");

        // The second bears a name of Hive's. The record alone shows the home to be Hive's, and undo takes
        // it: from then on no undo would remove that home.
        let own = layout.home.join("notes of mine.txt");
        for own in [
            own.clone(),
            layout.home.join("vault").join("files").join("bank.age"),
        ] {
            fs::create_dir_all(own.parent().expect("a folder")).expect("a folder");
            fs::write(&own, "mine").expect("a file of the person");
            assert_eq!(way(&found, false), "no way", "{}", own.display());
            assert_eq!(way(&found, true), "this program", "the record still stands");
            fs::remove_file(&own).expect("it goes");
        }
        fs::remove_dir_all(layout.home.join("vault")).expect("it goes");
        assert_eq!(way(&found, false), "the folder");
        crate::daemon::ids::write_ids(&layout.home, &some_ids()).expect("the ids");
        assert_eq!(way(&found, false), "the folder");
        fs::write(&own, "mine").expect("a file of the person");
        assert_eq!(way(&found, false), "an archive");
        fs::remove_file(&own).expect("it goes");

        for user in [None, Some(layout.home.join(".hive"))] {
            let mut kept = found.clone();
            kept.default_home = user;
            for dry_run in [false, true] {
                assert_eq!(way(&kept, dry_run), "no way", "no undo removes that home");
            }
            kept.this = home.folder().join("download").join("hive");
            assert_eq!(way(&kept, false), "no way", "nor does that of an archive");
        }

        // A hook of another home runs the program, so undo keeps it.
        let profile = found.profiles[0].0.clone();
        let hook = serde_json::json!({"hooks": {"Stop": [{"hooks": [{
            "type": "command",
            "command": program.to_str().expect("text"),
            "args": ["hook", "claude-code", "--home", user.join("another").to_str().expect("text")],
        }]}]}});
        fs::create_dir_all(&profile).expect("a profile");
        fs::write(profile.join("settings.json"), hook.to_string()).expect("its settings");
        assert_eq!(way(&found, false), "this program", "it stays");

        fs::remove_dir_all(&layout.home).expect("the home goes");
        assert_eq!(way(&found, false), "not a word", "there is no home");
    }

    /// The ids of a home of Hive.
    fn some_ids() -> hive_store::ingest::Home {
        let id = |last: u8| format!("019af463-8f9b-7005-8203-0405060708{last:02}");
        hive_store::ingest::Home {
            node: id(1).parse().expect("an id"),
            person: id(2).parse().expect("an id"),
            unfiled: id(3).parse().expect("an id"),
        }
    }

    /// The home as undo would find it for the words that it says of it, with ids, so that it is one of
    /// Hive, and its record; the program goes.
    fn kept_home(home: &Home) -> Found {
        let mut found = found(home);
        let user = home.folder().join("user");
        let program = found.layout.program();
        for folder in [&found.layout.home, &found.layout.bin, &user] {
            fs::create_dir_all(folder).expect("a folder");
        }
        fs::write(&program, "a program").expect("a program");
        crate::daemon::ids::write_ids(&found.layout.home, &some_ids()).expect("the ids");
        found.this = program.clone();
        found.installed = true;
        found.default_home = Some(user.join(".hive"));
        found.record = Some(Record::new(found.layout.prefix.clone(), program));
        found
    }

    /// What undo, or its dry run, says of the home that it keeps.
    fn says_of(found: &Found, dry_run: bool) -> Option<String> {
        let undo = Options {
            undo: true,
            dry_run,
            ..Options::default()
        };
        said_of_the_home(&undo, found)
    }

    /// What the plan of `options` says of the home that stays.
    fn said_of_the_home(options: &Options, found: &Found) -> Option<String> {
        let steps = plan(options, found).steps;
        steps.into_iter().find_map(|step| match step {
            Step::Skip {
                step: "remove_home",
                says,
            } => Some(says),
            _ => None,
        })
    }

    /// A home that is a link to a folder that is not there now, as on a disk that is away, is said as one,
    /// and with no way to remove it.
    #[test]
    fn a_home_that_is_a_link_to_what_is_away_is_said_as_one() {
        let home = Home::new("setup-steps-away").expect("a folder of the test");
        let mut found = kept_home(&home);
        let there = found.layout.home.clone();
        found.layout.home = home.folder().join("link");
        made::tests::link_to_folder(&there, &found.layout.home);
        let says = says_of(&found, false).expect("the home is said");
        assert!(says.contains("an unpacked archive"), "a link stays: {says}");
        fs::rename(&there, home.folder().join("disk")).expect("the disk is away");
        let says = says_of(&found, false).expect("the link is said");
        assert!(says.contains("is a link to"), "{says}");
        assert!(says.contains("not there now"), "{says}");
        assert!(says.ends_with("the home is left as it is"), "{says}");
        assert!(!says.contains("remove"), "{says}");

        // So it is for the undo that would take the home, and for a home that lies below the link.
        (found.record, found.database) = (None, false);
        let takes = Options {
            undo: true,
            remove_home: true,
            ..Options::default()
        };
        let link = found.layout.home.clone();
        for (at, is) in [
            (link.clone(), "is a link to"),
            (link.join("hive"), "lies below"),
        ] {
            found.layout.home = at;
            let plain = says_of(&found, false).expect("the link is said");
            let taking = said_of_the_home(&takes, &found).expect("the link is said");
            for says in [plain, taking] {
                assert!(says.contains(is), "{says}");
                assert!(says.contains("not there now"), "{says}");
                assert!(!says.contains("holds no Hive"), "{says}");
            }
        }
    }

    /// A record of a profile that does not read is named by its folder, and no name of a status line is
    /// promised, whichever program takes the home. One that undo forgets is nothing to look into.
    #[test]
    fn a_record_that_does_not_read_is_named_before_the_home_goes() {
        let home = Home::new("setup-steps-unread").expect("a folder of the test");
        let mut found = kept_home(&home);
        let folder = found.layout.home.join("setup").join("claude");
        let folder = folder.join("0123456789abcdef");
        fs::create_dir_all(&folder).expect("a folder");
        fs::write(folder.join("record.json"), "{").expect("a record");
        let installed = found.this.clone();
        for this in [
            installed.clone(),
            home.folder().join("download").join("hive"),
        ] {
            found.this = this;
            let says = says_of(&found, false).expect("the home is said");
            assert!(says.contains(&folder.display().to_string()), "{says}");
            assert!(says.contains("does not read"), "{says}");
            assert!(says.contains("look into it first"), "{says}");
            assert!(!says.contains("names each status line"), "{says}");
            assert!(!says.contains("remove that folder"), "{says}");
        }
        found.this = installed;
        found.stale = vec![folder.clone()];
        let says = says_of(&found, false).expect("the home is said");
        assert!(
            says.contains("remove that folder"),
            "undo forgets it: {says}"
        );

        // It is named too in a home that nothing proves to be one.
        found.stale = Vec::new();
        fs::remove_file(found.layout.home.join("ids.json")).expect("the ids go");
        let says = says_of(&found, false).expect("the home is said");
        assert!(says.contains(&folder.display().to_string()), "{says}");
        assert!(says.contains("Nothing in it proves"), "{says}");
    }

    /// Of a home that setup made and that holds the record of setup alone nothing is said: it goes with
    /// the record.
    #[test]
    fn a_home_that_goes_with_its_record_is_not_said_to_be_kept() {
        let home = Home::new("setup-steps-goes").expect("a folder of the test");
        let mut found = kept_home(&home);
        let at = found.layout.home.clone();
        fs::remove_file(at.join("ids.json")).expect("the ids go");
        let mut record = found.record.clone().expect("a record");
        record::write(&at, &record).expect("it is written");
        assert!(says_of(&found, false).is_some(), "setup did not make it");
        record.made = vec![at.clone()];
        found.record = Some(record);
        assert_eq!(says_of(&found, false), None);
        assert!(says_of(&found, true).is_some(), "a dry run takes nothing");
        // The record of a profile may be the only copy of a status line of the person.
        let profile = at.join("setup").join("claude").join("a-profile");
        fs::create_dir_all(&profile).expect("a folder of a profile");
        fs::write(profile.join("record.json"), "{}").expect("the record of a profile");
        assert!(says_of(&found, false).is_some(), "so the home stays");
        fs::remove_dir_all(at.join("setup").join("claude")).expect("it goes");
        assert_eq!(says_of(&found, false), None);
        fs::write(at.join("notes.txt"), "mine").expect("a file of the person");
        assert!(says_of(&found, false).is_some(), "the home stays");
    }

    /// Undo names what the home holds, and only that: the database, the logs and the vault. A folder in
    /// which nothing shows a Hive is no home that may go, and nobody is sent to remove it.
    #[test]
    fn undo_says_of_the_home_what_is_in_it() {
        let home = Home::new("setup-steps-worth").expect("a folder of the test");
        let mut found = kept_home(&home);
        let at = found.layout.home.clone();
        let says = |makes: Option<&str>| {
            if let Some(makes) = makes {
                let file = at.join(makes);
                fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
                fs::write(file, "").expect("a file");
            }
            says_of(&found, false).expect("the home is said")
        };
        for (makes, with) in [
            (None, " is kept: remove"),
            (
                Some("vault/handles.json"),
                " is kept, with its vault of secrets: ",
            ),
            (
                Some("logs/daemon.log"),
                " is kept, with its logs and vault of secrets: ",
            ),
            (
                Some("hive.db"),
                " is kept, with its database, logs and vault of secrets: ",
            ),
        ] {
            let says = says(makes);
            assert!(says.contains(with), "{with}: {says}");
        }

        // A folder of the person that the words name as the home, with files under names of Hive's, and
        // one that is empty.
        found.record = None;
        for name in ["vault/files/bank.age", ""] {
            found.layout.home = home
                .folder()
                .join(if name.is_empty() { "empty" } else { "mine" });
            fs::create_dir_all(&found.layout.home).expect("a folder");
            if !name.is_empty() {
                let file = found.layout.home.join(name);
                fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
                fs::write(file, "mine").expect("a file of the person");
            }
            found.database = made::holds_hive(&found.layout.home);
            let says = says_of(&found, false).expect("the folder is said");
            assert!(says.contains("holds no Hive"), "{says}");
            assert!(!says.contains("remove"), "{says}");
        }
        // Beside what is Hive's by its bytes lies the file of the person, for which no undo removes it.
        let mine = home.folder().join("mine");
        record::write(&mine, &Record::new(None, found.this.clone())).expect("it is written");
        found.layout.home = mine;
        found.database = made::holds_hive(&found.layout.home);
        assert!(made::shows_hive(&found.layout.home));
        let says = says_of(&found, false).expect("the folder is said");
        assert!(says.contains("holds no Hive"), "{says}");
    }

    /// A command that undo names after it came to its end repeats no `--gone`, since undo has just
    /// forgotten that record, and one named by a dry run does.
    #[test]
    fn the_command_after_undo_names_no_profile_that_undo_forgot() {
        let home = Home::new("setup-steps-gone").expect("a folder of the test");
        let mut found = kept_home(&home);
        found.gone = vec![home.folder().join("deleted")];
        fs::write(found.layout.home.join("notes.txt"), "mine").expect("a file of the person");
        for (this, dry_run, repeats) in [
            (found.this.clone(), false, false),
            (home.folder().join("download").join("hive"), false, false),
            (found.this.clone(), true, true),
        ] {
            found.this = this;
            let says = says_of(&found, dry_run).expect("the home is said");
            assert!(says.contains("--remove-home"), "{says}");
            assert_eq!(says.contains("--gone"), repeats, "{says}");
        }
    }

    /// In the shell of a session, setup that would start the daemon there is refused before any step, and
    /// the words name the harness and the ways that are left. One that starts none there is not: with the
    /// start at logon, beside a daemon that goes on, and undo.
    #[test]
    fn setup_in_a_session_is_refused_where_it_would_start_the_daemon_there() {
        let home = Home::new("setup-steps-session").expect("a folder of the test");
        let mut found = found(&home);
        (found.in_a_session, found.start_refused) = (Some(4242), true);
        found.serving = Serving::Not { before: false };
        let options = |no_logon, undo| Options {
            no_logon,
            undo,
            ..Options::default()
        };
        let says = |options: &Options, found: &Found| {
            refused(options, found).map(|refused| refused.to_string())
        };
        let said = says(&options(true, false), &found).expect("it is refused");
        assert!(said.contains("the process 4242"), "{said}");
        assert!(said.contains("Leave --no-logon out"), "{said}");
        assert!(
            said.contains("a terminal that no session started"),
            "{said}"
        );
        assert_eq!(says(&options(false, false), &found), None, "by the entry");
        assert_eq!(says(&options(true, true), &found), None, "undo");
        found.logon = false;
        let said = says(&options(false, false), &found).expect("no entry can be made");
        assert!(!said.contains("--no-logon"), "{said}");
        assert!(
            said.contains("a terminal that no session started"),
            "{said}"
        );

        // The daemon of the installed program goes on, and one of another program is stopped first.
        (found.installed, found.this_is_installed) = (true, true);
        found.serving = Serving::Ours;
        assert_eq!(says(&options(true, false), &found), None, "one serves");
        found.this_is_installed = false;
        assert!(says(&options(true, false), &found).is_some(), "an update");
        found.logon = true;
        assert_eq!(says(&options(false, false), &found), None, "by the system");
        found.start_refused = false;
        assert_eq!(says(&options(true, false), &found), None, "its entry");
        found.start_refused = true;

        // With nobody at the desktop the entry brings no daemon back, and a first setup stops none.
        found.at_the_desktop = false;
        let said = says(&options(false, false), &found).expect("none would be left");
        assert!(!said.contains("--no-logon"), "{said}");
        assert!(said.contains("at the desktop alone"), "{said}");
        found.serving = Serving::Not { before: false };
        assert_eq!(says(&options(false, false), &found), None, "it waits");
        let said = says(&options(true, false), &found).expect("it is refused");
        assert!(!said.contains("Leave --no-logon out"), "{said}");
        found.in_a_session = None;
        found.serving = Serving::Ours;
        assert_eq!(says(&options(true, false), &found), None, "a terminal");
        assert_eq!(says(&options(false, false), &found), None, "a terminal");
    }

    /// What a step says where the home has no record: of a stop alone it says nothing of a start at logon.
    #[test]
    fn an_undo_without_a_record_says_how_things_are_after_each_step() {
        let home = Home::new("setup-steps-none").expect("a folder of the test");
        let found = found(&home);
        let mut plan = none_of(true);
        let says = |plan: &Plan, word: &str| {
            let step = Step::Child {
                program: found.this.clone(),
                words: words(&["daemon", word]),
            };
            none_to_take_back(&step, &Done::Nothing, &found.layout, plan).map(|(_, says)| says)
        };
        let stop = says(&plan, "stop").expect("the stop says it");
        assert!(
            !stop.contains("logon") && stop.contains("no daemon"),
            "{stop}"
        );
        let uninstall = says(&plan, "uninstall").expect("the uninstall says it");
        assert!(uninstall.contains("no start at logon"), "{uninstall}");
        plan.record = Some(Record::new(None, found.layout.program()));
        assert_eq!(says(&plan, "stop"), None, "the record says what there was");
    }

    /// The home is said once the program is gone. Where that one does not go, undo puts its record back
    /// into the home, and says nothing of a folder to remove.
    #[test]
    fn undo_says_the_way_to_the_home_once_the_program_is_gone() {
        let home = Home::new("setup-steps-order").expect("a folder of the test");
        let mut found = found(&home);
        let (layout, user) = (found.layout.clone(), home.folder().join("user"));
        for folder in [&layout.home, &layout.bin, &user] {
            fs::create_dir_all(folder).expect("a folder");
        }
        let program = layout.program();
        fs::write(&program, "a program").expect("a program");
        found.this = program.clone();
        found.installed = true;
        found.default_home = Some(user.join(".hive"));
        found.record = Some(Record::new(layout.prefix.clone(), program));
        let undo = Options {
            undo: true,
            ..Options::default()
        };
        for fail in [None, Some("remove_binary")] {
            record::write(&layout.home, found.record.as_ref().expect("a record"))
                .expect("it is written");
            let outcome = run(
                &plan(&undo, &found),
                &layout,
                &mut seen(&found, fail),
                &mut Vec::new(),
            );
            let last = outcome.steps.last().expect("a step");
            let folder = |ran: &Ran| ran.says.contains("remove that folder");
            assert_eq!(last.step, fail.unwrap_or("remove_home"), "{outcome:?}");
            assert_eq!(
                outcome.steps.iter().any(folder),
                fail.is_none(),
                "{outcome:?}"
            );
            assert_eq!(record::file(&layout.home).is_file(), fail.is_some());
        }
    }

    /// Where there is no record of setup, a dry run of undo does not say that one would go.
    #[test]
    fn a_dry_run_of_undo_removes_no_record_where_there_is_none() {
        let home = Home::new("setup-steps-dry-record").expect("a folder of the test");
        let mut found = found(&home);
        let undo = Options {
            undo: true,
            dry_run: true,
            ..Options::default()
        };
        for (record, state) in [
            (None, State::Skipped),
            (
                Some(Record::new(None, found.layout.program())),
                State::Planned,
            ),
        ] {
            found.record = record;
            let outcome = planned(&plan(&undo, &found), &found.layout, None);
            let record = outcome.steps.iter().find(|ran| ran.step == "record");
            let record = record.expect("the step of the record");
            assert_eq!(record.state, state, "{}", record.says);
            assert_eq!(
                record.says.contains("holds no record of setup"),
                state == State::Skipped,
                "{}",
                record.says
            );
        }
    }

    /// The words after the last step: the cockpit opens once the daemon runs, which is said only where
    /// none runs yet, and undo names nothing to run next.
    #[test]
    fn what_to_run_next_follows_the_daemon_and_is_not_said_after_undo() {
        let home = Home::new("setup-steps-after").expect("a folder of the test");
        let found = found(&home);
        for undo in [false, true] {
            let options = Options {
                undo,
                ..Options::default()
            };
            let outcome = Outcome {
                setup: FORMAT,
                undo,
                steps: Vec::new(),
                record: None,
            };
            for runs in [false, true] {
                let mut doer = seen(&found, None);
                doer.runs = runs;
                let says = all_last_words(&options, &outcome, &found, &doer).join("\n");
                assert_eq!(says.contains("Hive is set up. Next"), !undo, "{says}");
                assert_eq!(
                    says.contains("once the daemon runs"),
                    !undo && !runs,
                    "{says}"
                );
            }
        }
    }

    /// Setup over an installed Hive stops its daemon first. Whichever step fails before the daemon
    /// runs again, the daemon is started again, once, and the step that failed stays named.
    #[test]
    fn a_step_that_fails_after_the_daemon_was_stopped_starts_it_again() {
        for (fail, starts_again) in [
            ("stop_daemon", true),
            ("place_binary", true),
            ("add_path", true),
            ("logon", true),
            ("logon", false),
        ] {
            let home = Home::new("setup-steps-again").expect("a folder of the test");
            let mut found = found(&home);
            found.installed = true;
            let mut doer = seen(&found, Some(fail));
            doer.starts_again = starts_again;
            let mut output = Vec::new();
            let outcome = carry_out(&Options::default(), &found, &mut doer, &mut output)
                .expect("a process that is not elevated runs");
            assert!(!outcome.done(), "{fail}");
            let again = if starts_again {
                State::Done
            } else {
                State::Failed
            };
            assert_eq!(
                states(&outcome)[outcome.steps.len() - 2..],
                [(fail, State::Failed), ("start_again", again)],
                "the daemon starts again after the step that failed"
            );
            assert_eq!(
                doer.steps.last(),
                Some(&Step::StartAgain {
                    program: found.layout.program(),
                    by_logon: false,
                }),
                "{fail}: by the program in place"
            );
            let output = String::from_utf8(output).expect("text");
            assert!(
                !output.contains("the test fails it") && !output.contains("it does not start"),
                "{fail}: the command says a failure once, on the standard error: {output}"
            );
            assert_eq!(
                output.contains("a daemon of the home runs again"),
                starts_again,
                "{fail}: {output}"
            );
        }
    }

    /// A daemon of another program that setup stopped is started again through that program where the
    /// new one does not come up. Where that one does not either, the command says how to start one.
    #[test]
    fn a_new_daemon_that_does_not_come_up_leaves_the_one_before_or_a_line_that_starts_one() {
        let home = Home::new("setup-steps-before").expect("a folder of the test");
        let mut found = found(&home);
        let other = home.folder().join("elsewhere").join("hive");
        found.serving = Serving::Other(other.clone());
        let not = Serving::Not { before: true };
        for starts_through in [None, Some(other.clone())] {
            let comes_up = starts_through.is_some();
            let mut doer = seen(&found, Some("logon"));
            doer.starts_again = false;
            doer.starts_through = starts_through;
            let outcome = carry_out(&Options::default(), &found, &mut doer, &mut io::sink())
                .expect("a process that is not elevated runs");
            let last = if comes_up { State::Done } else { State::Failed };
            assert_eq!(
                states(&outcome)[outcome.steps.len() - 3..],
                [
                    ("logon", State::Failed),
                    ("start_again", State::Failed),
                    ("start_again", last)
                ]
            );
            let through = [&found.this, &other].map(|program| Step::StartAgain {
                program: program.clone(),
                by_logon: false,
            });
            assert_eq!(doer.steps[doer.steps.len() - 2..], through);
            assert_eq!(start_by_hand(&outcome, &found, &found.serving), None);
            let says = start_by_hand(&outcome, &found, &not).expect("no daemon runs");
            // The home stands before the command, so that what a person copies is the command.
            let start = harness::typed(&found.this, "daemon start");
            let (home, command) = says.split_once(" starts one: ").expect("the command");
            assert!(home.contains("HIVE_HOME set to it"), "{says}");
            assert_eq!(command, start);
            assert_eq!(says.lines().count(), 1, "{says}");
        }
        // Where no step had tried to start the new daemon, the one of before comes first, so that
        // nothing of the home changed. The second is asked only where the first starts none.
        for (fail, first) in [("place_binary", &other), ("logon", &found.this)] {
            let mut doer = seen(&found, Some(fail));
            let outcome = carry_out(&Options::default(), &found, &mut doer, &mut io::sink())
                .expect("a process that is not elevated runs");
            assert_eq!(states(&outcome).last(), Some(&("start_again", State::Done)));
            let asked = doer.steps.iter().filter_map(|step| match step {
                Step::StartAgain { program, .. } => Some(program),
                _ => None,
            });
            assert_eq!(asked.collect::<Vec<_>>(), [first], "{fail}");
        }
        // A daemon that the person stopped is named too, and one that never was is not.
        found.serving = not.clone();
        for (fail, now, told) in [
            ("place_binary", not.clone(), true),
            ("place_binary", Serving::Not { before: false }, false),
            ("logon", Serving::Not { before: false }, true),
            ("guard", not.clone(), false),
        ] {
            let mut doer = seen(&found, Some(fail));
            let outcome = carry_out(&Options::default(), &found, &mut doer, &mut io::sink())
                .expect("a process that is not elevated runs");
            let says = start_by_hand(&outcome, &found, &now);
            assert_eq!(says.is_some(), told, "{fail}: {now:?}");
        }
    }

    /// In the shell of a session a setup that sets up the start at logon starts the daemon again by it,
    /// through the program in place, and the record names it before, so that undo takes it out. One with
    /// `--no-logon` has the entry that stands, and asks as in a terminal. What is said names no command
    /// that is refused there without the place where it is typed.
    #[test]
    fn in_a_session_the_daemon_starts_again_by_the_start_at_logon() {
        for (no_logon, session) in [(false, true), (true, true), (false, false)] {
            let home = Home::new("setup-steps-again-logon").expect("a folder of the test");
            let mut found = found(&home);
            found.installed = true;
            found.in_a_session = session.then_some(4242);
            let options = Options {
                no_logon,
                ..Options::default()
            };
            let mut doer = seen(&found, Some("place_binary"));
            let mut output = Vec::new();
            let outcome = carry_out(&options, &found, &mut doer, &mut output)
                .expect("a process that is not elevated runs");
            let by_logon = session && !no_logon;
            let again = Step::StartAgain {
                program: found.layout.program(),
                by_logon,
            };
            assert_eq!(doer.steps.last(), Some(&again), "{no_logon} {session}");
            let word = if by_logon { "install" } else { "start" };
            let line = again.line(&found.layout, false);
            assert!(line.contains(&format!("daemon {word}")), "{line}");
            let logon = by_logon.then_some(LogonDone::Installed);
            let named = |record: &Option<Record>| record.as_ref().and_then(|record| record.logon);
            assert_eq!(named(doer.records.last().expect("a record")), logon);
            assert_eq!(named(&outcome.record), logon);
            let output = String::from_utf8(output).expect("text");
            assert_eq!(
                output.contains("started by the start at logon"),
                by_logon,
                "{output}"
            );
        }
    }

    /// In the shell of a session, a line that names `hive daemon start` says where it is typed.
    #[test]
    fn in_a_session_a_start_by_hand_is_one_in_another_terminal() {
        let home = Home::new("setup-steps-terminal").expect("a folder of the test");
        let mut found = found(&home);
        for session in [false, true] {
            found.in_a_session = session.then_some(4242);
            let mut doer = seen(&found, Some("logon"));
            let outcome = carry_out(&Options::default(), &found, &mut doer, &mut io::sink())
                .expect("a process that is not elevated runs");
            let not = Serving::Not { before: true };
            let by_hand = start_by_hand(&outcome, &found, &not).expect("no daemon runs");
            let plan = plan(&Options::default(), &found);
            let install = |step: &&Step| step.name() == "logon";
            let install = plan.steps.iter().find(install).expect("the step");
            let (_, waits) = told(install, &Done::AtTheDesktop, &found.layout, &plan);
            for says in [by_hand, waits] {
                assert!(says.contains("daemon start"), "{says}");
                assert_eq!(says.contains(IN_A_TERMINAL), session, "{says}");
            }
        }
    }

    /// Nothing is started that did not run before setup or runs again already, and undo starts
    /// nothing.
    #[test]
    fn a_failing_step_starts_no_daemon_that_did_not_run_or_that_runs_again() {
        let home = Home::new("setup-steps-not-again").expect("a folder of the test");
        let mut found = found(&home);
        found.installed = true;
        for (undo, fail, runs) in [
            (false, "add_path", false),
            (false, "harness", true),
            (false, "guard", true),
            (true, "remove_binary", true),
        ] {
            let mut doer = seen(&found, Some(fail));
            doer.runs = runs;
            let options = Options {
                undo,
                ..Options::default()
            };
            let outcome = carry_out(&options, &found, &mut doer, &mut io::sink())
                .expect("a process that is not elevated runs");
            assert_eq!(
                states(&outcome).last(),
                Some(&(fail, State::Failed)),
                "{outcome:?}"
            );
        }
    }

    #[test]
    fn the_step_of_the_path_says_done_only_where_a_start_file_was_written() {
        let home = Home::new("setup-steps-path").expect("a folder of the test");
        let layout = found(&home).layout;
        let step = Step::AddPath {
            folder: layout.bin.clone(),
        };
        let file = FileDone {
            file: home.folder().join(".profile"),
            made: false,
        };
        for (files, wrote, state, part) in [
            (vec![file.clone()], true, State::Done, ".profile: a shell"),
            (vec![file], false, State::Skipped, "nothing is written"),
            (Vec::new(), false, State::Skipped, "is not put on PATH"),
        ] {
            let done = Done::Path(Added {
                done: PathDone::Files { files },
                wrote,
            });
            let (is, says) = told(&step, &done, &layout, &none_of(false));
            assert_eq!(is, state, "{says}");
            assert!(says.contains(part), "{part}: {says}");
        }
    }

    #[test]
    fn undo_names_each_start_file_in_which_a_line_of_the_person_stands_between_the_marks() {
        let home = Home::new("setup-steps-kept").expect("a folder of the test");
        let layout = found(&home).layout;
        let step = Step::RemovePath {
            folder: layout.bin.clone(),
            done: PathDone::NotAsked,
        };
        let kept = vec![home.folder().join(".bashrc"), home.folder().join(".zshenv")];
        let names = format!("in {}, {}", kept[0].display(), kept[1].display());
        let (is, says) = told(&step, &Done::OffPath(kept), &layout, &none_of(true));
        assert_eq!(is, State::Done);
        assert!(says.contains(&names), "{says}");
        let (_, says) = told(&step, &Done::OffPath(Vec::new()), &layout, &none_of(true));
        assert!(!says.contains("the marks"), "{says}");
    }

    #[test]
    fn a_failing_step_stops_the_run_and_the_record_names_the_steps_that_ran() {
        let home = Home::new("setup-steps-fail").expect("a folder of the test");
        let found = found(&home);
        let mut doer = seen(&found, Some("logon"));
        let outcome = carry_out(&Options::default(), &found, &mut doer, &mut io::sink())
            .expect("a process that is not elevated runs");
        assert!(!outcome.done());
        assert_eq!(
            states(&outcome),
            [
                ("guard", State::Done),
                ("place_binary", State::Done),
                ("add_path", State::Done),
                ("logon", State::Failed),
            ],
            "the run stops at the step that failed"
        );
        assert!(
            outcome.steps[3].says.contains("the test fails it"),
            "the failure says why: {}",
            outcome.steps[3].says
        );
        let record = record::read(&found.layout.home)
            .expect("the record reads")
            .expect("the record is written");
        assert_eq!(
            record.made,
            std::slice::from_ref(&found.layout.bin),
            "the binary's step is in it"
        );
        assert!(
            matches!(record.path, PathDone::Files { .. }),
            "the path's step is in it"
        );
        assert_eq!(
            record.logon,
            Some(LogonDone::Installed),
            "a start that failed may leave the entry, which undo takes out"
        );
        assert_eq!(record.harness, HarnessDone::NotAsked);
        assert!(record.made_home, "setup made the home");
        assert_eq!(outcome.record, Some(record));
    }

    #[test]
    fn a_step_of_the_path_that_fails_leaves_a_record_of_what_it_wrote() {
        let home = Home::new("setup-steps-path-fail").expect("a folder of the test");
        let mut found = found(&home);
        let outcome = carry_out(
            &Options::default(),
            &found,
            &mut seen(&found, Some("add_path")),
            &mut io::sink(),
        )
        .expect("a process that is not elevated runs");
        let last = outcome.steps.last().expect("a step");
        assert_eq!(
            (last.step.as_str(), last.state),
            ("add_path", State::Failed)
        );
        let record = record::read(&found.layout.home)
            .expect("the record reads")
            .expect("the record is written");
        let PathDone::Files { files } = &record.path else {
            panic!("the record names the start file: {record:?}");
        };
        assert_eq!(files.len(), 1);
        assert_eq!(outcome.record.as_ref(), Some(&record));
        found.record = Some(record.clone());
        let undo = Options {
            undo: true,
            ..Options::default()
        };
        assert!(
            plan(&undo, &found)
                .steps
                .iter()
                .any(|step| matches!(step, Step::RemovePath { done, .. } if *done == record.path)),
            "undo takes the start file back"
        );
    }

    #[test]
    fn the_record_is_written_after_each_step() {
        let home = Home::new("setup-steps-record").expect("a folder of the test");
        let found = found(&home);
        let mut doer = seen(&found, None);
        let outcome = carry_out(&Options::default(), &found, &mut doer, &mut io::sink())
            .expect("a process that is not elevated runs");
        assert!(outcome.done(), "{outcome:?}");
        assert_eq!(doer.records[0], None, "nothing is written before the guard");
        let seen: Vec<_> = doer
            .records
            .iter()
            .skip(1)
            .map(|record| {
                let record = record
                    .as_ref()
                    .expect("a record is there as each step begins");
                (
                    record.made.len(),
                    record.path != PathDone::NotAsked,
                    record.logon,
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                (0, false, None),
                (1, false, None),
                (1, true, Some(LogonDone::Installed)),
                (1, true, Some(LogonDone::Installed)),
            ],
            "each step begins with the record of the steps before it, and the entry is noted before it is registered"
        );
        let record = record::read(&found.layout.home)
            .expect("it reads")
            .expect("it is there");
        assert_eq!(
            record.harness,
            HarnessDone::Claude {
                profiles: vec![home.folder().join("profile")]
            }
        );
        assert_eq!(outcome.record, Some(record));
    }

    #[test]
    fn an_elevated_process_is_refused_before_any_step() {
        let home = Home::new("setup-steps-elevated").expect("a folder of the test");
        let mut found = found(&home);
        found.elevated = true;
        for undo in [false, true] {
            let mut doer = seen(&found, None);
            let options = Options {
                undo,
                ..Options::default()
            };
            assert_eq!(
                carry_out(&options, &found, &mut doer, &mut io::sink()),
                Err(Refused::Elevated)
            );
            assert!(doer.steps.is_empty(), "no step runs");
        }
        assert!(
            !found.layout.home.exists(),
            "nothing is written, not even the record"
        );
    }

    /// An entry of the start at logon that this user may not change stops neither setup nor undo:
    /// every other step runs, the outcome is not done, and what is left is kept for the end.
    #[test]
    fn a_locked_entry_stops_neither_setup_nor_undo() {
        let home = Home::new("setup-steps-locked").expect("a folder of the test");
        let mut found = found(&home);
        let undo = Options {
            undo: true,
            ..Options::default()
        };
        for options in [Options::default(), undo] {
            let mut free = seen(&found, None);
            let mut says = Vec::new();
            let done = carry_out(&options, &found, &mut free, &mut says).expect("it runs");
            assert!(done.done(), "{done:?}");
            if options.undo {
                record::write(&found.layout.home, found.record.as_ref().expect("a record"))
                    .expect("the record is there again");
            }
            let mut doer = Seen {
                locked: true,
                ..seen(&found, None)
            };
            let mut says = Vec::new();
            let outcome = carry_out(&options, &found, &mut doer, &mut says).expect("it runs");
            assert_eq!(doer.steps, free.steps, "every step runs");
            assert!(!outcome.done(), "{outcome:?}");
            let left: Vec<_> = outcome
                .steps
                .iter()
                .filter(|ran| ran.state != State::Done && ran.state != State::Skipped)
                .map(|ran| (ran.step.as_str(), ran.state))
                .collect();
            assert_eq!(left, [("logon", State::Left)]);
            if options.undo {
                // The program goes after the record.
                let kept = doer.records.iter().rev().find_map(Option::as_ref);
                assert_eq!(
                    kept.and_then(|record| record.logon),
                    Some(LogonDone::Installed),
                    "a record that undo keeps names the entry that is left"
                );
            }
            assert!(
                !String::from_utf8_lossy(&says).contains("the way out"),
                "the end says it once"
            );
            if !options.undo {
                assert_eq!(
                    outcome.record.as_ref().and_then(|record| record.logon),
                    Some(LogonDone::Installed),
                    "undo asks for the entry that stands"
                );
                found.record = outcome.record;
                found.installed = true;
            }
        }
        assert_eq!(record::read(&found.layout.home).expect("it reads"), None);
        // The second undo, over no record, names the entry again.
        found.record = None;
        found.installed = false;
        let mut doer = Seen {
            locked: true,
            ..seen(&found, None)
        };
        let again = Options {
            undo: true,
            ..Options::default()
        };
        let outcome = carry_out(&again, &found, &mut doer, &mut io::sink()).expect("it runs");
        assert!(
            outcome
                .steps
                .iter()
                .any(|ran| ran.step == "logon" && ran.state == State::Left),
            "{outcome:?}"
        );
    }

    #[test]
    fn only_an_install_or_uninstall_that_did_all_else_is_no_failure() {
        for word in ["install", "uninstall"] {
            let own = format!("the way out\nhive daemon {word}: {REST_DONE}\n");
            assert_eq!(locked(&words(&["daemon", word]), &own), Some("the way out"));
            assert_eq!(locked(&words(&["daemon", "stop"]), &own), None);
            assert_eq!(locked(&words(&["setup", "claude"]), &own), None);
            let failed = format!("{own}hive daemon {word}: it did not start");
            assert_eq!(locked(&words(&["daemon", word]), &failed), None);
            assert_eq!(locked(&words(&["daemon", word]), "the way out"), None);
            // The end of a child of these words is no failure of the run.
            let ran = std::process::Output {
                #[cfg(unix)]
                status: std::os::unix::process::ExitStatusExt::from_raw(1 << 8),
                #[cfg(windows)]
                status: std::os::windows::process::ExitStatusExt::from_raw(1),
                stdout: Vec::new(),
                stderr: own.into_bytes(),
            };
            let mut says = Vec::new();
            assert_eq!(
                ended(&ran, &words(&["daemon", word]), &mut says).expect("the rest is done"),
                Done::Locked("the way out".to_owned())
            );
            assert!(says.is_empty(), "the command says it at the end, once");
        }
    }

    #[test]
    fn undo_takes_the_record_back_and_removes_it() {
        let home = Home::new("setup-steps-undo").expect("a folder of the test");
        let mut found = found(&home);
        let mut doer = seen(&found, None);
        let setup =
            carry_out(&Options::default(), &found, &mut doer, &mut io::sink()).expect("setup runs");
        found.record = setup.record;
        found.installed = true;
        let mut doer = seen(&found, Some("remove_binary"));
        let undo = Options {
            undo: true,
            ..Options::default()
        };
        let stopped = carry_out(&undo, &found, &mut doer, &mut io::sink()).expect("undo runs");
        assert!(!stopped.done());
        let left = record::read(&found.layout.home)
            .expect("it reads")
            .expect("the record of what is left stays");
        let before = found.record.as_ref().expect("the record of setup");
        assert_eq!(
            left,
            Record {
                harness: HarnessDone::NotAsked,
                logon: None,
                path: PathDone::NotAsked,
                made: left.made.clone(),
                ..before.clone()
            },
            "it is the one of setup, and no new one"
        );
        assert_eq!(
            left.harness,
            HarnessDone::NotAsked,
            "the profile is taken back"
        );
        assert_eq!(left.logon, None, "the start at logon is taken back");
        assert_eq!(left.path, PathDone::NotAsked, "the path is taken back");
        assert_eq!(
            left.made,
            std::slice::from_ref(&found.layout.bin),
            "the binary is not"
        );
        found.record = Some(left);
        let mut doer = seen(&found, None);
        let outcome = carry_out(&undo, &found, &mut doer, &mut io::sink()).expect("undo runs");
        assert!(outcome.done(), "{outcome:?}");
        assert_eq!(outcome.record, None);
        assert_eq!(
            record::read(&found.layout.home).expect("it reads"),
            None,
            "the record is removed"
        );
        assert!(found.layout.home.is_dir(), "the home is kept");
        assert!(!found.layout.home.join(record::FOLDER).exists());
    }

    /// Over SSH on Windows, with no session at the desktop, the entry stands and starts nothing: setup
    /// says so and ends well, sets no hooks that need the ids of a home whose daemon never ran, and
    /// starts a daemon again that it had stopped.
    #[test]
    fn an_entry_that_waits_for_the_desktop_is_no_failure() {
        for upgrade in [false, true] {
            let home = Home::new("setup-steps-desktop").expect("a folder of the test");
            let mut found = found(&home);
            found.installed = upgrade;
            let mut doer = seen(&found, None);
            doer.waits = true;
            let outcome = carry_out(&Options::default(), &found, &mut doer, &mut io::sink())
                .expect("setup runs");
            assert!(outcome.done(), "{outcome:?}");
            let of = |name: &str| outcome.steps.iter().find(|ran| ran.step == name);
            let logon = of("logon").expect("the step of the start at logon");
            assert!(logon.says.contains("your next logon there"), "{logon:?}");
            let hooks = of("harness").expect("the step of the hooks");
            assert_eq!(hooks.state, State::Skipped, "{hooks:?}");
            assert_eq!(of("start_again").is_some(), upgrade, "{outcome:?}");
            let record = outcome.record.expect("a record");
            assert_eq!(record.logon, Some(LogonDone::Installed));
        }
    }

    /// A record that does not write is said as itself, by its file, and not as the step before which
    /// it was to be written.
    #[test]
    fn a_record_that_does_not_write_is_named_by_its_file() {
        let home = Home::new("setup-steps-unwritten").expect("a folder of the test");
        let found = found(&home);
        // A folder in the place of the file, which no system lets a file take.
        let file = record::file(&found.layout.home);
        fs::create_dir_all(file.join("held")).expect("a folder in its place");
        let mut doer = seen(&found, None);
        doer.reads = false;
        let outcome = carry_out(&Options::default(), &found, &mut doer, &mut io::sink())
            .expect("a process that is not elevated runs");
        let last = outcome.steps.last().expect("a step");
        assert_eq!((last.step.as_str(), last.state), ("record", State::Failed));
        assert!(
            last.says.contains(&file.display().to_string()),
            "{}",
            last.says
        );
    }

    /// The program goes last of all: whichever part of undo fails before it, it is there to run undo
    /// again, and the record says what is left.
    #[test]
    fn undo_that_fails_keeps_the_program_and_the_record() {
        for fail in ["harness", "logon", "remove_path", "remove_home"] {
            let home = Home::new("setup-steps-program-last").expect("a folder of the test");
            let mut found = found(&home);
            let mut doer = seen(&found, None);
            let setup = carry_out(&Options::default(), &found, &mut doer, &mut io::sink())
                .expect("setup runs");
            found.record = setup.record;
            found.installed = true;
            let undo = Options {
                undo: true,
                remove_home: true,
                ..Options::default()
            };
            let plan = plan(&undo, &found);
            if !plan.steps.iter().any(|step| step.name() == fail) {
                panic!("undo has no step {fail}: {:?}", plan.steps);
            }
            let mut doer = seen(&found, Some(fail));
            let outcome = carry_out(&undo, &found, &mut doer, &mut io::sink()).expect("undo runs");
            assert!(!outcome.done(), "{fail}");
            assert!(
                !doer
                    .steps
                    .iter()
                    .any(|step| matches!(step, Step::RemoveBinary { .. })),
                "{fail}: the program stays"
            );
            assert!(
                record::read(&found.layout.home)
                    .expect("it reads")
                    .is_some(),
                "{fail}: the record stays"
            );
        }
    }

    /// Hooks of another home that are set while undo runs, after its first look: the look right before
    /// the program goes finds them, keeps the program, and puts the record back.
    #[test]
    fn hooks_that_are_set_while_undo_runs_keep_the_program_and_bring_the_record_back() {
        let home = Home::new("setup-steps-meanwhile").expect("a folder of the test");
        let mut found = found(&home);
        let mut doer = seen(&found, None);
        let setup =
            carry_out(&Options::default(), &found, &mut doer, &mut io::sink()).expect("setup runs");
        found.record = setup.record;
        found.installed = true;
        let program = found.layout.program();
        fs::create_dir_all(program.parent().expect("a folder")).expect("the folder of the program");
        fs::write(&program, "").expect("the program");
        let profile = home.folder().join("profile");
        found.looked = vec![profile.clone()];
        let other = home.folder().join("other");
        fs::create_dir_all(&other).expect("the other home");
        let hook = serde_json::json!({
            "type": "command",
            "command": found.layout.program(),
            "args": ["hook", "claude-code", "--home", other],
        });
        let settings = serde_json::json!({"hooks": {"Stop": [{"hooks": [hook]}]}});
        let undo = Options {
            undo: true,
            ..Options::default()
        };
        for meanwhile in [false, true] {
            let mut doer = seen(&found, None);
            if meanwhile {
                record::write(&found.layout.home, found.record.as_ref().expect("a record"))
                    .expect("the record of a later setup");
                doer.meanwhile = Some((profile.join("settings.json"), settings.to_string()));
            }
            let outcome = carry_out(&undo, &found, &mut doer, &mut io::sink()).expect("undo runs");
            assert!(outcome.done(), "{:?}", outcome.steps);
            let removes = |step: &Step| matches!(step, Step::RemoveBinary { .. });
            assert_eq!(doer.steps.iter().any(removes), !meanwhile);
            let record = record::read(&found.layout.home).expect("the record reads");
            let made = record.as_ref().map(|record| record.made.clone());
            let looked = record.map(|record| record.looked_at);
            assert_eq!(looked, meanwhile.then(|| vec![profile.clone()]));
            // It is the record of setup, and no new one, which would know of nothing that setup made.
            assert_eq!(made, meanwhile.then(|| vec![found.layout.bin.clone()]));
        }
    }

    /// A program lies in a home however the two are spelled: in another case on Windows, or through
    /// a link.
    #[test]
    fn a_program_lies_in_a_home_however_it_is_spelled() {
        let test = Home::new("setup-steps-lies").expect("a folder of the test");
        let home = test.folder().join("home");
        let program = home.join("bin").join("hive");
        fs::create_dir_all(home.join("bin")).expect("the folders");
        fs::write(&program, "").expect("the program");
        #[cfg(windows)]
        let other = PathBuf::from(home.display().to_string().to_uppercase());
        #[cfg(unix)]
        let other = {
            let link = test.folder().join("link");
            std::os::unix::fs::symlink(&home, &link).expect("a link");
            link
        };
        assert!(lies_in(&program, &home));
        assert_eq!(
            within(&program, &other),
            Some(other.join("bin").join("hive"))
        );
        assert!(!lies_in(&program, &test.folder().join("another")));
    }

    #[test]
    fn undo_removes_only_a_home_that_holds_hive() {
        let home = Home::new("setup-steps-holds").expect("a folder of the test");
        let mut found = found(&home);
        found.home_exists = true;
        fs::create_dir_all(&found.layout.home).expect("a folder is made");
        fs::write(found.layout.home.join("notes.txt"), "kept").expect("a file is written");
        let undo = Options {
            undo: true,
            remove_home: true,
            ..Options::default()
        };
        let removes = |plan: &Plan| {
            plan.steps
                .iter()
                .any(|step| matches!(step, Step::RemoveHome { .. }))
        };
        let plan = plan(&undo, &found);
        assert!(!removes(&plan), "a folder with neither database nor record");
        assert!(
            plan.steps.iter().any(|step| matches!(
                step,
                Step::Skip { step: "remove_binary", says } if says.contains("no program is installed")
            )),
            "undo without a record and without a program removes no program: {:?}",
            plan.steps
        );
        found.installed = true;
        assert!(
            super::plan(&undo, &found)
                .steps
                .iter()
                .any(|step| matches!(step, Step::RemoveBinary { .. })),
            "a program that is there is removed"
        );
        found.installed = false;
        assert!(
            plan.steps.iter().any(|step| matches!(
                step,
                Step::Skip { step: "remove_home", says } if says.contains("holds no Hive")
            )),
            "{:?}",
            plan.steps
        );
        let mut doer = seen(&found, None);
        let outcome = carry_out(&undo, &found, &mut doer, &mut io::sink()).expect("undo runs");
        assert!(outcome.done(), "{outcome:?}");
        assert!(
            !doer
                .steps
                .iter()
                .any(|step| matches!(step, Step::RemoveHome { .. })),
            "no step removes the folder"
        );
        assert_eq!(
            fs::read_to_string(found.layout.home.join("notes.txt")).expect("the file stays"),
            "kept"
        );

        found.database = true;
        assert!(
            removes(&super::plan(&undo, &found)),
            "a home with the database"
        );
        found.database = false;
        let setup = carry_out(
            &Options::default(),
            &found,
            &mut seen(&found, None),
            &mut io::sink(),
        )
        .expect("setup runs");
        found.record = setup.record;
        assert!(removes(&super::plan(&undo, &found)), "a home with a record");
    }

    #[test]
    fn the_folders_that_setup_makes_are_named_outermost_first() {
        let home = Home::new("setup-steps-missing").expect("a folder of the test");
        let prefix = home.folder().join("prefix");
        let layout = Layout::under(System::Linux, &prefix, None).expect("a full path");
        assert_eq!(
            missing(&layout, None, &[]),
            [prefix.clone(), prefix.join("bin"), prefix.join("home")]
        );
        fs::create_dir_all(prefix.join("home")).expect("the home is made");
        assert_eq!(missing(&layout, None, &[]), [prefix.join("bin")]);
        // The lock of setup made the home and the prefix above it.
        let made = [prefix.clone(), layout.home.clone()];
        assert_eq!(
            missing(&layout, None, &made),
            [prefix.clone(), prefix.join("bin"), layout.home.clone()]
        );
        let mut found = found(&home);
        found.layout = layout;
        found.missing = vec![prefix.clone(), prefix.join("bin")];
        let mut doer = seen(&found, None);
        let outcome = carry_out(&Options::default(), &found, &mut doer, &mut io::sink())
            .expect("a process that is not elevated runs");
        assert_eq!(
            outcome.record.expect("a record").made,
            [prefix.clone(), prefix.join("bin")],
            "the record names each folder once, the outermost first"
        );
    }

    /// The removal of a home in which no program lies.
    fn remove_home(home: &Path, user: Option<&Path>) -> io::Result<Taken> {
        super::remove_home(home, user, Path::new(""))
    }

    /// The dry run of undo says of a home that may not go what the run would say.
    #[test]
    fn a_dry_run_says_that_the_users_folder_does_not_go() {
        let home = Home::new("setup-steps-dry-user").expect("a folder of the test");
        let mut found = found(&home);
        found.database = true;
        fs::create_dir_all(&found.layout.home).expect("the home is made");
        let undo = Options {
            undo: true,
            remove_home: true,
            ..Options::default()
        };
        let plan = plan(&undo, &found);
        let of = |user: &Path| {
            let outcome = planned(&plan, &found.layout, Some(user));
            let goes = outcome.steps.iter().find(|ran| ran.step == "remove_home");
            let goes = goes.expect("the step of the home").clone();
            (goes.state, goes.says, outcome.done())
        };
        let (state, says, done) = of(&found.layout.home);
        assert_eq!((state, done), (State::Failed, false));
        assert!(says.contains("is a root, the user's folder"), "{says}");
        let other = home.folder().join("user");
        fs::create_dir_all(&other).expect("a user's folder");
        let (state, _, done) = of(&other);
        assert_eq!((state, done), (State::Planned, true));
    }

    /// Setup is refused in a folder that is no home and holds names of Hive's, and undo is not.
    #[test]
    fn a_folder_with_names_of_hives_that_is_no_home_is_refused_before_any_step() {
        let home = Home::new("setup-steps-strangers").expect("a folder of the test");
        let mut found = found(&home);
        found.unproven.strangers = vec!["open.html".into()];
        let mut doer = seen(&found, None);
        let refused = carry_out(&Options::default(), &found, &mut doer, &mut io::sink())
            .expect_err("setup is refused");
        assert!(
            refused.to_string().contains("holds an entry under names"),
            "{refused}"
        );
        assert_eq!(doer.steps, [], "no step ran");
        let undo = Options {
            undo: true,
            ..Options::default()
        };
        assert_eq!(super::refused(&undo, &found), None);
    }

    /// What a first start of a daemon writes into its home until the proof of it stands and after, by
    /// the code of the daemon, with `point` after each write.
    fn first_start(home: &Path, point: &mut dyn FnMut()) {
        use crate::daemon::{ids, logs, starting};
        let mut log = logs::Rotating::open(home, logs::Rotation::DAEMON).expect("the log opens");
        point();
        log.write_all(b"2030-01-01T00:00:00.000Z hive daemon: it starts\n")
            .expect("a line");
        point();
        let _held = HomeLock::take(home).expect("the lock of the home");
        point();
        // A kill takes no word back.
        std::mem::forget(starting::Starting::begin(home));
        point();
        let made = || {
            hive_core::clock::draw(
                &hive_core::clock::SimulatedClock::new(hive_core::time::Timestamp::MIN),
                &hive_core::clock::SeededEntropy::new(8),
            )
            .map_err(io::Error::other)
        };
        ids::kept(home, made).expect("the ids");
        point();
        for moment in guard::moments::all() {
            guard::moments::put(home, &moment);
            point();
        }
    }

    /// A doer that writes into the home what the steps write there, and ends the run at one of the
    /// points between the writes, as a kill does.
    struct Killed {
        home: PathBuf,
        user: PathBuf,
        points: usize,
        ends_at: usize,
    }

    impl Killed {
        fn point(&mut self) {
            if self.points == self.ends_at {
                // An end of the run, which no hook of a panic says.
                std::panic::resume_unwind(Box::new(()));
            }
            self.points += 1;
        }
    }

    impl Doer for Killed {
        fn daemon_runs(&self) -> bool {
            false
        }

        fn step(&mut self, step: &Step, _: &mut dyn Write, _: &mut Note<'_>) -> io::Result<Done> {
            self.point();
            let home = self.home.clone();
            let done = match step {
                Step::Guard => {
                    assert_eq!(guard::judge(&home), Guarded::Pass);
                    Done::Nothing
                }
                Step::PlaceBinary { .. } => Done::Placed(Placed::Written { made: Vec::new() }),
                Step::Child { words, .. } if starts(words) => {
                    first_start(&home, &mut || self.point());
                    Done::Nothing
                }
                Step::Child { words, .. } if words.first().is_some_and(|word| word == "setup") => {
                    let kept = home.join("setup/claude/0123456789abcdef");
                    fs::create_dir_all(&kept)?;
                    fs::write(kept.join("record.json"), "{}")?;
                    Done::Nothing
                }
                Step::RemoveHome { program, .. } => {
                    Done::Home(super::remove_home(&home, Some(&self.user), program)?)
                }
                Step::AddPath { .. } => Done::Path(Added {
                    done: PathDone::WasThere,
                    wrote: false,
                }),
                _ => Done::Nothing,
            };
            self.point();
            Ok(done)
        }
    }

    /// Wherever a first setup ends by a kill, between any two of its steps and of the writes of the
    /// first start in it, the next setup goes through in the home that is left, and so does the
    /// next undo, which takes it away. The same holds for a first start by hand, which has no
    /// record. What a kill inside one write leaves is held by the tests of [`made`].
    #[test]
    fn wherever_a_first_setup_ends_the_next_setup_and_the_next_undo_go_through() {
        let undo = Options {
            undo: true,
            remove_home: true,
            ..Options::default()
        };
        let mut ends = 0;
        for by_hand in [false, true] {
            for ends_at in 0.. {
                let mut ended = false;
                for next in [
                    &[Options::default(), undo.clone()][..],
                    std::slice::from_ref(&undo),
                ] {
                    let test = Home::new("setup-steps-killed").expect("a folder of the test");
                    let look = || {
                        let mut found = found(&test);
                        let home = &found.layout.home;
                        found.home_exists = home.is_dir();
                        found.database = made::holds_hive(home);
                        found.unproven = made::unproven(home);
                        found.record = record::read(home).expect("the record reads");
                        found
                    };
                    let user = test.folder().join("user");
                    fs::create_dir_all(&user).expect("a user's folder");
                    let home = look().layout.home;
                    let doer = |ends_at| Killed {
                        home: home.clone(),
                        user: user.clone(),
                        points: 0,
                        ends_at,
                    };
                    ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        let mut doer = doer(ends_at);
                        if by_hand {
                            first_start(&home, &mut || doer.point());
                        } else {
                            carry_out(&Options::default(), &look(), &mut doer, &mut io::sink())
                                .expect("setup runs");
                        }
                    }))
                    .is_err();
                    for options in next {
                        let ran =
                            carry_out(options, &look(), &mut doer(usize::MAX), &mut io::sink())
                                .unwrap_or_else(|refused| {
                                    panic!("by hand {by_hand}, ended at {ends_at}: {refused}")
                                });
                        assert!(ran.done(), "by hand {by_hand}, ended at {ends_at}: {ran:?}");
                    }
                    assert!(!home.exists(), "by hand {by_hand}, ended at {ends_at}");
                }
                if !ended {
                    break;
                }
                ends += 1;
            }
        }
        assert!(ends >= 39, "{ends} ends");
    }

    /// The record goes last, with the home: where the removal of the home fails, the next undo has
    /// the record, and with it the folders that setup made.
    #[test]
    fn a_home_that_does_not_go_keeps_its_record_for_the_next_undo() {
        let home = Home::new("setup-steps-record-last").expect("a folder of the test");
        let mut found = found(&home);
        let record = Record::new(None, found.layout.program());
        record::write(&found.layout.home, &record).expect("the record is written");
        found.record = Some(record.clone());
        let undo = Options {
            undo: true,
            remove_home: true,
            ..Options::default()
        };
        let mut doer = seen(&found, Some("remove_home"));
        let outcome = carry_out(&undo, &found, &mut doer, &mut io::sink()).expect("undo runs");
        assert!(!outcome.done(), "{outcome:?}");
        assert_eq!(
            record::read(&found.layout.home).expect("it reads"),
            Some(record),
            "the record stays"
        );
        let says = |outcome: &Outcome| {
            let ran = outcome.steps.iter().find(|ran| ran.step == "record");
            ran.expect("the step of the record").says.clone()
        };
        assert!(says(&outcome).ends_with("goes with the home, last of all"));

        let user = home.folder().join("user");
        fs::create_dir_all(&user).expect("a user's folder");
        let mut real = AtLogon {
            real: Real {
                home: found.layout.home.clone(),
                user: Some(user.clone()),
                this: found.this.clone(),
            },
            folder: user,
        };
        let plan = plan(&undo, &found);
        let takes = |step: &&Step| matches!(step, Step::RemoveHome { .. });
        let home_goes = plan.steps.iter().find(takes).expect("a step");
        let done = real
            .step(home_goes, &mut io::sink(), &mut |_| Ok(()))
            .expect("it goes");
        assert_eq!(done, Done::Home(Taken::default()));
        assert!(!found.layout.home.exists());
    }

    #[test]
    fn the_home_that_is_the_users_folder_is_never_removed() {
        let home = Home::new("setup-steps-home").expect("a folder of the test");
        let user = home.folder().join("user");
        fs::create_dir_all(&user).expect("a folder is made");
        assert!(remove_home(&user, Some(&user)).is_err());
        assert!(
            remove_home(home.folder(), Some(&user)).is_err(),
            "a folder above it"
        );
        assert!(user.is_dir());
        let hive = user.join(".hive");
        fs::create_dir_all(hive.join("logs")).expect("a home is made");
        assert!(
            remove_home(&hive, None).is_err(),
            "a user's folder that is not known"
        );
        assert!(
            remove_home(&hive, Some(&home.folder().join("nobody"))).is_err(),
            "a user's folder that does not resolve"
        );
        assert!(hive.is_dir());
        remove_home(&hive, Some(&user)).expect("a home in the user's folder is removed");
        assert!(!hive.exists());
        remove_home(&hive, None).expect("a home that is not there removes nothing");
    }

    #[test]
    fn the_users_folder_named_with_dots_is_never_removed() {
        let home = Home::new("setup-steps-home-dots").expect("a folder of the test");
        let user = home.folder().join("user");
        fs::create_dir_all(user.join(".hive")).expect("a folder is made");
        let dots = user.join(".hive").join("..");
        assert!(
            remove_home(&dots, Some(&user)).is_err(),
            "the user's folder"
        );
        assert!(
            remove_home(&dots.join(".."), Some(&user)).is_err(),
            "a folder above it"
        );
        assert!(
            remove_home(&user, Some(&dots)).is_err(),
            "the user's folder named with dots"
        );
        assert!(user.join(".hive").is_dir());
    }

    #[cfg(windows)]
    #[test]
    fn the_users_folder_named_in_another_case_is_never_removed() {
        let home = Home::new("setup-steps-home-case").expect("a folder of the test");
        let user = home.folder().join("user");
        fs::create_dir_all(user.join(".hive")).expect("a folder is made");
        assert!(
            remove_home(&home.folder().join("USER"), Some(&user)).is_err(),
            "the user's folder"
        );
        assert!(
            remove_home(&user, Some(&home.folder().join("USER"))).is_err(),
            "the user's folder, named in another case"
        );
        assert!(user.join(".hive").is_dir());
    }

    /// The doer of the program, but for the children: the start at logon writes its entry into
    /// `folder`, making the folders, and takes it out again, as `hive daemon install` and
    /// `hive daemon uninstall` do on Linux; no other child is started.
    struct AtLogon {
        real: Real,
        folder: PathBuf,
    }

    impl Doer for AtLogon {
        fn daemon_runs(&self) -> bool {
            self.real.daemon_runs()
        }

        fn step(
            &mut self,
            step: &Step,
            output: &mut dyn Write,
            note: &mut Note<'_>,
        ) -> io::Result<Done> {
            let entry = self.folder.join("hive-daemon.service");
            match step {
                Step::Child { words, .. } if words[..] == ["daemon", "install"] => {
                    fs::create_dir_all(&self.folder)?;
                    fs::write(&entry, "[Unit]\n")?;
                    Ok(Done::Nothing)
                }
                Step::Child { words, .. } if words[..] == ["daemon", "uninstall"] => {
                    fs::remove_file(&entry)?;
                    Ok(Done::Nothing)
                }
                Step::Child { .. } => Ok(Done::Nothing),
                _ => self.real.step(step, output, note),
            }
        }
    }

    /// Setup and undo in a user's folder of the test, with the folder of the configuration there
    /// before setup or not, `there`: undo leaves the folders of the user as setup found them.
    fn setup_and_undo_with_the_start_at_logon(there: bool) {
        let home = Home::new("setup-steps-logon").expect("a folder of the test");
        let user = home.folder().join("user");
        let config = user.join(".config");
        fs::create_dir_all(&user).expect("the user's folder");
        if there {
            fs::create_dir_all(&config).expect("a folder of the configuration");
            fs::write(config.join("kept"), "of another program").expect("a file of it");
        }
        let source = home.folder().join("download").join("hive");
        fs::create_dir_all(source.parent().expect("a folder")).expect("the download");
        fs::write(&source, "a program").expect("the program");
        let layout =
            Layout::under(System::Linux, &home.folder().join("prefix"), None).expect("a full path");
        let folder = super::super::session::logon_folder(System::Linux, &|_| None, Some(&user))
            .expect("Linux has a folder of the start at logon");
        assert_eq!(folder, config.join("systemd").join("user"));
        let mut found = Found {
            this: source.clone(),
            installed: false,
            this_is_installed: false,
            logon: true,
            elevated: false,
            home_exists: false,
            database: false,
            unproven: Unproven::default(),
            missing: missing(&layout, Some(&folder), &[]),
            record: None,
            profiles: Vec::new(),
            recorded: Vec::new(),
            standing: Vec::new(),
            no_limit: Vec::new(),
            unnamed: Vec::new(),
            away: Vec::new(),
            gone: Vec::new(),
            wrong: Vec::new(),
            serving: Serving::Not { before: false },
            in_a_session: None,
            start_refused: false,
            at_the_desktop: true,
            first: None,
            past: Vec::new(),
            entry: None,
            stale: Vec::new(),
            lines_kept: Vec::new(),
            looked: Vec::new(),
            default_home: None,
            path: PathDone::NotAsked,
            layout: layout.clone(),
        };
        let mut doer = AtLogon {
            real: Real {
                home: layout.home.clone(),
                user: Some(user.clone()),
                this: source,
            },
            folder: folder.clone(),
        };
        let quiet = Options {
            no_path: true,
            no_harness: true,
            ..Options::default()
        };
        let set = carry_out(&quiet, &found, &mut doer, &mut io::sink()).expect("setup runs");
        assert!(set.done(), "{set:?}");
        assert!(folder.join("hive-daemon.service").is_file(), "the entry");
        let record = record::read(&layout.home)
            .expect("the record reads")
            .expect("a record");
        assert!(record.made.contains(&folder), "{:?}", record.made);
        assert_eq!(
            record.made.contains(&config),
            !there,
            "a folder that was there before setup is not setup's: {:?}",
            record.made
        );
        found.installed = true;
        found.home_exists = true;
        found.missing = Vec::new();
        found.record = Some(record);
        let undo = Options {
            undo: true,
            remove_home: true,
            ..quiet
        };
        let undone = carry_out(&undo, &found, &mut doer, &mut io::sink()).expect("undo runs");
        assert!(undone.done(), "{undone:?}");
        assert!(
            !config.join("systemd").exists(),
            "the folders of the entry go"
        );
        assert_eq!(config.is_dir(), there, "the folder of the configuration");
        if there {
            assert!(config.join("kept").is_file(), "the file of another program");
        }
        assert!(user.is_dir(), "the user's folder stays");
        assert!(
            !home.folder().join("prefix").exists(),
            "the folders of the binary go"
        );
    }

    #[test]
    fn undo_removes_the_folders_that_the_start_at_logon_made() {
        setup_and_undo_with_the_start_at_logon(false);
    }

    #[test]
    fn undo_keeps_a_folder_of_the_user_that_was_there_before_setup() {
        setup_and_undo_with_the_start_at_logon(true);
    }
}
