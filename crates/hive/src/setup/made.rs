//! What Hive makes in a home, as a list of names, and the removal of that and of nothing else, for
//! `hive setup --undo --remove-home`.
//!
//! A home may be a folder that held files of the person before Hive came, and a person writes files
//! of their own into it. So undo takes away what [`HOME`] names, entry by entry, and then the
//! folder where it is empty. What else lies there stays, and undo says so ([`Taken::said`]).
//!
//! **The list** is made from the constants of the code that makes each name. Where that code keeps
//! a name to itself, the name stands here, and the tests hold the list to what a daemon and the
//! commands leave in a home. A part of Hive that makes a new name in the home adds it here.
//!
//! **What proves a home** is read from its files and not from their names ([`holds_hive`]): the
//! database says by its application id that it is Hive's, and `ids.json` reads as the ids of a home.
//! One that does not is the person's, stays with the files beside it, and makes no folder a home.
//! The other names prove nothing, so setup takes no folder that holds something under one of them
//! and is no home of Hive ([`unproven`]). Whatever bears such a name in a home came after Hive.
//!
//! **What Hive left without a proof** is no stranger. A home that a person deleted comes back with the
//! next hook, and a setup, a first start or an undo that is killed may leave files before the proof
//! stands or after it went. Each file that can come about so is told by its bytes ([`told`]): setup goes
//! on in such a folder, and undo takes it away.
//!
//! **What a person writes is theirs**, and stays: the definitions, which Hive reads and never
//! writes, as `rules.toml`, `prices.toml`, `accounts.toml`, `jobs.toml`, `inbox.toml`,
//! `export.toml`, `vault.toml`, and the folders of roles, projects and landscapes; and a copy that `hive db backup`
//! wrote where the person said. So do the results of the check of the nodes, `nodes-check`, which a
//! tool of the repository writes, and what a harness itself wrote in the folder of a session.
//!
//! **Each entry is looked at as itself.** A link or a junction of a name of the list is removed as
//! a link, and what it leads to stays; undo says which they were. A folder of the list is gone
//! through by a list of its own, so a file of the person in `logs` stays, and `logs` with it. A
//! folder where the list has a file, or the other way round, is not Hive's. A home that is itself a
//! link is one that the person made: what Hive made goes from the folder that it leads to, and the
//! link and that folder stay.
//!
//! **The order of the list is the order of the removal**, and what proves that the folder is a
//! home of Hive goes last: the database, the ids, and at the very end the record of setup, which
//! also says what undo has still to take back. What the home keeps of the profiles goes before them,
//! as nothing in it says whose it is, and the journal of the database goes after the database where it
//! alone says whose that is. So a removal that ends halfway is found by the next
//! undo, and gone on with. An entry that the system does not let go holds up no other, but the ids
//! and the record, or the database where it is the one proof, which then stay.
//!
//! **No daemon runs in it.** The removal holds the lock of the home from before its first entry to
//! its end, and takes nothing where another process holds it. So a daemon that started since undo
//! stopped the one before keeps its home, and one that starts meanwhile ends at the lock. The lock
//! file goes while it is held.
//!
//! **What it does not hold against** is a change by another process between the look at an entry
//! and its removal, such as a folder of Hive's that is changed for a link in that instant: the
//! system removes by paths. Whoever can do that may write in the home, and so remove what is there.

use std::borrow::Cow;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use hive_api::contract::door::API_FILE;
use hive_claude::launch::env::ANTHROPIC_FOLDER;
use hive_claude::render::{connectors_file, connectors_folder};
use hive_core::name::JobName;
use hive_store::{blobs, sqlite};
use hive_vault::folder::Folder;

use super::claude::files::BESIDE;
use super::joins::HomeLock;
use super::{binary, guard, record};
use crate::cli::hook::DROPPED;
use crate::cli::out::text::printable;
use crate::cli::statusline::HARNESS;
use crate::cli::{open, tui::remember};
use crate::daemon::launched::{keeper, part};
use crate::daemon::launching::off;
use crate::daemon::lock::NotTaken;
use crate::daemon::logs::Rotation;
use crate::daemon::{
    ends, export, hook_key, ids, install, kept, lock, logs, readings, spool, starting, taken, watch,
};
use crate::{import, rules, vault};
use told::Told;

/// One name of the list, or the names of one form, with what lies under it.
struct Made {
    name: Name,
    what: What,
}

