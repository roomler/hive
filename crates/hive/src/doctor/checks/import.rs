//! The check of the folders to import: `import`.
//!
//! Each folder on the list of the harness (`crate::import::folders`) is looked at as the importer
//! of the daemon looks at it on each tick, by the importer's own look (`crate::import::walk::listed`)
//! with the system's judgement (`Looks`), and never by a second judgement: whether it is there,
//! whether it and the way to it are safe, and whether the walk enters every folder under it. The
//! look reads names and rights, and no byte of a transcript. Each look has a bound
//! ([`LOOK_MOST`]): a folder on a disk of a network that is away does not answer, and the checks
//! after this one run all the same.
//!
//! No finding is a `fail`: Hive works without the import, and the daemon passes over what it
//! refuses. What keeps a folder from the import is a `warn` that says why, in the words of the
//! importer, and what mends it:
//!
//! | What the look finds | The advice |
//! |---|---|
//! | the folder is not there | to put it back, or to take its line out of the list |
//! | the folder, a folder above it or one under it is refused | what mends the rights of that very folder ([`mends`]), or its own path in the place of a link |
//! | another program holds it now ([`held`]) | to look again later: nothing is wrong with its rights |
//! | the system has no more open files or memory for the process | to look again with more of them: what was not reached is not known |
//! | it does not answer within the bound | whether its disk is there |
//! | the list does not read | to write it anew, unless it is held |
//!
//! The folder of the projects of a profile that stands is made by the harness at its first session,
//! so one that is not there yet is no finding. A home with no list, or an empty one, is a `pass`.
//!
//! `import` skips where `home` failed.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use hive_claude::adapter::HARNESS;
use hive_claude::sessions::profile_of;

use super::store::alone;
use super::{Given, needs};
use crate::doctor::machine::within;
use crate::doctor::report::{Check, Findings, Id};
use crate::import::folders::{self, Looks};
use crate::import::handle::wanting;
use crate::import::walk::{self, Judge, Judged, Looked, Walked};
use crate::setup::shell::{Shell, quoted, quoted_for};

/// The most that the look at one listed folder may take: the walk under it reads the names and the
/// rights of each folder, some thousands in a second.
pub const LOOK_MOST: Duration = Duration::from_secs(20);

/// The check `import`.
pub fn import(given: &Given<'_>, done: &[Check]) -> Check {
    bounded(given, done, LOOK_MOST, |folder| {
        look(folder, &Looks::default())
    })
}

/// The check with `looks` as the look at each folder, which may take `most`.
fn bounded(
    given: &Given<'_>,
    done: &[Check],
    most: Duration,
    looks: impl Fn(&Path) -> Seen + Clone + Send + 'static,
) -> Check {
    if let Some(skip) = needs(done, Id::Import, Id::Home) {
        return skip;
    }
    judged(&given.home, &|folder| {
        let (folder, looks) = (folder.to_owned(), looks.clone());
        within(most, move || Ok(looks(&folder)))
    })
}

/// What the look at a listed folder found.
#[derive(Debug)]
enum Seen {
    /// It is imported, and so is every folder under it.
    Taken,
    /// It is imported, but what lies at a path under it, and so many others, are passed over.
    Partly {
        path: PathBuf,
        error: io::Error,
        more: usize,
    },
    /// It is refused.
    Refused(io::Error),
    /// It is not there.
    Away,
    /// Another folder came to its path during the look.
    Changed(io::Error),
    /// The system had no more open files or memory for the process: the look did not reach all.
    Wanting(io::Error),
}

/// Looks at the listed folder `folder`, as the importer does, with `judge` as the judgement.
fn look(folder: &Path, judge: &dyn Judge) -> Seen {
    match walk::listed(folder, judge, Judged::AtTheRead, &BTreeSet::new()) {
        Looked::Walked { walked, .. } => seen_under(walked),
        Looked::Refused { error, .. } => Seen::Refused(error),
        Looked::Unread(error) if error.kind() == io::ErrorKind::NotFound => Seen::Away,
        Looked::Unread(error) => Seen::Changed(error),
        Looked::Wanting(error) => Seen::Wanting(error),
    }
}

