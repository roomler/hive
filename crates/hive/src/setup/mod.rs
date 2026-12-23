//! `hive setup`: puts Hive in place for one user, with no rights of an administrator, and
//! `hive setup --undo` takes it out again.
//!
//! ```text
//! hive setup [--prefix <folder>] [--home <folder>] [--config-dir <folder>]...
//!            [--no-path] [--no-logon] [--no-harness] [--json] [--dry-run]
//! hive setup --undo [the same words] [--gone <folder>]... [--remove-home]
//! hive setup claude ...        the hooks and the status line of Claude Code alone (block B12)
//! ```
//!
//! Setup does four parts, in this order, and undo takes them back in the other order ([`steps`]):
//!
//! 1. **The binary** ([`binary`]). The program that runs setup writes its own bytes into a new
//!    file in the folder of the binary ([`layout`]) and moves it onto its name, so a download's
//!    marks (`Zone.Identifier` on Windows, `com.apple.quarantine` on macOS) stay on the download.
//!    A binary that is there already is moved aside first, since Windows lets a running program be
//!    renamed and not replaced.
//! 2. **The path** ([`path`]). The folder of the binary joins the user's path: on Windows the
//!    value `Path` of `HKCU\Environment`, with the notice that the system sends its windows; on
//!    macOS and Linux one marked block in each start file of a shell that the user has, which puts
//!    the folder before the others where `PATH` does not hold it.
//! 3. **The start at logon**. The installed binary runs `hive daemon install` (block B14), which
//!    registers the entry of the home and starts the daemon. With `--no-logon`, or in a session
//!    that reaches no start at logon of the system ([`session`]), it runs `hive daemon start`
//!    instead, and setup says so: the daemon makes the node of the home at its first start, which
//!    the next part needs.
//! 4. **The harness**. The installed binary runs `hive setup claude` (block B12) for each profile
//!    that `--config-dir` names, or for the one of the environment. No other code of Hive writes
//!    a file of Claude Code's configuration. A profile whose settings hold Hive's entries for this
//!    binary already is left as it is, and one whose folder is not there is passed over and named,
//!    since Claude Code makes it at its first run ([`harness`]).
//!
//! Every part that ran is written in the record of the home ([`record`]), which undo and
//! `hive doctor` read. Setup and undo start no shell and no script: the programs that they start
//! are the installed binary itself and, through it, the tools of the system that block B14 names,
//! and on Windows the copy that removes the binary and the system's `net.exe`, which holds the
//! handle that removes the copy (`remove`).
//! Nothing is written outside the user's own folders, the user's own keys of the registry and the
//! user's own entries of the system's start at logon.
//!
//! **An elevated process is refused** ([`session`]). Run as root, as SYSTEM or with the elevated
//! token of an administrator, setup and undo change nothing and end with 1, before any step: the
//! binary, the path, the entry and the profiles would be of another user, or of rights that the
//! user cannot change.
//!
//! **A newer database refuses an older binary** ([`guard`]). Before the binary is put in place,
//! setup reads the version of the schema of the home's database; where a newer Hive wrote it,
//! setup changes nothing and ends with 1, with the message of the store.
//!
//! **An upgrade** is setup again with a newer binary: the daemon of the home is stopped through
//! the binary that is installed, the binary is replaced, and `hive daemon install` starts the new
//! one. The database, the settings and the records of the home stay as they are.
//!
//! **Under a prefix** (`--prefix <folder>`), the folder of the binary is `<folder>/bin` and the
//! home is `<folder>/home`, or the folder of `--home`. The selftest of block B25 runs setup so,
//! with `--home`, `--config-dir`, `--no-path`, `--no-logon` and `--json`, and undoes it with the
//! same words. `--json` prints what each step did (`steps::Outcome`).
//!
//! **Undo** keeps the home, with its database and logs, unless `--remove-home` is given, and says
//! where it is. With it, nothing that setup or the daemon wrote is left, and what Hive did not make
//! stays ([`made`]). On Windows, undo run from
//! the installed binary removes that binary after it has ended (`remove`).
//!
//! **A folder that is not there.** Where that of a profile that Hive set up is not there, nobody knows
//! what its hooks run, so undo keeps the binary and ends with 1. `--config-dir` cleans one that was
//! renamed at its new place, and `--gone` says of a folder that no profile stands there any more. The
//! binary goes only where each was cleaned or is said to be gone; what is said holds for that run.
//!
//! The calls into blocks that are built beside this one go through [`joins`], one line each.
//!
//! The modules named `claude` and `toolbelt` are folders that `plan/owners.toml` gives to blocks
//! B12 and B41. Their lines stay.

pub mod claude;
pub mod toolbelt;

pub mod alone;
pub mod binary;
pub mod command;
pub mod guard;
pub mod harness;
pub mod joins;
pub mod layout;
pub mod made;
pub mod past;
pub mod path;
pub mod record;
#[cfg(windows)]
pub mod registry;
#[cfg(windows)]
pub mod remove;
pub mod serving;
pub mod session;
pub(crate) mod shell;
pub mod steps;
