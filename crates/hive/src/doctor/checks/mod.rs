//! The table of the checks, in the order that they run and print.
//!
//! A check is a function of what is given ([`Given`]) and of the findings of the checks before
//! it, so a check that needs another (the roundtrip needs the daemon) says `skip` where that one
//! failed, and names it ([`needs`]). No check changes anything. Each check catches what it calls:
//! a check that cannot learn what it asks is a `fail` or a `warn` that says why, or a `skip` where
//! this build or this system cannot tell, never a panic and never the end of the doctor. [`run`]
//! holds that last rule as well: a check that panics all the same is a `fail` that says so, and
//! the checks after it run.
//!
//! | Module | Checks |
//! |---|---|
//! | [`install`] | `binary`, `marks`, `logon` |
//! | [`store`] | `home`, `database`, `bodies` |
//! | [`spool`] | `spool` |
//! | [`vault`] | `vault` |
//! | [`daemon`] | `daemon`, `web`, `harness.claude-code.roundtrip` |
//! | [`harness`] | `harness.claude-code.version`, `harness.claude-code.hooks` |
//! | [`super::leftover`] | `harness.claude-code.leftover` |
//! | [`import`] | `import` |
//! | [`system`] | `clock`, `long_paths`, `proxy`, `trust` |
//!
//! | Check | Needs |
//! |---|---|
//! | `database`, `bodies`, `spool`, `vault`, `import` | `home` |
//! | `web` | `daemon` |
//! | `harness.claude-code.roundtrip` | `daemon`, `database` |

pub mod daemon;
pub mod harness;
pub mod import;
pub mod install;
pub mod spool;
pub mod store;
pub mod system;
pub mod vault;

use std::fs;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};

use hive_core::place::System;

use super::leftover::leftover;
use super::machine::Machine;
use super::report::{Check, Id, Report, State};
use crate::setup::layout::{Layout, NoLayout};
use crate::setup::record::Record;

/// What the checks are given.
pub struct Given<'a> {
    /// The machine.
    pub machine: &'a dyn Machine,
    /// The home that the command line found.
    pub home: PathBuf,
    /// The record of setup in the home, where there is one that reads.
    pub record: Option<Record>,
    /// Why the record of setup in the home does not read, where one is there that does not.
    pub record_unread: Option<String>,
    /// The profiles of the harness: those of `--config-dir`, else those of the record, else the
    /// one of the environment. Empty where the person passed `--no-harness` to setup and the
    /// profile of the environment holds no entry of Hive's.
    pub profiles: Vec<PathBuf>,
    /// The other profiles that a session may run under, which the person did not ask Hive for: the
    /// one that the environment names, and the one of the user's folder where it is there. Empty
    /// where `--config-dir` or `--no-harness` says which count.
    pub beside: Vec<PathBuf>,
    /// The version of this build.
    pub hive: &'static str,
    /// When this build was made, as the release sets it at build time, where it did.
    pub built_at: Option<&'static str>,
}

impl Given<'_> {
    /// The installed program: the program of the record, or else the one of the user's layout.
    pub fn program(&self) -> Result<PathBuf, NoLayout> {
        if let Some(record) = &self.record {
            return Ok(record.program.clone());
        }
        let machine = self.machine;
        let user = machine.user();
        Layout::of_user(
            machine.system(),
            &|name| machine.var(name),
            user.as_deref(),
            &self.home,
        )
        .map(|layout| layout.program())
    }
}

