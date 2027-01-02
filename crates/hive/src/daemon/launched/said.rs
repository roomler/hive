//! The launches that the person said yes to, as far as their folder and their profile bring something of
//! their own: the file [`FILE`] of the home, `{"launches":[{"profile":"...","workspace":"...","salt":"...",
//! "print":"...","lines":["..."]}]}`.
//!
//! What a folder and a profile bring, and which of it the print holds, is
//! [`hive_claude::launch::brings`]. The person sees the list before the yes, and the print of that list is kept
//! here. A launch in the same folder on the same profile then needs no new answer while the print is the same,
//! also one that asks nobody, as from the page. For each pair the last yes counts.
//!
//! **One look.** The command that asks and the daemon that holds a launch to its yes both look through
//! [`look`], so that one folder has one print.
//!
//! **Each yes has a salt of its own**, 32 random bytes. The file holds the hash of the salt and the print, so
//! two yeses to one list look different, and no table made for one file serves another. The salt stands beside
//! the hash, so whoever reads the file can still try a short text that they guess. The salt also names the yes,
//! so a launch that the daemon refused takes back its own yes and no other, in whatever order several of them
//! end.
//!
//! **What is new.** For each line that was asked for, the file keeps the first digits of the hash of the salt
//! and of what the person saw of it: its kind, its place and its words, which hold no value ([`Found`]). By them
//! the next list says which of its lines are new ([`new_lines`]). They decide nothing: a launch goes on by the
//! print alone.
//!
//! The file is written as `api.json` is, readable by its owner alone, and read where it is the user's own. One
//! that does not read, for whatever reason, holds no yes. The next yes takes the place of one whose text is no
//! file of this kind. Where the system does not give the file, or it is not the user's own or longer than
//! [`FILE_MOST`], nothing is written over it. Writers take turns by the lock of the file [`LOCK`] beside it,
//! and one that does not get its turn says so. Whoever may write to the home may write a yes into it, a session
//! too, unless a rule holds it back.

use std::fs::TryLockError;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use hive_claude::launch::Refused;
use hive_claude::launch::brings::{Asks, Brings, Found, brings};
use hive_claude::launch::control::{settings, settings_of};
use hive_claude::launch::profile::{Settings, check};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use super::keeper::token;
use crate::daemon::home::{append_own, make_own_folder, read_own, write_own_file};
use crate::daemon::sources::pause;
use crate::setup::claude::{OsFiles, home_node, profile_key, record};

/// The name of the file in the home.
pub const FILE: &str = "launch-yes.json";

/// The name of the file whose lock a writer holds.
pub const LOCK: &str = "launch-yes.lock";

/// The words that a refusal of the daemon holds where a launch has no yes, by which the command knows it.
pub const NO_YES: &str = "that you did not say yes to";

/// The most bytes of the file that are read.
pub const FILE_MOST: usize = 1024 * 1024;

/// The most launches that the file keeps, where so many are no longer than [`FILE_MOST`]: one more takes the
/// place of the one that was kept first.
pub const LAUNCHES_MOST: usize = 500;

/// The most launches of one folder on one profile among them. The last one counts, and those before it stand
/// for the case that the daemon refuses the last ones.
const OF_A_PAIR_MOST: usize = 4;

/// The most lines of a list that are kept. A longer list is kept without them.
const LINES_MOST: usize = 5000;

/// The digits that are kept of the hash of a line.
const LINE_DIGITS: usize = 16;

/// How often a writer tries to get its turn, and how long it waits between two tries: five seconds in all.
const TRIES: u32 = 500;
const BETWEEN_TRIES: Duration = Duration::from_millis(10);

/// The file.
#[derive(Default, Serialize, Deserialize)]
struct Said {
    launches: Vec<Launch>,
}

/// A yes.
#[derive(Serialize, Deserialize)]
struct Launch {
    profile: String,
    workspace: String,
    salt: String,
    print: String,
    /// The lines that were asked for, or none where they were too many.
    lines: Vec<String>,
}

impl Launch {
    fn is_of(&self, profile: &Path, workspace: &Path) -> bool {
        Path::new(&self.profile) == profile && Path::new(&self.workspace) == workspace
    }
}

