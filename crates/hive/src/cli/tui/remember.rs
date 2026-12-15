//! The narrowing that the person chose last, kept for the next start of the cockpit in the home:
//! `tui.json`, `{"projects":["<id>",...]}`.
//!
//! It is written as a file of the home is: a new file beside it, under a name of the process's
//! own, for its owner alone, then moved into place. The file beside is made new, after whatever
//! stood at its name is removed, so that nothing is written through a link, and the move replaces
//! a link at `tui.json` without following it. On Windows the file has the rights that the home
//! hands down, which are its owner's alone where the daemon made the home. At the join with B14
//! the writing is `home::write_own_file`.
//!
//! It is read as `api.json` is read: no link is followed and nothing waits, so a link or a FIFO
//! named `tui.json` is no choice. Only ids are kept, never a name, so a project that moved or was
//! renamed stays chosen, and one that is gone is dropped at the next start. A file that does not
//! read, or that is longer than [`FILE_MOST`], is taken for no choice: all projects.

use std::fs::{self, File};
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};

use hive_api::contract::query::ProjectSet;
use hive_core::id::ProjectId;

/// The name of the file in the home.
pub const FILE: &str = "tui.json";

/// The most bytes of the file that are read.
pub const FILE_MOST: u64 = 64 * 1024;

/// The choice kept in `home`, or `None` where there is none or it does not read.
pub fn read(home: &Path) -> Option<ProjectSet> {
    let file = opened(&home.join(FILE)).ok()?;
    let metadata = file.metadata().ok()?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return None;
    }
    let mut text = Vec::new();
    file.take(FILE_MOST + 1).read_to_end(&mut text).ok()?;
    if u64::try_from(text.len()).ok()? > FILE_MOST {
        return None;
    }
    let value: serde_json::Value = serde_json::from_slice(&text).ok()?;
    let ids = value.as_object()?.get("projects")?.as_array()?;
    let mut set = ProjectSet::default();
    for id in ids {
        set.0.insert(id.as_str()?.parse::<ProjectId>().ok()?);
    }
    Some(set)
}

/// Keeps `set` in `home`. An empty set, for all, removes the file.
pub fn write(home: &Path, set: &ProjectSet) -> io::Result<()> {
    let path = home.join(FILE);
    if set.0.is_empty() {
        return match fs::remove_file(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        };
    }
    let ids: Vec<String> = set.0.iter().map(ToString::to_string).collect();
    let text =
        serde_json::to_vec(&serde_json::json!({ "projects": ids })).map_err(io::Error::other)?;
    let beside = beside(home);
    // What stands at the name beside, left by an earlier process of the same number or put there,
    // goes first, and the file is created where none is: one that comes back in between fails.
    match fs::remove_file(&beside) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let written = created(&beside)
        .and_then(|mut file| file.write_all(&text))
        .and_then(|()| fs::rename(&beside, &path));
    if written.is_err() {
        let _ = fs::remove_file(&beside);
    }
    written
}

/// The name beside the file, of this process's own.
fn beside(home: &Path) -> PathBuf {
    home.join(format!("{FILE}.{}.new", std::process::id()))
}

/// Creates the file at `path`, which is not there, for writing: never through a link, and on the
/// systems that have file modes readable and writable by its owner alone.
fn created(path: &Path) -> io::Result<File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    options.open(path)
}