/// How a name is told.
enum Name {
    /// This name.
    Is(&'static str),
    /// This name, and the one of the file beside it, `<name>.new`, from which it is moved into its
    /// place.
    Written(&'static str),
    /// Each name of a form.
    Form(fn(&str) -> bool),
}

/// What Hive makes under a name.
enum What {
    File,
    /// A file that is known by what it holds, also where nothing proves the home ([`told`]).
    Told(Told),
    /// A folder, which holds what this list names.
    Folder(&'static [Made]),
    /// A folder of any name, so that a file in its place has no name of Hive's.
    AnyFolder(&'static [Made]),
    /// The lock of the home, a file that says nothing while it is empty.
    Lock,
    /// The database, which is Hive's by its application id.
    Database,
    /// A file beside the database, which is Hive's where the database is.
    OfDatabase,
    /// The journal of write-ahead of the database, which alone says whose the database is where the
    /// store was never closed.
    Journal,
    /// The ids of the home, which are Hive's where they read as such.
    Ids,
    /// The record of setup.
    Record,
    /// A folder that comes again further down in the list, of which this goes before the proofs.
    Ahead(&'static [Made]),
}

const fn file(name: &'static str) -> Made {
    Made {
        name: Name::Is(name),
        what: What::File,
    }
}

const fn written(name: &'static str) -> Made {
    Made {
        name: Name::Written(name),
        what: What::File,
    }
}

const fn is_told(name: &'static str, told: Told) -> Made {
    Made {
        name: Name::Written(name),
        what: What::Told(told),
    }
}

const fn all_told(form: fn(&str) -> bool, told: Told) -> Made {
    Made {
        name: Name::Form(form),
        what: What::Told(told),
    }
}

const fn files(form: fn(&str) -> bool) -> Made {
    Made {
        name: Name::Form(form),
        what: What::File,
    }
}

const fn proof(name: &'static str, what: What) -> Made {
    Made {
        name: Name::Is(name),
        what,
    }
}

const fn folder(name: &'static str, holds: &'static [Made]) -> Made {
    Made {
        name: Name::Is(name),
        what: What::Folder(holds),
    }
}

const fn folders(form: fn(&str) -> bool, holds: &'static [Made]) -> Made {
    Made {
        name: Name::Form(form),
        what: What::Folder(holds),
    }
}

/// What Hive makes in a home, in the order in which it is removed (the module doc).
static HOME: &[Made] = &[
    // The daemon's own files.
    is_told(API_FILE, |_, bytes| {
        told::object(bytes, &["api", "port", "proof", "token"])
    }),
    is_told(kept::KEPT_FILE, |_, bytes| {
        told::object(bytes, &["port", "process", "started_at"])
    }),
    is_told(starting::STARTING_FILE, |_, bytes| {
        told::object(bytes, &["made", "process", "step"])
    }),
    is_told(off::OFF_FILE, |_, bytes| {
        told::object(bytes, &["again", "made", "process", "why"])
    }),
    is_told(hook_key::FILE, |_, bytes| {
        told::object(bytes, &["key", "port"])
    }),
    is_told(watch::WATCH_FILE, |_, bytes| {
        told::object(bytes, &["boot", "held", "version"])
    }),
    // The checkouts whose files the daemon reads, over a restart.
    is_told("checkouts.json", |_, bytes| {
        told::object(bytes, &["checkouts", "version"])
    }),
    // One that named none, set aside before the next is written.
    file("checkouts.json.broken"),
    // The commands of the sessions that Hive launched, as the daemon keeps them over a restart.
    written("commands.jsonl"),
    // The marks of the jobs that the person starts by hand, each empty and named as its job.
    folder(
        "jobs-started",
        &[all_told(
            |name| name.parse::<JobName>().is_ok(),
            |_, _| false,
        )],
    ),
    files(counts),
    // `<name of the task>.<part>.xml`, for as long as Windows registers the start at logon.
    files(|name| name.starts_with(install::NAME) && name.ends_with(".xml")),
    folder(
        logs::LOGS,
        &[
            // `daemon.log`, and `daemon.<n>.log` of the numbers that the daemon keeps.
            all_told(
                |name| {
                    name == logs::LOG_FILE
                        || within(name, "daemon.", ".log").is_some_and(|n| {
                            (1..=Rotation::DAEMON.kept).any(|kept| n == kept.to_string())
                        })
                },
                |_, bytes| told::log(bytes),
            ),
        ],
    ),
    // The inputs of the hooks, and what is kept of those taken.
    folder(
        spool::SPOOL,
        &[
            // The counts, by harness: of the inputs dropped, and of a spool of an earlier build.
            all_told(
                |name| {
                    unmoved(name)
                        .rsplit_once('.')
                        .is_some_and(|(stem, ending)| {
                            harness(stem) && [DROPPED, "count"].contains(&ending)
                        })
                },
                |_, bytes| told::counts(bytes),
            ),
            folders(harness, SPOOLED),
        ],
    ),
    folder(
        taken::TAKEN,
        &[
            all_told(|name| digits(unmoved(name)), |_, bytes| told::stamps(bytes)),
            // `<the stamp, of two parts>.<turn>.<agent>.end`.
            folder(
                ends::FOLDER,
                &[files(|name| {
                    ends(name, &["end"]) && name.split('.').count() == 5
                })],
            ),
        ],
    ),
    folder(
        readings::READINGS,
        &[folders(
            harness,
            &[all_told(
                |name| hex(unmoved(name), 32),
                |_, bytes| told::hash(bytes),
            )],
        )],
    ),
    folder(
        export::FOLDER,
        &[is_told(export::STATE, |_, bytes| {
            told::object(bytes, &["endpoint", "pending", "version"])
        })],
    ),
    folder(
        import::folders::FOLDER,
        // The folders to import of a harness, their lock, and the memory of its importer.
        &[
            is_told(HARNESS, |_, bytes| told::folders(bytes)),
            // The lock of that list, which says nothing: one that does is no lock of Hive's.
            all_told(
                |name| name.strip_prefix(HARNESS) == Some(".lock"),
                |_, _| false,
            ),
            all_told(
                |name| unmoved(name).strip_prefix(HARNESS) == Some(".memory"),
                |_, bytes| told::object(bytes, &["bindings", "handed", "marked"]),
            ),
        ],
    ),
    // The table of the rules, and the count of the asks that no rule answered in time.
    folder(
        rules::table::FOLDER,
        &[
            all_told(
                |name| unmoved(name) == "late.json",
                |_, bytes| told::object(bytes, &["days", "version"]),
            ),
            is_told(rules::table::FILE, |_, bytes| {
                told::object(bytes, &["closed", "format", "rules", "said", "version"])
            }),
        ],
    ),
    // The sessions that Hive launched.
    folder(
        part::LAUNCHING,
        &[files(|name| {
            within(unmoved(name), "", ".json").is_some_and(uuid)
        })],
    ),
    folder(part::SESSIONS, &[folders(uuid, SESSION)]),
    // What the commands keep.
    written(open::PAGE_FILE),
    // `tui.json`, and `tui.json.<process>.new` beside it.
    files(|name| {
        name.strip_prefix(remember::FILE)
            .is_some_and(|rest| rest.is_empty() || within(rest, ".", ".new").is_some_and(digits))
    }),
    file(hive_analyse::findings::rated::FILE),
    folder(
        vault::FOLDER,
        &[
            files(|name| {
                let is = |path: PathBuf| path.file_name() == Some(OsStr::new(whole(name)));
                let vault = Folder::at(PathBuf::new());
                is(vault.id_file())
                    || is(vault.book())
                    || is(vault.known())
                    || is(vault.file_key())
                    || is(vault.key_record())
                    || is(vault.lock_file())
            }),
            folders(
                |name| Folder::at(PathBuf::new()).grants() == Path::new(name),
                &[files(|name| ends(whole(name), &["json"]))],
            ),
            folders(
                |name| Folder::at(PathBuf::new()).files() == Path::new(name),
                &VALUES,
            ),
        ],
    ),
    // The bodies of the store, each by its hash: `sha256/<two digits>/<the others>`.
    folder(
        blobs::FOLDER,
        &[folder(
            "sha256",
            &[folders(
                |name| hex(name, 2),
                &[
                    all_told(|name| hex(name, 62), told::body),
                    files(|name| {
                        ends(name, &["part"]) && hex(name.split('.').next().unwrap_or(""), 64)
                    }),
                ],
            )],
        )],
    ),
    all_told(
        |name| within(name, ids::IDS_FILE, ".new") == Some(""),
        |_, bytes| told::object(bytes, &["node", "person", "unfiled"]),
    ),
    // What is kept of the profiles goes before the proofs, since nothing in it says whose it is.
    Made {
        name: Name::Is(record::FOLDER),
        what: What::Ahead(&[folder("claude", PROFILES)]),
    },
    // From here on, what proves that the folder is a home of Hive, with its lock.
    Made {
        name: Name::Form(|name| {
            of_the_database(name) && name != sqlite::FILE && !is_the_journal(name)
        }),
        what: What::OfDatabase,
    },
    Made {
        name: Name::Form(is_the_journal),
        what: What::Journal,
    },
    proof(sqlite::FILE, What::Database),
    proof(lock::LOCK_FILE, What::Lock),
    proof(ids::IDS_FILE, What::Ids),
    folder(
        record::FOLDER,
        &[
            folder("claude", PROFILES),
            all_told(record::is_beside, |_, bytes| {
                told::object(bytes, &["setup", "hive", "program"])
            }),
            proof(record::FILE, What::Record),
        ],
    ),
];

/// The folders that Hive makes straight in a home, by the names of the list, for the test of a part that has to know
/// each of them.
#[cfg(test)]
pub(crate) fn folders_of_a_home() -> std::collections::BTreeSet<&'static str> {
    let folders = HOME.iter().filter(|made| {
        matches!(
            made.what,
            What::Folder(_) | What::AnyFolder(_) | What::Ahead(_)
        )
    });
    let names = folders.map(|made| match made.name {
        Name::Is(name) | Name::Written(name) => name,
        Name::Form(_) => panic!("a folder straight in a home has one name"),
    });
    names.collect()
}

/// What is kept of the profiles that `hive setup claude` set up, each in a folder of its key.
static PROFILES: &[Made] = &[folders(
    |name| hex(name, hive_core::id::ProfileKey::DIGITS),
    &[files(|name| {
        [
            "record.json",
            "before.json",
            "after.json",
            "chained.json",
            "http.json",
        ]
        .contains(&name.strip_suffix(BESIDE).unwrap_or(name))
    })],
)];

/// What the spool holds of one harness: the appended file, the segments, the files of one hook of
/// an earlier build, what did not read, and the inputs of the sessions that wait for their folder.
static SPOOLED: &[Made] = &[
    all_told(
        |name| name == spool::OPEN || ends(unmoved(name), &[spool::SEGMENT]),
        |_, bytes| told::frames(bytes),
    ),
    all_told(
        |name| ends(unmoved(name), &[spool::ENDING]),
        |_, bytes| told::hook(bytes),
    ),
    folder(
        spool::UNREAD,
        &[
            all_told(
                |name| ends(unmoved(name), &[spool::SEGMENT, "torn"]),
                |_, bytes| told::frames(bytes),
            ),
            all_told(
                |name| ends(unmoved(name), &[spool::ENDING]),
                |_, bytes| told::hook(bytes),
            ),
        ],
    ),
    // `<session>.log` and `<session>.lost` (`daemon/waits.rs`).
    folder(
        "waits",
        &[
            all_told(
                |name| within(unmoved(name), "", ".log").is_some_and(uuid),
                |_, bytes| told::frames(bytes),
            ),
            all_told(
                |name| within(unmoved(name), "", ".lost").is_some_and(uuid),
                |_, bytes| told::loss(bytes),
            ),
        ],
    ),
];

/// What the folder of a launched session holds. The folder of its Anthropic profiles is made empty,
/// and what a harness wrote there is not Hive's.
static SESSION: &[Made] = &[
    written(part::KEPT),
    written(keeper::REACH),
    written(keeper::TREE),
    file(keeper::STREAM),
    file(keeper::ERRORS),
    // `<place>-<event>.json`.
    folder(
        part::PENDING,
        &[files(|name| {
            within(unmoved(name), "", ".json")
                .and_then(|name| name.split_once('-'))
                .is_some_and(|(place, event)| digits(place) && uuid(event))
        })],
    ),
    folders(
        |name| connectors_folder(Path::new("")) == Path::new(name),
        &[files(|name| {
            connectors_file(Path::new("")).file_name() == Some(OsStr::new(name))
        })],
    ),
    folder(ANTHROPIC_FOLDER, &[]),
];

/// The encrypted files of the vault, each in the folders that its handle names.
static VALUES: [Made; 2] = [
    files(|name| ends(whole(name), &["age"])),
    Made {
        name: Name::Form(|_| true),
        what: What::AnyFolder(&VALUES),
    },
];

/// Whether a name is that of the journal of write-ahead of the database.
fn is_the_journal(name: &str) -> bool {
    name.strip_suffix("-wal") == Some(sqlite::FILE)
}

/// Whether a name is one of the files of the store: the database, its journals, the lock of its
/// writer, the copies that stand before a migration, `hive.db.before-<version>-<change>`, also
/// the part of one, and what an opening that made a new file of a damaged one left: the damaged one,
/// `hive.db.damaged-<time>-lost-<events>`, and the parts `hive.db.anew` and `hive.db.anew.kept`.
fn of_the_database(name: &str) -> bool {
    let bare = ["-wal", "-shm", "-journal"]
        .iter()
        .find_map(|ending| name.strip_suffix(ending))
        .unwrap_or(name);
    let Some(rest) = bare.strip_prefix(sqlite::FILE) else {
        return false;
    };
    let before = |rest: &str| {
        let rest = rest.strip_suffix(".part").unwrap_or(rest);
        rest.strip_prefix(".before-")
            .and_then(|rest| rest.split_once('-'))
            .is_some_and(|(version, change)| digits(version) && digits(change))
    };
    let damaged = |rest: &str| {
        let of_a_time = |at: &str| {
            at.starts_with(|first: char| first.is_ascii_digit())
                && at
                    .chars()
                    .all(|one| one.is_ascii_digit() || "-TtZz".contains(one))
        };
        rest.strip_prefix(".damaged-")
            .and_then(|rest| rest.split_once("-lost-"))
            .is_some_and(|(at, lost)| of_a_time(at) && digits(lost))
    };
    let of_the_store = rest.is_empty() || name == sqlite::LOCK || before(rest);
    of_the_store || matches!(rest, ".anew" | ".anew.kept") || damaged(rest)
}

/// Whether a name of the store is that of a file that holds the log beside the database: of a copy before a migration, or of
/// a damaged one, or of a file beside one of them.
fn is_a_copy(name: &str) -> bool {
    name.strip_prefix(sqlite::FILE)
        .is_some_and(|rest| rest.starts_with(".before-") || rest.starts_with(".damaged-"))
}

/// `name` without the ending of a file beside its place.
fn unmoved(name: &str) -> &str {
    name.strip_suffix(".new").unwrap_or(name)
}

/// `name` without the ending of a file of the vault beside its place, `.<process>-<n>.new`.
fn whole(name: &str) -> &str {
    name.strip_suffix(".new")
        .and_then(|name| name.rsplit_once('.'))
        .filter(|(_, write)| {
            write
                .split_once('-')
                .is_some_and(|(process, n)| digits(process) && digits(n))
        })
        .map_or(name, |(name, _)| name)
}

/// What stands between a start and an end of `name`.
fn within<'a>(name: &'a str, start: &str, end: &str) -> Option<&'a str> {
    name.strip_prefix(start)?.strip_suffix(end)
}

/// Whether `name` is a text with one of these endings after a point.
fn ends(name: &str, endings: &[&str]) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(stem, ending)| !stem.is_empty() && endings.contains(&ending))
}