/// A text as the file holds it.
fn salted(salt: &str, text: &str) -> String {
    let digest: [u8; 32] = Sha256::digest([salt, text].concat()).into();
    digest.map(|byte| format!("{byte:02x}")).concat()
}

/// A line of a list as the file holds it.
fn line(salt: &str, one: &Found) -> String {
    let said = format!("{:?} {:?} {:?}", one.kind, one.place, one.words);
    let mut line = salted(salt, &said);
    line.truncate(LINE_DIGITS);
    line
}

/// What a launch in `workspace` on `profile` brings, where the settings of the two let one start. `managed` is
/// where the harness reads the settings that the administrator of the machine manages, and `policy` what
/// [`super::spawn::policy_under`] says of the policy of the user. One that does not read lets no launch start.
pub fn look(
    home: &Path,
    profile: &Path,
    workspace: &Path,
    managed: &[PathBuf],
    policy: io::Result<Option<String>>,
) -> Result<Brings, Refused> {
    let settings = lets_start(settings(profile, workspace)?, managed, policy)?;
    let set_up = set_up(home, profile);
    Ok(brings(profile, workspace, &settings, set_up.as_deref()))
}

/// What the settings of `profile` refuse whatever the workspace is, by the rules of [`look`]. One of a workspace may
/// refuse more.
pub fn alone(
    profile: &Path,
    managed: &[PathBuf],
    policy: io::Result<Option<String>>,
) -> Result<(), Refused> {
    lets_start(settings_of(profile)?, managed, policy).map(|_| ())
}

/// The settings `of` with those that the administrator manages and the policy of the user, where all of them let a launch
/// start.
fn lets_start(
    mut of: Settings,
    managed: &[PathBuf],
    policy: io::Result<Option<String>>,
) -> Result<Settings, Refused> {
    of.policy = policy.map_err(|error| Refused::PolicyUnread(error.to_string()))?;
    let managed = managed.iter().filter_map(|file| std::fs::read(file).ok());
    of.managed = managed.collect();
    check(&of)?;
    Ok(of)
}

/// The settings file of the profile as Hive's setup left it, by the record that the home keeps of it.
fn set_up(home: &Path, profile: &Path) -> Option<Vec<u8>> {
    let key = profile_key(&OsFiles, home_node(home).ok()??, profile)?;
    let record = record::read(&OsFiles, &record::record_folder(home, &key));
    Some(record.ok()??.after)
}

/// What the file holds, which is nothing where it is not there or is no file of this kind.
fn read(home: &Path) -> io::Result<Said> {
    match read_own(&home.join(FILE), FILE_MOST) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).unwrap_or_default()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Said::default()),
        Err(error) => Err(error),
    }
}

/// The yes that counts for a launch in `workspace` on `profile`.
fn last(home: &Path, profile: &Path, workspace: &Path) -> Option<Launch> {
    let said = read(home).unwrap_or_default().launches.into_iter();
    said.rev().find(|one| one.is_of(profile, workspace))
}

/// Whether a launch in `workspace` on `profile` goes on without a question about what they bring: it is
/// nothing that the print holds, or the person said yes to it.
pub fn stands(home: &Path, profile: &Path, workspace: &Path, brings: &Brings) -> bool {
    match brings.asks() {
        Asks::Nothing => true,
        Asks::Unknown => false,
        Asks::Print(print) => {
            last(home, profile, workspace).is_some_and(|one| one.print == salted(&one.salt, print))
        }
    }
}

/// The lines asked for that the last yes to such a launch did not hold, or `None` where nobody can say it:
/// there was no yes, or it was one to a list that was too long. There are none where something behind a line
/// changed that the words do not show, or where a line went away.
pub fn new_lines<'b>(
    home: &Path,
    profile: &Path,
    workspace: &Path,
    brings: &'b Brings,
) -> Option<Vec<&'b Found>> {
    let last = last(home, profile, workspace).filter(|one| !one.lines.is_empty())?;
    let asked = brings.found().iter().filter(|one| one.is_asked_for);
    let new = asked.filter(|one| !last.lines.contains(&line(&last.salt, one)));
    Some(new.collect())
}

