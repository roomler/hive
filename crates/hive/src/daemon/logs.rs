//! The log of the daemon in its home: what it says, in files that rotate.
//!
//! A daemon that runs in the foreground says what it says on its standard error, as the walking
//! skeleton did. A daemon that runs detached, as `hive daemon start` and the start at logon run it,
//! has no standard error that anyone reads, so the writer of diagnostics writes to
//! `<home>/logs/daemon.log` instead ([`Rotating`]). Both pass through the same queue
//! (`diagnostics.rs`), so no request waits on a disk either.
//!
//! Each line starts with the time of the clock of the daemon when the writer took it, in UTC
//! ([`Stamped`]). A line holds no token, no code and no credential: the door and the server print
//! none.
//!
//! # Rotation
//!
//! A file is rotated by its size, never by a time, so the rotation reads no clock. Before a write
//! that would take `daemon.log` past [`Rotation::most`] bytes, `daemon.<n>.log` becomes
//! `daemon.<n + 1>.log` for each kept file, the oldest past [`Rotation::kept`] is removed,
//! `daemon.log` becomes `daemon.1.log`, and a new `daemon.log` is begun. So the logs of a home take
//! at most `most * (kept + 1)` bytes. A rename that the system refuses, as Windows refuses one of a
//! file that another program holds open, leaves the files as they are: the writer goes on in
//! `daemon.log`, says once that the rotation failed, and tries again at the next bound.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read as _, Seek as _, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hive_core::clock::Clock;

use super::home::make_own_folder;

/// The folder of the logs in the home.
pub const LOGS: &str = "logs";

/// The file that a running daemon writes.
pub const LOG_FILE: &str = "daemon.log";

/// The bounds of the logs of a home.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rotation {
    /// The most bytes of one file.
    pub most: u64,
    /// How many rotated files are kept beside the one that is written.
    pub kept: u32,
}

impl Rotation {
    /// The bounds of the daemon: 8 MiB a file and four files kept, at most 40 MiB.
    pub const DAEMON: Self = Self {
        most: 8 * 1024 * 1024,
        kept: 4,
    };
}

/// The files of the logs of a home, as a sink of the writer of diagnostics
/// (`Queue::write_to`), which writes from its thread alone.
#[derive(Debug)]
pub struct Rotating {
    folder: PathBuf,
    rotation: Rotation,
    file: Option<File>,
    /// The bytes of `daemon.log`.
    written: u64,
    /// The size past which the next write rotates: [`Rotation::most`], and one more of it after
    /// each rotation that the system refused.
    bound: u64,
    /// Whether a refused rotation was said since the last that went well.
    said: bool,
}

impl Rotating {
    /// Opens `daemon.log` in `<home>/logs/` for appending, and makes the folder where it is
    /// missing, readable by its owner only.
    pub fn open(home: &Path, rotation: Rotation) -> io::Result<Self> {
        make_own_folder(home)?;
        let folder = home.join(LOGS);
        make_own_folder(&folder)?;
        let file = appended(&Self::file_of(&folder, 0))?;
        let written = file.metadata()?.len();
        Ok(Self {
            folder,
            rotation,
            file: Some(file),
            written,
            bound: rotation.most,
            said: false,
        })
    }

    /// The file of the logs at a place: `daemon.log` at 0, `daemon.<n>.log` after it.
    pub fn file_of(folder: &Path, place: u32) -> PathBuf {
        if place == 0 {
            folder.join(LOG_FILE)
        } else {
            folder.join(format!("daemon.{place}.log"))
        }
    }

    /// Rotates the files as the module doc says, before a write of `next` bytes would take the
    /// file past its bound.
    fn rotate_before(&mut self, next: usize) -> io::Result<()> {
        let next = next as u64;
        if self.written == 0 || self.written + next <= self.bound {
            return Ok(());
        }
        match self.rotate() {
            Ok(file) => {
                self.file = Some(file);
                self.written = 0;
                self.bound = self.rotation.most;
                self.said = false;
            }
            Err(error) => {
                // The files stay as they are, and the writer goes on in daemon.log: it tries again
                // once one more bound of bytes is written.
                if !self.said {
                    self.said = true;
                    let line = format!(
                        "hive daemon: the logs did not rotate, so they go on in {LOG_FILE}: {error}\n"
                    );
                    self.append(line.as_bytes())?;
                }
                self.bound = self.written.saturating_add(self.rotation.most);
            }
        }
        Ok(())
    }

    /// Moves each file one place on, the oldest past [`Rotation::kept`] out, and opens a new
    /// `daemon.log`. The first move that the system refuses ends the rotation with its error.
    fn rotate(&self) -> io::Result<File> {
        let kept = self.rotation.kept;
        let gone = Self::file_of(&self.folder, kept.max(1));
        if kept == 0 || gone.exists() {
            remove(&gone)?;
        }
        for place in (0..kept).rev() {
            let from = Self::file_of(&self.folder, place);
            if place == 0 || from.exists() {
                fs::rename(&from, Self::file_of(&self.folder, place + 1))?;
            }
        }
        if kept == 0 {
            remove(&Self::file_of(&self.folder, 0))?;
        }
        appended(&Self::file_of(&self.folder, 0))
    }