/// Whether `name` is that of the counts of coverage, `default_<build>_<n>_<process>.profraw`, which a
/// daemon built to measure coverage leaves in the folder in which it runs, the home. A Hive that a
/// person installs writes none, so in its home such a file is the person's. The name of the setting
/// is that of the tool that builds so, and no setting of the workspace declares it.
#[allow(unexpected_cfgs)]
fn counts(name: &str) -> bool {
    cfg!(coverage)
        && within(name, "default_", ".profraw").is_some_and(|name| name.split('_').all(digits))
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn hex(text: &str, length: usize) -> bool {
    text.len() == length && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn uuid(text: &str) -> bool {
    text.len() == 36 && uuid::Uuid::try_parse(text).is_ok()
}

/// Whether `name` may be that of a harness, which names a folder of the home.
fn harness(name: &str) -> bool {
    name.parse::<hive_core::name::HarnessName>().is_ok()
}

/// Whether `home` is a home of Hive: its database is one of Hive, or its ids read. A home with a
/// record of setup is one as well, which the plan knows from the record. Where none of them stands,
/// undo may still take what is there: where each file under a name of the list is Hive's by what it
/// holds ([`told`]), and where the folder holds nothing at all, or what is nothing to lose.
pub fn holds_hive(home: &Path) -> bool {
    shown_to_be_hives(home, Path::new(""), false)
}

/// Whether undo would still take from `home` ([`holds_hive`]) once it took the installed program
/// `program` and all that setup keeps in the home, its record among it.
pub fn holds_hive_without_setup(home: &Path, program: &Path) -> bool {
    shown_to_be_hives(home, program, true)
}

/// [`holds_hive`], of what is left once undo took what setup keeps, where it is `after` that.
fn shown_to_be_hives(home: &Path, program: &Path, after: bool) -> bool {
    if is_home(home) {
        return true;
    }
    let walk = Walk::of(home, program, None);
    let read = home.is_dir() && walk.failed.is_empty();
    let alone = walk.taken.stays.is_empty();
    let found = walk.unproven();
    let record = record::file(home);
    let mut strangers = found.strangers.iter();
    let stranger = strangers.any(|at| !(after && home.join(at) == record));
    let left = (found.left.iter()).any(|at| !(after && at.starts_with("setup")));
    read && !stranger && (alone || left)
}

/// Whether `home` is a home of Hive by what lies in it: its database is one of Hive, or its ids read.
pub fn is_home(home: &Path) -> bool {
    guard::is_of_hive(&home.join(sqlite::FILE)) || holds_ids(home)
}

fn holds_ids(home: &Path) -> bool {
    matches!(ids::read_ids(home), Ok(Some(_)))
}

fn is_empty_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|entry| entry.is_dir())
        && names(path).is_ok_and(|names| names.is_empty())
}