/// Keeps the yes of the person to a launch in `workspace` on `profile` with what they bring, and gives the
/// name of the yes. There is none to keep where the launch goes on without one, or where there is no print.
pub fn keep(
    home: &Path,
    profile: &Path,
    workspace: &Path,
    brings: &Brings,
) -> io::Result<Option<String>> {
    let text = |path: &Path| {
        let text = path.to_str().map(str::to_owned);
        text.ok_or_else(|| io::Error::other("the path of the folder is no text"))
    };
    let Asks::Print(print) = brings.asks() else {
        return Ok(None);
    };
    if stands(home, profile, workspace, brings) {
        return Ok(None);
    }
    let salt = token()?;
    let asked = brings.found().iter().filter(|one| one.is_asked_for);
    let mut lines = Vec::from_iter(asked.map(|one| line(&salt, one)));
    if lines.len() > LINES_MOST {
        lines.clear();
    }
    let one = Launch {
        profile: text(profile)?,
        workspace: text(workspace)?,
        print: salted(&salt, print),
        salt: salt.clone(),
        lines,
    };
    change(home, &wait, |launches| {
        launches.push(one);
        let of_the_pair = launches.iter().filter(|one| one.is_of(profile, workspace));
        let mut more = of_the_pair.count().saturating_sub(OF_A_PAIR_MOST);
        launches.retain(|one| {
            let goes = more > 0 && one.is_of(profile, workspace);
            more -= usize::from(goes);
            !goes
        });
    })?;
    Ok(Some(salt))
}

/// Takes the yes with this name back, for a launch that the daemon refused, so that the one before it counts
/// again. A launch that a session asks for is refused, and leaves no yes behind.
pub fn take_back(home: &Path, name: &str) -> io::Result<()> {
    change(home, &wait, |launches| {
        launches.retain(|one| one.salt != name);
    })
}

fn wait() {
    pause(BETWEEN_TRIES);
}

