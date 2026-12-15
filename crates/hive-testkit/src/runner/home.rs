//! A temporary home for one test.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use super::process::until;

/// The homes that this process made: the count in the name of the next one.
static MADE: AtomicU64 = AtomicU64::new(0);

/// The longest word in the name of a home.
const WORD_MOST: usize = 32;

/// How long a drop tries to remove a home, by the real clock: a bound of the end of a test that
/// its caller counts, as the live play of the skeleton counts the homes of its play and of its
/// daemon.
pub const REMOVE_WAIT: Duration = Duration::from_secs(1);

/// The pause between two tries to remove a home.
const TRY_PAUSE: Duration = Duration::from_millis(50);

/// A folder of one test, made empty under the temporary folder of the system and removed when the
/// test lets it go. Its name holds the id of the process and a count, and nothing of a clock.
pub struct Home {
    folder: PathBuf,
}

impl Home {
    /// A new empty home, with this word in its name: `hive-<word>-<process>-<count>` in the
    /// temporary folder of the system. The word is 1 to 32 of `a` to `z`, `0` to `9` and `-`, so
    /// that a home lies in that folder and nowhere else; another is refused as `InvalidInput`. A
    /// folder of that name that a process before this one left, whose id the system gave again,
    /// is emptied first.
    pub fn new(word: &str) -> io::Result<Self> {
        let plain = (1..=WORD_MOST).contains(&word.len())
            && word
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if !plain {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{word:?} is no word of a home: 1 to {WORD_MOST} of a-z, 0-9 and -"),
            ));
        }
        let count = MADE.fetch_add(1, Ordering::Relaxed);
        let folder =
            std::env::temp_dir().join(format!("hive-{word}-{}-{count}", std::process::id()));
        match std::fs::remove_dir_all(&folder) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        std::fs::create_dir_all(&folder)?;
        Ok(Self { folder })
    }

    /// The folder.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Removes the folder with all it holds, and tries again a pause apart where the system
    /// refuses, until `wait` has passed by the real clock ([`until`]). Where the folder is still
    /// there then, it gives the last refusal, with the folder and the wait.
    fn remove_within(&self, wait: Duration) -> io::Result<()> {
        let mut refused = None;
        let removed = until(wait, TRY_PAUSE, || {
            match std::fs::remove_dir_all(&self.folder) {
                Ok(()) => Some(()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Some(()),
                Err(error) => {
                    refused = Some(error);
                    None
                }
            }
        });
        if removed.is_some() {
            return Ok(());
        }
        let kind = refused
            .as_ref()
            .map_or(io::ErrorKind::Other, io::Error::kind);
        let why = refused.map_or_else(
            || "no try was refused".to_owned(),
            |error| error.to_string(),
        );
        Err(io::Error::new(
            kind,
            format!(
                "the home {} was not removed within {wait:?}: {why}",
                self.folder.display()
            ),
        ))
    }
}

impl Drop for Home {
    /// Removes the folder with all it holds. Where the system refuses, as Windows does for a while
    /// for a file that a process held open as it was ended, the drop tries again, a pause apart,
    /// for `REMOVE_WAIT` by the real clock. A home that is still there then is left, and the
    /// drop says so on standard error, with the folder and the last refusal.
    fn drop(&mut self) {
        if let Err(why) = self.remove_within(REMOVE_WAIT) {
            eprintln!("hive-testkit: {why}, and it is left in the temporary folder");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn a_home_is_empty_and_gone_after_its_test() {
        let home = Home::new("gone").expect("a home");
        let folder = home.folder().to_owned();
        assert!(folder.is_dir(), "a home is a folder: {}", folder.display());
        assert_eq!(
            std::fs::read_dir(&folder).expect("the home reads").count(),
            0,
            "a home starts empty"
        );
        assert_eq!(
            folder.parent(),
            Some(std::env::temp_dir().as_path()),
            "a home lies in the temporary folder of the system"
        );
        let name = folder
            .file_name()
            .expect("a home has a name")
            .to_string_lossy()
            .into_owned();
        assert!(
            name.starts_with("hive-gone-") && name.contains(&format!("-{}-", std::process::id())),
            "the name of a home holds its word and the id of its process: {name}"
        );
        std::fs::create_dir_all(folder.join("deep").join("deeper")).expect("folders in the home");
        std::fs::write(folder.join("deep").join("deeper").join("file"), b"text")
            .expect("a file in the home");
        drop(home);
        assert!(
            !folder.exists(),
            "a home that its test let go is gone with all it held: {}",
            folder.display()
        );
    }

    #[test]
    fn two_homes_of_one_process_differ() {
        let first = Home::new("same").expect("a home");
        let second = Home::new("same").expect("a second home");
        assert_ne!(first.folder(), second.folder(), "two homes of one word");
        assert!(first.folder().is_dir() && second.folder().is_dir());
        let homes: Vec<Home> = std::thread::scope(|scope| {
            let made: Vec<_> = (0..8)
                .map(|_| {
                    scope.spawn(|| {
                        (0..8)
                            .map(|_| Home::new("same").expect("a home of a thread"))
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            made.into_iter()
                .flat_map(|thread| thread.join().expect("a thread that makes homes"))
                .collect()
        });
        let folders: BTreeSet<&Path> = homes.iter().map(Home::folder).collect();
        assert_eq!(
            folders.len(),
            homes.len(),
            "the homes that eight threads made at once differ"
        );
        drop(second);
        assert!(
            first.folder().is_dir(),
            "the drop of one home leaves another"
        );
    }

    /// A home that holds a file that a process holds open, with no share of its deletion, as
    /// Windows keeps a file of a process that was ended for a while, is not removed, and the
    /// removal says which home and how long it tried; it goes once nothing holds it.
    #[cfg(windows)]
    #[test]
    fn a_home_that_is_held_says_that_it_was_not_removed() {
        use std::os::windows::fs::OpenOptionsExt;

        let home = Home::new("held").expect("a home");
        let held = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .share_mode(0)
            .open(home.folder().join("held"))
            .expect("a file of the home, held open with no share");
        let wait = Duration::from_millis(200);
        let refused = home
            .remove_within(wait)
            .expect_err("a home with a file that is held open with no share is not removed");
        let said = refused.to_string();
        assert!(
            said.contains(&home.folder().display().to_string())
                && said.contains(&format!("was not removed within {wait:?}")),
            "the failure of the removal names the home and how long it tried: {said}"
        );
        drop(held);
        let folder = home.folder().to_owned();
        drop(home);
        assert!(
            !folder.exists(),
            "a home goes once nothing holds it: {}",
            folder.display()
        );
    }

    #[test]
    fn a_word_that_could_lead_out_of_the_temporary_folder_is_refused() {
        for word in [
            "",
            "..",
            "a/b",
            "a\\b",
            "Big",
            "a b",
            &"x".repeat(WORD_MOST + 1),
        ] {
            let refused = Home::new(word).err();
            assert_eq!(
                refused.map(|error| error.kind()),
                Some(io::ErrorKind::InvalidInput),
                "{word:?} is no word of a home"
            );
        }
    }
}