fn is_empty_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|entry| entry.is_file() && entry.len() == 0)
}

/// What stands in the folder `home` under names of the list where it is no home of Hive: what the
/// person or another program put there, and what is Hive's by its bytes.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Unproven {
    /// Files that Hive would write over, and that undo would take for its own. Setup refuses a
    /// folder that holds one. Empty folders, an empty lock and a database that holds nothing are
    /// nothing to lose.
    pub strangers: Vec<PathBuf>,
    /// What an earlier Hive left ([`told`]). Setup goes on in the folder, and the daemon takes the
    /// inputs that wait there.
    pub left: Vec<PathBuf>,
}

/// What the folder `home` holds under names of the list, or nothing where it is a home of Hive.
pub fn unproven(home: &Path) -> Unproven {
    if is_home(home) || matches!(record::read(home), Ok(Some(_))) {
        return Unproven::default();
    }
    Walk::of(home, Path::new(""), None).unproven()
}

/// What undo takes of a home, or what it would take.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Taken {
    /// What Hive did not make, and stays: the outermost of each, by its path in the home.
    pub stays: Vec<PathBuf>,
    /// The links that stand where Hive makes a file or a folder. Each goes as a link.
    pub links: Vec<PathBuf>,
    /// Whether the home is itself a link, which stays with the folder that it leads to.
    pub linked: bool,
    /// Whether the home is a place where a disk is mounted, whose empty folder the system keeps.
    pub mounted: bool,
    /// Whether the program of this layout still lies in the home, whose removal is another step's.
    pub program: bool,
}

