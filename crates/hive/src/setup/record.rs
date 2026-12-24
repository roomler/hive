//! The record of setup: `<home>/setup/install.json`, what setup did, so that undo takes back
//! exactly that and `hive doctor` knows what was asked.
//!
//! Setup writes the record whole before each step that changes the machine and again after it,
//! readable by its owner alone (`crate::daemon::home::write_own` of block B14, through
//! [`super::joins`]). So a setup that stops in the middle leaves a record
//! of every step that ended, and the next setup or undo goes on from there. The step of the path
//! writes the record before each start file as well, so the record names each file that was
//! written, also where a later one fails. A part that a setup
//! finds done already keeps what the record of an earlier setup says of it, so setup run again
//! leaves the record as it was. Undo reads the record, takes each part back, writes the record
//! after each, and removes it last. A home without a record is undone from the layout and from
//! what each part finds by itself: the marked block of a start file, the entry of the folder in
//! the user's `Path`, the entry of the home at logon, Hive's entries in a profile.
//!
//! [`FORMAT`] is the version of the record. A build reads every version that a build ever wrote,
//! and writes its own. The fields only grow, and a reader passes over a field that it does not
//! know. The format stays outside the frozen contract in phase 1 (decision D10 of block B22), held
//! by the golden test of this module.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::joins::{make_own_folder, read_own, write_own};

/// The folder of the records of setup in the home. Block B12 keeps its records under
/// `setup/claude/` in it.
pub const FOLDER: &str = "setup";

/// The file of the record in [`FOLDER`].
pub const FILE: &str = "install.json";

/// The version of the record that this build writes.
pub const FORMAT: u32 = 1;

/// The most bytes of a record that a reader reads: far over what setup writes.
pub const MOST: u64 = 1024 * 1024;

/// What setup did.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Record {
    /// The version of the record.
    pub setup: u32,
    /// The version of Hive that wrote it.
    pub hive: String,
    /// The prefix, where setup ran under one.
    pub prefix: Option<PathBuf>,
    /// The installed program.
    pub program: PathBuf,
    /// The folders that setup made for the binary, the outermost first, which undo removes where
    /// they are empty, the innermost first.
    pub made: Vec<PathBuf>,
    /// Whether setup made the home.
    pub made_home: bool,
    /// What setup did to the path.
    pub path: PathDone,
    /// What setup did for the start at logon, or `None` before that step ended.
    pub logon: Option<LogonDone>,
    /// The profiles of the harness that setup set up, as `--config-dir` named them or as the
    /// environment gave the one.
    pub harness: HarnessDone,
    /// Whether the last setup was asked to set up the harness: `false` where the person passed
    /// `--no-harness`. `None` in the record of a build before this field, which does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness_asked: Option<bool>,
    /// Profiles that this setup did not set up and that its last undo kept the program for, or could
    /// not read. The next undo looks at them as well, whatever the environment names then. They are
    /// no part of the install: nothing else reads them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub looked_at: Vec<PathBuf>,
    /// Whether the past sessions are imported: `false` where the person passed `--no-import`, which
    /// stands for every later setup of the home. `None` where no setup listed a folder yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import_asked: Option<bool>,
    /// The folders that setup put on the list of the import ([`super::past`]), each named before it is
    /// listed. Undo takes these off, and no other.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub listed: Vec<PathBuf>,
}

/// What setup did to the path.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(tag = "done", rename_all = "snake_case")]
pub enum PathDone {
    /// `--no-path`, or the step has written nothing yet: nothing to take back.
    NotAsked,
    /// The folder was on the path already.
    WasThere,
    /// Windows: the value `Path` of `HKCU\Environment` before and after.
    Registry {
        /// The value before, or `None` where there was none.
        before: Option<String>,
        /// The value after.
        after: String,
    },
    /// macOS and Linux: the start files that hold the block. Where the step stopped midway, the
    /// last may lack it, since each is named before it is written.
    Files {
        /// The files.
        files: Vec<FileDone>,
    },
}

