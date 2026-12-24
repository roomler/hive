//! The files of the last readings of the status line under `<home>/statusline/<harness>/`, which
//! the daemon sweeps at its start.
//!
//! No code of this tree writes them. The status line command of the adapter of Claude Code (block
//! B12) is to keep there one file for each session, with the last reading that the daemon took,
//! and the hook of the end of a session is to remove the file of that session; a session whose end
//! never came, as one whose harness was killed, leaves its file behind. So each start of the daemon
//! removes every file in the folder of a harness that was last written more than [`KEPT`] before
//! the start, by the clock of the daemon, whatever wrote it. A file that goes too soon costs one
//! more post and nothing else: the next run of the status line of its session finds no file and
//! posts its reading again, which the daemon takes as one more reading.
//!
//! The sweep lists the folder of each harness and nothing below it, follows no link, and leaves
//! what is no file. Where a link stands in the place of `statusline` itself, it lists nothing, as
//! what the link leads to is not of the home. A file whose time it cannot read, or that it cannot
//! remove, stays, and the start says how many stayed so; a start never fails for the sweep.

use std::fs;
use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hive_core::time::Timestamp;

/// The folder of the home that holds the files of the readings, a folder for each harness, which
/// the status line command writes (block B12).
pub const READINGS: &str = "statusline";

/// How long the file of a reading stays after its last write: a week. A session that the person
/// leaves open that long without a change of its reading posts its reading once more.
pub const KEPT: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// What a sweep did.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Swept {
    /// The files that it removed.
    pub removed: usize,
    /// The files and the folders that it could not read or remove, which stay.
    pub left: usize,
}

/// Removes each file of a reading in `home` that was last written more than [`KEPT`] before `now`
/// (the module doc).
pub fn sweep(home: &Path, now: Timestamp) -> Swept {
    let mut swept = Swept::default();
    let readings = home.join(READINGS);
    // `read_dir` follows a link in this place, unlike the types of the entries below.
    if fs::symlink_metadata(&readings).is_ok_and(|kind| !kind.is_dir()) {
        return swept;
    }
    let harnesses = match fs::read_dir(&readings) {
        Ok(harnesses) => harnesses,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return swept,
        Err(_) => {
            swept.left += 1;
            return swept;
        }
    };
    for harness in harnesses {
        // The type of an entry is that of the entry itself, so a link is no folder here.
        let Ok(harness) = harness else {
            swept.left += 1;
            continue;
        };
        match harness.file_type() {
            Ok(kind) if kind.is_dir() => {}
            Ok(_) => continue,
            Err(_) => {
                swept.left += 1;
                continue;
            }
        }
        let Ok(files) = fs::read_dir(harness.path()) else {
            swept.left += 1;
            continue;
        };
        for file in files {
            let Ok(file) = file else {
                swept.left += 1;
                continue;
            };
            match file.file_type() {
                Ok(kind) if kind.is_file() => {}
                Ok(_) => continue,
                Err(_) => {
                    swept.left += 1;
                    continue;
                }
            }
            match file.metadata().and_then(|metadata| metadata.modified()) {
                Ok(written) if old(written, now) => match fs::remove_file(file.path()) {
                    Ok(()) => swept.removed += 1,
                    // The hook of the end of its session removed it meanwhile.
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(_) => swept.left += 1,
                },
                Ok(_) => {}
                Err(_) => swept.left += 1,
            }
        }
    }
    swept
}

/// What the start says of a sweep that left files it should have removed, or `None` where it left
/// none.
pub fn said(home: &Path, swept: Swept) -> Option<String> {
    (swept.left > 0).then(|| {
        format!(
            "hive daemon: {} of the files of the last readings of the status line under {} could not be read or removed, and stay",
            swept.left,
            home.join(READINGS).display()
        )
    })
}

/// Whether a file last written at `written` was written more than [`KEPT`] before `now`. A time
/// before 1970, or one that a count of milliseconds does not hold, is no time that the sweep
/// reads, and its file stays.
fn old(written: SystemTime, now: Timestamp) -> bool {
    let Some(millis) = written
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|since| i64::try_from(since.as_millis()).ok())
    else {
        return false;
    };
    let kept = i64::try_from(KEPT.as_millis()).unwrap_or(i64::MAX);
    now.unix_millis().saturating_sub(millis) > kept
}

#[cfg(test)]
mod tests {
    use std::fs::File;

    use hive_claude::adapter::HARNESS;
    use hive_testkit::runner::home::Home;

    use super::*;

    /// The start of the daemon of a test.
    const NOW_MS: i64 = 1_893_456_000_000;

    /// The time of the start of the daemon of a test.
    fn now() -> Timestamp {
        Timestamp::from_unix_millis(NOW_MS).expect("a time")
    }