/// A check: what it is given and the findings before it, to its finding.
pub type Run = fn(&Given<'_>, &[Check]) -> Check;

/// The table, in order.
pub const TABLE: [(Id, Run); 19] = [
    (Id::Binary, install::binary),
    (Id::Marks, install::marks),
    (Id::Home, store::home),
    (Id::Database, store::database),
    (Id::Bodies, store::bodies),
    (Id::Spool, spool::spool),
    (Id::Vault, vault::vault),
    (Id::Daemon, daemon::daemon),
    (Id::Logon, install::logon),
    (Id::Web, daemon::web),
    (Id::Harness, harness::harness),
    (Id::Hooks, harness::hooks),
    (Id::Roundtrip, daemon::roundtrip),
    (Id::Leftover, |given, _| leftover(Id::Leftover, given)),
    (Id::Import, import::import),
    (Id::Clock, system::clock),
    (Id::LongPaths, system::long_paths),
    (Id::Proxy, system::proxy),
    (Id::Trust, system::trust),
];

/// What [`run_told`] tells while the checks run.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Step<'a> {
    /// This check begins and takes longer than some seconds, for this reason.
    Slow(Id, String),
    /// This check ended.
    Done(&'a Check),
}

/// Runs the checks of the table, or those of `only` where it names any, and makes the report.
pub fn run(given: &Given<'_>, only: &[Id]) -> Report {
    run_told(given, only, &mut |_| ())
}

/// Runs the checks as [`run`] does, and tells each one as it ends, and one that takes long before it begins.
pub fn run_told(given: &Given<'_>, only: &[Id], tell: &mut dyn FnMut(Step<'_>)) -> Report {
    run_table(given, only, &TABLE, tell)
}