/// The most entries that stay that are named.
const NAMED_MOST: usize = 5;

impl Taken {
    /// What it says of `home`, before or, where it is `done`, after.
    pub fn said(&self, home: &Path, done: bool) -> String {
        let home = home.display();
        let mut why = Vec::new();
        if !self.stays.is_empty() {
            let count = self.stays.len();
            why.push(format!(
                "it holds {count} {} that Hive did not make: {}",
                if count == 1 { "entry" } else { "entries" },
                first_of(&self.stays)
            ));
        }
        if self.linked {
            why.push("it is a link, which stays with the folder that it leads to".to_owned());
        }
        if self.mounted {
            why.push("a disk is mounted there, and the empty folder stays as its place".to_owned());
        }
        let mut says = match (done, why.is_empty()) {
            (false, true) => format!("remove the home {home}"),
            (false, false) => format!(
                "remove what Hive made in the home {home}, and keep the folder: {}",
                why.join("; ")
            ),
            (true, true) if self.program => format!(
                "what Hive made in the home {home} is removed, with its database and logs; the program in it goes last, and the folder with it where it is empty then"
            ),
            (true, true) => format!("the home {home} is removed, with its database and logs"),
            (true, false) => format!(
                "what Hive made in the home {home} is removed, with its database and logs, and the folder is kept: {}",
                why.join("; ")
            ),
        };
        if !self.links.is_empty() {
            says.push_str(&format!(
                "; what these links in it lead to stays: {}",
                listed(self.links.iter())
            ));
        }
        says
    }
}

/// The first few of `paths` in a line, and how many more there are.
pub fn first_of(paths: &[PathBuf]) -> String {
    let mut named = listed(paths.iter().take(NAMED_MOST));
    if paths.len() > NAMED_MOST {
        named.push_str(&format!(" and {} more", paths.len() - NAMED_MOST));
    }
    named
}

/// Paths in a line, each without a character that moves the cursor of a terminal.
fn listed<'a>(paths: impl Iterator<Item = &'a PathBuf>) -> String {
    paths
        .map(|path| printable(&path.to_string_lossy()).into_owned())
        .collect::<Vec<_>>()
        .join(", ")
}

/// What [`take`] would take of `home`, with nothing removed: the dry run says it. `program` is
/// the installed program.
pub fn look(home: &Path, program: &Path) -> Taken {
    Walk::of(home, program, None).taken()
}

/// What the folder of a home holds, for whoever would remove it by hand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Holds {
    /// What Hive made, and no more. A disk that is mounted at the folder is not seen on Linux and
    /// macOS, and what lies on it is judged as any other.
    Hives,
    /// Something else too, or what nothing proves to be Hive's though it has one of its names, or it
    /// leads elsewhere: a link in it, or itself one, as the place of a mounted disk is on Windows.
    More,
    /// Not known: a part of it did not read.
    Unread,
}

/// What `home` holds beside the installed program `program`, whose removal is another step's, as it
/// will be judged once undo took the record of setup away.
pub fn holds(home: &Path, program: &Path) -> Holds {
    let shown = holds_hive_without_setup(home, program);
    let walk = Walk::of(home, program, None);
    let unread = !walk.failed.is_empty();
    let looked = Taken {
        program: false,
        ..walk.taken()
    };
    if unread {
        Holds::Unread
    } else if looked == Taken::default() && shown {
        Holds::Hives
    } else {
        Holds::More
    }
}