    /// Appends bytes to `daemon.log`, opened again where an earlier write lost it.
    fn append(&mut self, bytes: &[u8]) -> io::Result<()> {
        let file = match &mut self.file {
            Some(file) => file,
            empty => empty.insert(appended(&Self::file_of(&self.folder, 0))?),
        };
        file.write_all(bytes)?;
        self.written += bytes.len() as u64;
        Ok(())
    }
}

/// Opens the file of the logs at `path` for appending, made readable by its owner alone where it
/// is missing.
fn appended(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.append(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    options.open(path)
}

/// Removes a file, where it is there.
fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

impl Write for Rotating {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.rotate_before(bytes.len())?;
        self.append(bytes)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.as_mut().map_or(Ok(()), Write::flush)
    }
}

/// How many of the last bytes of `daemon.log` [`says`] reads.
const LAST_MOST: u64 = 64 * 1024;

/// Whether the last [`LAST_MOST`] bytes of the `daemon.log` of a home hold `text`, so that a start
/// that a service tries again and again says once why it fails. A log that does not read says nothing.
pub fn says(home: &Path, text: &str) -> bool {
    let last = || {
        let mut file = File::open(Rotating::file_of(&home.join(LOGS), 0))?;
        let from = file.metadata()?.len().saturating_sub(LAST_MOST);
        file.seek(SeekFrom::Start(from))?;
        let mut last = Vec::new();
        file.take(LAST_MOST).read_to_end(&mut last)?;
        io::Result::Ok(last)
    };
    last().is_ok_and(|last| String::from_utf8_lossy(&last).contains(text))
}

/// Whether any file of the logs of a home holds `text`, the rotated ones as well. One that does not read says nothing.
pub fn say_anywhere(home: &Path, text: &str) -> bool {
    (0..=Rotation::DAEMON.kept).any(|place| {
        fs::read(Rotating::file_of(&home.join(LOGS), place))
            .is_ok_and(|log| String::from_utf8_lossy(&log).contains(text))
    })
}

/// A sink that starts each line with the time of the clock of the daemon, in UTC.
pub struct Stamped<W> {
    sink: W,
    clock: Arc<dyn Clock>,
    at_start: bool,
}

impl<W: Write> Stamped<W> {
    /// The sink `sink`, each line stamped by `clock`.
    pub fn new(sink: W, clock: Arc<dyn Clock>) -> Self {
        Self {
            sink,
            clock,
            at_start: true,
        }
    }
}

impl<W: Write> Write for Stamped<W> {
    /// Writes the bytes with the time before each line that they begin, in one write of the sink,
    /// so that a line and its time go to one file.
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut stamped = Vec::with_capacity(bytes.len() + 32);
        for line in bytes.split_inclusive(|byte| *byte == b'\n') {
            if self.at_start {
                stamped.extend_from_slice(format!("{} ", self.clock.now()).as_bytes());
            }
            stamped.extend_from_slice(line);
            self.at_start = line.ends_with(b"\n");
        }
        self.sink.write_all(&stamped)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.sink.flush()
    }
}

#[cfg(test)]
mod tests {
    use hive_core::time::Duration;

    use hive_core::clock::SimulatedClock;
    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home;

    use super::*;

    /// What the last bytes of the log hold is said, and no more what stands before them.
    #[test]
    fn a_log_says_what_its_last_bytes_hold() {
        let home = Home::new("logs-say").expect("a home of the test");
        assert!(!says(home.folder(), "held"), "a home with no log");
        let mut logs = Rotating::open(home.folder(), Rotation::DAEMON).expect("the log opens");
        logs.write_all(b"the home is held\n").expect("a line");
        assert!(says(home.folder(), "held"));
        assert!(!says(home.folder(), "free"));
        let after = "x".repeat(usize::try_from(LAST_MOST).expect("a length"));
        logs.write_all(after.as_bytes()).expect("much after it");
        assert!(!says(home.folder(), "held"), "past the last bytes");
    }

    /// Small bounds, so that a test writes past them in a few lines.
    const SMALL: Rotation = Rotation { most: 64, kept: 2 };

    /// A line of 20 bytes with its end, which names its number.
    fn line(number: u32) -> String {
        format!("line {number:>14}\n")
    }

    /// What the file of the logs at a place holds, or `None` where it is missing.
    fn held(home: &Home, place: u32) -> Option<String> {
        fs::read_to_string(Rotating::file_of(&home.folder().join(LOGS), place)).ok()
    }