/// Runs the checks of `table` as [`run_told`] runs those of [`TABLE`].
fn run_table(
    given: &Given<'_>,
    only: &[Id],
    table: &[(Id, Run)],
    tell: &mut dyn FnMut(Step<'_>),
) -> Report {
    let mut done: Vec<Check> = Vec::new();
    for &(id, check) in table {
        if only.is_empty() || only.contains(&id) {
            if let Some(why) = store::slow(given, &done, id, store::SLOW_FROM) {
                tell(Step::Slow(id, why));
            }
            let found = panic::catch_unwind(AssertUnwindSafe(|| check(given, &done)))
                .unwrap_or_else(|_| {
                    Check::fail(
                        id,
                        "the check stopped on a fault of this build",
                        "run hive doctor again, and report the fault with its output",
                    )
                });
            tell(Step::Done(&found));
            done.push(found);
        }
    }
    Report::of(given.hive, given.machine.system(), done)
}

/// The finding of the check `id` among those before, where it ran.
pub fn earlier(done: &[Check], id: Id) -> Option<&Check> {
    done.iter().find(|check| check.id == id)
}

/// The `skip` of the check `id` where the check `need` ran before it and failed, naming it. A
/// check that did not run, as under `--only`, is no reason to skip.
pub fn needs(done: &[Check], id: Id, need: Id) -> Option<Check> {
    earlier(done, need)
        .filter(|check| check.state == State::Fail)
        .map(|_| Check::skip(id, format!("needs the check {need}, which failed")))
}

/// Whether a path is the file `file`: the same text (on Windows without regard to case, as its
/// file systems read a name), or the same file (`crate::setup::binary::same_file`), as a hard
/// link or another spelling of the path.
pub fn is_the(path: &Path, file: &Path) -> bool {
    let same_text = if cfg!(windows) {
        path.as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(&file.as_os_str().to_string_lossy())
    } else {
        path == file
    };
    same_text || crate::setup::binary::same_file(path, file)
}

/// The endings that Windows tries after a name on the path where `PATHEXT` is not set.
pub const PATHEXT: &str = ".COM;.EXE;.BAT;.CMD";

/// The first program of the name `name` on the path of the machine: in the order of the
/// folders of `PATH`, and on Windows with each ending of `PATHEXT` in its order, the first
/// file that is there and, on the systems that have file modes, may be run.
pub fn on_path(machine: &dyn Machine, name: &str) -> Option<PathBuf> {
    let path = machine.var("PATH")?;
    let endings: Vec<String> = if machine.system() == System::Windows {
        machine
            .var("PATHEXT")
            .map_or_else(
                || PATHEXT.to_owned(),
                |text| text.to_string_lossy().into_owned(),
            )
            .split(';')
            .filter(|ending| !ending.is_empty())
            .map(str::to_owned)
            .collect()
    } else {
        vec![String::new()]
    };
    std::env::split_paths(&path)
        .filter(|folder| !folder.as_os_str().is_empty())
        .find_map(|folder| {
            endings
                .iter()
                .map(|ending| folder.join(format!("{name}{ending}")))
                .find(|file| runnable(file))
        })
}

/// Whether a file is there and may be run.
pub fn runnable(file: &Path) -> bool {
    let Ok(metadata) = fs::metadata(file) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        metadata.is_file()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doctor::testing::Fake;

    /// A check of a table of the test that fails.
    fn home_fails(_: &Given<'_>, _: &[Check]) -> Check {
        Check::fail(Id::Home, "the home is not there", "run hive setup")
    }

    /// A check of a table of the test that needs the one before.
    fn database_needs_home(_: &Given<'_>, done: &[Check]) -> Check {
        needs(done, Id::Database, Id::Home)
            .unwrap_or_else(|| Check::pass(Id::Database, "the database reads"))
    }

    /// A check of a table of the test with a fault of its own.
    fn bodies_panics(_: &Given<'_>, _: &[Check]) -> Check {
        panic!("a fault of a check of the test")
    }

    #[test]
    fn a_check_whose_need_failed_skips_and_names_it() {
        let folder = std::env::temp_dir();
        let machine = Fake::in_folder(&folder);
        let given = machine.given(&folder);
        let table: [(Id, Run); 2] = [(Id::Home, home_fails), (Id::Database, database_needs_home)];
        let mut told = Vec::new();
        let report = run_table(&given, &[], &table, &mut |step| match step {
            Step::Done(check) => told.push(check.clone()),
            Step::Slow(..) => panic!("nothing here takes long: {step:?}"),
        });
        assert_eq!(told, report.checks, "each check is told, in its order");
        let database = &report.checks[1];
        assert_eq!(database.state, State::Skip, "{database:?}");
        assert!(
            database.says.contains("home"),
            "the skip names the check it needs: {}",
            database.says
        );
        let alone = run_table(&given, &[Id::Database], &table, &mut |_| ());
        assert_eq!(
            alone.checks,
            vec![Check::pass(Id::Database, "the database reads")],
            "a need that did not run, under --only, is no reason to skip"
        );
        let warned = [Check::warn(Id::Daemon, "another build", "restart it")];
        assert_eq!(
            needs(&warned, Id::Web, Id::Daemon),
            None,
            "a need that warned is met"
        );
    }

    thread_local! {
        /// What the text holds as the second check of the test below runs.
        static SAID: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    /// A check of a table of the test that says what was told before it ran.
    fn says_what_was_told(_: &Given<'_>, _: &[Check]) -> Check {
        let told = SAID.with_borrow(|said| said.join(", "));
        Check::pass(Id::Database, told)
    }

    /// A check is told as it ends and not with the others at the end, and one that takes long before it begins.
    #[test]
    fn a_check_is_told_before_the_next_one_begins() {
        let home = hive_testkit::runner::home::Home::new("doctor-told").expect("a home");
        let machine = Fake::in_folder(home.folder());
        let given = machine.given(home.folder());
        let database = fs::File::create(home.folder().join(hive_store::sqlite::FILE));
        let database = database.expect("a file in the place of the database");
        database.set_len(store::SLOW_FROM).expect("its length");
        let table: [(Id, Run); 2] = [
            (Id::Binary, |_, _| Check::pass(Id::Binary, "it is there")),
            (Id::Database, says_what_was_told),
        ];
        let report = run_table(&given, &[], &table, &mut |step| {
            let word = match step {
                Step::Slow(id, _) => format!("{id} takes long"),
                Step::Done(check) => format!("{} ended", check.id),
            };
            SAID.with_borrow_mut(|said| said.push(word));
        });
        assert_eq!(report.checks[1].says, "binary ended, database takes long");
    }

    #[test]
    fn a_check_that_panics_is_a_fail_and_the_checks_after_it_run() {
        let folder = std::env::temp_dir();
        let machine = Fake::in_folder(&folder);
        let given = machine.given(&folder);
        let table: [(Id, Run); 2] = [
            (Id::Bodies, bodies_panics),
            (Id::Database, database_needs_home),
        ];
        let report = run_table(&given, &[], &table, &mut |_| ());
        assert_eq!(report.checks[0].state, State::Fail, "{report:?}");
        assert_eq!(report.checks[0].id, Id::Bodies);
        assert_eq!(report.checks[1].state, State::Pass, "{report:?}");
        assert!(!report.green);
    }

    #[test]
    fn the_table_holds_each_check_once_in_the_order_of_the_ids() {
        let ids: Vec<Id> = TABLE.iter().map(|(id, _)| *id).collect();
        assert_eq!(
            ids,
            Id::ALL.to_vec(),
            "every check has its line in the table, once, in the order of the ids"
        );
    }
}