/// Whether `home` holds the record of setup and nothing else, or nothing at all.
pub fn holds_the_record_alone(home: &Path) -> bool {
    let record = record::file(home);
    let holds = |folder: &Path, alone: &Path| {
        names(folder).is_ok_and(|names| names.iter().all(|name| folder.join(name) == alone))
    };
    let folder = record.parent().unwrap_or(home);
    holds(home, folder) && (!folder.exists() || holds(folder, &record))
}

/// Whether something in `home` shows that Hive made it: its database, its ids, the record of setup, or a
/// file that is Hive's by what it holds. An empty folder shows nothing.
pub fn shows_hive(home: &Path) -> bool {
    is_home(home)
        || matches!(record::read(home), Ok(Some(_)))
        || !Walk::of(home, Path::new(""), None)
            .unproven()
            .left
            .is_empty()
}

/// What a person would lose with `home`, each by the word for it: only what is there.
pub fn worth(home: &Path) -> Vec<&'static str> {
    let vault = Folder::at(vault::folder(home));
    let secrets =
        vault.book().exists() || names(&vault.files()).is_ok_and(|names| !names.is_empty());
    [
        (home.join(sqlite::FILE).exists(), "database"),
        (home.join(logs::LOGS).is_dir(), "logs"),
        (secrets, "vault of secrets"),
    ]
    .into_iter()
    .filter_map(|(there, word)| there.then_some(word))
    .collect()
}

/// Removes what Hive made in `home`, and then the folder where it is empty (the module doc). A
/// home that is not there is nothing to do. The error names what the system did not let go.
pub fn take(home: &Path, program: &Path) -> io::Result<Taken> {
    take_with(home, program, &|_| Ok(()))
}

/// How often the removal begins again where something wrote into the home meanwhile, as a hook does.
const TRIES: usize = 3;

/// [`take`], with `before` run before each removal, where a test refuses it or ends the run.
fn take_with(home: &Path, program: &Path, before: Before<'_>) -> io::Result<Taken> {
    // Once, since a home may be named through a folder of its own, which goes.
    let Ok(root) = fs::canonicalize(home) else {
        return Ok(Taken::default());
    };
    let mut links = Vec::new();
    for _ in 0..TRIES {
        if !root.is_dir() {
            break;
        }
        // Asked before the lock is taken, which makes its file, so that a refusal leaves none. One that
        // was made is not taken back: a daemon that starts may have it open, and would then hold a
        // lock that no other finds.
        no_stranger(&root)?;
        let held = held(&root)?;
        // And again, since a person may put a file there between the two looks. In that case alone, a
        // refusal leaves an empty lock file that this run made.
        no_stranger(&root)?;
        let mut walk = Walk::over(home, root.clone(), program, Some(before));
        links.append(&mut walk.taken.links);
        walk.taken.links.clone_from(&links);
        let left = walk.failed.len();
        if left > 0 {
            walk.failed.truncate(NAMED_MOST);
            return Err(io::Error::other(format!(
                "{left} of its files and folders did not go, and the next undo goes on with them: {}",
                walk.failed.join("; ")
            )));
        }
        if !walk.taken.stays.is_empty() || walk.taken.linked || walk.taken.program {
            return Ok(walk.taken());
        }
        // Let go here, since a disk that keeps a removed file until it is closed keeps the lock file
        // in the folder. A daemon that takes the folder now finds it empty and writes into it, and
        // the next look finds the daemon.
        drop(held);
        match before(&walk.root).and_then(|()| fs::remove_dir(&walk.root)) {
            // What came since is looked at in its turn.
            Err(error) if error.kind() == io::ErrorKind::DirectoryNotEmpty => {}
            // The place of a disk that is mounted there. On Windows such a place is a link.
            Err(error) if cfg!(unix) && error.kind() == io::ErrorKind::ResourceBusy => {
                walk.taken.mounted = true;
                return Ok(walk.taken());
            }
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                return Err(io::Error::new(
                    error.kind(),
                    format!(
                        "what Hive made in it is removed, with its database, its logs and the record of setup, but the empty folder did not go, and the next undo takes it: {error}"
                    ),
                ));
            }
            _ => return Ok(walk.taken()),
        }
    }
    if root.is_dir() {
        return Err(io::Error::other(
            "a program writes into it while it is removed, and what that wrote is left. End the program and run undo again",
        ));
    }
    Ok(Taken {
        links,
        ..Taken::default()
    })
}

/// Refuses a folder in which nothing proves the home, or does so any more, and in which something lies
/// under the names of Hive's that is not Hive's by its bytes.
fn no_stranger(root: &Path) -> io::Result<()> {
    let came = unproven(root).strangers;
    if came.is_empty() {
        return Ok(());
    }
    Err(io::Error::other(format!(
        "it holds what Hive did not write under names that Hive gives its own files, and nothing shows that it is a home of Hive, so no more of it is removed: {}. Move that to another place and run undo again",
        first_of(&came)
    )))
}

/// Holds the lock of the home for the removal, so that no daemon runs in it or starts. `None` is a
/// name that no daemon could take for its lock: a folder, or a link that leads nowhere.
fn held(home: &Path) -> io::Result<Option<HomeLock>> {
    let file = home.join(lock::LOCK_FILE);
    if fs::symlink_metadata(&file).is_ok_and(|entry| entry.is_dir() || entry.is_symlink())
        && !file.is_file()
    {
        return Ok(None);
    }
    match HomeLock::take(home) {
        Ok(lock) => Ok(Some(lock)),
        Err(NotTaken::Held(_)) => Err(io::Error::new(
            io::ErrorKind::ResourceBusy,
            "a daemon runs in it, which started after undo stopped the one before, so nothing in it is removed. Run undo again",
        )),
        Err(NotTaken::Io(error)) => Err(io::Error::new(
            error.kind(),
            format!(
                "its lock {} does not open, so nothing shows that no daemon runs in it, and nothing in it is removed: {error}",
                file.display()
            ),
        )),
    }
}