    /// Writes a file at `path` whose last write was `ago` before [`NOW_MS`].
    fn written_ago(path: &Path, ago: Duration) {
        let at = UNIX_EPOCH + Duration::from_millis(NOW_MS.unsigned_abs()) - ago;
        let file = File::create(path).expect("the file is made");
        file.set_modified(at).expect("the time of the file is set");
    }

    /// The names of the files under a folder, as text, in order.
    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .expect("the folder is there")
            .map(|entry| {
                entry
                    .expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_sweep_removes_the_readings_older_than_a_week_of_every_harness_and_nothing_else() {
        let home = Home::new("readings").expect("a home of the test");
        let readings = home.folder().join(READINGS);
        let claude = readings.join(HARNESS);
        let other = readings.join("another-harness");
        for folder in [&claude, &other, &claude.join("a-folder")] {
            fs::create_dir_all(folder).expect("the folder is made");
        }
        let second = Duration::from_secs(1);
        written_ago(&claude.join("old"), KEPT + second);
        written_ago(&claude.join("old.new"), KEPT + second);
        written_ago(&claude.join("recent"), KEPT - second);
        written_ago(&other.join("old"), KEPT + second);
        written_ago(&readings.join("beside"), KEPT + second);
        written_ago(&claude.join("a-folder").join("below"), KEPT + second);
        assert_eq!(
            sweep(home.folder(), now()),
            Swept {
                removed: 3,
                left: 0
            }
        );
        assert_eq!(names(&claude), ["a-folder", "recent"]);
        assert_eq!(names(&other), Vec::<String>::new());
        assert_eq!(
            names(&readings),
            ["another-harness", "beside", "claude-code"],
            "a file that is no harness's folder stays"
        );
        assert_eq!(names(&claude.join("a-folder")), ["below"]);
        assert_eq!(said(home.folder(), sweep(home.folder(), now())), None);
    }

    /// A link in the place of the folder of the readings leads out of the home: no file behind it
    /// goes, however old, and once the folder stands there itself the same file does.
    #[test]
    fn nothing_is_swept_behind_a_link_in_the_place_of_the_folder() {
        let home = Home::new("readings-link").expect("a home of the test");
        let readings = home.folder().join(READINGS);
        let away = home.folder().join("away");
        fs::create_dir_all(away.join(HARNESS)).expect("the folder is made");
        written_ago(
            &away.join(HARNESS).join("old"),
            KEPT + Duration::from_secs(1),
        );
        link_to_folder(&away, &readings);
        assert_eq!(sweep(home.folder(), now()), Swept::default());
        assert_eq!(names(&away.join(HARNESS)), ["old"]);
        #[cfg(unix)]
        fs::remove_file(&readings).expect("the link is removed");
        #[cfg(windows)]
        fs::remove_dir(&readings).expect("the link is removed");
        fs::rename(&away, &readings).expect("the folder is moved");
        assert_eq!(
            sweep(home.folder(), now()),
            Swept {
                removed: 1,
                left: 0
            }
        );
    }

    /// A link at `link` to the folder `target`: a junction on Windows, which each user may make.
    fn link_to_folder(target: &Path, link: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).expect("the link is made");
        #[cfg(windows)]
        {
            // `mklink` reads a `/` as the start of a switch, so each path is written with the
            // separator of the system alone.
            let made = std::process::Command::new("cmd")
                .args(["/D", "/C", "mklink", "/J"])
                .arg(link.components().collect::<std::path::PathBuf>())
                .arg(target.components().collect::<std::path::PathBuf>())
                .output()
                .expect("mklink runs");
            assert!(made.status.success(), "a junction is made: {made:?}");
        }
    }

    #[test]
    fn a_home_without_readings_is_swept_of_nothing() {
        let home = Home::new("no-readings").expect("a home of the test");
        assert_eq!(sweep(home.folder(), now()), Swept::default());
    }

    #[test]
    fn a_file_written_after_the_start_or_before_1970_stays() {
        let start = now();
        let in_the_future =
            UNIX_EPOCH + Duration::from_millis(NOW_MS.unsigned_abs()) + Duration::from_secs(60);
        assert!(!old(in_the_future, start));
        assert!(!old(UNIX_EPOCH - Duration::from_secs(1), start));
        assert!(old(UNIX_EPOCH, start));
    }

    #[test]
    fn what_stayed_is_said_once_with_its_count() {
        let home = Path::new("home");
        assert_eq!(said(home, Swept::default()), None);
        let line = said(
            home,
            Swept {
                removed: 1,
                left: 2,
            },
        )
        .expect("a line");
        assert!(line.starts_with("hive daemon: 2 of the files"), "{line}");
    }
}
