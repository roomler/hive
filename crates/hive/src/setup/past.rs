//! The past sessions of a profile that setup lists for the import.
//!
//! The daemon reads the transcripts under the folders of a list ([`crate::import::folders`]), and
//! setup puts the folder of the projects of each profile that it sets up on it. It does so openly:
//! before and as it lists a folder it says which one, how many conversations lie in it and how large
//! they are, that Hive reads them to show past sessions, that they stay on this machine, and the word
//! that leaves them out, `--no-import`. That choice stands in the record of setup
//! ([`Record::import_asked`]), so a later setup without the word lists nothing where the person left
//! it out.
//!
//! The look at a folder ([`looked`]) is the importer's own, `crate::import::walk::listed` with the
//! judgement of the system. It reads names, sizes and rights, and no byte of a transcript, and has a
//! bound ([`LOOK_MOST`]). A folder that the importer would refuse is not listed, and is no failure of
//! setup: a listed folder that is refused is marked, and what it holds by then stays passed over once
//! its rights are mended.
//!
//! The record names each folder before setup lists it ([`Record::listed`]), and none that was on the
//! list before, so undo takes off what setup put there and nothing of the person's. What Hive read of
//! the transcripts lies in the home, and goes with `--remove-home` alone.
//!
//! [`Record::import_asked`]: super::record::Record::import_asked
//! [`Record::listed`]: super::record::Record::listed

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use hive_claude::adapter::HARNESS;
use hive_claude::transcript::file::Of;

use super::harness::Call;
use crate::doctor::machine::within;
use crate::import::folders::{self, Looks};
use crate::import::walk::{self, Judge, Judged, Looked};

/// The folder of the transcripts in a profile of Claude Code.
pub const PROJECTS: &str = "projects";

/// The most that the look at one folder may take.
pub const LOOK_MOST: Duration = Duration::from_secs(20);

/// What a look at the folder of the projects of a profile found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Past {
    /// The importer takes it. Claude Code makes it at the first session of the profile, so it may not
    /// be there yet.
    Taken {
        /// The conversations in it, each the transcript of a session.
        conversations: u64,
        /// The bytes of every transcript in it, those of the workers of the sessions too.
        bytes: u64,
    },
    /// It is on the list already.
    Listed,
    /// It is not listed: why.
    Left(String),
}

/// The folder of the projects of a profile.
pub fn projects(profile: &Path) -> PathBuf {
    profile.join(PROJECTS)
}

/// Looks at the folder of the projects of a profile, for the list of the home `home`.
pub fn looked(home: &Path, folder: &Path) -> Past {
    match folders::listed(home, HARNESS) {
        Ok(listed) if listed.iter().any(|one| one == folder) => return Past::Listed,
        Ok(_) => {}
        Err(error) => {
            return Past::Left(format!(
                "the list of folders to import {} does not read: {error}",
                folders::list_file(home, HARNESS).display()
            ));
        }
    }
    let of = folder.to_owned();
    within(LOOK_MOST, move || Ok(look(&of, &Looks::default())))
        .unwrap_or_else(|error| Past::Left(error.to_string()))
}

/// The look at `folder`, with `judge` as the judgement.
fn look(folder: &Path, judge: &dyn Judge) -> Past {
    let walked = match walk::listed(folder, judge, Judged::AtTheRead, &BTreeSet::new()) {
        Looked::Walked { walked, .. } => walked,
        Looked::Unread(error) if error.kind() == io::ErrorKind::NotFound => {
            return Past::Taken {
                conversations: 0,
                bytes: 0,
            };
        }
        Looked::Refused { error, .. } | Looked::Unread(error) | Looked::Wanting(error) => {
            return Past::Left(error.to_string());
        }
    };
    if let Some(error) = walked.wanting {
        return Past::Left(error.to_string());
    }
    let sessions = walked
        .found
        .iter()
        .filter(|found| matches!(found.of, Of::Session { .. }));
    Past::Taken {
        conversations: sessions.count() as u64,
        bytes: walked.found.iter().map(|found| found.length).sum(),
    }
}

/// What setup says of a folder that it lists, after the words that say so. Its commands are lines of
/// `call`.
pub fn says(call: &Call, conversations: u64, bytes: u64) -> String {
    let what = match conversations {
        0 => "no conversation is in it yet, and Hive will read those to come".to_owned(),
        1 => format!("Hive reads the 1 conversation in it ({})", size(bytes)),
        many => format!(
            "Hive reads the {many} conversations in it ({})",
            size(bytes)
        ),
    };
    let without = call.line("setup --no-import", &[]);
    format!("{what}, to show past sessions. They stay on this machine. {without} leaves them out")
}