/// The names in a folder, in their order.
fn names(folder: &Path) -> io::Result<Vec<std::ffi::OsString>> {
    let mut names = fs::read_dir(folder)?
        .map(|entry| entry.map(|entry| entry.file_name()))
        .collect::<io::Result<Vec<_>>>()?;
    names.sort();
    Ok(names)
}

/// What runs before each removal, with its path.
type Before<'a> = &'a dyn Fn(&Path) -> io::Result<()>;

/// One way through a home by the list.
struct Walk<'a> {
    /// The home as it is named.
    home: &'a Path,
    /// The folder that it is, as the system resolves it: a home that is named through one of its
    /// own folders is found also once that folder is gone.
    root: PathBuf,
    /// The installed program, by its path in the home, where it lies there.
    program: Option<&'a Path>,
    /// What runs before each removal, or `None` where nothing is removed.
    removes: Option<Before<'a>>,
    /// Whether the database, and the ids, are Hive's by what they hold, and whether the journal
    /// alone says so of the database.
    database: bool,
    by_journal: bool,
    /// Whether the database holds nothing yet, so that it and its journals are nothing to lose.
    blank: bool,
    ids: bool,
    taken: Taken,
    /// What stands under a name of the list, but for the folders that the list goes into, empty
    /// folders and an empty lock, each with how its bytes tell whose it is, where they do.
    named: Vec<(PathBuf, Option<Told>)>,
    /// What the system refused, each with its path and why.
    failed: Vec<String>,
    /// Whether a proof of the home was left since something did not go.
    held: bool,
}

impl<'a> Walk<'a> {
    fn of(home: &'a Path, program: &'a Path, removes: Option<Before<'a>>) -> Self {
        let root = fs::canonicalize(home).unwrap_or_else(|_| home.to_owned());
        Self::over(home, root, program, removes)
    }

    fn over(home: &'a Path, root: PathBuf, program: &'a Path, removes: Option<Before<'a>>) -> Self {
        let database = root.join(sqlite::FILE);
        let blank = guard::holds_nothing(&database);
        let mut walk = Self {
            home,
            // A database that is gone, or in which nothing was ever written, disowns nothing.
            database: fs::symlink_metadata(&database).is_err()
                || is_empty_file(&database)
                || blank
                || guard::is_of_hive(&database),
            by_journal: guard::by_journal(&database),
            blank,
            ids: holds_ids(&root),
            root,
            program: program.strip_prefix(home).ok(),
            removes,
            taken: Taken {
                // Told by its last name, so without the separator that would lead through a link.
                linked: fs::symlink_metadata(home.components().collect::<PathBuf>())
                    .is_ok_and(|home| home.is_symlink()),
                ..Taken::default()
            },
            named: Vec::new(),
            failed: Vec::new(),
            held: false,
        };
        walk.folder(Path::new(""), HOME);
        walk
    }

    fn taken(mut self) -> Taken {
        self.taken.stays.sort();
        self.taken
    }

    /// Goes through the folder `at`, which holds what `list` names. Whether nothing in it stays.
    fn folder(&mut self, at: &Path, list: &[Made]) -> bool {
        let left = |walk: &Self| {
            (
                walk.taken.stays.len(),
                walk.failed.len(),
                walk.taken.program,
                walk.held,
            )
        };
        let before = left(self);
        match names(&self.root.join(at)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => self.refused(at, &error),
            Ok(names) => {
                let mut found = Vec::new();
                for name in names {
                    let ahead = |made: &Made| matches!(made.what, What::Ahead(_));
                    let place = |ahead_of: bool| {
                        list.iter()
                            .position(|made| ahead(made) == ahead_of && made.is(&name))
                    };
                    if let Some(place) = place(true) {
                        found.push((Some(place), false, name.clone()));
                    }
                    // The journal goes after the database, whose place is the next, where it says
                    // whose that is.
                    let place = place(false);
                    let late = self.by_journal
                        && place.is_some_and(|place| matches!(list[place].what, What::Journal));
                    found.push((place, late, name));
                }
                found.sort_by_key(|(place, late, name)| {
                    (
                        place.map(|place| place + usize::from(*late)),
                        *late,
                        name.clone(),
                    )
                });
                for (place, _, name) in found {
                    let what = place.map(|place| &list[place].what);
                    let at = at.join(name);
                    if let Err(error) = self.entry(&at, what) {
                        self.refused(&at, &error);
                    }
                }
            }
        }
        before == left(self)
    }