/// What a walk under a listed folder says of it.
fn seen_under(walked: Walked) -> Seen {
    if let Some(error) = walked.wanting {
        return Seen::Wanting(error);
    }
    let mut passed_over: Vec<_> = walked
        .refused
        .into_iter()
        .chain(walked.refused_transcripts)
        .collect();
    // What a person can mend comes before what another program holds for now.
    passed_over.sort_by_key(|refused| held(&refused.error));
    let more = passed_over.len().saturating_sub(1);
    match passed_over.into_iter().next() {
        None => Seen::Taken,
        Some(first) => Seen::Partly {
            path: first.path,
            error: first.error,
            more,
        },
    }
}

/// Whether another program holds the file or the folder for now: on Windows it opened it and shares
/// it with nobody, or locked its bytes.
fn held(error: &io::Error) -> bool {
    const SHARING_VIOLATION: i32 = 32;
    const LOCK_VIOLATION: i32 = 33;
    cfg!(windows)
        && matches!(
            error.raw_os_error(),
            Some(SHARING_VIOLATION | LOCK_VIOLATION)
        )
}

/// What a person does about what is held, or was not reached, for now.
const AGAIN: &str = "run hive doctor --only import again later";

/// The finding for the list of the home `home`, with `ask` as the look at each folder of it.
fn judged(home: &Path, ask: &dyn Fn(&Path) -> io::Result<Seen>) -> Check {
    let mut findings = Findings::of(Id::Import);
    let list = folders::list_file(home, HARNESS);
    let listed = match folders::listed(home, HARNESS) {
        Ok(listed) => listed,
        Err(error) => {
            unread(&list, &error, &mut findings);
            return findings.check();
        }
    };
    if listed.is_empty() {
        findings.pass("no folder is listed for the import");
    }
    for folder in &listed {
        said(folder, &list, ask(folder), &mut findings);
    }
    findings.check()
}

/// Says that the list `list` does not read. One that is held, or that the system had no open files
/// for, is as it was, and is not to be moved away.
fn unread(list: &Path, error: &io::Error, findings: &mut Findings) {
    let shown = list.display();
    let advice = if held(error) || wanting(error) {
        AGAIN.to_owned()
    } else {
        format!(
            "move {shown} away, and list each folder again with hive import transcripts <folder>"
        )
    };
    findings.warn(
        format!(
            "the list of folders to import {shown} does not read, so the daemon imports nothing: {error}"
        ),
        advice,
    );
}

/// Says what the look at the listed folder `folder` of the list `list` found.
fn said(folder: &Path, list: &Path, seen: io::Result<Seen>, findings: &mut Findings) {
    let shown = folder.display();
    match seen {
        Ok(Seen::Taken) => findings.pass(format!("the folder {shown} is imported")),
        Ok(Seen::Partly { path, error, more }) => {
            let others = match more {
                0 => String::new(),
                1 => ", and one more".to_owned(),
                more => format!(", and {more} more"),
            };
            let path_shown = path.display();
            if held(&error) {
                findings.warn(
                    format!(
                        "the folder {shown} is imported, but another program holds {path_shown} under it now{others}: the import looks again later"
                    ),
                    AGAIN,
                );
            } else {
                findings.warn(
                    format!(
                        "the folder {shown} is imported, but {path_shown} under it is passed over{others}: {error}"
                    ),
                    mends(&path, list, &error),
                );
            }
        }
        Ok(Seen::Refused(error)) if held(&error) => findings.warn(
            format!("another program holds the folder {shown} now: the import looks again later"),
            AGAIN,
        ),
        Ok(Seen::Refused(error)) => findings.warn(
            format!("the folder {shown} is not imported: {error}"),
            mends(folder, list, &error),
        ),
        Ok(Seen::Away) if profile_of(folder).is_some_and(Path::is_dir) => findings.pass(format!(
            "the folder {shown} is not there yet: Claude Code makes it at its first session"
        )),
        Ok(Seen::Away) => findings.warn(
            format!("the folder {shown} is not there, so nothing of it is imported"),
            format!(
                "put it back, as by connecting the disk that holds it, or take its line out of {}",
                list.display()
            ),
        ),
        Ok(Seen::Changed(error)) => findings.warn(
            format!("the folder {shown} was not looked at to the end: {error}"),
            AGAIN,
        ),
        Ok(Seen::Wanting(error)) => findings.warn(
            format!(
                "the folder {shown} was not looked at to the end, so it is not known whether all of it is imported: the system has no more open files or memory for this process: {error}"
            ),
            if cfg!(windows) {
                "end programs that hold many files or much memory, and run hive doctor --only import again"
            } else {
                "raise the limit of open files, as with ulimit -n, or end programs that hold much memory, and run hive doctor --only import again"
            },
        ),
        Err(error) if error.kind() == io::ErrorKind::TimedOut => findings.warn(
            format!(
                "the folder {shown} did not answer in {} seconds, so it is not known whether it is imported",
                LOOK_MOST.as_secs()
            ),
            "look whether the disk or the network that holds it is there, and run hive doctor --only import again",
        ),
        Err(error) => findings.warn(
            format!("the folder {shown} was not looked at: {error}"),
            AGAIN,
        ),
    }
}