/// One start file of a shell that setup wrote the block into.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct FileDone {
    /// The file.
    pub file: PathBuf,
    /// Whether setup made the file.
    pub made: bool,
}

/// What setup did for the start at logon.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogonDone {
    /// `hive daemon install` registered the entry of the home.
    Installed,
    /// `--no-logon`, or a session where the system's start at logon cannot be reached (no user
    /// manager of systemd, a macOS session without its graphical domain): setup started the
    /// daemon once with `hive daemon start`, which `hive setup claude` needs, and undo stops it.
    Started,
}

/// What setup did for the harness.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(tag = "done", rename_all = "snake_case")]
pub enum HarnessDone {
    /// `--no-harness`, or no profile was set up yet: nothing to take back.
    NotAsked,
    /// `hive setup claude` ran for these profiles, or found them set up for this program.
    Claude {
        /// The profiles, as they were named.
        profiles: Vec<PathBuf>,
    },
}

impl Record {
    /// The record of a setup that has done nothing yet.
    pub fn new(prefix: Option<PathBuf>, program: PathBuf) -> Self {
        Self {
            setup: FORMAT,
            hive: env!("CARGO_PKG_VERSION").to_owned(),
            prefix,
            program,
            made: Vec::new(),
            made_home: false,
            path: PathDone::NotAsked,
            logon: None,
            harness: HarnessDone::NotAsked,
            harness_asked: None,
            looked_at: Vec::new(),
            import_asked: None,
            listed: Vec::new(),
        }
    }

    /// The profiles that the record names.
    pub fn profiles(&self) -> &[PathBuf] {
        match &self.harness {
            HarnessDone::NotAsked => &[],
            HarnessDone::Claude { profiles } => profiles,
        }
    }
}

/// The file of the record of a home.
pub fn file(home: &Path) -> PathBuf {
    home.join(FOLDER).join(FILE)
}

/// The format of a record alone, which is read before the rest: a newer format may hold fields
/// that this build does not read.
#[derive(Deserialize)]
struct Format {
    /// The version of the record.
    setup: u32,
}

/// Reads the record of a home: `None` where there is none. The file is read as every file of
/// the home is (`crate::daemon::home::read_own` of block B14): a link, a file that is not the
/// user's own, one that others may write and one of more than [`MOST`] bytes are refused, since
/// the record decides what undo removes and puts back. A record of a newer format than
/// [`FORMAT`] is refused as such, before the rest of it is read, and one that does not read is
/// an error. Each error names the file.
pub fn read(home: &Path) -> io::Result<Option<Record>> {
    let file = file(home);
    let bytes = match read_own(&file, usize::try_from(MOST).unwrap_or(usize::MAX)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(io::Error::new(
                error.kind(),
                format!("the record of setup {} is refused: {error}", file.display()),
            ));
        }
        Ok(bytes) => bytes,
    };
    let unread = |error: serde_json::Error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "the record of setup {} does not read: {error}",
                file.display()
            ),
        )
    };
    let format: Format = serde_json::from_slice(&bytes).map_err(unread)?;
    if format.setup > FORMAT {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "the record of setup {} is of format {}, which a newer Hive wrote: this Hive reads formats up to {FORMAT}",
                file.display(),
                format.setup
            ),
        ));
    }
    serde_json::from_slice(&bytes).map(Some).map_err(unread)
}

/// Writes the record of a home whole, readable by its owner alone, and makes the home and the
/// folder of the record where they are missing, as the home is made.
pub fn write(home: &Path, record: &Record) -> io::Result<()> {
    let mut text = serde_json::to_vec_pretty(record).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("the record of setup does not write as JSON: {error}"),
        )
    })?;
    text.push(b'\n');
    make_own_folder(home)?;
    make_own_folder(&home.join(FOLDER))?;
    write_own(&file(home), &text)
}