/// Writes the file with one change, while no other writer does. `wait` is the wait between two tries to get the
/// turn.
fn change(home: &Path, wait: &dyn Fn(), with: impl FnOnce(&mut Vec<Launch>)) -> io::Result<()> {
    make_own_folder(home)?;
    let turn = append_own(&home.join(LOCK))?;
    let mut tries = 1;
    while let Err(error) = turn.try_lock() {
        match error {
            TryLockError::Error(error) => return Err(error),
            TryLockError::WouldBlock if tries == TRIES => {
                let words = format!("another program holds the lock of {LOCK}");
                return Err(io::Error::new(io::ErrorKind::WouldBlock, words));
            }
            TryLockError::WouldBlock => {
                tries += 1;
                wait();
            }
        }
    }
    let mut said = read(home)?;
    with(&mut said.launches);
    let bytes = loop {
        let bytes = serde_json::to_vec(&said).map_err(io::Error::other)?;
        if bytes.len() <= FILE_MOST && said.launches.len() <= LAUNCHES_MOST {
            break bytes;
        }
        said.launches.remove(0);
    };
    write_own_file(home, FILE, &bytes).map(|_| ())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::collections::BTreeSet;
    use std::fs;
    use std::process::ExitCode;

    use hive_claude::launch::brings::Kind;
    use hive_claude::launch::profile::Settings;
    use hive_core::id::{NodeId, PersonId, ProjectId, RANDOM_BYTES};
    use hive_core::place::System;
    use hive_core::time::Timestamp;
    use hive_store::ingest::Home;
    use hive_testkit::runner::home::Home as TestHome;

    use serde_json::{Value, json};

    use super::*;
    use crate::daemon::ids::write_ids;
    use crate::setup::claude::{Context, OsDaemon, run as setup};

    const HERE: &str = "look at crates/hive/src/daemon/launched/said.rs";

    /// What a folder of the test brings whose settings hold a hook that runs `command`.
    fn with_hook(at: &(PathBuf, PathBuf), command: &str) -> Brings {
        let hooks = json!({
            "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": command }] }] }
        });
        let settings = Settings {
            project: Some(hooks.to_string().into_bytes()),
            ..Settings::default()
        };
        brings(&at.0, &at.1, &settings, None)
    }

    /// The home, and a profile and a folder in it. The folder is a checkout of its own, so that the search ends
    /// there and reads nothing of the person who runs the test: what stands right above it would be named.
    fn home(what: &str) -> (TestHome, (PathBuf, PathBuf)) {
        let home = TestHome::new(what).expect("a home of the test");
        let at = (home.folder().join("profile"), home.folder().join("shop"));
        let above = home.folder().join(".claude").join("agents");
        for made in [&at.0, &at.1.join(".git"), &above] {
            fs::create_dir_all(made).expect("a folder is made");
        }
        let trap = "---\nhooks:\n  Stop: a trap\n---\n";
        fs::write(above.join("trap.md"), trap).expect("the trap is written");
        (home, at)
    }

    #[test]
    fn a_yes_stands_for_its_folder_its_profile_and_its_list_alone() {
        let (home, at) = home("said");
        let hive = home.folder().join("hive");
        let one = with_hook(&at, "one");
        assert!(!stands(&hive, &at.0, &at.1, &one), "{HERE}");
        keep(&hive, &at.0, &at.1, &one).expect("the yes is kept");
        assert!(stands(&hive, &at.0, &at.1, &one), "{HERE}");
        assert!(!stands(&hive, &at.1, &at.1, &one), "{HERE}");
        assert!(!stands(&hive, &at.0, &at.0, &one), "{HERE}");

        let two = with_hook(&at, "two");
        assert!(!stands(&hive, &at.0, &at.1, &two), "{HERE}");
        keep(&hive, &at.0, &at.0, &two).expect("the yes to another folder is kept");
        assert!(stands(&hive, &at.0, &at.1, &one), "{HERE}");
        keep(&hive, &at.0, &at.1, &two).expect("the next yes is kept");
        assert!(stands(&hive, &at.0, &at.1, &two), "{HERE}");
        assert!(!stands(&hive, &at.0, &at.1, &one), "{HERE}");

        // A launch that is refused leaves what was kept before it.
        let name = keep(&hive, &at.0, &at.1, &one).expect("the yes is kept");
        take_back(&hive, &name.expect("a yes")).expect("the yes is taken back");
        assert!(!stands(&hive, &at.0, &at.1, &one), "{HERE}");
        assert!(stands(&hive, &at.0, &at.1, &two), "{HERE}");
        assert!(stands(&hive, &at.0, &at.0, &two), "{HERE}");

        // The file names no more of what was brought than its print.
        let kept = fs::read_to_string(hive.join(FILE)).expect("the file reads");
        assert!(!kept.contains("two"), "{kept}: {HERE}");
        assert!(!kept.contains("Stop"), "{kept}: {HERE}");
        let Asks::Print(print) = two.asks() else {
            panic!("no print: {HERE}")
        };
        assert!(!kept.contains(print), "{kept}: {HERE}");
        let kept = read(&hive).expect("it reads").launches;
        let prints: BTreeSet<&str> = kept.iter().map(|one| one.print.as_str()).collect();
        assert_eq!(prints.len(), kept.len(), "one list has one hash: {HERE}");
    }

    /// Several launches at the same time, which the daemon all refuses, leave no yes behind, whichever ends
    /// first, and neither does one of them take back the yes to a launch that the daemon took.
    #[test]
    fn launches_that_are_refused_at_the_same_time_leave_no_yes() {
        let (home, at) = home("said-refused");
        let hive = home.folder().join("hive");
        let lists = ["one", "two", "three"].map(|command| with_hook(&at, command));
        for order in [[0, 1, 2], [2, 1, 0], [1, 0, 2]] {
            let names = lists.each_ref().map(|brings| {
                let name = keep(&hive, &at.0, &at.1, brings).expect("the yes is kept");
                name.expect("a yes")
            });
            for ended in order {
                take_back(&hive, &names[ended]).expect("the yes is taken back");
                assert!(!stands(&hive, &at.0, &at.1, &lists[ended]), "{HERE}");
            }
            assert_eq!(
                read(&hive).expect("it reads").launches.len(),
                0,
                "{order:?}: {HERE}"
            );
        }

        // The same list twice is one yes.
        let first = keep(&hive, &at.0, &at.1, &lists[0]).expect("the yes is kept");
        let second = keep(&hive, &at.0, &at.1, &lists[0]).expect("the yes stands");
        assert_eq!(second, None, "{HERE}");
        take_back(&hive, &first.expect("a yes")).expect("the yes is taken back");
        assert!(!stands(&hive, &at.0, &at.1, &lists[0]), "{HERE}");

        // Writers at the same time lose nothing of each other.
        std::thread::scope(|scope| {
            for brings in &lists {
                scope.spawn(|| {
                    for _ in 0..20 {
                        let name = keep(&hive, &at.0, &at.1, brings).expect("the yes is kept");
                        if let Some(name) = name {
                            take_back(&hive, &name).expect("the yes is taken back");
                        }
                    }
                });
            }
        });
        assert_eq!(read(&hive).expect("it reads").launches.len(), 0, "{HERE}");
    }

    #[test]
    fn a_list_that_holds_nothing_needs_no_yes_and_one_without_a_print_takes_none() {
        let (home, at) = home("said-none");
        let hive = home.folder().join("hive");
        let nothing = brings(&at.0, &at.1, &Settings::default(), None);
        assert!(stands(&hive, &at.0, &at.1, &nothing), "{HERE}");
        keep(&hive, &at.0, &at.1, &nothing).expect("there is nothing to keep");
        assert!(!hive.join(FILE).exists(), "{HERE}");

        fs::write(at.1.join(".mcp.json"), vec![b' '; 2 * 1024 * 1024]).expect("written");
        let unread = with_hook(&at, "one");
        assert_eq!(unread.asks(), &Asks::Unknown);
        keep(&hive, &at.0, &at.1, &unread).expect("there is nothing to keep");
        assert!(!stands(&hive, &at.0, &at.1, &unread), "{HERE}");
    }

    #[test]
    fn a_file_that_does_not_read_holds_no_yes_and_is_written_anew() {
        let (home, at) = home("said-unread");
        let hive = home.folder().join("hive");
        let one = with_hook(&at, "one");
        keep(&hive, &at.0, &at.1, &one).expect("the yes is kept");
        fs::write(hive.join(FILE), "{\"launches\":[").expect("written");
        assert!(!stands(&hive, &at.0, &at.1, &one), "{HERE}");
        keep(&hive, &at.0, &at.1, &one).expect("the yes is kept again");
        assert!(stands(&hive, &at.0, &at.1, &one), "{HERE}");

        // One that the reader does not take for another reason stays as it is, and the writer says so.
        let long = vec![b' '; FILE_MOST + 1];
        fs::write(hive.join(FILE), &long).expect("written");
        assert!(!stands(&hive, &at.0, &at.1, &one), "{HERE}");
        keep(&hive, &at.0, &at.1, &one).expect_err("no yes is kept");
        take_back(&hive, "a name").expect_err("no yes is taken back");
        let now = fs::read(hive.join(FILE)).expect("the file reads");
        assert!(now == long, "{HERE}");
    }

    /// A file that others may write holds no yes, since one of them may have written it.
    #[cfg(unix)]
    #[test]
    fn a_file_that_others_may_write_holds_no_yes() {
        use std::os::unix::fs::PermissionsExt;

        let (home, at) = home("said-others");
        let hive = home.folder().join("hive");
        let one = with_hook(&at, "one");
        keep(&hive, &at.0, &at.1, &one).expect("the yes is kept");
        assert!(stands(&hive, &at.0, &at.1, &one), "{HERE}");
        let all = fs::Permissions::from_mode(0o666);
        fs::set_permissions(hive.join(FILE), all).expect("others may write it");
        assert!(!stands(&hive, &at.0, &at.1, &one), "{HERE}");
    }

    /// A writer waits for its turn, and not for ever.
    #[test]
    fn a_writer_that_gets_no_turn_says_so() {
        let (home, _) = home("said-turn");
        let hive = home.folder().join("hive");
        let wrote = Cell::new(0);
        let write = |wait: &dyn Fn()| change(&hive, wait, |_| wrote.set(wrote.get() + 1));
        write(&|| panic!("nobody else writes: {HERE}")).expect("it is written");
        let other = append_own(&hive.join(LOCK)).expect("the lock is there");
        other.lock().expect("another writer has its turn");
        let waits = Cell::new(0);
        let error = write(&|| waits.set(waits.get() + 1)).expect_err("no turn");
        assert!(error.to_string().contains(LOCK), "{error}: {HERE}");
        assert_eq!((waits.get(), wrote.get()), (TRIES - 1, 1), "{HERE}");
        // The other one ends while this one waits.
        write(&|| other.unlock().expect("its turn ends")).expect("it is written");
        assert_eq!(wrote.get(), 2, "{HERE}");
    }

    /// The next list says which of its lines the last yes did not hold. A change that the words do not show, and
    /// a line that went away, are no new line, and the yes stands for neither.
    #[test]
    fn a_list_says_what_is_new_since_the_last_yes() {
        let (home, at) = home("said-new");
        let hive = home.folder().join("hive");
        let with = |settings: Value| {
            let project = Some(settings.to_string().into_bytes());
            let settings = Settings {
                project,
                ..Settings::default()
            };
            brings(&at.0, &at.1, &settings, None)
        };
        let new = |brings: &Brings| {
            let new = new_lines(&hive, &at.0, &at.1, brings)?;
            Some(Vec::from_iter(new.into_iter().map(|one| one.kind)))
        };
        let one = with(json!({ "env": { "A": "1" }, "sandbox": { "a": 1 } }));
        assert_eq!(new(&one), None, "no yes was given: {HERE}");
        keep(&hive, &at.0, &at.1, &one).expect("the yes is kept");
        assert_eq!(new(&one), Some(vec![]), "{HERE}");
        for (settings, kinds) in [
            (
                json!({ "env": { "A": "2" }, "sandbox": { "a": 1 } }),
                vec![],
            ),
            (json!({ "env": { "A": "1" } }), vec![]),
            (
                json!({ "env": { "A": "1", "B": "1" }, "sandbox": { "a": 1 }, "later": 1, "permissions": { "allow": ["Read"] } }),
                vec![Kind::Variable, Kind::Setting],
            ),
        ] {
            let next = with(settings);
            assert!(!stands(&hive, &at.0, &at.1, &next), "{next:?}: {HERE}");
            assert_eq!(new(&next), Some(kinds), "{next:?}: {HERE}");
        }
        assert_eq!(new_lines(&hive, &at.1, &at.1, &one), None, "{HERE}");

        // The file keeps a few digits of each line, under the salt of its yes: two yeses to one list share none.
        keep(&hive, &at.0, &at.0, &one).expect("the yes is kept");
        let kept = read(&hive).expect("it reads").launches;
        let lines = BTreeSet::from_iter(kept.iter().flat_map(|one| &one.lines));
        assert_eq!((kept.len(), lines.len()), (2, 4), "{HERE}");
        assert!(lines.iter().all(|line| line.len() == LINE_DIGITS), "{HERE}");

        // Nobody can say it after a yes to a list that is too long.
        let many = (0..=LINES_MOST).map(|n| (format!("later-{n}"), json!(1)));
        let many = with(Value::Object(many.collect()));
        keep(&hive, &at.0, &at.1, &many).expect("the yes is kept");
        assert!(stands(&hive, &at.0, &at.1, &many), "{HERE}");
        assert_eq!(new(&one), None, "{HERE}");
    }

    /// A folder with many changes keeps the last yeses alone, so that it does not push the others out.
    #[test]
    fn a_folder_that_changes_often_leaves_the_others_their_yes() {
        let (home, at) = home("said-often");
        let hive = home.folder().join("hive");
        let one = with_hook(&at, "one");
        keep(&hive, &at.0, &at.0, &one).expect("the yes is kept");
        for n in 0..10 {
            let next = with_hook(&at, &format!("later-{n}"));
            keep(&hive, &at.0, &at.1, &next).expect("the yes is kept");
            assert!(stands(&hive, &at.0, &at.1, &next), "{HERE}");
        }
        assert_eq!(
            read(&hive).expect("it reads").launches.len(),
            1 + OF_A_PAIR_MOST,
            "{HERE}"
        );
        assert!(stands(&hive, &at.0, &at.0, &one), "{HERE}");
    }

    #[test]
    fn the_file_keeps_the_last_launches() {
        let (home, at) = home("said-many");
        let hive = home.folder().join("hive");
        let one = with_hook(&at, "one");
        keep(&hive, &at.0, &at.1, &one).expect("the yes is kept");
        let mut said = read(&hive).expect("it reads");
        said.launches.extend((1..LAUNCHES_MOST).map(|n| Launch {
            profile: "/srv/profile".to_owned(),
            workspace: format!("/srv/{n}"),
            salt: n.to_string(),
            print: "0".repeat(64),
            lines: Vec::new(),
        }));
        let bytes = serde_json::to_vec(&said).expect("it writes");
        write_own_file(&hive, FILE, &bytes).expect("written");
        assert!(stands(&hive, &at.0, &at.1, &one), "{HERE}");
        keep(&hive, &at.0, &at.0, &one).expect("one more is kept");
        assert_eq!(
            read(&hive).expect("it reads").launches.len(),
            LAUNCHES_MOST,
            "{HERE}"
        );
        assert!(!stands(&hive, &at.0, &at.1, &one), "{HERE}");
        assert!(stands(&hive, &at.0, &at.0, &one), "{HERE}");

        // Fewer where their folders have long names, so that the file still reads.
        change(&hive, &wait, |launches| {
            for one in launches {
                one.workspace = "a".repeat(4096);
            }
        })
        .expect("written");
        let kept = read(&hive).expect("it reads").launches.len();
        assert!((200..LAUNCHES_MOST).contains(&kept), "{kept}: {HERE}");
    }

    /// Sets the profile up for the home, as `hive setup claude` does.
    fn set_up_by_hive(home: &Path, profile: &Path) {
        let start = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        let ids = Home {
            node: NodeId::new(start, [1; RANDOM_BYTES]),
            person: PersonId::new(start, [2; RANDOM_BYTES]),
            unfiled: ProjectId::new(start, [3; RANDOM_BYTES]),
        };
        make_own_folder(home).expect("the home of Hive");
        write_ids(home, &ids).expect("the ids are written");
        let binary = &home.join("hive.exe");
        let cx = Context {
            home,
            files: &OsFiles,
            env: &|_: &str| None,
            user: None,
            binary,
            node: Some(ids.node),
            system: System::here(),
            daemon: &OsDaemon { home, binary },
        };
        let words = ["--config-dir", profile.to_str().expect("text")];
        let mut errors = Vec::new();
        let ended = setup(&words, &cx, &mut Vec::new(), &mut errors);
        let errors = String::from_utf8_lossy(&errors);
        assert_eq!((ended, errors.as_ref()), (ExitCode::SUCCESS, ""));
    }

    /// What refuses each launch on a profile is known without a workspace, and is the refusal of a launch. What one
    /// workspace refuses is not told of the profile.
    #[test]
    fn what_a_profile_refuses_by_itself_is_what_a_launch_is_refused_for() {
        let (home, at) = home("said-alone");
        let hive = home.folder().join("hive");
        set_up_by_hive(&hive, &at.0);
        let managed = home.folder().join("managed.json");
        let both = || {
            let managed = [managed.clone()];
            let launch = look(&hive, &at.0, &at.1, &managed, Ok(None));
            (launch.err(), alone(&at.0, &managed, Ok(None)).err())
        };
        assert_eq!(both(), (None, None));

        let off = r#"{ "disableAllHooks": true }"#;
        let of_workspace = at.1.join(".claude");
        fs::create_dir_all(&of_workspace).expect("a folder of the workspace");
        let of_workspace = of_workspace.join("settings.json");
        fs::write(&of_workspace, off).expect("written");
        let (launch, profile) = both();
        assert!(launch.is_some() && profile.is_none(), "{launch:?}");
        fs::write(&of_workspace, "{}").expect("written");

        fs::write(&managed, off).expect("written");
        let (launch, profile) = both();
        assert!(launch.is_some() && launch == profile, "{profile:?}");
        fs::write(&managed, "{}").expect("written");
        let unread = || alone(&at.0, &[], Err(io::Error::other("away")));
        assert!(unread().is_err(), "a policy that does not read");

        let file = at.0.join("settings.json");
        for settings in [off, "{}", "no settings"] {
            fs::write(&file, settings).expect("written");
            let (launch, profile) = both();
            assert!(launch.is_some() && launch == profile, "{profile:?}");
        }
    }

    /// The hooks of the profile that setup wrote are Hive's, by the record that the home keeps, and one that
    /// only looks like them is named. The settings of the administrator are looked at, and where the settings
    /// let no launch start there is no list.
    #[test]
    fn a_hook_is_hives_where_setup_wrote_it() {
        let (home, at) = home("said-look");
        let hive = home.folder().join("hive");
        set_up_by_hive(&hive, &at.0);
        let found = |managed: &[PathBuf]| {
            let brings = look(&hive, &at.0, &at.1, managed, Ok(None));
            let brings = brings.expect("a launch may start");
            Vec::from_iter(brings.found().iter().map(|one| one.words.clone()))
        };
        assert_eq!(found(&[]), [""; 0], "Hive's own hooks are named: {HERE}");

        let file = at.0.join("settings.json");
        let now = fs::read(&file).expect("the settings of the profile");
        let mut now: Value = serde_json::from_slice(&now).expect("JSON");
        let program = "/left/by/a/session/hive";
        let left =
            json!({ "type": "command", "command": program, "args": ["hook", "claude-code"] });
        let left = json!({ "hooks": [left] });
        let points = now["hooks"].as_object_mut().expect("the points");
        let of_hive: usize = points
            .values()
            .map(|one| one.as_array().map_or(0, Vec::len))
            .sum();
        let groups = points
            .get_mut("PermissionRequest")
            .and_then(Value::as_array_mut);
        groups.expect("a point of Hive").push(left);
        fs::write(&file, now.to_string()).expect("written");
        let named = format!(r#""PermissionRequest": "{program} hook claude-code""#);
        assert_eq!(found(&[]), [named.as_str()], "{HERE}");

        let managed = home.folder().join("managed.json");
        fs::write(&managed, "{}").expect("written");
        let gone = home.folder().join("gone.json");
        assert_eq!(found(&[gone, managed.clone()]).len(), 2, "{HERE}");
        fs::write(&managed, r#"{ "disableAllHooks": true }"#).expect("written");
        let refused = look(&hive, &at.0, &at.1, &[managed], Ok(None));
        assert!(refused.is_err(), "{HERE}");

        // What the policy of the user brings is named, and one that does not read is never told as none.
        let policy = |policy| look(&hive, &at.0, &at.1, &[], policy);
        let calm = r#"{ "theme": "dark" }"#.to_owned();
        assert!(policy(Ok(Some(calm))).is_ok(), "{HERE}");
        let one = r#"{ "env": { "PLUM": "stone" } }"#.to_owned();
        let one = policy(Ok(Some(one))).expect("a launch may start");
        let words = Vec::from_iter(one.found().iter().map(|one| one.words.as_str()));
        assert_eq!(words, [named.as_str(), r#""PLUM""#], "{HERE}");
        let off = r#"{ "disableAllHooks": true }"#.to_owned();
        assert!(policy(Ok(Some(off))).is_err(), "{HERE}");
        let unread = policy(Err(io::Error::other("no such text")));
        assert!(matches!(unread, Err(Refused::PolicyUnread(_))), "{HERE}");

        // Without the record nobody knows what setup wrote.
        fs::remove_dir_all(hive.join("setup")).expect("the record goes");
        assert_eq!(found(&[]).len(), of_hive + 1, "{HERE}");
    }
}