/// The folder above `folder` that the words of the judgement refuse, on its path as listed or on its
/// canonical path, as the judgement walks them.
fn above(folder: &Path, says: &str) -> Option<PathBuf> {
    let paths = [std::path::absolute(folder), folder.canonicalize()];
    paths
        .iter()
        .flatten()
        .flat_map(|path| path.ancestors().skip(1))
        .find(|above| says.starts_with(&format!("the folder {} above it ", above.display())))
        .map(Path::to_owned)
}

/// What a person does about `place`, a folder of the list `list` or what lies under one, that the
/// importer refuses with `error`: a command names the very folder that the reason is about.
fn mends(place: &Path, list: &Path, error: &io::Error) -> String {
    let says = error.to_string();
    let any = |reasons: &[&str]| reasons.iter().any(|reason| says.contains(reason));
    let elsewhere = "move the folder to import to a place of your own and list it there with hive import transcripts <folder>";
    if says.contains(" above it is refused: ") {
        let above = above(place, &says);
        let named = above.as_ref().map_or_else(
            || "the folder above that is named".to_owned(),
            |above| above.display().to_string(),
        );
        if cfg!(windows) {
            return format!(
                "in the properties of {named}, under Security, take from every other account the right to delete, to change permissions and to take ownership, or {elsewhere}"
            );
        }
        let group = any(&[folders::GROUP_WRITE]);
        let command = above
            .and_then(|above| quoted_for(Shell::Posix, &above))
            .map_or_else(
                || format!("take the right to write in {named} from every other account, by hand"),
                |above| {
                    format!(
                        "run chmod {} {}",
                        if group { "g-w" } else { "go-w" },
                        above.word
                    )
                },
            );
        return format!("{command}, where that folder is yours, or {elsewhere}");
    }
    if any(&[
        folders::ENTRY,
        folders::REPARSE,
        folders::UNFOLLOWED,
        "the way to it passes more than",
    ]) {
        let own = place
            .canonicalize()
            .ok()
            .and_then(|own| quoted(&plain(own)))
            .map_or_else(
                || "<folder>".to_owned(),
                |own| format!("{}{}", own.word, own.shell_named()),
            );
        return format!(
            "list the folder by its own path, with hive import transcripts {own}, and take the line {} out of {}",
            place.display(),
            list.display()
        );
    }
    if any(&[folders::GROUP_WRITE]) {
        return quoted_for(Shell::Posix, place).map_or_else(
            || "take the right to write in it from its group, by hand".to_owned(),
            |place| {
                format!(
                    "run chmod g-w {}, which takes the write from its group",
                    place.word
                )
            },
        );
    }
    if any(&[folders::NOT_OWN, folders::DELETED, folders::RETARGETED]) {
        return alone(place, "it");
    }
    if error.kind() == io::ErrorKind::NotADirectory {
        return format!(
            "take the line {} out of {}",
            place.display(),
            list.display()
        );
    }
    // It does not open or read.
    format!(
        "give your own account the right to read {}, and run hive doctor --only import again",
        place.display()
    )
}