/// Opens the file at `path` to read it, as `api.json` is opened: without following a link and
/// without waiting on it.
fn opened(path: &Path) -> io::Result<File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        options.custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT);
    }
    options.open(path)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home;

    use super::*;

    /// The project numbered `n`.
    fn project(n: u8) -> ProjectId {
        let made = Timestamp::from_unix_millis(1_765_000_000_000).unwrap();
        ProjectId::new(made, [4, n, 0, 0, 0, 0, 0, 0, 0, 0])
    }

    #[test]
    fn a_choice_is_kept_and_read_at_the_next_start() {
        let home = Home::new("tui-remember").unwrap();
        assert_eq!(read(home.folder()), None);

        let chosen = ProjectSet(BTreeSet::from([project(1), project(2)]));
        write(home.folder(), &chosen).unwrap();
        assert_eq!(read(home.folder()), Some(chosen.clone()));
        // Only the ids are kept, and nothing is left beside the file.
        let text = fs::read_to_string(home.folder().join(FILE)).unwrap();
        assert_eq!(
            text,
            format!(r#"{{"projects":["{}","{}"]}}"#, project(1), project(2))
        );
        assert!(!beside(home.folder()).exists());
        assert_eq!(
            fs::read_dir(home.folder()).unwrap().count(),
            1,
            "nothing but the file"
        );

        // A new choice takes the place of the last.
        let one = ProjectSet(BTreeSet::from([project(3)]));
        write(home.folder(), &one).unwrap();
        assert_eq!(read(home.folder()), Some(one));

        // All removes the file, and a second time does no harm.
        write(home.folder(), &ProjectSet::default()).unwrap();
        assert!(!home.folder().join(FILE).exists());
        write(home.folder(), &ProjectSet::default()).unwrap();
        assert_eq!(read(home.folder()), None);
    }

    #[test]
    fn a_file_that_does_not_read_is_no_choice() {
        let home = Home::new("tui-remember").unwrap();
        let id = project(1).to_string();
        let long = format!(
            r#"{{"projects":["{id}"],"pad":"{}"}}"#,
            "x".repeat(usize::try_from(FILE_MOST).unwrap())
        );
        for text in [
            "",
            "not json",
            "[]",
            r#"{"projects":"all"}"#,
            r#"{"projects":["media"]}"#,
            r#"{"projects":[7]}"#,
            r#"{"chosen":[]}"#,
            long.as_str(),
        ] {
            fs::write(home.folder().join(FILE), text).unwrap();
            assert_eq!(read(home.folder()), None, "{:.40}", text);
        }
        // The same file, under the most, reads.
        fs::write(
            home.folder().join(FILE),
            format!(r#"{{"projects":["{id}"],"pad":"x"}}"#),
        )
        .unwrap();
        assert_eq!(
            read(home.folder()),
            Some(ProjectSet(BTreeSet::from([project(1)])))
        );
    }

    #[test]
    fn a_link_beside_the_file_or_at_it_is_not_written_through() {
        let home = Home::new("tui-remember-links").unwrap();
        let others = Home::new("tui-remember-others").unwrap();
        let kept = |name: &str| {
            let path = others.folder().join(name);
            fs::write(&path, "kept").unwrap();
            path
        };
        // A hard link at the name beside, and one at the file, to files of another folder.
        fs::hard_link(kept("beside.txt"), beside(home.folder())).unwrap();
        fs::hard_link(kept("at.txt"), home.folder().join(FILE)).unwrap();
        let chosen = ProjectSet(BTreeSet::from([project(1)]));
        write(home.folder(), &chosen).unwrap();
        for name in ["beside.txt", "at.txt"] {
            assert_eq!(
                fs::read_to_string(others.folder().join(name)).unwrap(),
                "kept",
                "{name}: no link is written through"
            );
        }
        assert_eq!(read(home.folder()), Some(chosen));
        assert!(!beside(home.folder()).exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(home.folder().join(FILE))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600, "for its owner alone: {mode:o}");
            // A link of the system at the name beside, to a file that is not there, is not
            // followed to make it.
            let pointed = others.folder().join("made.txt");
            std::os::unix::fs::symlink(&pointed, beside(home.folder())).unwrap();
            write(home.folder(), &ProjectSet(BTreeSet::from([project(2)]))).unwrap();
            assert!(!pointed.exists(), "no file is made through a link");
            assert_eq!(
                read(home.folder()),
                Some(ProjectSet(BTreeSet::from([project(2)])))
            );
        }
    }

    #[test]
    fn a_link_named_tui_json_is_no_choice() {
        let home = Home::new("tui-remember-read-link").unwrap();
        let others = Home::new("tui-remember-read-other").unwrap();
        let chosen = ProjectSet(BTreeSet::from([project(1)]));
        write(others.folder(), &chosen).unwrap();
        let pointed = others.folder().join(FILE);
        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink(&pointed, home.folder().join(FILE)).is_ok();
        // Windows makes a link for a user who holds the right to, or in its mode for developers.
        #[cfg(windows)]
        let linked = std::os::windows::fs::symlink_file(&pointed, home.folder().join(FILE)).is_ok();
        #[cfg(unix)]
        assert!(linked, "a link is made");
        if linked {
            assert_eq!(read(home.folder()), None, "no link is followed");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_fifo_named_tui_json_is_no_choice_and_nothing_waits_on_it() {
        use std::os::unix::fs::OpenOptionsExt as _;
        use std::sync::mpsc;

        let home = Home::new("tui-remember-fifo").unwrap();
        let fifo = home.folder().join(FILE);
        crate::daemon::home::testing::fifo::make(&fifo);
        let folder = home.folder().to_path_buf();
        let (sent, came) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = sent.send(read(&folder));
        });
        let wait = std::time::Duration::from_secs(10);
        match came.recv_timeout(wait) {
            Ok(read) => assert_eq!(read, None, "a FIFO is no plain file"),
            Err(why) => {
                // A writer lets the reader that waits go.
                let _ = fs::OpenOptions::new()
                    .write(true)
                    .custom_flags(libc::O_NONBLOCK)
                    .open(&fifo);
                panic!("the reader still waits {wait:?} on a FIFO named tui.json: {why}");
            }
        }
    }
}