/// What setup says of a folder that it does not list, and how the person lists it later.
pub fn left(call: &Call, folder: &Path, why: &str) -> String {
    format!(
        "the past sessions in {} are not imported: {why}. {} lists it later",
        folder.display(),
        call.on("import transcripts", folder)
    )
}

/// A size as a person reads it.
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return format!("{bytes} bytes");
    }
    // Tenths of the unit, so that no size goes through a float.
    let (mut tenths, mut unit) = (bytes / 100, 0);
    while tenths >= 10_000 && unit + 1 < UNITS.len() {
        tenths /= 1000;
        unit += 1;
    }
    if tenths < 100 {
        format!("{}.{} {}", tenths / 10, tenths % 10, UNITS[unit])
    } else {
        format!("{} {}", tenths / 10, UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::import::handle::Handle;
    use crate::import::walk::What;

    /// The judgement of a test: it refuses the way to the folder where it is told to.
    struct Says(bool);

    impl Judge for Says {
        fn way(&self, _folder: &Path) -> io::Result<()> {
            if self.0 {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    folders::NOT_OWN,
                ));
            }
            Ok(())
        }

        fn judge(&self, _handle: &Handle, _path: &Path, _what: What) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_look_counts_the_conversations_and_the_size_of_every_transcript() {
        let home = Home::new("setup-past-count").expect("a folder of the test");
        let folder = home.folder().join(PROJECTS);
        let taken = |conversations, bytes| Past::Taken {
            conversations,
            bytes,
        };
        assert_eq!(look(&folder, &Says(false)), taken(0, 0), "not made yet");
        let session = "10000000-0000-4000-8000-000000000001";
        let project = folder.join("-work-one");
        let workers = project.join(session).join("subagents");
        fs::create_dir_all(&workers).expect("the folders");
        let write = |file: PathBuf| fs::write(file, "0123456789").expect("a file");
        write(project.join(format!("{session}.jsonl")));
        write(project.join("10000000-0000-4000-8000-000000000002.jsonl"));
        write(project.join("notes.txt"));
        write(workers.join("agent-a1b2c3d4e5f6a7b8c.jsonl"));
        assert_eq!(look(&folder, &Says(false)), taken(2, 30));
        assert_eq!(
            look(&folder, &Says(true)),
            Past::Left(folders::NOT_OWN.to_owned())
        );
    }

    #[test]
    fn a_folder_on_the_list_is_listed_and_a_list_that_does_not_read_is_said() {
        let home = Home::new("setup-past-listed").expect("a folder of the test");
        let folder = home.folder().join(PROJECTS);
        assert!(matches!(looked(home.folder(), &folder), Past::Taken { .. }));
        folders::add(home.folder(), HARNESS, &folder).expect("it is listed");
        assert_eq!(looked(home.folder(), &folder), Past::Listed);
        let list = folders::list_file(home.folder(), HARNESS);
        fs::remove_file(&list).expect("the list goes");
        fs::create_dir(&list).expect("a folder in its place");
        let Past::Left(why) = looked(home.folder(), &folder) else {
            panic!("the list does not read");
        };
        assert!(why.contains("does not read"), "{why}");
    }

    #[test]
    fn a_size_is_said_as_a_person_reads_it() {
        for (bytes, said) in [
            (0, "0 bytes"),
            (999, "999 bytes"),
            (1000, "1.0 KB"),
            (9_990, "9.9 KB"),
            (10_000, "10 KB"),
            (999_999, "999 KB"),
            (1_000_000, "1.0 MB"),
            (12_345_678, "12 MB"),
            (3_400_000_000, "3.4 GB"),
        ] {
            assert_eq!(size(bytes), said, "{bytes}");
        }
    }

    #[test]
    fn what_is_said_names_the_folder_and_the_word_that_leaves_it_out() {
        let folder = Path::new("/work/profile/projects");
        let call = Call {
            program: "hive".into(),
            prefix: None,
            home: None,
            words: crate::setup::harness::Again::default(),
        };
        for (conversations, words) in [
            (0, "no conversation is in it yet"),
            (1, "the 1 conversation in it (1.0 KB)"),
            (12, "the 12 conversations in it (1.0 KB)"),
        ] {
            let says = says(&call, conversations, 1000);
            for part in [
                words,
                "to show past sessions",
                "stay on this machine",
                "--no-import",
            ] {
                assert!(says.contains(part), "{part}: {says}");
            }
        }
        let says = left(&call, folder, "why");
        assert!(
            says.contains("why. hive import transcripts \"/work/profile/projects\""),
            "{says}"
        );
    }
}