/// A canonical path as a person writes it: on Windows without the prefix of its long form, where
/// it names a drive.
fn plain(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => path,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::doctor::report::State;
    use crate::doctor::testing::Fake;
    use crate::import::handle::Handle;
    use crate::import::walk::What;

    /// The judgement of a test: it refuses with its words the way to the folder, or what lies at
    /// one path, and takes everything else.
    #[derive(Default)]
    struct Says {
        way: Option<Why>,
        at: Option<(PathBuf, Why)>,
    }

    /// Why the judgement of a test refuses: its words, or an error of the system.
    enum Why {
        Words(String),
        Code(i32),
    }

    fn refuses(why: &Why) -> io::Error {
        match why {
            Why::Words(words) => io::Error::new(io::ErrorKind::PermissionDenied, words.clone()),
            Why::Code(code) => io::Error::from_raw_os_error(*code),
        }
    }

    fn not_own() -> Why {
        Why::Words(folders::NOT_OWN.to_owned())
    }

    /// The check of the home with `judge` as the judgement.
    fn judged_by(home: &Path, judge: &dyn Judge) -> Check {
        judged(home, &|folder| Ok(look(folder, judge)))
    }

    impl Judge for Says {
        fn way(&self, _: &Path) -> io::Result<()> {
            self.way.as_ref().map_or(Ok(()), |why| Err(refuses(why)))
        }

        fn judge(&self, _: &Handle, path: &Path, _: What) -> io::Result<()> {
            match &self.at {
                Some((at, why)) if at == path => Err(refuses(why)),
                _ => Ok(()),
            }
        }
    }

    /// A home with the folder `name` on its list, which is not made.
    fn listing(test: &str, name: &str) -> (Home, PathBuf) {
        let home = Home::new(test).expect("a home of the test");
        let folder = home.folder().join(name);
        folders::add(home.folder(), HARNESS, &folder).expect("the list is written");
        (home, folder)
    }

    fn advice(check: &Check) -> &str {
        check.advice.as_deref().unwrap_or_default()
    }

    #[test]
    fn a_home_that_lists_no_folder_passes_and_one_that_failed_skips() {
        let home = Home::new("doctor-import-none").expect("a home of the test");
        let machine = Fake::in_folder(home.folder());
        let given = machine.given(home.folder());
        let none = import(&given, &[]);
        assert_eq!(none.state, State::Pass, "{none:?}");
        assert!(none.says.contains("no folder is listed"), "{none:?}");
        let failed = [Check::fail(Id::Home, "it is not there", "make it")];
        assert_eq!(import(&given, &failed).state, State::Skip);
    }

    #[test]
    fn a_listed_folder_that_the_system_judges_safe_passes() {
        let (home, folder) = listing("doctor-import-safe", "transcripts");
        fs::create_dir_all(folder.join("p-one")).expect("the folder");
        let machine = Fake::in_folder(home.folder());
        let check = import(&machine.given(home.folder()), &[]);
        assert_eq!(check.state, State::Pass, "{check:?}");
        assert!(
            check.says.contains(&folder.display().to_string()),
            "{check:?}"
        );
    }

    #[test]
    fn a_folder_that_is_not_there_warns_but_that_of_a_profile_before_its_first_session() {
        let (home, folder) = listing("doctor-import-gone", "profile/projects");
        let gone = judged_by(home.folder(), &Says::default());
        assert_eq!(gone.state, State::Warn, "{gone:?}");
        assert!(gone.says.contains("is not there"), "{gone:?}");
        let list = folders::list_file(home.folder(), HARNESS);
        assert!(
            advice(&gone).contains(&list.display().to_string()),
            "{gone:?}"
        );
        fs::create_dir_all(folder.parent().expect("the profile")).expect("the profile");
        let yet = judged_by(home.folder(), &Says::default());
        assert_eq!(yet.state, State::Pass, "{yet:?}");
        assert!(yet.says.contains("not there yet"), "{yet:?}");
    }

    #[test]
    fn each_folder_is_said_and_one_that_is_refused_does_not_hide_another() {
        let (home, first) = listing("doctor-import-two", "first");
        let second = home.folder().join("second");
        folders::add(home.folder(), HARNESS, &second).expect("the list is written");
        for folder in [&first, &second] {
            fs::create_dir_all(folder).expect("the folder");
        }
        let judge = Says {
            at: Some((first.clone(), not_own())),
            ..Says::default()
        };
        let check = judged_by(home.folder(), &judge);
        assert_eq!(check.state, State::Warn, "never a fail: {check:?}");
        for says in [
            format!(
                "the folder {} is not imported: {}",
                first.display(),
                folders::NOT_OWN
            ),
            format!("the folder {} is imported", second.display()),
        ] {
            assert!(check.says.contains(&says), "{says}: {check:?}");
        }
    }

    #[test]
    fn a_folder_under_a_listed_one_that_is_passed_over_is_named() {
        let (home, folder) = listing("doctor-import-under", "transcripts");
        let under = folder.join("p-one");
        fs::create_dir_all(&under).expect("the folder");
        fs::create_dir_all(folder.join("p-two")).expect("the folder");
        let judge = Says {
            at: Some((under.clone(), not_own())),
            ..Says::default()
        };
        let check = judged_by(home.folder(), &judge);
        assert_eq!(check.state, State::Warn, "{check:?}");
        let says = format!("but {} under it is passed over: ", under.display());
        assert!(check.says.contains(&says), "{says}: {check:?}");
        assert!(
            advice(&check).contains(&under.display().to_string()),
            "{check:?}"
        );
    }

    /// A refusal of a folder above names that folder, and the advice is of that one and never of the
    /// listed folder below it.
    #[test]
    fn a_folder_above_that_is_refused_is_the_one_to_mend() {
        let (home, folder) = listing("doctor-import-above", "above/transcripts");
        fs::create_dir_all(&folder).expect("the folder");
        let above = folder.parent().expect("the folder above");
        for (reason, sign) in [(folders::ABOVE, "go-w"), (folders::GROUP_WRITE, "g-w")] {
            let judge = Says {
                way: Some(Why::Words(format!(
                    "the folder {} above it is refused: {reason}",
                    above.display()
                ))),
                ..Says::default()
            };
            let check = judged_by(home.folder(), &judge);
            assert!(
                !advice(&check).contains(&folder.display().to_string()),
                "{check:?}"
            );
            assert!(
                advice(&check).contains(&above.display().to_string()),
                "{check:?}"
            );
            if cfg!(unix) {
                assert!(
                    advice(&check).contains(&format!("chmod {sign} ")),
                    "{check:?}"
                );
            }
        }
    }

    /// A look that the system stopped for want of open files knows nothing of the rest: it says neither
    /// that the folder is imported nor that it is refused.
    #[test]
    fn a_want_of_open_files_is_no_finding_about_the_folder() {
        let (home, folder) = listing("doctor-import-want", "transcripts");
        let under = folder.join("p-one");
        fs::create_dir_all(&under).expect("the folder");
        // EMFILE, and ERROR_TOO_MANY_OPEN_FILES.
        let code = if cfg!(windows) { 4 } else { 24 };
        for at in [&folder, &under] {
            let judge = Says {
                at: Some((at.clone(), Why::Code(code))),
                ..Says::default()
            };
            let check = judged_by(home.folder(), &judge);
            assert_eq!(check.state, State::Warn, "{check:?}");
            assert!(check.says.contains("not looked at to the end"), "{check:?}");
            for claims in ["is imported,", "is not imported", "refused", "passed over"] {
                assert!(!check.says.contains(claims), "{claims}: {check:?}");
            }
            assert!(!advice(&check).contains("chmod") && !advice(&check).contains("icacls"));
        }
    }

    /// What another program holds is taken later, and no advice changes its rights.
    #[cfg(windows)]
    #[test]
    fn what_another_program_holds_is_taken_later() {
        let (home, folder) = listing("doctor-import-held", "transcripts");
        let under = folder.join("p-one");
        fs::create_dir_all(&under).expect("the folder");
        fs::create_dir_all(folder.join("p-two")).expect("the folder");
        for code in [32, 33] {
            for at in [&folder, &under] {
                let judge = Says {
                    at: Some((at.clone(), Why::Code(code))),
                    ..Says::default()
                };
                let check = judged_by(home.folder(), &judge);
                assert_eq!(check.state, State::Warn, "{check:?}");
                assert!(check.says.contains("looks again later"), "{check:?}");
                assert_eq!(advice(&check), AGAIN);
            }
        }
    }

    /// The look of the check itself has the bound: one that does not come back is given up.
    #[test]
    fn a_look_that_does_not_come_back_is_given_up() {
        let (home, folder) = listing("doctor-import-bound", "transcripts");
        let machine = Fake::in_folder(home.folder());
        let given = machine.given(home.folder());
        let (ends, waits) = std::sync::mpsc::channel::<()>();
        let waits = std::sync::Arc::new(std::sync::Mutex::new(waits));
        let check = bounded(&given, &[], Duration::ZERO, move |_| {
            // Until the test ends, and not for ever where nothing gives it up.
            let waits = waits.lock().expect("one look");
            let _ = waits.recv_timeout(Duration::from_secs(30));
            Seen::Taken
        });
        drop(ends);
        assert_eq!(check.state, State::Warn, "{check:?}");
        let says = format!("{} did not answer", folder.display());
        assert!(check.says.contains(&says), "{check:?}");
    }

    /// A list that is held, or that the system had no open files for, is as it was: nobody is told to
    /// move it away.
    #[test]
    fn a_list_that_is_held_is_not_to_be_moved_away() {
        let list = Path::new("a-list");
        let advice_on = |error: io::Error| {
            let mut findings = Findings::of(Id::Import);
            unread(list, &error, &mut findings);
            advice(&findings.check()).to_owned()
        };
        // EMFILE; ERROR_TOO_MANY_OPEN_FILES, ERROR_SHARING_VIOLATION and ERROR_LOCK_VIOLATION.
        let codes: &[i32] = if cfg!(windows) { &[4, 32, 33] } else { &[24] };
        for code in codes {
            assert_eq!(advice_on(io::Error::from_raw_os_error(*code)), AGAIN);
        }
        let broken = advice_on(io::Error::from(io::ErrorKind::InvalidData));
        assert!(broken.contains("move a-list away"), "{broken}");
    }

    /// A folder and a transcript that are passed over count alike, and what a person can mend is
    /// named before what another program holds.
    #[test]
    fn all_that_is_passed_over_counts_and_what_can_be_mended_is_named() {
        let refused = |path: &str, error: io::Error| walk::Refused {
            path: PathBuf::from(path),
            identity: None,
            above: Vec::new(),
            own: true,
            error,
        };
        let denied = || io::Error::from(io::ErrorKind::PermissionDenied);
        let first_of = |walked: Walked| match seen_under(walked) {
            Seen::Partly { path, more, .. } => (path.display().to_string(), more),
            seen => panic!("{seen:?}"),
        };
        let transcript = Walked {
            refused_transcripts: vec![refused("transcript", denied())],
            ..Walked::default()
        };
        assert_eq!(first_of(transcript), ("transcript".to_owned(), 0));
        // ERROR_SHARING_VIOLATION, which no other system has.
        let held = io::Error::from_raw_os_error(32);
        let first = if cfg!(windows) { "one" } else { "held" };
        let three = Walked {
            refused: vec![refused("held", held)],
            refused_transcripts: vec![refused("one", denied()), refused("two", denied())],
            ..Walked::default()
        };
        assert_eq!(first_of(three), (first.to_owned(), 2));
    }

    #[test]
    fn a_line_that_names_no_folder_is_to_be_taken_out() {
        let error = io::Error::from(io::ErrorKind::NotADirectory);
        let advice = mends(Path::new("a-file"), Path::new("a-list"), &error);
        assert_eq!(advice, "take the line a-file out of a-list");
    }

    #[test]
    fn a_folder_that_does_not_answer_warns_and_the_next_one_is_looked_at() {
        let (home, first) = listing("doctor-import-hangs", "first");
        let second = home.folder().join("second");
        folders::add(home.folder(), HARNESS, &second).expect("the list is written");
        let check = judged(home.folder(), &|folder| {
            if folder == first {
                Err(io::Error::from(io::ErrorKind::TimedOut))
            } else {
                Ok(Seen::Taken)
            }
        });
        assert_eq!(check.state, State::Warn, "{check:?}");
        let says = format!("{} did not answer in 20 seconds", first.display());
        assert!(check.says.contains(&says), "{check:?}");
        let says = format!("{} is imported", second.display());
        assert!(check.says.contains(&says), "{check:?}");
    }

    #[test]
    fn the_advice_is_of_what_the_judgement_names() {
        let (home, folder) = listing("doctor-import-advice", "transcripts");
        fs::create_dir_all(&folder).expect("the folder");
        let said = |why: String| {
            let judge = Says {
                way: Some(Why::Words(why)),
                ..Says::default()
            };
            judged_by(home.folder(), &judge)
        };
        let above = said(format!(
            "the folder /x above it is refused: {}",
            folders::ABOVE
        ));
        assert!(
            advice(&above).contains("the folder above that is named"),
            "{above:?}"
        );
        let list = folders::list_file(home.folder(), HARNESS);
        for why in [
            folders::ENTRY,
            folders::REPARSE,
            folders::UNFOLLOWED,
            "the way to it passes more than 40 links",
        ] {
            let link = said(why.to_owned());
            assert!(
                advice(&link).contains("by its own path")
                    && advice(&link).contains(&list.display().to_string())
                    && !advice(&link).contains(r"\\?\"),
                "{link:?}"
            );
        }
        let group = said(folders::GROUP_WRITE.to_owned());
        assert!(advice(&group).contains("chmod g-w"), "{group:?}");
    }

    #[test]
    fn a_list_that_does_not_read_warns() {
        let (home, _) = listing("doctor-import-list", "transcripts");
        let list = folders::list_file(home.folder(), HARNESS);
        fs::write(&list, [0xff, 0xfe, b'\n']).expect("the list");
        let check = judged_by(home.folder(), &Says::default());
        assert_eq!(check.state, State::Warn, "{check:?}");
        assert!(check.says.contains("does not read"), "{check:?}");
        assert!(
            advice(&check).contains(&list.display().to_string()),
            "{check:?}"
        );
    }

    /// Runs what the advice says to run, in the shell that it names.
    fn follow(advice: &str, here: &Path) {
        let commands = advice.strip_prefix("run ").expect("a command");
        let (commands, _) = commands.split_once(", which ").expect("what it does");
        let commands = commands.strip_suffix(" in PowerShell").unwrap_or(commands);
        for command in commands.split(" and then ") {
            let mut shell = if cfg!(windows) {
                let mut shell = std::process::Command::new("powershell");
                shell.args(["-NoProfile", "-NonInteractive", "-Command"]);
                shell
            } else {
                let mut shell = std::process::Command::new("sh");
                shell.arg("-c");
                shell
            };
            let ran = shell
                .arg(command)
                .current_dir(here)
                .output()
                .expect("the shell runs");
            assert!(ran.status.success(), "{command}: {ran:?}");
        }
    }

    /// Lets everyone write into the folder.
    fn open_to_all(folder: &Path) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(folder, fs::Permissions::from_mode(0o777)).expect("the mode");
        }
        #[cfg(windows)]
        {
            let ran = std::process::Command::new("icacls")
                .arg(folder)
                .args(["/grant", "*S-1-1-0:(OI)(CI)M"])
                .stdout(std::process::Stdio::null())
                .status()
                .expect("icacls runs");
            assert!(ran.success(), "icacls gives everyone the right to write");
        }
    }

    /// The system's own judgement refuses a folder that others may write into, listed or under a listed
    /// one, and the printed line mends it, run in its shell: also where the name of the folder holds a
    /// command, which would leave a file behind if it ran.
    #[test]
    fn the_printed_line_mends_a_folder_and_runs_nothing_of_its_name() {
        let run = if cfg!(windows) { "ni ran" } else { "touch ran" };
        for (n, name) in [
            "transcripts".to_owned(),
            format!("a$({run})b"),
            format!("a'; {run}; 'b"),
            format!("a`{run}`b"),
        ]
        .into_iter()
        .enumerate()
        {
            for under in [false, true] {
                let (home, folder) = if under {
                    listing(&format!("doctor-import-open-{n}-under"), "transcripts")
                } else {
                    listing(&format!("doctor-import-open-{n}"), &name)
                };
                let place = if under { folder.join(&name) } else { folder };
                fs::create_dir_all(&place).expect("the folder");
                open_to_all(&place);
                let machine = Fake::in_folder(home.folder());
                let given = machine.given(home.folder());
                let open = import(&given, &[]);
                assert_eq!(open.state, State::Warn, "{open:?}");
                assert!(open.says.contains(folders::NOT_OWN), "{open:?}");
                follow(advice(&open), home.folder());
                assert!(
                    !home.folder().join("ran").exists(),
                    "the name ran: {open:?}"
                );
                let mended = import(&given, &[]);
                assert_eq!(mended.state, State::Pass, "{mended:?}");
            }
        }
    }
}