    #[test]
    fn a_write_past_the_bound_rotates_and_the_oldest_file_goes() {
        let home = Home::new("logs-rotate").expect("a home of the test");
        let mut logs = Rotating::open(home.folder(), SMALL).expect("the logs open");
        // Three lines of 20 bytes fit a file of 64, and the fourth begins the next file.
        for number in 0..15 {
            logs.write_all(line(number).as_bytes())
                .expect("a line is written");
        }
        logs.flush().expect("the logs flush");
        let lines = |numbers: std::ops::Range<u32>| numbers.map(line).collect::<String>();
        assert_eq!(held(&home, 0).as_deref(), Some(lines(12..15).as_str()));
        assert_eq!(held(&home, 1).as_deref(), Some(lines(9..12).as_str()));
        assert_eq!(held(&home, 2).as_deref(), Some(lines(6..9).as_str()));
        assert_eq!(
            held(&home, 3),
            None,
            "past the kept files the oldest goes, so the logs take at most most * (kept + 1) bytes"
        );
        drop(logs);
        let mut again = Rotating::open(home.folder(), SMALL).expect("the logs open again");
        again
            .write_all(line(15).as_bytes())
            .expect("a line after an open");
        assert_eq!(
            held(&home, 0).as_deref(),
            Some(lines(15..16).as_str()),
            "an open counts the bytes of the file that it appends to, and rotates past them"
        );
    }

    #[test]
    fn a_rotation_that_the_system_refuses_goes_on_in_the_same_file_and_says_so_once() {
        let home = Home::new("logs-refused").expect("a home of the test");
        let mut logs = Rotating::open(home.folder(), SMALL).expect("the logs open");
        for number in 0..3 {
            logs.write_all(line(number).as_bytes())
                .expect("a line is written");
        }
        let refusing = Refusing::new(&home);
        for number in 3..12 {
            logs.write_all(line(number).as_bytes())
                .expect("a line is written while the rotation is refused");
        }
        drop(refusing);
        let text = held(&home, 0).expect("daemon.log is there");
        assert_eq!(
            text.matches("did not rotate").count(),
            1,
            "a refused rotation is said once, however many writes pass the bound: {text}"
        );
        for number in 0..12 {
            assert!(
                text.contains(&line(number)),
                "every line goes on in daemon.log: {number} is missing from {text}"
            );
        }
        logs.write_all(line(12).as_bytes())
            .expect("a line once the system lets the rotation go");
        logs.write_all(line(13).as_bytes()).expect("a line");
        logs.write_all(line(14).as_bytes()).expect("a line");
        logs.write_all(line(15).as_bytes()).expect("a line");
        let rotated = (1..=SMALL.kept).filter_map(|place| held(&home, place));
        assert!(
            rotated.into_iter().any(|text| text.contains(&line(11)))
                && held(&home, 0).is_some_and(|text| !text.contains(&line(11))),
            "the rotation is tried again at the next bound, and goes"
        );
    }

    /// What makes the system refuse a rotation while it lives: on Windows a hold of `daemon.1.log`
    /// that lets no other program move it, elsewhere a folder of the logs that may not be changed.
    struct Refusing {
        #[cfg(windows)]
        _held: File,
        #[cfg(unix)]
        folder: PathBuf,
    }

    impl Refusing {
        #[cfg(windows)]
        fn new(home: &Home) -> Self {
            use std::os::windows::fs::OpenOptionsExt as _;
            use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
            let path = Rotating::file_of(&home.folder().join(LOGS), 1);
            fs::write(&path, b"").expect("a rotated file");
            let held = OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_READ)
                .open(&path)
                .expect("the rotated file is held");
            Self { _held: held }
        }

        #[cfg(unix)]
        fn new(home: &Home) -> Self {
            use std::os::unix::fs::PermissionsExt as _;
            let folder = home.folder().join(LOGS);
            fs::set_permissions(&folder, fs::Permissions::from_mode(0o500))
                .expect("the folder of the logs may not be changed");
            Self { folder }
        }
    }

    #[cfg(unix)]
    impl Drop for Refusing {
        fn drop(&mut self) {
            use std::os::unix::fs::PermissionsExt as _;
            let _ = fs::set_permissions(&self.folder, fs::Permissions::from_mode(0o700));
        }
    }

    #[test]
    fn each_line_starts_with_the_time_of_the_clock() {
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        let clock = Arc::new(SimulatedClock::new(at));
        let mut stamped = Stamped::new(Vec::new(), clock.clone());
        stamped.write_all(b"one\ntwo ").expect("a write");
        clock.advance(Duration::from_millis(1500).expect("a duration"));
        stamped.write_all(b"goes on\n").expect("a write");
        stamped.write_all(b"three\n").expect("a write");
        let later = Timestamp::from_unix_millis(1_893_456_001_500).expect("a time");
        assert_eq!(
            String::from_utf8(stamped.sink).expect("text"),
            format!("{at} one\n{at} two goes on\n{later} three\n"),
            "each line starts with the time at which its first byte was written, and only a line's start does"
        );
    }
}