/// Removes the record of a home, and its folder where it is empty then. A home without a record
/// is no error.
pub fn remove(home: &Path) -> io::Result<()> {
    let file = file(home);
    let mut beside = file.clone().into_os_string();
    beside.push(".new");
    for path in [file.as_path(), Path::new(&beside)] {
        match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    let folder = home.join(FOLDER);
    let empty = fs::read_dir(&folder).is_ok_and(|mut entries| entries.next().is_none());
    if empty {
        fs::remove_dir(&folder)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use hive_testkit::runner::home::Home;

    use super::*;

    /// A record of format 1 as setup writes it under a prefix on Linux, with invented paths.
    const FORMAT_1: &str = r#"{
  "setup": 1,
  "hive": "0.1.0",
  "prefix": "/work/prefix",
  "program": "/work/prefix/bin/hive",
  "made": [
    "/work/prefix/bin"
  ],
  "made_home": true,
  "path": {
    "done": "files",
    "files": [
      {
        "file": "/work/user/.profile",
        "made": false
      },
      {
        "file": "/work/user/.config/fish/conf.d/hive.fish",
        "made": true
      }
    ]
  },
  "logon": "started",
  "harness": {
    "done": "claude",
    "profiles": [
      "/work/user/.claude"
    ]
  }
}
"#;

    /// The record that [`FORMAT_1`] holds.
    fn format_1() -> Record {
        Record {
            setup: 1,
            hive: "0.1.0".to_owned(),
            prefix: Some(PathBuf::from("/work/prefix")),
            program: PathBuf::from("/work/prefix/bin/hive"),
            made: vec![PathBuf::from("/work/prefix/bin")],
            made_home: true,
            path: PathDone::Files {
                files: vec![
                    FileDone {
                        file: PathBuf::from("/work/user/.profile"),
                        made: false,
                    },
                    FileDone {
                        file: PathBuf::from("/work/user/.config/fish/conf.d/hive.fish"),
                        made: true,
                    },
                ],
            },
            logon: Some(LogonDone::Started),
            harness: HarnessDone::Claude {
                profiles: vec![PathBuf::from("/work/user/.claude")],
            },
            harness_asked: None,
            looked_at: Vec::new(),
            import_asked: None,
            listed: Vec::new(),
        }
    }

    #[test]
    fn a_record_says_whether_the_harness_was_asked_for_and_one_from_before_does_not() {
        let home = Home::new("setup-record-asked").expect("a folder of the test");
        for asked in [None, Some(false), Some(true)] {
            let mut record = format_1();
            record.harness_asked = asked;
            write(home.folder(), &record).expect("the record is written");
            let text = fs::read_to_string(file(home.folder())).expect("the record reads");
            assert_eq!(text.contains("harness_asked"), asked.is_some(), "{text}");
            assert_eq!(read(home.folder()).expect("it reads"), Some(record));
        }
    }

    #[test]
    fn a_record_reads_back_as_written() {
        let home = Home::new("setup-record").expect("a folder of the test");
        let home = home.folder().join("home");
        let mut record = Record::new(None, home.join("bin").join("hive"));
        record.path = PathDone::Registry {
            before: None,
            after: r"C:\work\bin".to_owned(),
        };
        record.logon = Some(LogonDone::Installed);
        write(&home, &record).expect("the record is written, and its home made");
        assert_eq!(read(&home).expect("the record reads"), Some(record.clone()));
        record.made_home = true;
        write(&home, &record).expect("the record is written again");
        assert_eq!(read(&home).expect("the record reads"), Some(record));
        let names: Vec<_> = fs::read_dir(home.join(FOLDER))
            .expect("the folder of the record lists")
            .map(|entry| entry.expect("an entry").file_name())
            .collect();
        assert_eq!(names, [FILE], "nothing is left beside the record");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(file(&home))
                .expect("the record is there")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600, "the record is its owner's alone");
        }
        remove(&home).expect("the record is removed");
        assert_eq!(read(&home).expect("a home without a record reads"), None);
        assert!(
            !home.join(FOLDER).exists(),
            "the folder of the record goes with it where it is empty"
        );
        assert!(home.is_dir(), "the home stays");
    }

    #[test]
    fn a_record_of_format_1_reads() {
        let home = Home::new("setup-record-golden").expect("a folder of the test");
        let folder = home.folder().join(FOLDER);
        fs::create_dir_all(&folder).expect("the folder of the record is made");
        fs::write(folder.join(FILE), FORMAT_1).expect("the golden record is written");
        assert_eq!(read(home.folder()).expect("it reads"), Some(format_1()));
        let written = serde_json::to_string_pretty(&format_1()).expect("it writes") + "\n";
        assert_eq!(
            written, FORMAT_1,
            "this build writes format 1 as the golden text holds it"
        );
        let newer = FORMAT_1.replacen("\"setup\": 1", "\"setup\": 2", 1);
        fs::write(folder.join(FILE), &newer).expect("a record of a newer format is written");
        let refused = read(home.folder()).expect_err("a newer format is refused");
        assert!(
            refused.to_string().contains("newer Hive"),
            "the refusal says why: {refused}"
        );
        // A newer format whose fields this build cannot read says that it is newer, and not that
        // it does not read.
        let newer_shape = newer.replacen("\"made_home\": true", "\"made_home\": \"later\"", 1);
        assert_ne!(newer_shape, newer, "the golden record names made_home");
        fs::write(folder.join(FILE), newer_shape).expect("a record of a newer shape is written");
        let refused = read(home.folder()).expect_err("a newer shape is refused");
        assert!(
            refused.to_string().contains("newer Hive"),
            "the refusal of a newer shape says why: {refused}"
        );
        let grown = FORMAT_1.replacen("\"setup\": 1,", "\"setup\": 1,\n  \"later\": [],", 1);
        fs::write(folder.join(FILE), grown).expect("a record with a later field is written");
        assert_eq!(
            read(home.folder()).expect("a field that this build does not know is passed over"),
            Some(format_1())
        );
    }

    #[test]
    #[cfg(unix)]
    fn a_record_that_is_a_link_is_refused() {
        let home = Home::new("setup-record-link").expect("a folder of the test");
        let folder = home.folder().join(FOLDER);
        fs::create_dir_all(&folder).expect("the folder of the record is made");
        let elsewhere = home.folder().join("elsewhere.json");
        fs::write(&elsewhere, FORMAT_1).expect("a record elsewhere is written");
        std::os::unix::fs::symlink(&elsewhere, folder.join(FILE)).expect("the link is made");
        let refused = read(home.folder()).expect_err("a record that is a link is refused");
        assert!(
            refused
                .to_string()
                .contains(&file(home.folder()).display().to_string()),
            "the refusal names the file: {refused}"
        );
    }

    #[test]
    fn a_record_that_others_may_change_is_refused_and_written_anew_as_its_owners() {
        let home = Home::new("setup-record-others").expect("a folder of the test");
        let home = home.folder().join("home");
        let record = Record::new(None, home.join("bin").join("hive"));
        write(&home, &record).expect("the record is written");
        super::super::joins::let_others_write(&file(&home));
        let refused = read(&home).expect_err("a record that others may change is refused");
        assert!(
            refused
                .to_string()
                .contains(&file(&home).display().to_string()),
            "the refusal names the file: {refused}"
        );
        // Setup writes the record anew, as its owner's alone, over the one that others may change.
        write(&home, &record).expect("the record is written again");
        assert_eq!(read(&home).expect("the record reads"), Some(record));
    }

    #[test]
    fn a_home_without_a_record_reads_none() {
        let home = Home::new("setup-record-none").expect("a folder of the test");
        assert_eq!(read(home.folder()).expect("it reads"), None);
        assert_eq!(
            read(&home.folder().join("missing")).expect("a missing home reads"),
            None
        );
        remove(home.folder()).expect("removing no record is no error");
    }
}