    /// Removes the entry `at` where it is `what` Hive makes there, looked at as itself, or keeps it.
    fn entry(&mut self, at: &Path, what: Option<&What>) -> io::Result<()> {
        let path = self.root.join(at);
        let kind = match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            found => found?.file_type(),
        };
        let of_setup = compared(at.as_os_str()).as_deref() == Some(record::FOLDER);
        if let Some(What::Ahead(list)) = what {
            if self.removes.is_some() && kind.is_dir() && self.failed.is_empty() {
                // What stays there is told where the folder comes again.
                let stays = self.taken.stays.len();
                self.folder(at, list);
                self.taken.stays.truncate(stays);
            }
            return Ok(());
        }
        let nothing = match what {
            Some(What::Folder(_)) => kind.is_dir(),
            // A link there goes, as one in the place of any folder of Hive's.
            Some(What::AnyFolder(_)) => !kind.is_symlink(),
            Some(What::Lock) => is_empty_file(&path) || is_empty_folder(&path),
            Some(What::Database | What::Journal) if self.blank && kind.is_file() => true,
            Some(What::OfDatabase) if self.blank && kind.is_file() => {
                !compared(at.as_os_str()).is_some_and(|name| is_a_copy(&name))
            }
            Some(_) => is_empty_folder(&path),
            None => true,
        };
        if !nothing {
            let told = match what {
                Some(What::Told(told)) => Some(*told),
                Some(What::Journal) => Some(told::journal as Told),
                _ => None,
            };
            self.named.push((at.to_owned(), told));
        }
        let what = what.filter(|what| match what {
            What::Database | What::OfDatabase | What::Journal => self.database,
            What::Ids => self.ids,
            _ => true,
        });
        if (of_setup && !self.failed.is_empty())
            || (!kind.is_dir() && what.is_some_and(|what| self.holds_on_to(what)))
        {
            self.held = true;
            return Ok(());
        }
        match what {
            Some(_) if kind.is_symlink() => {
                self.taken.links.push(at.to_owned());
                self.gone(&path, || remove_link(&path, kind))
            }
            Some(What::Folder(list) | What::AnyFolder(list)) if kind.is_dir() => {
                if self.folder(at, list) {
                    self.gone(&path, || fs::remove_dir(&path))
                } else {
                    Ok(())
                }
            }
            Some(What::Folder(_) | What::AnyFolder(_) | What::Ahead(_)) | None => {
                self.kept(at, kind.is_dir());
                Ok(())
            }
            Some(_) if kind.is_file() => self.gone(&path, || fs::remove_file(&path)),
            Some(_) => {
                self.kept(at, kind.is_dir());
                Ok(())
            }
        }
    }

    /// Whether `what` is left since something did not go: by it the next undo knows the home.
    fn holds_on_to(&self, what: &What) -> bool {
        !self.failed.is_empty()
            && match what {
                What::Ids | What::Record => true,
                What::Database => !self.ids && !record::file(&self.root).is_file(),
                // Without it, a database that did not go would be no one's.
                What::Journal => {
                    self.by_journal && fs::symlink_metadata(self.root.join(sqlite::FILE)).is_ok()
                }
                _ => false,
            }
    }

    /// What stands under names of the list, told by its bytes.
    fn unproven(self) -> Unproven {
        let root = self.root;
        let (mut left, mut strangers): (Vec<_>, Vec<_>) = self
            .named
            .into_iter()
            .partition(|(at, told)| told.is_some_and(|told| told::holds(&root.join(at), told)));
        left.sort_by(|one, other| one.0.cmp(&other.0));
        strangers.sort_by(|one, other| one.0.cmp(&other.0));
        let paths = |of: Vec<(PathBuf, _)>| of.into_iter().map(|(at, _)| at).collect();
        Unproven {
            strangers: paths(strangers),
            left: paths(left),
        }
    }

    /// Notes that `at` is not Hive's and stays, but for the program and the folders on the way to
    /// it, which are taken back by a step of their own.
    fn kept(&mut self, at: &Path, is_folder: bool) {
        let Some(program) = self.program else {
            self.taken.stays.push(at.to_owned());
            return;
        };
        let of_the_program = [
            program.to_owned(),
            binary::beside(program, binary::OLD),
            binary::beside(program, binary::NEW),
        ];
        if of_the_program.iter().any(|path| path == at) {
            self.taken.program = true;
        } else if is_folder && program.starts_with(at) {
            // Without the program in it, it is a folder that setup did not make.
            if self.folder(at, &[]) {
                self.taken.stays.push(at.to_owned());
            }
        } else {
            self.taken.stays.push(at.to_owned());
        }
    }

    /// Runs a removal, where this way removes. What is gone already is no error.
    fn gone(&self, path: &Path, remove: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
        let Some(before) = self.removes else {
            return Ok(());
        };
        match before(path).and_then(|()| remove()) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    fn refused(&mut self, at: &Path, error: &io::Error) {
        self.failed.push(format!(
            "{}: {error}",
            printable(&self.home.join(at).to_string_lossy())
        ));
    }
}

impl Made {
    /// Whether `name` is one of this entry of the list ([`compared`]).
    fn is(&self, name: &OsStr) -> bool {
        let Some(name) = compared(name) else {
            return false;
        };
        let name = name.as_ref();
        match self.name {
            Name::Is(is) => name == is,
            Name::Written(is) => unmoved(name) == is,
            Name::Form(form) => form(name),
        }
    }
}

/// `name` as the system compares names: without its case where the file system does so. `None` is a
/// name that is no text, and so none of Hive's.
fn compared(name: &OsStr) -> Option<Cow<'_, str>> {
    let name = name.to_str()?;
    Some(if cfg!(any(windows, target_os = "macos")) {
        Cow::Owned(name.to_ascii_lowercase())
    } else {
        Cow::Borrowed(name)
    })
}

/// Removes a link and leaves what it leads to. Windows removes a junction, and a link to a folder,
/// as a folder.
fn remove_link(path: &Path, kind: fs::FileType) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileTypeExt as _;
        if kind.is_symlink_dir() {
            return fs::remove_dir(path);
        }
    }
    #[cfg(not(windows))]
    let _ = kind;
    fs::remove_file(path)
}

mod told;

#[cfg(test)]
pub(super) mod tests;
