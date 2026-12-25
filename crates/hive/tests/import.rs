//! The importer of transcripts in the binary: the follower of a file, the walk of a folder, the
//! import through the daemon and the list of background sessions.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::{self, BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use hive::cli::client::Client;
use hive::daemon::home::{HOME_VAR, read_api_file};
use hive::daemon::sources::pause;
use hive::import::follow::{self, Bounds, Files, Followed, Head, Look};
use hive::import::importer::{
    HEAD_TICKS, Importer, Keep, PARTS_MOST, PROGRESS_TICKS, Part, Progressing,
};
use hive::import::progress::{Looked, Progress, Progressed, Summary};
use hive::import::{background, command, folders};
use hive_adapter::{Adapter as _, Cx, Input, Known, Observed, Resume, Tree};
use hive_claude::adapter::ClaudeCode;
use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::event::{Data, Event, ReadEvent, Source};
use hive_core::id::{ExternalId, NodeId, PersonId, RANDOM_BYTES, SessionId};
use hive_core::spine::EndCause;
use hive_core::time::Timestamp;
use hive_store::contract::{Entry, MemoryStore, Reader as _, Scope, Store as _, StoreId, catch_up};
use hive_store::ingest::{Around, Given, Ingest};
use hive_testkit::fake::claude::case::{Case, Run, Start, transcript_in};
use hive_testkit::fake::claude::hooks::Log;
use hive_testkit::fake::claude::transcript::Transcripts;
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::{Deadline, Group};
use proptest::prelude::*;

/// Files that a test changes between two looks.
#[derive(Default)]
struct Held(RefCell<BTreeMap<PathBuf, Vec<u8>>>);

impl Files for Held {
    fn length(&self, path: &Path) -> io::Result<Option<u64>> {
        Ok(self.0.borrow().get(path).map(|bytes| bytes.len() as u64))
    }

    fn read_at(&self, path: &Path, from: u64, most: usize) -> io::Result<Vec<u8>> {
        let held = self.0.borrow();
        let Some(bytes) = held.get(path) else {
            return Err(io::ErrorKind::NotFound.into());
        };
        let from = usize::try_from(from).unwrap_or(usize::MAX).min(bytes.len());
        Ok(bytes[from..bytes.len().min(from.saturating_add(most))].to_vec())
    }
}

#[test]
fn a_file_cut_below_what_was_read_is_read_again() {
    let files = Held::default();
    let path = PathBuf::from("session.jsonl");
    files.0.borrow_mut().insert(path.clone(), b"{}\n".to_vec());
    let followed = Followed {
        read: 9,
        ..Followed::default()
    };
    assert_eq!(follow::look(&files, &path, &followed).unwrap(), Look::Again);
    files.0.borrow_mut().clear();
    assert_eq!(follow::look(&files, &path, &followed).unwrap(), Look::Gone);
}

#[test]
fn a_line_is_handed_on_once_it_is_whole() {
    let files = Held::default();
    let path = PathBuf::from("session.jsonl");
    files
        .0
        .borrow_mut()
        .insert(path.clone(), b"{\"a\":1}\n{\"b\"".to_vec());
    let Look::Appended {
        bytes,
        then,
        passed,
    } = follow::look(&files, &path, &Followed::default()).unwrap()
    else {
        panic!("the first whole line is appended");
    };
    assert_eq!(
        (bytes.as_slice(), then.read, passed),
        (&b"{\"a\":1}\n"[..], 8, 0)
    );
    assert!(then.head.is_some());
    assert_eq!(follow::look(&files, &path, &then).unwrap(), Look::Same);
    files
        .0
        .borrow_mut()
        .get_mut(&path)
        .unwrap()
        .extend_from_slice(b":2}\r\n");
    let Look::Appended { bytes, .. } = follow::look(&files, &path, &then).unwrap() else {
        panic!("the second line is appended once it is whole");
    };
    assert_eq!(bytes, b"{\"b\":2}\r\n");
}

#[test]
fn a_file_replaced_by_another_first_line_is_read_again() {
    let files = Held::default();
    let path = PathBuf::from("session.jsonl");
    files
        .0
        .borrow_mut()
        .insert(path.clone(), b"{\"a\":1}\n".to_vec());
    let Look::Appended { then, .. } = follow::look(&files, &path, &Followed::default()).unwrap()
    else {
        panic!("the first line is appended");
    };
    files
        .0
        .borrow_mut()
        .insert(path.clone(), b"{\"z\":9}\n{\"z\":8}\n".to_vec());
    assert_eq!(follow::look(&files, &path, &then).unwrap(), Look::Again);
}

#[test]
fn a_file_changed_below_what_was_read_is_read_again() {
    let files = Held::default();
    let path = PathBuf::from("session.jsonl");
    files
        .0
        .borrow_mut()
        .insert(path.clone(), b"{\"a\":1}\n{\"b\":2}\n".to_vec());
    let Look::Appended { then, .. } = follow::look(&files, &path, &Followed::default()).unwrap()
    else {
        panic!("the lines are appended");
    };
    // The first line stays and the second is written again longer: the byte before what was read
    // is no longer the end of a line.
    files
        .0
        .borrow_mut()
        .insert(path.clone(), b"{\"a\":1}\n{\"b\":22222}\n".to_vec());
    assert_eq!(follow::look(&files, &path, &then).unwrap(), Look::Again);
}

#[test]
fn a_line_longer_than_a_part_is_a_part_of_its_own_and_a_line_too_long_is_passed() {
    let bounds = Bounds {
        part: 8,
        lines: usize::MAX,
        line: 24,
        head: 4,
    };
    let files = Held::default();
    let path = PathBuf::from("session.jsonl");
    let long = b"{\"long\":\"aaaaaaaaaaa\"}\n";
    let too_long = b"{\"too long\":\"aaaaaaaaaaaaaaaaaaaaaa\"}\n";
    let mut bytes = b"{}\n".to_vec();
    bytes.extend_from_slice(long);
    bytes.extend_from_slice(too_long);
    bytes.extend_from_slice(b"{}\n");
    files.0.borrow_mut().insert(path.clone(), bytes);
    let mut followed = Followed::default();
    let mut parts = Vec::new();
    loop {
        match follow::look_within(&files, &path, &followed, bounds).unwrap() {
            Look::Appended {
                bytes,
                then,
                passed,
            } => {
                parts.push((bytes, passed));
                followed = then;
            }
            // A look scans at most a line of a line that has no end in it.
            Look::Scanned { then } if then != followed => followed = then,
            _ => break,
        }
    }
    assert_eq!(
        parts,
        [
            (b"{}\n".to_vec(), 0),
            (long.to_vec(), 0),
            (Vec::new(), 1),
            (b"{}\n".to_vec(), 0)
        ]
    );
}

/// A file in memory whose reads are counted.
struct Counted {
    bytes: RefCell<Vec<u8>>,
    read: std::cell::Cell<u64>,
}

impl Files for Counted {
    fn length(&self, _: &Path) -> io::Result<Option<u64>> {
        Ok(Some(self.bytes.borrow().len() as u64))
    }

    fn read_at(&self, _: &Path, from: u64, most: usize) -> io::Result<Vec<u8>> {
        let bytes = self.bytes.borrow();
        let from = usize::try_from(from).unwrap_or(usize::MAX).min(bytes.len());
        let out = bytes[from..bytes.len().min(from.saturating_add(most))].to_vec();
        self.read.set(self.read.get() + out.len() as u64);
        Ok(out)
    }
}

/// D28, proof H2-1 of the review. A line with no end yet, longer than a line may be, is scanned on
/// from where the last look stopped: each look reads at most a line and two parts, and the scan
/// moves on, so the line is read once however many looks find it unended. Once it ends, it is
/// passed over and the line after it is handed on.
#[test]
fn an_unended_line_is_scanned_on_from_where_the_last_look_stopped() {
    let bounds = Bounds {
        part: 1024,
        lines: usize::MAX,
        line: 4096,
        head: 16,
    };
    let mut bytes = b"{}\n".to_vec();
    bytes.extend(std::iter::repeat_n(b'a', 1_000_000));
    let files = Counted {
        bytes: RefCell::new(bytes),
        read: std::cell::Cell::new(0),
    };
    let path = Path::new("session.jsonl");
    let Look::Appended { mut then, .. } =
        follow::look_within(&files, path, &Followed::default(), bounds).unwrap()
    else {
        panic!("the first line is taken");
    };
    let most = (bounds.line + 2 * bounds.part) as u64;
    let mut total = 0;
    let mut looks = 0;
    loop {
        files.read.set(0);
        let look = follow::look_within(&files, path, &then, bounds).unwrap();
        assert!(
            files.read.get() <= most,
            "a look reads at most a line and two parts, but read {}",
            files.read.get()
        );
        total += files.read.get();
        looks += 1;
        let Look::Scanned { then: scanned } = look else {
            panic!("an unended line is scanned: {look:?}");
        };
        assert_eq!(scanned.read, 3);
        if scanned == then {
            break;
        }
        then = scanned;
    }
    assert_eq!(
        then.scanned.as_ref().map(|scan| scan.to),
        Some(1_000_003),
        "the scan reached the end of the file"
    );
    assert!(looks > 2, "the scan took several looks: {looks}");
    assert!(
        total <= 1_000_000 + looks * 2 * bounds.part as u64,
        "the line was read about once: {total} bytes"
    );
    // The scan that reached the end costs a look the start of the line and the head of the file.
    files.read.set(0);
    assert!(matches!(
        follow::look_within(&files, path, &then, bounds).unwrap(),
        Look::Scanned { .. }
    ));
    assert!(
        files.read.get() <= 2 * bounds.head as u64 + 1,
        "{}",
        files.read.get()
    );
    // The line ends: it is passed over, and the line after it is handed on.
    files.bytes.borrow_mut().extend_from_slice(b"\n{\"b\":1}\n");
    let Look::Appended {
        bytes,
        then: after,
        passed,
    } = follow::look_within(&files, path, &then, bounds).unwrap()
    else {
        panic!("the long line ends");
    };
    assert_eq!(
        (bytes.len(), passed, after.read, after.scanned.is_none()),
        (0, 1, 1_000_004, true)
    );
    let Look::Appended { bytes, .. } = follow::look_within(&files, path, &after, bounds).unwrap()
    else {
        panic!("the line after it is handed on");
    };
    assert_eq!(bytes, b"{\"b\":1}\n");
    // A scan that the file no longer holds, after a cut, is let go.
    files.bytes.borrow_mut().truncate(500);
    let Look::Scanned { then: let_go } = follow::look_within(&files, path, &then, bounds).unwrap()
    else {
        panic!("a scan past the end of the file is let go");
    };
    assert_eq!((let_go.read, let_go.scanned), (3, None));
}

/// D24, proof H2-2 of the review. A file replaced by another of the same length, whose first line
/// differs, is read again: a look at a file of the length that was read reads its head.
#[test]
fn a_file_replaced_at_the_same_length_is_read_again() {
    let files = Held::default();
    let path = PathBuf::from("session.jsonl");
    files
        .0
        .borrow_mut()
        .insert(path.clone(), b"{\"a\":1}\n".to_vec());
    let Look::Appended { then, .. } = follow::look(&files, &path, &Followed::default()).unwrap()
    else {
        panic!("the first line is taken");
    };
    assert_eq!(follow::look(&files, &path, &then).unwrap(), Look::Same);
    files
        .0
        .borrow_mut()
        .insert(path.clone(), b"{\"z\":9}\n".to_vec());
    assert_eq!(follow::look(&files, &path, &then).unwrap(), Look::Again);
    // The importer's look on a tick between two that read the head takes the file as it was.
    assert_eq!(
        follow::look_as(
            &files,
            &path,
            &then,
            follow::BOUNDS,
            follow::SameLength::Trust
        )
        .unwrap(),
        Look::Same
    );
}

/// The bounds of the property: small, so that a drawn file has lines longer than the head, than a
/// part and than a line.
const SMALL: Bounds = Bounds {
    part: 16,
    lines: 2,
    line: 40,
    head: 8,
};

/// A change of the file of the property, or a look of the follower.
#[derive(Clone, Debug)]
enum Change {
    /// Bytes appended at the end, which may end in the middle of a line.
    Append(Vec<u8>),
    /// The file cut to the byte at this share of its length, in hundredths, and looked at before it
    /// grows again: a cut that grows past what was read between two looks is no change that the
    /// follower can see (the module doc of `follow`).
    Cut(u8),
    /// The file replaced by another, whose first line no file had before.
    Replace(Vec<u8>),
    /// A look.
    Look,
}

/// The bytes of an append or a replacement: pieces of a line, each ended or not.
fn written() -> impl Strategy<Value = Vec<u8>> {
    let letter = prop::sample::select(vec![b'a', b'b', b'{', b'"', b'\r']);
    prop::collection::vec((prop::collection::vec(letter, 0..24), any::<bool>()), 1..4).prop_map(
        |pieces| {
            pieces
                .into_iter()
                .flat_map(|(mut piece, ends)| {
                    if ends {
                        piece.push(b'\n');
                    }
                    piece
                })
                .collect()
        },
    )
}

fn change() -> impl Strategy<Value = Change> {
    prop_oneof![
        5 => written().prop_map(Change::Append),
        1 => (0..100u8).prop_map(Change::Cut),
        1 => written().prop_map(Change::Replace),
        3 => Just(Change::Look),
    ]
}

/// What the follower handed on in the pass of the file that it reads now.
#[derive(Default)]
struct Pass {
    bytes: Vec<u8>,
    passed: u64,
    /// Whether the file was cut or replaced since the pass began: a file that was only appended to
    /// is never read again.
    changed: bool,
}

/// One look as the importer makes it: a file read again starts a new pass at once.
fn look_once(
    files: &Held,
    path: &Path,
    followed: &mut Followed,
    pass: &mut Pass,
) -> Result<bool, TestCaseError> {
    for _ in 0..2 {
        let before = files.0.borrow().get(path).cloned().unwrap_or_default();
        match follow::look_within(files, path, followed, SMALL)
            .map_err(|error| TestCaseError::fail(format!("a look failed: {error}")))?
        {
            Look::Same | Look::Gone => return Ok(false),
            Look::Scanned { then } => {
                // A long line with no end yet: the next look scans on from where this one stopped.
                prop_assert_eq!(then.read, followed.read);
                let moved = then != *followed;
                *followed = then;
                return Ok(moved);
            }
            Look::Again => {
                prop_assert!(
                    pass.changed,
                    "a file that was only appended to is read again"
                );
                *followed = Followed::default();
                *pass = Pass::default();
            }
            Look::Appended {
                bytes,
                then,
                passed,
            } => {
                let from = usize::try_from(followed.read).unwrap();
                let to = usize::try_from(then.read).unwrap();
                prop_assert!(from < to && to <= before.len());
                let span = &before[from..to];
                prop_assert!(span.ends_with(b"\n"), "a part ends a line");
                prop_assert!(from == 0 || before[from - 1] == b'\n');
                if passed == 0 {
                    prop_assert_eq!(&bytes[..], span, "a part is the bytes after what was read");
                    let lines = bytes.iter().filter(|&&byte| byte == b'\n').count();
                    prop_assert!(
                        (bytes.len() <= SMALL.part && lines <= SMALL.lines)
                            || (bytes.len() <= SMALL.line && lines == 1),
                        "a part is at most a part of lines, or one line"
                    );
                } else {
                    prop_assert_eq!(passed, 1);
                    prop_assert!(bytes.is_empty());
                    prop_assert!(span.len() > SMALL.line);
                    prop_assert_eq!(span.iter().filter(|&&byte| byte == b'\n').count(), 1);
                }
                pass.bytes.extend_from_slice(&bytes);
                pass.passed += passed;
                *followed = then;
                return Ok(true);
            }
        }
    }
    Err(TestCaseError::fail(
        "a file read again from its start was read again at once",
    ))
}

/// The lines of a file that the follower hands on, and the count of those it passes over.
fn lines_of(file: &[u8]) -> (Vec<u8>, u64) {
    let mut handed = Vec::new();
    let mut passed = 0;
    for line in file.split_inclusive(|&byte| byte == b'\n') {
        if !line.ends_with(b"\n") {
            break;
        }
        if line.len() > SMALL.line {
            passed += 1;
        } else {
            handed.extend_from_slice(line);
        }
    }
    (handed, passed)
}

proptest! {
    #![proptest_config(hive_core::strategy::config())]

    #[test]
    fn a_file_appended_at_any_cuts_is_followed_with_no_lost_or_doubled_line(
        changes in prop::collection::vec(change(), 0..40),
    ) {
        let files = Held::default();
        let path = PathBuf::from("session.jsonl");
        let mut followed = Followed::default();
        let mut pass = Pass::default();
        let mut replaced = 0u32;
        for change in changes {
            match change {
                Change::Append(bytes) => {
                    files.0.borrow_mut().entry(path.clone()).or_default().extend(bytes);
                }
                Change::Cut(share) => {
                    pass.changed = true;
                    if let Some(file) = files.0.borrow_mut().get_mut(&path) {
                        file.truncate(file.len() * usize::from(share) / 100);
                    }
                    look_once(&files, &path, &mut followed, &mut pass)?;
                }
                Change::Replace(bytes) => {
                    pass.changed = true;
                    replaced += 1;
                    let mut file = format!("r{replaced}|").into_bytes();
                    file.extend(bytes);
                    files.0.borrow_mut().insert(path.clone(), file);
                }
                Change::Look => {
                    look_once(&files, &path, &mut followed, &mut pass)?;
                }
            }
        }
        // The writer ends its last line, and the follower looks until it finds nothing new.
        if let Some(file) = files.0.borrow_mut().get_mut(&path)
            && !file.is_empty()
            && !file.ends_with(b"\n")
        {
            file.push(b'\n');
        }
        let mut looks = 0;
        while look_once(&files, &path, &mut followed, &mut pass)? {
            looks += 1;
            prop_assert!(looks < 10_000, "the follower ends at the end of the file");
        }
        let file = files.0.borrow().get(&path).cloned().unwrap_or_default();
        let (handed, passed) = lines_of(&file);
        prop_assert_eq!(String::from_utf8_lossy(&pass.bytes), String::from_utf8_lossy(&handed));
        prop_assert_eq!(pass.passed, passed);
        prop_assert_eq!(followed.read, file.len() as u64);
    }
}

/// The variable that makes the test executable the writer of [`writer`]: the folder it writes in.
const WRITER: &str = "HIVE_FOLLOW_WRITER";

/// The name of the writer among the tests of the executable.
const WRITER_TEST: &str = "writer";

/// The bound of the test of following on the real clock: of each step of the writer, and of the
/// looks after its last.
const FOLLOW_WAIT: Duration = Duration::from_secs(60);

/// The name of the followed file.
const FOLLOWED: &str = "session.jsonl";

/// A line of the writer: a generation of the file and a count, and a pad of a length of their own.
fn written_line(generation: u32, count: u32) -> String {
    let pad = "x".repeat(usize::try_from((generation * 7 + count * 13) % 40).unwrap_or(0));
    format!("{{\"g\":{generation},\"l\":{count},\"pad\":\"{pad}\"}}|")
}

/// The steps of the writer, one on each line of its input. `|` stands for the end of a line.
fn steps() -> Vec<String> {
    let mut steps = Vec::new();
    let appended = |steps: &mut Vec<String>, generation: u32, lines: std::ops::Range<u32>| {
        for count in lines {
            let line = written_line(generation, count);
            let (head, tail) = line.split_at(line.len() / 3);
            steps.push(format!("append {head}"));
            steps.push(format!("append {tail}"));
            if count % 5 == 4 {
                steps.push("close".to_owned());
            }
        }
    };
    appended(&mut steps, 0, 0..20);
    steps.push(format!("rename {FOLLOWED} moved.jsonl"));
    steps.push(format!("rename moved.jsonl {FOLLOWED}"));
    appended(&mut steps, 0, 20..30);
    let replacement: String = (0..5).map(|count| written_line(1, count)).collect();
    steps.push(format!("put next.jsonl {replacement}"));
    steps.push(format!("rename next.jsonl {FOLLOWED}"));
    appended(&mut steps, 1, 5..15);
    steps.push(format!("remove {FOLLOWED}"));
    appended(&mut steps, 2, 0..25);
    steps
}

/// A followed file on the file system, through a writer of another process that appends to it,
/// renames it and removes it while the follower looks at it. The follower looks at the file all
/// the time that the writer takes a step, and once after it, so that its opens fall among the
/// renames and removes of the writer: on Windows those fail where a reader holds the file without
/// the sharing flag of removing.
#[test]
fn an_appended_file_is_followed_with_no_lost_or_doubled_line() {
    let home = Home::new("import-follow").unwrap();
    let path = home.folder().join(FOLLOWED);
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args([WRITER_TEST, "--exact", "--ignored", "--nocapture"])
        .env(WRITER, home.folder());
    let mut group = Group::new();
    let place = group
        .start_with("writer", command, Stdio::piped(), Stdio::inherit())
        .unwrap();
    let output = group.at(place).unwrap().take_output().unwrap();
    let (sender, said) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines() {
            let Ok(line) = line else { break };
            if let Some(at) = line.find("writer: ")
                && sender.send(line[at + 8..].to_owned()).is_err()
            {
                break;
            }
        }
    });
    let mut followed = Followed::default();
    let mut pass = Vec::new();
    let mut again = 0;
    let mut refused = Vec::new();
    let mut look = |followed: &mut Followed, pass: &mut Vec<u8>| -> bool {
        match follow::look(&follow::System, &path, followed) {
            Ok(Look::Appended { bytes, then, .. }) => {
                pass.extend_from_slice(&bytes);
                *followed = then;
                true
            }
            Ok(Look::Again) => {
                again += 1;
                *followed = Followed::default();
                pass.clear();
                true
            }
            Ok(Look::Scanned { then }) => {
                let moved = then != *followed;
                *followed = then;
                moved
            }
            Ok(Look::Same | Look::Gone) => false,
            Err(error) => {
                refused.push(error.kind());
                false
            }
        }
    };
    for step in steps() {
        let input = group.at(place).unwrap().input().unwrap();
        writeln!(input, "{step}").unwrap();
        input.flush().unwrap();
        let deadline = Deadline::after(FOLLOW_WAIT);
        loop {
            look(&mut followed, &mut pass);
            match said.recv_timeout(Duration::from_millis(1)) {
                Ok(said) if said == "ok" => break,
                Ok(said) => panic!("the writer at the step {step:?}: {said}"),
                Err(RecvTimeoutError::Timeout) if !deadline.passed() => {}
                Err(error) => panic!(
                    "the writer did not take the step {step:?} within {FOLLOW_WAIT:?}: {error}"
                ),
            }
        }
        look(&mut followed, &mut pass);
    }
    let deadline = Deadline::after(FOLLOW_WAIT);
    while look(&mut followed, &mut pass) {
        assert!(
            !deadline.passed(),
            "the follower found something new for {FOLLOW_WAIT:?}"
        );
    }
    drop(look);
    let file = std::fs::read(&path).unwrap();
    assert_eq!(
        String::from_utf8_lossy(&pass),
        String::from_utf8_lossy(&file),
        "the pass of the last file is that file, line for line (looks refused: {refused:?})"
    );
    assert_eq!(
        again, 2,
        "a file is read again once where it was replaced and once where it was removed and written anew, and not where it was renamed and back (looks refused: {refused:?})"
    );
    let written: String = (0..25).map(|count| written_line(2, count)).collect();
    assert_eq!(file, written.replace('|', "\n").into_bytes());
    assert!(matches!(
        group.end(place, FOLLOW_WAIT).unwrap(),
        hive_testkit::runner::process::Ended::Exit(0)
    ));
}

/// The writer of [`an_appended_file_is_followed_with_no_lost_or_doubled_line`], which that test
/// starts as a process of its own: it takes one step on each line of its input, says `ok` or why
/// not, and ends with its input.
#[test]
#[ignore = "the writer of the test of following, which that test starts"]
fn writer() {
    let Some(folder) = std::env::var_os(WRITER) else {
        return;
    };
    let folder = PathBuf::from(folder);
    let mut open: Option<std::fs::File> = None;
    let say = |said: &str| {
        let mut output = io::stdout().lock();
        let _ = writeln!(output, "writer: {said}");
        let _ = output.flush();
    };
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let (word, rest) = line.split_once(' ').unwrap_or((line.as_str(), ""));
        let text = |text: &str| text.replace('|', "\n").into_bytes();
        let done = match word {
            "append" => {
                let file = match open.as_mut() {
                    Some(file) => Ok(file),
                    None => std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(folder.join(FOLLOWED))
                        .map(|file| open.insert(file)),
                };
                file.and_then(|file| file.write_all(&text(rest)))
            }
            "close" => {
                open = None;
                Ok(())
            }
            "rename" => {
                open = None;
                let (from, to) = rest.split_once(' ').unwrap_or((rest, ""));
                std::fs::rename(folder.join(from), folder.join(to))
            }
            "put" => {
                let (name, written) = rest.split_once(' ').unwrap_or((rest, ""));
                std::fs::write(folder.join(name), text(written))
            }
            "remove" => {
                open = None;
                std::fs::remove_file(folder.join(rest))
            }
            _ => Err(io::Error::other(format!("no step {word}"))),
        };
        match done {
            Ok(()) => say("ok"),
            Err(error) => say(&format!("{line}: {error}")),
        }
    }
}

/// The log of the tests of the importer, as batches in memory, and an adapter of its own: it reads
/// each line `<key>:<count>` as one event, and holds the resume of each part to the lines read
/// before it, so that a lost or a doubled line fails at once.
#[derive(Default)]
struct Kept {
    /// The events and the body of the progress of each batch, where it holds one, in their order.
    batches: Vec<(Vec<String>, Option<serde_json::Value>)>,
    /// Refuses every batch beyond this many, as a store that stopped.
    stops_after: Option<usize>,
    /// The resume of each part that it took, in their order.
    resumes: Vec<Option<String>>,
}

impl Keep for Kept {
    fn stored(&mut self, kind: &str) -> io::Result<Vec<serde_json::Value>> {
        assert_eq!(kind, "import.progressed");
        Ok(self
            .batches
            .iter()
            .filter_map(|(_, body)| body.clone())
            .collect())
    }

    fn take(&mut self, part: Part<'_>, progress: Progressing) -> io::Result<Observed> {
        if self
            .stops_after
            .is_some_and(|most| self.batches.len() >= most)
        {
            return Err(io::Error::other("the store stopped"));
        }
        assert_eq!(part.harness, "claude-code");
        // A resume of another form is a file read again from its start.
        let before: u64 = part
            .resume
            .and_then(|resume| resume.as_str().strip_prefix("n="))
            .map_or(0, |count| count.parse().unwrap());
        self.resumes
            .push(part.resume.map(|resume| resume.as_str().to_owned()));
        let mut events = Vec::new();
        for (at, line) in part
            .bytes
            .split_inclusive(|&byte| byte == b'\n')
            .enumerate()
        {
            assert!(line.ends_with(b"\n"), "a part holds whole lines");
            let line: serde_json::Value = serde_json::from_slice(line).unwrap();
            let label = line["l"].as_str().unwrap();
            let (_, count) = label.rsplit_once(':').unwrap();
            assert_eq!(
                count.parse::<u64>().unwrap(),
                before + at as u64,
                "the line {label} comes after the lines that the resume of its part counts"
            );
            events.push(label.to_owned());
        }
        let mut observed = Observed::default();
        observed.resume = Resume::new(format!("n={}", before + events.len() as u64));
        let body = progress(&observed);
        self.batches.push((events, body));
        Ok(observed)
    }
}

/// The resume of the adapter of the tests for a file read again: none, as it cuts and replaces no
/// file.
fn read_as_new(_: Option<&Resume>) -> Option<Resume> {
    None
}

/// A change of the transcripts of the importer's property, or a look of the importer.
#[derive(Clone, Debug)]
enum Turn {
    /// Lines appended to one of the transcripts, the last one maybe not whole yet.
    Append {
        file: usize,
        lines: u64,
        whole: bool,
    },
    /// A tick of the importer.
    Tick,
}

fn turn() -> impl Strategy<Value = Turn> {
    prop_oneof![
        (0..3usize, 0..4u64, any::<bool>()).prop_map(|(file, lines, whole)| Turn::Append {
            file,
            lines,
            whole
        }),
        Just(Turn::Tick),
    ]
}

/// The invented id of the first session of the property, in the harness's form.
const S1: &str = "10000000-0000-4000-8000-000000000001";

/// The invented id of the second session of the property.
const S2: &str = "20000000-0000-4000-8000-000000000002";

/// The invented id of a worker of the first session, in the harness's form.
const W1: &str = "a0000000000000001";

/// The key of the worker of the first session.
const S1_W1: &str = "10000000-0000-4000-8000-000000000001.a0000000000000001";

/// The transcripts of the property: two sessions of one project and a worker of the first.
fn transcript_files(projects: &Path) -> [(PathBuf, &'static str); 3] {
    [
        (projects.join("p-one").join(format!("{S1}.jsonl")), S1),
        (
            projects
                .join("p-one")
                .join(S1)
                .join("subagents")
                .join(format!("agent-{W1}.jsonl")),
            S1_W1,
        ),
        (projects.join("p-one").join(format!("{S2}.jsonl")), S2),
    ]
}

/// Appends to a transcript of the property the lines after those it holds, the last one cut
/// before its end where it is not whole, after the end of a line that the last append cut.
fn append(path: &Path, key: &str, written: &mut (u64, Option<String>), lines: u64, whole: bool) {
    let mut text = written.1.take().unwrap_or_default();
    for _ in 0..lines {
        text.push_str(&line(key, written.0));
        written.0 += 1;
    }
    if !whole {
        let line = line(key, written.0);
        let (now, later) = line.split_at(line.len() - 2);
        text.push_str(now);
        written.1 = Some(later.to_owned());
        written.0 += 1;
    }
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    file.write_all(text.as_bytes()).unwrap();
}

/// The line `count` of the transcript of `key`, as the harness writes each line, naming its session,
/// with the label `<key>:<count>` that the keeper of the tests reads.
fn line(key: &str, count: u64) -> String {
    let session = key.split('.').next().unwrap();
    format!("{{\"sessionId\":\"{session}\",\"l\":\"{key}:{count}\"}}\n")
}

/// The property runs its cases in the folders of one home, one folder for each, which the home
/// removes at the end: a case makes and reads files, and a home of its own for each would double
/// what the system does for it.
#[test]
fn an_import_stopped_at_any_batch_and_started_again_gives_one_pass() {
    let home = Home::new("import-restart").unwrap();
    let case = std::cell::Cell::new(0u32);
    let mut runner = proptest::test_runner::TestRunner::new(hive_core::strategy::config());
    let drawn = (
        prop::collection::vec(turn(), 0..16),
        0..12usize,
        0..16usize,
        any::<bool>(),
    );
    let result = runner.run(&drawn, |(turns, stops_after, restart_at, stopped)| {
        case.set(case.get() + 1);
        let home = home.folder().join(format!("case-{}", case.get()));
        one_pass(&home, turns, stops_after, restart_at, stopped)
    });
    if let Err(failure) = result {
        panic!("{failure}");
    }
}

/// One case of [`an_import_stopped_at_any_batch_and_started_again_gives_one_pass`], in `home`.
/// Where `stopped`, the daemon stops before each start, and the importer writes the progress that
/// waits; otherwise it ends as in a crash, and a start reads again what the log holds no progress
/// of, whose events the store holds once by their ids, as here by their lines.
fn one_pass(
    home: &Path,
    turns: Vec<Turn>,
    stops_after: usize,
    restart_at: usize,
    stopped: bool,
) -> Result<(), TestCaseError> {
    let projects = home.join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    prop_assert!(folders::add(home, "claude-code", &projects).unwrap());
    let files = transcript_files(&projects);
    let mut written = [(0, None), (0, None), (0, None)];
    let mut kept = Kept {
        stops_after: Some(stops_after),
        ..Kept::default()
    };
    let mut importer = Importer::start(home, "claude-code", read_as_new, &mut kept).unwrap();
    for (at, turn) in turns.into_iter().enumerate() {
        if at == restart_at {
            // The daemon stops, with what it held of the import, and starts again from the log.
            kept.stops_after = None;
            if stopped {
                prop_assert!(importer.stop(&mut kept).said.is_empty());
            }
            importer = Importer::start(home, "claude-code", read_as_new, &mut kept).unwrap();
        }
        match turn {
            Turn::Append { file, lines, whole } => {
                let (path, key) = &files[file];
                append(path, key, &mut written[file], lines, whole);
            }
            Turn::Tick => {
                importer.tick(&mut kept);
            }
        }
    }
    // Every writer ends its last line, the store takes every batch, and the importer starts
    // again and looks until nothing is new.
    for (file, (path, key)) in files.iter().enumerate() {
        if written[file].1.is_some() {
            append(path, key, &mut written[file], 0, true);
        }
    }
    kept.stops_after = None;
    if stopped {
        prop_assert!(importer.stop(&mut kept).said.is_empty());
    }
    let mut importer = Importer::start(home, "claude-code", read_as_new, &mut kept).unwrap();
    let mut ticks = 0;
    while importer.tick(&mut kept).parts > 0 {
        ticks += 1;
        prop_assert!(ticks < 100, "the importer ends at the end of its files");
    }
    for (file, (path, key)) in files.iter().enumerate() {
        let imported: Vec<&String> = kept
            .batches
            .iter()
            .flat_map(|(events, _)| events)
            .filter(|event| event.split_once(':').is_some_and(|(of, _)| of == *key))
            .collect();
        let lines: Vec<String> = (0..written[file].0)
            .map(|count| format!("{key}:{count}"))
            .collect();
        let mut held = std::collections::BTreeSet::new();
        let once: Vec<&String> = imported
            .iter()
            .copied()
            .filter(|line| held.insert(*line))
            .collect();
        prop_assert_eq!(
            once,
            lines.iter().collect::<Vec<_>>(),
            "the lines of {}",
            key
        );
        if stopped {
            prop_assert_eq!(
                imported.len(),
                lines.len(),
                "a stop leaves the progress of every part: no line of {} is read twice",
                key
            );
        }
        let progress = &importer
            .progressed()
            .0
            .get(*key)
            .cloned()
            .unwrap_or_default();
        prop_assert_eq!(progress.lines, written[file].0);
        let length = std::fs::metadata(path).map_or(0, |metadata| metadata.len());
        prop_assert_eq!(progress.followed.read, length);
    }
    Ok(())
}

#[test]
fn a_tick_reads_a_transcript_found_under_two_folders_once() {
    let home = Home::new("import-twice").unwrap();
    let projects = home.folder().join("projects");
    let inner = projects.join("p-one");
    let (path, key) = transcript_files(&projects)[0].clone();
    append(&path, key, &mut (0, None), 3, true);
    assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
    assert!(folders::add(home.folder(), "claude-code", &inner).unwrap());
    let mut kept = Kept::default();
    let mut importer =
        Importer::start(home.folder(), "claude-code", read_as_new, &mut kept).unwrap();
    let ticked = importer.tick(&mut kept);
    assert_eq!((ticked.parts, ticked.said), (1, Vec::<String>::new()));
    assert_eq!(importer.tick(&mut kept).parts, 0);
    assert_eq!(
        kept.batches[0].0,
        [format!("{S1}:0"), format!("{S1}:1"), format!("{S1}:2")]
    );
}

/// D24, proof H2-3 of the review. Of two listed folders that hold a transcript of one key in two
/// files, the first listed stands: the file of the later is passed over and said once, and the
/// summary of the later folder counts it as passed over, so that the wait of
/// `hive import transcripts` on it ends.
#[test]
fn a_key_that_a_folder_listed_before_holds_is_passed_over_and_counted() {
    let home = Home::new("import-two-files").unwrap();
    let live = home.folder().join("live");
    let archive = home.folder().join("archive");
    let name = format!("{S1}.jsonl");
    append(&live.join("p-one").join(&name), S1, &mut (0, None), 2, true);
    append(
        &archive.join("p-one").join(&name),
        S1,
        &mut (0, None),
        3,
        true,
    );
    append(
        &archive.join("p-two").join(format!("{S2}.jsonl")),
        S2,
        &mut (0, None),
        1,
        true,
    );
    assert!(folders::add(home.folder(), "claude-code", &live).unwrap());
    assert!(folders::add(home.folder(), "claude-code", &archive).unwrap());
    let listed = folders::listed(home.folder(), "claude-code").unwrap();
    let mut kept = Kept::default();
    let mut importer =
        Importer::start(home.folder(), "claude-code", read_as_new, &mut kept).unwrap();
    let ticked = importer.tick(&mut kept);
    assert_eq!(ticked.said.len(), 1, "{:?}", ticked.said);
    assert!(
        ticked.said[0].contains("is passed over"),
        "{:?}",
        ticked.said
    );
    for _ in 0..3 {
        assert_eq!(importer.tick(&mut kept).said, Vec::<String>::new());
    }
    let imported: Vec<&String> = kept.batches.iter().flat_map(|(lines, _)| lines).collect();
    assert_eq!(
        imported,
        [&format!("{S1}:0"), &format!("{S1}:1"), &format!("{S2}:0")]
    );
    let summary = Summary::of(&listed, &archive, importer.progressed()).unwrap();
    assert_eq!((summary.found, summary.read, summary.passed), (1, 1, 1));
    assert!(
        summary.done(),
        "the wait on the later folder ends: {summary:?}"
    );
    let first = Summary::of(&listed, &live, importer.progressed()).unwrap();
    assert_eq!((first.found, first.read, first.passed), (1, 1, 0));
}

/// D23. The importer writes the progress of a transcript where its position moved, at most once in
/// [`PROGRESS_TICKS`] ticks, and at its stop: a transcript that grows on every tick adds a progress
/// to the log once a minute, not once a tick, and one that does not grow adds none.
#[test]
fn the_importer_writes_progress_once_a_minute_and_at_its_stop() {
    let home = Home::new("import-progress-rate").unwrap();
    let projects = home.folder().join("projects");
    let (path, key) = transcript_files(&projects)[0].clone();
    assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
    let mut kept = Kept::default();
    let mut importer =
        Importer::start(home.folder(), "claude-code", read_as_new, &mut kept).unwrap();
    let mut written = (0, None);
    let ticks = 3 * PROGRESS_TICKS;
    for _ in 0..ticks {
        append(&path, key, &mut written, 1, true);
        assert_eq!(importer.tick(&mut kept).parts, 1);
    }
    let bodies = |kept: &mut Kept| kept.stored("import.progressed").unwrap().len() as u64;
    assert_eq!(bodies(&mut kept), 3, "one progress a minute, not {ticks}");
    importer.tick(&mut kept);
    assert_eq!(
        bodies(&mut kept),
        4,
        "the progress that waited, at the first tick with nothing new"
    );
    for _ in 0..2 * PROGRESS_TICKS {
        importer.tick(&mut kept);
    }
    assert_eq!(bodies(&mut kept), 4, "and no other");
    assert!(importer.stop(&mut kept).said.is_empty());
    assert_eq!(
        bodies(&mut kept),
        4,
        "a stop with no position moved writes nothing"
    );
    append(&path, key, &mut written, 2, true);
    importer.tick(&mut kept);
    assert_eq!(
        bodies(&mut kept),
        5,
        "a part once the progress is due carries it"
    );
    append(&path, key, &mut written, 1, true);
    importer.tick(&mut kept);
    assert_eq!(bodies(&mut kept), 5, "a part before it is due does not");
    assert!(importer.stop(&mut kept).said.is_empty());
    assert_eq!(
        bodies(&mut kept),
        6,
        "a stop writes the progress that waits"
    );
    let started = Importer::start(home.folder(), "claude-code", read_as_new, &mut kept).unwrap();
    assert_eq!(started.progressed(), importer.progressed());
    assert_eq!(started.progressed().0[key].lines, ticks + 3);
}

/// How many lines of each transcript the log says are read, by its last progress, and how many
/// progresses it holds.
fn lines_in_the_log(kept: &mut Kept) -> (BTreeMap<String, u64>, usize) {
    let bodies = kept.stored("import.progressed").unwrap();
    let lines = bodies
        .iter()
        .map(|body| {
            let key = body["transcript"].as_str().unwrap().to_owned();
            (key, body["lines"].as_u64().unwrap())
        })
        .collect();
    (lines, bodies.len())
}

/// An import of many transcripts shows as done when it is done: the tick after the one that read
/// each to its end writes the progress of each that the log holds behind, and not a minute later.
/// Each transcript has one progress more for it at most, and one whose first part held all of it
/// none. A transcript that a tick leaves with parts to read waits, as it is not at its end.
#[test]
fn an_import_shows_as_done_a_tick_after_it_is_done() {
    let home = Home::new("import-progress-done").unwrap();
    let projects = home.folder().join("projects");
    assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
    let part = follow::PART_LINES_MOST as u64;
    let longest = part * PARTS_MOST as u64 + 1;
    let of = |n: u64| match n {
        0 => longest,
        n if n.is_multiple_of(4) => part,
        n => part * (n % 4) + 1,
    };
    let whole: BTreeMap<String, u64> = (0..24)
        .map(|n| {
            let key = format!("60000000-0000-4000-8000-0000000000{n:02}");
            let path = projects.join("p-one").join(format!("{key}.jsonl"));
            append(&path, &key, &mut (0, None), of(n), true);
            (key, of(n))
        })
        .collect();
    let mut kept = Kept::default();
    let mut importer =
        Importer::start(home.folder(), "claude-code", read_as_new, &mut kept).unwrap();
    importer.tick(&mut kept);
    let (logged, written) = lines_in_the_log(&mut kept);
    assert_eq!(written, 24, "the first part of each carries its progress");
    assert!(logged.values().all(|lines| *lines == part), "{logged:?}");
    // All but the longest are read, and its last line is read now.
    assert_eq!(importer.tick(&mut kept).parts, 1);
    let (mut logged, written) = lines_in_the_log(&mut kept);
    let longest_key = whole.keys().next().unwrap();
    assert_eq!(logged.insert(longest_key.clone(), longest), Some(part));
    assert_eq!(logged, whole);
    let one_part = whole.values().filter(|lines| **lines == part).count();
    assert_eq!(written, 24 + 24 - one_part - 1);
    assert_eq!(importer.tick(&mut kept).parts, 0);
    assert_eq!(
        lines_in_the_log(&mut kept),
        (whole.clone(), 24 + 24 - one_part)
    );
    for _ in 0..2 * PROGRESS_TICKS {
        importer.tick(&mut kept);
    }
    assert_eq!(lines_in_the_log(&mut kept), (whole, 24 + 24 - one_part));
}

/// A transcript that grows on every other tick finds a tick with nothing new after each: the
/// progress does not wait for its minute at the first of them alone, so that a session at work adds
/// one event a minute to the log, and one more.
#[test]
fn a_transcript_that_grows_now_and_then_does_not_wait_for_its_minute_once() {
    let home = Home::new("import-progress-once").unwrap();
    let projects = home.folder().join("projects");
    let (path, key) = transcript_files(&projects)[0].clone();
    assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
    let mut kept = Kept::default();
    let mut importer =
        Importer::start(home.folder(), "claude-code", read_as_new, &mut kept).unwrap();
    let mut written = (0, None);
    let mut held = Vec::new();
    for tick in 0..10 * PROGRESS_TICKS {
        if tick.is_multiple_of(2) {
            append(&path, key, &mut written, 1, true);
        }
        importer.tick(&mut kept);
        held.push(lines_in_the_log(&mut kept).1);
    }
    // The first part, the first tick with nothing new after a part that carried none, and then each
    // minute.
    assert_eq!(held[..4], [1, 1, 1, 2]);
    assert_eq!(held.last(), Some(&11), "{held:?}");
}

/// A transcript that ends in a line longer than a part with no end yet is not at its end, though no
/// tick reads a part of it: its progress waits for its minute, and what follows once the line ended
/// does not.
#[test]
fn a_transcript_with_a_long_line_that_has_no_end_yet_waits_for_its_minute() {
    let home = Home::new("import-progress-unended").unwrap();
    let projects = home.folder().join("projects");
    let (path, key) = transcript_files(&projects)[0].clone();
    assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
    let part = follow::PART_LINES_MOST as u64;
    append(&path, key, &mut (0, None), part + 1, true);
    let long = line(key, part + 1);
    let (start, end) = long.split_at(long.len() - 2);
    let add = |text: &str| {
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap();
        file.write_all(text.as_bytes()).unwrap();
    };
    add(&format!(
        "{{\"long\":\"{}\",{}",
        "x".repeat(follow::PART_MOST),
        &start[1..]
    ));
    let mut kept = Kept::default();
    let mut importer =
        Importer::start(home.folder(), "claude-code", read_as_new, &mut kept).unwrap();
    assert_eq!(importer.tick(&mut kept).parts, 2);
    for _ in 1..PROGRESS_TICKS {
        assert_eq!(importer.tick(&mut kept).parts, 0);
        assert_eq!(lines_in_the_log(&mut kept).1, 1);
    }
    importer.tick(&mut kept);
    let lines = |n| BTreeMap::from([(key.to_owned(), n)]);
    assert_eq!(lines_in_the_log(&mut kept), (lines(part + 1), 2));
    add(end);
    assert_eq!(importer.tick(&mut kept).parts, 1);
    assert_eq!(lines_in_the_log(&mut kept), (lines(part + 1), 2));
    importer.tick(&mut kept);
    assert_eq!(lines_in_the_log(&mut kept), (lines(part + 2), 3));
}

/// A keeper that refuses the progress of a transcript at its end did not take it: the next tick
/// gives it again, and once it is taken no tick does.
#[test]
fn a_progress_at_the_end_that_the_keeper_refuses_is_given_again() {
    let home = Home::new("import-progress-refused").unwrap();
    let projects = home.folder().join("projects");
    let (path, key) = transcript_files(&projects)[0].clone();
    assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
    let lines = follow::PART_LINES_MOST as u64 + 1;
    append(&path, key, &mut (0, None), lines, true);
    let mut kept = Kept::default();
    let mut importer =
        Importer::start(home.folder(), "claude-code", read_as_new, &mut kept).unwrap();
    assert_eq!(importer.tick(&mut kept).parts, 2);
    kept.stops_after = Some(2);
    for _ in 0..2 {
        importer.tick(&mut kept);
        assert_eq!(lines_in_the_log(&mut kept).1, 1);
    }
    kept.stops_after = None;
    for _ in 0..2 {
        importer.tick(&mut kept);
        let whole = BTreeMap::from([(key.to_owned(), lines)]);
        assert_eq!(lines_in_the_log(&mut kept), (whole, 2));
    }
}

/// D31, finding N3 of the narrow check of B13, and D36, finding L3 of the second. The importer
/// reads again a transcript replaced by another of the same length whose first line differs,
/// within [`HEAD_TICKS`] ticks (decision D24): on the ticks between two that read the head it
/// reads nothing of a file that did not grow, counted by the bytes that each tick read, and on the
/// tick of the transcript among them it reads its head.
#[test]
fn the_importer_reads_again_a_file_replaced_at_the_same_length_within_a_minute() {
    let home = Home::new("import-same-length").unwrap();
    let projects = home.folder().join("projects");
    let path = projects.join("p-one").join(format!("{S1}.jsonl"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, line(S1, 0)).unwrap();
    assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
    let mut kept = Kept::default();
    let mut importer =
        Importer::start(home.folder(), "claude-code", read_as_new, &mut kept).unwrap();
    assert_eq!(importer.tick(&mut kept).parts, 1);
    // The bytes that each tick of two minutes reads of the file, which did not grow.
    let mut read = Vec::new();
    for _ in 0..2 * HEAD_TICKS {
        let ticked = importer.tick(&mut kept);
        assert_eq!(ticked.parts, 0);
        read.push(ticked.read);
    }
    let reading: Vec<usize> = (0..read.len()).filter(|&at| read[at] > 0).collect();
    assert_eq!(
        reading.len(),
        2,
        "one tick in {HEAD_TICKS} reads the head, and the others read nothing: {read:?}"
    );
    assert_eq!(reading[1] - reading[0], HEAD_TICKS as usize, "{read:?}");
    let length = line(S1, 0).len() as u64;
    assert!(
        read.iter().all(|&bytes| bytes <= length),
        "a tick reads at most the head: {read:?}"
    );
    // Another first line of the same session, of the same length.
    std::fs::write(
        &path,
        line(S1, 0).replace(&format!("{S1}:"), &format!("{S2}:")),
    )
    .unwrap();
    for _ in 0..HEAD_TICKS {
        importer.tick(&mut kept);
    }
    let imported: Vec<&String> = kept.batches.iter().flat_map(|(lines, _)| lines).collect();
    assert_eq!(
        imported,
        [&format!("{S1}:0"), &format!("{S2}:0")],
        "the replaced file is read again within {HEAD_TICKS} ticks"
    );
}

/// The files of the system, whose reads are counted.
struct ReadOf(std::cell::Cell<u64>);

impl Files for ReadOf {
    fn length(&self, path: &Path) -> io::Result<Option<u64>> {
        follow::System.length(path)
    }

    fn read_at(&self, path: &Path, from: u64, most: usize) -> io::Result<Vec<u8>> {
        let bytes = follow::System.read_at(path, from, most)?;
        self.0.set(self.0.get() + bytes.len() as u64);
        Ok(bytes)
    }
}

/// One look of `hive import transcripts` at `folder` within `bounds`, from how its looks before
/// left each transcript: where the import stands, and the bytes that the look read.
fn command_look(
    listed: &[PathBuf],
    folder: &Path,
    progressed: &Progressed,
    bounds: Bounds,
    looked: &mut Looked,
) -> (Summary, u64) {
    let files = ReadOf(std::cell::Cell::new(0));
    let summary = Summary::looked(listed, folder, progressed, &files, bounds, looked).unwrap();
    (summary, files.0.get())
}

/// D29, finding N1 of the narrow check of B13. `hive import transcripts` keeps how far its looks
/// scanned each transcript, and takes one look of the follower at each file per look: two looks at
/// a transcript that ends in a line with no end, longer than one look may scan, read at most twice
/// what one look may read, and the looks scan the line on from where the last one stopped, so that
/// it is read about once before the command finds it scanned to the end of the file. Once the
/// progress in the log moves, the looks go on from there.
#[test]
fn the_command_scans_an_unended_line_on_from_where_its_last_look_stopped() {
    let bounds = Bounds {
        part: 1024,
        lines: usize::MAX,
        line: 4096,
        head: 16,
    };
    let home = Home::new("import-command-scan").unwrap();
    let projects = home.folder().join("projects");
    let path = projects.join("p-one").join(format!("{S1}.jsonl"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let first = format!("{S1}:0\n");
    let unended = 16 * bounds.line;
    let mut bytes = first.clone().into_bytes();
    bytes.extend(std::iter::repeat_n(b'a', unended));
    std::fs::write(&path, &bytes).unwrap();
    assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
    let listed = folders::listed(home.folder(), "claude-code").unwrap();
    // The importer read the first line, and the log says so.
    let read_to = |read: usize| Progress {
        followed: Followed {
            read: read as u64,
            head: Head::of(first.as_bytes(), bounds.head),
            scanned: None,
        },
        ..Progress::default()
    };
    let mut progressed = Progressed(BTreeMap::from([(S1.to_owned(), read_to(first.len()))]));
    let most = (bounds.line + 2 * bounds.part) as u64;
    let mut looked = Looked::default();
    let (one, read_one) = command_look(&listed, &projects, &progressed, bounds, &mut looked);
    let (two, read_two) = command_look(&listed, &projects, &progressed, bounds, &mut looked);
    assert!(
        read_one + read_two <= 2 * most,
        "two looks read at most twice what one look may read, {most} bytes, but read {read_one} and {read_two}"
    );
    assert_eq!((one.found, one.read, two.read), (1, 0, 0));
    // The looks go on from where the last stopped, until the line is scanned to the end of the
    // file.
    let (mut looks, mut total) = (2, read_one + read_two);
    loop {
        let (summary, read) = command_look(&listed, &projects, &progressed, bounds, &mut looked);
        assert!(
            read <= most,
            "a look reads at most {most} bytes, but read {read}"
        );
        looks += 1;
        total += read;
        if summary.done() {
            break;
        }
        assert!(
            looks <= unended / bounds.line + 2,
            "the line is not scanned on from where the last look stopped: {looks} looks"
        );
    }
    assert!(
        total <= (unended + looks * 2 * bounds.part) as u64,
        "the line was read about once: {total} bytes in {looks} looks"
    );
    // The line ends, and a whole line waits for the importer until the progress in the log moves.
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap();
    file.write_all(b"\n").unwrap();
    drop(file);
    let (waits, _) = command_look(&listed, &projects, &progressed, bounds, &mut looked);
    assert_eq!((waits.found, waits.read), (1, 0));
    progressed
        .0
        .insert(S1.to_owned(), read_to(first.len() + unended + 1));
    let (moved, read) = command_look(&listed, &projects, &progressed, bounds, &mut looked);
    assert_eq!((moved.found, moved.read), (1, 1));
    assert!(read <= most, "{read}");
}

#[test]
fn a_folder_that_is_gone_is_said_once() {
    let home = Home::new("import-gone").unwrap();
    let gone = home.folder().join("gone");
    std::fs::create_dir_all(&gone).unwrap();
    assert!(folders::add(home.folder(), "claude-code", &gone).unwrap());
    std::fs::remove_dir(&gone).unwrap();
    let mut kept = Kept::default();
    let mut importer =
        Importer::start(home.folder(), "claude-code", read_as_new, &mut kept).unwrap();
    assert_eq!(importer.tick(&mut kept).said.len(), 1);
    assert_eq!(importer.tick(&mut kept).said.len(), 0);
    std::fs::create_dir_all(&gone).unwrap();
    assert_eq!(importer.tick(&mut kept).said.len(), 0);
    std::fs::remove_dir(&gone).unwrap();
    assert_eq!(
        importer.tick(&mut kept).said.len(),
        1,
        "what went right in between is said again"
    );
}

#[test]
fn a_file_cut_is_read_again_with_the_resume_of_the_adapter() {
    fn again(resume: Option<&Resume>) -> Option<Resume> {
        Resume::new(format!("again-{}", resume?.as_str().replace('=', "-")))
    }
    let home = Home::new("import-cut").unwrap();
    let projects = home.folder().join("projects");
    let (path, key) = transcript_files(&projects)[0].clone();
    append(&path, key, &mut (0, None), 3, true);
    assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
    let mut kept = Kept::default();
    let mut importer = Importer::start(home.folder(), "claude-code", again, &mut kept).unwrap();
    assert_eq!(importer.tick(&mut kept).parts, 1);
    std::fs::write(&path, line(key, 0)).unwrap();
    assert_eq!(importer.tick(&mut kept).parts, 1);
    assert_eq!(
        kept.resumes,
        [None, Some("again-n-3".to_owned())],
        "a file cut is read from its start with the resume that the adapter gives for it"
    );
    assert_eq!(kept.batches[1].0, [format!("{key}:0")]);
    let progress = &importer.progressed().0[key];
    assert_eq!(
        (progress.lines, progress.followed.read),
        (1, line(key, 0).len() as u64)
    );
    // The daemon stops, and the importer writes the progress that waits.
    assert!(importer.stop(&mut kept).said.is_empty());
    let mut kept_again = Kept {
        batches: kept.batches.clone(),
        ..Kept::default()
    };
    let started = Importer::start(home.folder(), "claude-code", again, &mut kept_again).unwrap();
    assert_eq!(
        started.progressed(),
        importer.progressed(),
        "the log holds the progress that the importer held"
    );
}

/// The keeper of the test of the recorded transcript: the adapter of Claude Code in one context,
/// as the keeper of the daemon runs it, and the events of each batch. It makes the progress of each
/// part on a thread of its own, as the keeper of the daemon makes it on the writer of the store.
struct Adapted<'a> {
    cx: Cx<'a>,
    batches: Vec<(Vec<Event>, Option<serde_json::Value>)>,
    /// The bytes and the lines of each part of lines that it kept.
    parts: Vec<(usize, usize)>,
    /// Whether it refuses a part of lines and takes a progress alone, as the keeper of a daemon
    /// that stops does.
    stopping: bool,
}

impl<'a> Adapted<'a> {
    fn new(cx: Cx<'a>) -> Self {
        Self {
            cx,
            batches: Vec::new(),
            parts: Vec::new(),
            stopping: false,
        }
    }
}

impl Keep for Adapted<'_> {
    fn stored(&mut self, kind: &str) -> io::Result<Vec<serde_json::Value>> {
        assert_eq!(kind, "import.progressed");
        Ok(self
            .batches
            .iter()
            .filter_map(|(_, body)| body.clone())
            .collect())
    }

    fn take(&mut self, part: Part<'_>, progress: Progressing) -> io::Result<Observed> {
        if self.stopping && !part.bytes.is_empty() {
            return Err(io::Error::other("the daemon stops"));
        }
        let source = Source::TranscriptImport;
        let input = match part.resume {
            Some(resume) => Input::resumed(&source, part.bytes, resume),
            None => Input::new(&source, part.bytes),
        };
        let observed = ClaudeCode::observing()
            .observe(input, &self.cx)
            .map_err(io::Error::other)?;
        let given = &observed;
        let body = std::thread::scope(|scope| scope.spawn(move || progress(given)).join())
            .map_err(|_| io::Error::other("the progress of the part was not made"))?;
        self.batches.push((observed.events.clone(), body));
        if !part.bytes.is_empty() {
            let lines = part.bytes.iter().filter(|&&byte| byte == b'\n').count();
            self.parts.push((part.bytes.len(), lines));
        }
        Ok(observed)
    }
}

/// Hive launched no session, ended none and holds the start of none.
struct Nothing;

impl Known for Nothing {
    fn session(&self, _: &ExternalId) -> Option<Tree> {
        None
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, _: SessionId) -> bool {
        false
    }
}

/// The recorded transcript of Claude Code, written by its harness in three appends that end in the
/// middle of a line, with a stop of the daemon between two of them, imports to the events of one
/// reading of the whole file.
#[test]
fn the_recorded_transcript_imports_in_parts_and_across_a_stop_as_in_one_pass() {
    let recorded = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("hive-claude")
            .join("fixtures")
            .join("transcripts")
            .join("first-session")
            .join("transcript.jsonl"),
    )
    .unwrap();
    let first: serde_json::Value =
        serde_json::from_slice(recorded.split(|&byte| byte == b'\n').next().unwrap()).unwrap();
    let session = first["sessionId"].as_str().unwrap();
    let at = Timestamp::from_unix_millis(1_893_456_000_000).unwrap();
    let node = NodeId::new(at, [7; RANDOM_BYTES]);
    let one_pass = {
        let clock = SimulatedClock::new(at);
        let entropy = SeededEntropy::new(7);
        let cx = Cx::new(node, &clock, &entropy, &Nothing);
        let source = Source::TranscriptImport;
        ClaudeCode::observing()
            .observe(Input::new(&source, &recorded), &cx)
            .unwrap()
            .events
    };
    let home = Home::new("import-recorded").unwrap();
    let projects = home.folder().join("projects");
    let path = projects.join("p-one").join(format!("{session}.jsonl"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
    let clock = SimulatedClock::new(at);
    let entropy = SeededEntropy::new(7);
    let mut kept = Adapted::new(Cx::new(node, &clock, &entropy, &Nothing));
    let mut importer = Importer::claude_code(home.folder(), &mut kept).unwrap();
    let thirds = [recorded.len() / 3, recorded.len() * 2 / 3, recorded.len()];
    let mut written = 0;
    for (third, end) in thirds.into_iter().enumerate() {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .unwrap();
        file.write_all(&recorded[written..end]).unwrap();
        written = end;
        if third == 1 {
            assert!(importer.stop(&mut kept).said.is_empty());
            importer = Importer::claude_code(home.folder(), &mut kept).unwrap();
        }
        importer.tick(&mut kept);
    }
    let imported: Vec<Event> = kept
        .batches
        .iter()
        .flat_map(|(events, _)| events.iter().cloned())
        .collect();
    assert!(kept.batches.len() >= 3, "the import came in parts");
    assert_eq!(imported.len(), one_pass.len());
    assert!(
        imported == one_pass,
        "the import in parts gives the events of one pass"
    );
    let progress = &importer.progressed().0[session];
    assert_eq!(progress.followed.read, recorded.len() as u64);
    assert_eq!(
        progress.lines,
        recorded.iter().filter(|&&byte| byte == b'\n').count() as u64
    );
}

/// A recorded transcript of the fixtures of the adapter.
fn recording(parts: &[&str]) -> Vec<u8> {
    let mut path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("hive-claude")
        .join("fixtures")
        .join("transcripts");
    for part in parts {
        path = path.join(part);
    }
    std::fs::read(path).unwrap()
}

/// The id of the session of a recorded transcript, from its first line.
fn session_of(recorded: &[u8]) -> String {
    let first: serde_json::Value =
        serde_json::from_slice(recorded.split(|&byte| byte == b'\n').next().unwrap()).unwrap();
    first["sessionId"].as_str().unwrap().to_owned()
}

/// The events of one reading of a whole transcript.
fn one_reading(recorded: &[u8], at: Timestamp, node: NodeId) -> Vec<Event> {
    let clock = SimulatedClock::new(at);
    let entropy = SeededEntropy::new(7);
    let cx = Cx::new(node, &clock, &entropy, &Nothing);
    let source = Source::TranscriptImport;
    ClaudeCode::observing()
        .observe(Input::new(&source, recorded), &cx)
        .unwrap()
        .events
}

/// A dense history, a request on each line, of the session of the first recorded transcript: its
/// first six lines, which start the session and its first turn, then a line of a request of its
/// own for each of `requests`, and the line of the request at `long` made longer than a part of
/// lines may be. The bytes of the transcript and its session.
fn dense(requests: usize, long: Option<usize>) -> (Vec<u8>, String) {
    let recorded = recording(&["first-session", "transcript.jsonl"]);
    let session = session_of(&recorded);
    let lines: Vec<&[u8]> = recorded.split_inclusive(|&byte| byte == b'\n').collect();
    let request = std::str::from_utf8(lines[39]).unwrap();
    let named: serde_json::Value = serde_json::from_str(request).unwrap();
    let id = named["requestId"].as_str().unwrap();
    let mut bytes: Vec<u8> = lines[..6].concat();
    for n in 0..requests {
        let mut line = request.replace(id, &format!("req_dense_{n:06}"));
        if long == Some(n) {
            let thinking = format!(r#""thinking":"{}""#, "x".repeat(follow::PART_MOST));
            line = line.replacen(r#""thinking":"""#, &thinking, 1);
        }
        bytes.extend_from_slice(line.as_bytes());
    }
    (bytes, session)
}

/// Imports `bytes` as the transcript of `session` through `kept`, a tick at a time until a tick
/// takes no part, and gives the importer.
fn imported_through(
    home: &Home,
    session: &str,
    bytes: &[u8],
    kept: &mut Adapted<'_>,
    importer: Option<Importer>,
) -> Importer {
    let projects = home.folder().join("projects");
    let path = projects.join("p-one").join(format!("{session}.jsonl"));
    if importer.is_none() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
    }
    let mut importer =
        importer.unwrap_or_else(|| Importer::claude_code(home.folder(), kept).unwrap());
    for _ in 0..64 {
        if importer.tick(kept).parts == 0 {
            return importer;
        }
    }
    panic!(
        "the import of {} bytes did not end within 64 ticks",
        bytes.len()
    );
}

/// The events of every batch that `kept` took, in their order.
fn events_of(kept: &Adapted<'_>) -> Vec<Event> {
    kept.batches
        .iter()
        .flat_map(|(events, _)| events.iter().cloned())
        .collect()
}

/// A dense history is taken in parts none of which is over the cap of a part, of lines and of
/// bytes, and the log holds the events of one reading of the whole file: the same events, in the
/// same order, under the same ids.
#[test]
fn a_dense_history_is_taken_in_parts_none_over_the_cap_as_in_one_reading() {
    let requests = 3 * follow::PART_LINES_MOST + 5;
    let (bytes, session) = dense(requests, None);
    let at = Timestamp::from_unix_millis(1_893_456_000_000).unwrap();
    let node = NodeId::new(at, [7; RANDOM_BYTES]);
    let one_pass = one_reading(&bytes, at, node);
    let home = Home::new("import-dense").unwrap();
    let clock = SimulatedClock::new(at);
    let entropy = SeededEntropy::new(7);
    let mut kept = Adapted::new(Cx::new(node, &clock, &entropy, &Nothing));
    let importer = imported_through(&home, &session, &bytes, &mut kept, None);
    let lines = requests + 6;
    assert!(
        kept.parts.len() >= lines.div_ceil(follow::PART_LINES_MOST),
        "{lines} lines come in parts of at most {} lines: {:?}",
        follow::PART_LINES_MOST,
        kept.parts
    );
    assert!(
        kept.parts
            .iter()
            .all(|&(length, lines)| length <= follow::PART_MOST
                && (1..=follow::PART_LINES_MOST).contains(&lines)),
        "no part is over the cap: {:?}",
        kept.parts
    );
    let imported = events_of(&kept);
    assert_eq!(imported.len(), one_pass.len());
    assert!(
        imported == one_pass,
        "the parts give the events of one reading"
    );
    let progress = &importer.progressed().0[&session];
    assert_eq!(
        (progress.followed.read, progress.lines),
        (bytes.len() as u64, lines as u64)
    );
}

/// A line longer than the cap of bytes of a part is a part of its own, never split, and the lines
/// around it come in parts within the cap.
#[test]
fn a_line_over_the_cap_is_a_part_of_its_own() {
    let requests = 2 * follow::PART_LINES_MOST;
    let (bytes, session) = dense(requests, Some(follow::PART_LINES_MOST / 2));
    let at = Timestamp::from_unix_millis(1_893_456_000_000).unwrap();
    let node = NodeId::new(at, [7; RANDOM_BYTES]);
    let one_pass = one_reading(&bytes, at, node);
    let home = Home::new("import-dense-long").unwrap();
    let clock = SimulatedClock::new(at);
    let entropy = SeededEntropy::new(7);
    let mut kept = Adapted::new(Cx::new(node, &clock, &entropy, &Nothing));
    imported_through(&home, &session, &bytes, &mut kept, None);
    let over: Vec<_> = kept
        .parts
        .iter()
        .filter(|&&(length, _)| length > follow::PART_MOST)
        .collect();
    assert_eq!(over.len(), 1, "one part is over the cap: {:?}", kept.parts);
    assert_eq!(over[0].1, 1, "the part over the cap is the one long line");
    assert!(
        kept.parts
            .iter()
            .all(|&(length, lines)| length > follow::PART_MOST || lines <= follow::PART_LINES_MOST),
        "every other part is within the cap: {:?}",
        kept.parts
    );
    assert!(
        events_of(&kept) == one_pass,
        "the parts give the events of one reading"
    );
}

/// A stop between two parts of a dense history keeps the progress of the last part kept, and the
/// next start reads on from the line after its last: nothing is lost and nothing comes twice.
#[test]
fn a_stop_between_parts_resumes_with_nothing_lost_or_doubled() {
    let requests = 4 * follow::PART_LINES_MOST;
    let (bytes, session) = dense(requests, None);
    let at = Timestamp::from_unix_millis(1_893_456_000_000).unwrap();
    let node = NodeId::new(at, [7; RANDOM_BYTES]);
    let one_pass = one_reading(&bytes, at, node);
    let home = Home::new("import-dense-stop").unwrap();
    let projects = home.folder().join("projects");
    let path = projects.join("p-one").join(format!("{session}.jsonl"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
    let clock = SimulatedClock::new(at);
    let entropy = SeededEntropy::new(7);
    let mut kept = Adapted::new(Cx::new(node, &clock, &entropy, &Nothing));
    let mut importer = Importer::claude_code(home.folder(), &mut kept).unwrap();
    // The first two parts are kept, then the daemon stops: its keeper refuses the next part and
    // takes the progress that waits alone.
    let first: Vec<u8> = {
        let ends: Vec<usize> = bytes
            .iter()
            .enumerate()
            .filter(|(_, byte)| **byte == b'\n')
            .map(|(at, _)| at + 1)
            .collect();
        bytes[..ends[2 * follow::PART_LINES_MOST - 1]].to_vec()
    };
    std::fs::write(&path, &first).unwrap();
    importer.tick(&mut kept);
    assert_eq!(kept.parts.len(), 2, "two parts: {:?}", kept.parts);
    std::fs::write(&path, &bytes).unwrap();
    kept.stopping = true;
    assert_eq!(
        importer.tick(&mut kept).parts,
        0,
        "a stopping keeper keeps no part"
    );
    assert!(importer.stop(&mut kept).said.is_empty());
    kept.stopping = false;
    let kept_before: usize = kept.parts.iter().map(|&(length, _)| length).sum();
    let started = Importer::claude_code(home.folder(), &mut kept).unwrap();
    assert_eq!(
        started.progressed().0[&session].followed.read,
        kept_before as u64,
        "the progress names the line after the last of the last part kept"
    );
    let importer = imported_through(&home, &session, &bytes, &mut kept, Some(started));
    let imported = events_of(&kept);
    assert_eq!(imported.len(), one_pass.len(), "nothing lost or doubled");
    assert!(
        imported == one_pass,
        "the parts across the stop give the events of one reading"
    );
    assert_eq!(
        importer.progressed().0[&session].followed.read,
        bytes.len() as u64
    );
}

/// D23. A daemon that ends with no stop, as in a crash, reads again at its start the parts of
/// which the log holds no progress: every part that wrote an event of a made id carried its
/// progress, so the parts read again write only events of keyed ids, which the store holds once.
#[test]
fn a_crash_reads_again_only_events_of_keyed_ids() {
    let recorded = recording(&["release-2.1.347", "i1-sitting", "transcript.jsonl"]);
    let session = session_of(&recorded);
    let at = Timestamp::from_unix_millis(1_893_456_000_000).unwrap();
    let node = NodeId::new(at, [7; RANDOM_BYTES]);
    let one_pass = one_reading(&recorded, at, node);
    let home = Home::new("import-crash").unwrap();
    let projects = home.folder().join("projects");
    let path = projects.join("p-one").join(format!("{session}.jsonl"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
    let clock = SimulatedClock::new(at);
    let entropy = SeededEntropy::new(7);
    let mut kept = Adapted::new(Cx::new(node, &clock, &entropy, &Nothing));
    let mut importer = Importer::claude_code(home.folder(), &mut kept).unwrap();
    // The transcript grows by a line at each tick, and the daemon ends with no stop every forty
    // lines, and after each tick that wrote a mode, whose event has a made id.
    let lines: Vec<&[u8]> = recorded.split_inclusive(|&byte| byte == b'\n').collect();
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .unwrap();
    let mut crashes = 0;
    for (at, line) in lines.iter().enumerate() {
        file.write_all(line).unwrap();
        let before = kept.batches.len();
        importer.tick(&mut kept);
        let moded = kept.batches[before..].iter().any(|(events, _)| {
            events
                .iter()
                .any(|event| event.data.name() == "permission.mode_set")
        });
        if moded || at % 40 == 39 {
            importer = Importer::claude_code(home.folder(), &mut kept).unwrap();
            crashes += 1;
        }
    }
    assert!(
        crashes > lines.len() / 40,
        "the daemon crashed after a mode too"
    );
    let imported: Vec<Event> = kept
        .batches
        .iter()
        .flat_map(|(events, _)| events.iter().cloned())
        .collect();
    let mut held = std::collections::BTreeSet::new();
    let mut again = Vec::new();
    let mut once = Vec::new();
    for event in imported {
        if held.insert(event.id) {
            once.push(event);
        } else {
            again.push(event);
        }
    }
    assert!(!again.is_empty(), "a crash reads parts again");
    assert!(
        again.iter().all(|event| event.id.is_derived()),
        "no event of a made id is written twice"
    );
    assert!(
        once == one_pass,
        "the events held once are those of one reading"
    );
}

/// D24, proof H2-4 of the review. A file is a transcript only where its name has the form of the
/// harness's id of a session, so a copy named as a file manager names one is none; and a file
/// whose name has the form but whose lines name another session is passed over and said once. So
/// the modes of a session, whose events have made ids, are written once whatever files hold its
/// lines.
#[test]
fn a_file_whose_lines_name_another_session_is_passed_over() {
    let recorded = recording(&["release-2.1.347", "i1-sitting", "transcript.jsonl"]);
    let session = session_of(&recorded);
    let at = Timestamp::from_unix_millis(1_893_456_000_000).unwrap();
    let node = NodeId::new(at, [7; RANDOM_BYTES]);
    let home = Home::new("import-another-session").unwrap();
    let projects = home.folder().join("projects");
    let folder = projects.join("p-one");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(format!("{session}.jsonl")), &recorded).unwrap();
    std::fs::write(folder.join(format!("{session}-copy.jsonl")), &recorded).unwrap();
    std::fs::write(folder.join(format!("{S2}.jsonl")), &recorded).unwrap();
    assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
    let clock = SimulatedClock::new(at);
    let entropy = SeededEntropy::new(7);
    let mut kept = Adapted::new(Cx::new(node, &clock, &entropy, &Nothing));
    let mut importer = Importer::claude_code(home.folder(), &mut kept).unwrap();
    let mut said = Vec::new();
    loop {
        let ticked = importer.tick(&mut kept);
        said.extend(ticked.said);
        if ticked.parts == 0 {
            break;
        }
    }
    for _ in 0..2 {
        said.extend(importer.tick(&mut kept).said);
    }
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].contains(S2) && said[0].contains("names another session"),
        "{said:?}"
    );
    let keys: Vec<&String> = importer.progressed().0.keys().collect();
    assert_eq!(
        keys,
        [&session],
        "the copy is no transcript, and the other is passed over"
    );
    let modes = |events: &mut dyn Iterator<Item = &Event>| -> Vec<hive_core::event::EventId> {
        events
            .filter(|event| event.data.name() == "permission.mode_set")
            .map(|event| event.id)
            .collect()
    };
    let imported = modes(&mut kept.batches.iter().flat_map(|(events, _)| events));
    let one_pass = modes(&mut one_reading(&recorded, at, node).iter());
    assert!(!one_pass.is_empty());
    assert_eq!(
        imported.len(),
        one_pass.len(),
        "the modes of one session are written once"
    );
}

/// The invented id of the session whose transcript a daemon imports across its stops and kills, in
/// the harness's form.
const S3: &str = "30000000-0000-4000-8000-000000000003";

/// The folder of the session of [`S3`], as its hooks name it.
const S3_FOLDER: &str = "/work/shop";

/// The bound of a wait for a daemon: for its start, for its stop, or for twelve ticks of its
/// importer to read what was appended.
const DAEMON_WAIT: Duration = Duration::from_secs(60);

/// The transcript of the session of [`S3`] as the fake harness of the kit writes it in `folder`:
/// the case `allowed` in a new session, and then the case `refused-auto` in the same session taken
/// up again with `--resume` in auto mode, which writes on in its file. Its lines are the kit's own,
/// and no recording is read.
fn played(folder: &Path) -> Vec<u8> {
    let config = folder.join("config").display().to_string();
    let mut transcript = PathBuf::new();
    for (case, start) in [
        (Case::Allowed, Start::New),
        (Case::RefusedAuto, Start::Resumed),
    ] {
        let mut run = Run::at(S3, start, false, S3_FOLDER, &config);
        run.transcript = transcript_in(folder, &run.cwd, S3);
        let mut transcripts = Transcripts::new(Log::default(), true, &run);
        for fired in case.points(&run) {
            transcripts.point(fired.point, &fired.input);
        }
        transcript = PathBuf::from(run.transcript);
    }
    std::fs::read(&transcript).unwrap()
}

/// The daemon of the program `hive` in the foreground of a home of the test, whose standard input
/// the test holds: it stops at the end of its input, as the kit stops a daemon, and a kill ends it
/// at once with no stop, as a crash does. Its drop kills it where it still runs.
struct Running {
    child: std::process::Child,
}

impl Running {
    /// Starts the daemon of `home`, its standard error written to `errors`, and waits within
    /// [`DAEMON_WAIT`] until it answers at the port of a new `api.json`: a daemon that was killed
    /// leaves its own behind, and each start draws a new token.
    fn start(home: &Path, errors: &Path) -> Self {
        Self::start_by(Command::new(env!("CARGO_BIN_EXE_hive")), home, errors)
    }

    /// [`Running::start`] by `program`, which becomes the program `hive` with the words that it is
    /// given.
    fn start_by(mut program: Command, home: &Path, errors: &Path) -> Self {
        let token = |home: &Path| {
            read_api_file(home)
                .ok()
                .map(|file| file.token.as_str().to_owned())
        };
        let before = token(home);
        let child = program
            .args(["daemon", "--until-stdin-ends"])
            .env(HOME_VAR, home)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(errors).unwrap())
            .spawn()
            .unwrap_or_else(|why| panic!("the daemon does not start: {why}"));
        let mut running = Self { child };
        let deadline = Deadline::after(DAEMON_WAIT);
        loop {
            let serves = token(home).is_some_and(|now| Some(&now) != before.as_ref())
                && Client::find(home)
                    .and_then(|client| client.ask("GET", "/v1/installation", b"", DAEMON_WAIT))
                    .is_ok_and(|answered| answered.status == 200);
            if serves {
                return running;
            }
            if let Ok(Some(ended)) = running.child.try_wait() {
                panic!(
                    "the daemon ended with {ended} before it served: {}",
                    std::fs::read_to_string(errors).unwrap_or_default()
                );
            }
            assert!(
                !deadline.passed(),
                "the daemon serves within {DAEMON_WAIT:?}"
            );
            pause(Duration::from_millis(100));
        }
    }

    /// Ends the input of the daemon, and holds that it stops by itself within [`DAEMON_WAIT`],
    /// with the exit code 0.
    fn stop(mut self, errors: &Path) {
        drop(self.child.stdin.take());
        let deadline = Deadline::after(DAEMON_WAIT);
        loop {
            if let Some(ended) = self.child.try_wait().unwrap() {
                assert!(
                    ended.success(),
                    "the daemon stops cleanly, and ended with {ended}: {}",
                    std::fs::read_to_string(errors).unwrap_or_default()
                );
                return;
            }
            assert!(
                !deadline.passed(),
                "the daemon stops within {DAEMON_WAIT:?}"
            );
            pause(Duration::from_millis(100));
        }
    }

    /// Kills the daemon with no stop, as a crash ends it, and waits for its end.
    fn kill(mut self) {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Every event of the log of the daemon of `home`, in the order of the log, page after page.
fn logged(home: &Path) -> Vec<serde_json::Value> {
    let client = Client::find(home).unwrap();
    let mut events = Vec::new();
    let mut target = "/v1/events?limit=1000".to_owned();
    loop {
        let answered = client.ask("GET", &target, b"", DAEMON_WAIT).unwrap();
        assert_eq!(
            answered.status,
            200,
            "{}",
            String::from_utf8_lossy(&answered.body)
        );
        let page: serde_json::Value = serde_json::from_slice(&answered.body).unwrap();
        events.extend(
            page["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| item["event"].clone()),
        );
        let Some(next) = page["next"].as_str() else {
            return events;
        };
        target = format!("/v1/events?limit=1000&after={next}");
    }
}

/// The events of the log that the import of a transcript wrote.
fn of_the_import(log: &[serde_json::Value]) -> Vec<serde_json::Value> {
    log.iter()
        .filter(|event| event["source"] == "transcript_import")
        .cloned()
        .collect()
}

/// The node and the person of the home of a daemon, from the run that its ingest opened around
/// the session of the transcript, where it opened one.
fn home_of(log: &[serde_json::Value]) -> Option<(NodeId, PersonId)> {
    let opened = log.iter().find(|event| event["kind"] == "run.started")?;
    let node = opened["node"].as_str()?.parse().ok()?;
    let person = opened["actor"]["person"].as_str()?.parse().ok()?;
    Some((node, person))
}

/// The events of one pass of the adapter of Claude Code over `lines`, in the context of a node and
/// a person, of which Hive launched no session.
fn one_pass_of(lines: &[u8], node: NodeId, person: Option<PersonId>) -> Vec<serde_json::Value> {
    let clock = SimulatedClock::new(Timestamp::from_unix_millis(1_893_456_000_000).unwrap());
    let entropy = SeededEntropy::new(7);
    let cx = Cx::new(node, &clock, &entropy, &Nothing).with_person(person);
    let source = Source::TranscriptImport;
    ClaudeCode::observing()
        .observe(Input::new(&source, lines), &cx)
        .unwrap()
        .events
        .iter()
        .map(|event| serde_json::to_value(event).unwrap())
        .collect()
}

/// Whether `event` has a made id, which each reading draws anew: a UUID of version 7, where a keyed
/// id is one of version 8.
fn made(event: &serde_json::Value) -> bool {
    event["id"]
        .as_str()
        .and_then(|id| id.chars().nth(14))
        .is_some_and(|version| version == '7')
}

/// The events of an import as they compare: each as its text says it, but with no id where the id
/// is made, in an order of their own.
fn compared(events: &[serde_json::Value]) -> Vec<String> {
    let mut compared: Vec<String> = events
        .iter()
        .map(|event| {
            let mut event = event.clone();
            if made(&event) {
                event["id"] = serde_json::Value::Null;
            }
            event.to_string()
        })
        .collect();
    compared.sort();
    compared
}

/// Whether the log holds, of the import, the events of one pass over `lines`: the events of keyed
/// ids alike, and each event of a made id once.
fn is_one_pass(log: &[serde_json::Value], lines: &[u8]) -> bool {
    home_of(log).is_some_and(|(node, person)| {
        compared(&of_the_import(log)) == compared(&one_pass_of(lines, node, Some(person)))
    })
}

/// Waits within [`DAEMON_WAIT`] until the log of the daemon of `home` holds the events of one pass
/// over `lines`, and gives the log as it found it last.
fn until_one_pass(home: &Path, lines: &[u8]) -> Vec<serde_json::Value> {
    let deadline = Deadline::after(DAEMON_WAIT);
    loop {
        let log = logged(home);
        if is_one_pass(&log, lines) || deadline.passed() {
            return log;
        }
        pause(Duration::from_millis(250));
    }
}

/// The daemon that the system lets open 256 files, as macOS does by itself, imports a folder of
/// more transcripts than that: each is read whole and once, nothing is said to be passed over, and
/// the daemon answers its command line all the while, each ask over a connection of its own. The
/// limit is that of the process of the daemon alone, and the test keeps its own.
#[cfg(unix)]
#[test]
fn a_daemon_that_may_open_256_files_imports_more_transcripts_than_that() {
    const TRANSCRIPTS: usize = 400;
    let home = Home::new("import-256").unwrap();
    let of_the_daemon = home.folder().join("hive");
    std::fs::create_dir(&of_the_daemon).unwrap();
    let projects = home.folder().join("projects");
    let lines = played(&home.folder().join("played"));
    let text = String::from_utf8(lines.clone()).unwrap();
    for at in 0..TRANSCRIPTS {
        let session = format!("60000000-0000-4000-8000-{at:012}");
        let project = projects.join(format!("p-{}", at / 50));
        std::fs::create_dir_all(&project).unwrap();
        let path = project.join(format!("{session}.jsonl"));
        std::fs::write(path, text.replace(S3, &session)).unwrap();
    }
    assert!(folders::add(&of_the_daemon, "claude-code", &projects).unwrap());
    let errors = home.folder().join("errors");
    let mut limited = Command::new("sh");
    limited
        .args(["-c", "ulimit -n 256 && exec \"$0\" \"$@\""])
        .arg(env!("CARGO_BIN_EXE_hive"));
    let running = Running::start_by(limited, &of_the_daemon, &errors);
    let deadline = Deadline::after(DAEMON_WAIT);
    let imported = loop {
        let log = logged(&of_the_daemon);
        let (node, person) = home_of(&log).unzip();
        let wanted = node.map(|node| one_pass_of(&lines, node, person).len() * TRANSCRIPTS);
        let imported = of_the_import(&log);
        if wanted.is_some_and(|wanted| imported.len() >= wanted) || deadline.passed() {
            assert_eq!(Some(imported.len()), wanted, "the events of the import");
            break imported;
        }
        pause(Duration::from_millis(250));
    };
    running.stop(&errors);
    let sessions: std::collections::BTreeSet<&str> = imported
        .iter()
        .filter(|event| event["kind"] == "session.started")
        .filter_map(|event| event["data"]["harness_id"].as_str())
        .collect();
    assert_eq!(sessions.len(), TRANSCRIPTS);
    let said = std::fs::read_to_string(&errors).unwrap();
    for word in ["passed over", "ended this look early", "open files"] {
        assert!(!said.contains(word), "{said}");
    }
}

/// The home of an older build whose importer took a want of open files for a refusal: it marked a
/// transcript that it had not read and that nothing was wrong with. The daemon lets the mark go by
/// itself and imports the transcript whole, by the times that the system really gives: the home was
/// made and started first, the transcript was written then, and its folder was listed last. The
/// same mark stays where the transcript was changed after that, and it is read on from its end.
#[cfg(unix)]
#[test]
fn the_daemon_puts_the_home_of_an_older_build_right() {
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
    let place = Home::new("import-older").unwrap();
    let home = place.folder().join("hive");
    std::fs::create_dir(&home).unwrap();
    let errors = place.folder().join("errors");
    Running::start(&home, &errors).stop(&errors);
    let lines = played(&place.folder().join("played"));
    let text = String::from_utf8(lines.clone()).unwrap();
    let project = place.folder().join("projects").join("p-1");
    std::fs::create_dir_all(&project).unwrap();
    let transcripts = ["1", "2"].map(|of| {
        let session = format!("70000000-0000-4000-8000-00000000000{of}");
        let path = project.join(format!("{session}.jsonl"));
        std::fs::write(&path, text.replace(S3, &session)).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        (session, path)
    });
    let changed = |path: &Path| {
        let metadata = std::fs::metadata(path).unwrap();
        (metadata.ctime(), metadata.ctime_nsec())
    };
    // The clock of the file system moves on before anything else is written.
    let moves_on = |from: &Path| {
        let probe = place.folder().join("probe");
        while {
            std::fs::write(&probe, b"").unwrap();
            changed(&probe) <= changed(from)
        } {}
    };
    let [(whole, first), (_, second)] = &transcripts;
    moves_on(second);
    assert!(folders::add(&home, "claude-code", project.parent().unwrap()).unwrap());
    moves_on(second);
    std::fs::set_permissions(second, std::fs::Permissions::from_mode(0o400)).unwrap();
    let marked = [first, second].map(|path| {
        let metadata = std::fs::metadata(path).unwrap();
        format!("{}:{}", metadata.dev(), metadata.ino())
    });
    let memory = home.join("import").join("claude-code.memory");
    let older = serde_json::json!({ "bindings": [], "marked": marked, "handed": [] });
    std::fs::write(&memory, older.to_string()).unwrap();
    std::fs::set_permissions(&memory, std::fs::Permissions::from_mode(0o600)).unwrap();
    let running = Running::start(&home, &errors);
    let deadline = Deadline::after(DAEMON_WAIT);
    let (log, read) = loop {
        let log = logged(&home);
        let read: BTreeMap<String, (u64, u64)> = log
            .iter()
            .filter(|event| event["kind"] == "import.progressed")
            .map(|event| {
                let count = |of: &str| event["data"][of].as_u64().unwrap();
                let key = event["data"]["transcript"].as_str().unwrap().to_owned();
                (key, (count("lines"), count("skipped")))
            })
            .collect();
        if read.len() == transcripts.len() || deadline.passed() {
            break (log, read);
        }
        pause(Duration::from_millis(250));
    };
    running.stop(&errors);
    let said = std::fs::read_to_string(&errors).unwrap();
    let all = u64::try_from(lines.iter().filter(|&&byte| byte == b'\n').count()).unwrap();
    let skipped: Vec<u64> = transcripts
        .iter()
        .filter_map(|(session, _)| read.get(session))
        .map(|(lines, skipped)| {
            assert_eq!(*lines, all, "{said}");
            *skipped
        })
        .collect();
    let born = std::fs::metadata(&home).unwrap().created().is_ok();
    assert_eq!(skipped, [if born { 0 } else { all }, all], "{said}");
    let started: Vec<&str> = log
        .iter()
        .filter(|event| event["kind"] == "session.started")
        .filter_map(|event| event["data"]["harness_id"].as_str())
        .collect();
    assert_eq!(
        started,
        if born {
            vec![whole.as_str()]
        } else {
            Vec::new()
        }
    );
}

/// How far each `import.progressed` of the transcript of [`S3`] in the log read, in its order.
fn progress_of_s3(log: &[serde_json::Value]) -> Vec<u64> {
    log.iter()
        .filter(|event| event["kind"] == "import.progressed")
        .filter(|event| event["data"]["transcript"] == S3)
        .map(|event| event["data"]["read"].as_u64().unwrap())
        .collect()
}

/// The log of a daemon of the kit that imports the transcript of a session, and that is killed, as
/// in a crash, or stopped at drawn lines of it and started again, is the log of one pass over the
/// whole transcript. The transcript is one that the fake harness of the kit writes (`played`), a
/// session and the same session taken up again in another mode, so it holds a mode at each start,
/// whose event has a made id, which a second reading would draw anew. The harness writes it in
/// parts, up to each of four drawn lines, and at some of them half of the next line too, as a
/// writer that has not ended its line. Once the daemon has read a part, its log holds one pass over
/// the whole lines of it. The daemon reads two parts in each run: it is stopped after the second,
/// which writes the progress that waited, and killed after the fourth, which loses it, so that its
/// next start reads again what the log holds no progress of. The first part that a run reads
/// carries its progress, and so does a later part that holds an event of a made id, or a kill after
/// it would read that event again under a new id: the drawn cases hold such a kill. The cases are
/// few and drawn from the fixed seed of the property tests, since each starts a real daemon four
/// times, and its importer looks at its folders every five seconds.
#[test]
fn an_import_interrupted_at_any_line_and_resumed_gives_the_same_log() {
    let home = Home::new("import-interrupted").unwrap();
    let written = played(&home.folder().join("played"));
    let ends: Vec<usize> = written
        .iter()
        .enumerate()
        .filter(|(_, byte)| **byte == b'\n')
        .map(|(at, _)| at + 1)
        .collect();
    assert_eq!(
        ends.last(),
        Some(&written.len()),
        "the transcript ends its lines"
    );
    let at = Timestamp::from_unix_millis(1_893_456_000_000).unwrap();
    let node = NodeId::new(at, [7; RANDOM_BYTES]);
    let modes = one_pass_of(&written, node, None)
        .iter()
        .filter(|event| event["kind"] == "permission.mode_set")
        .count();
    assert_eq!(modes, 2, "each start of the session sets its mode");
    let case = std::cell::Cell::new(0u32);
    let mut runner = proptest::test_runner::TestRunner::new(proptest::test_runner::Config {
        cases: 2,
        max_shrink_iters: 0,
        ..hive_core::strategy::config()
    });
    // A cut is drawn at a line that gives an event, the last line aside, so that the log shows that
    // the daemon read up to it: a line that gives none leaves the log nothing to wait for.
    let given = |line: usize| one_pass_of(&written[..ends[line]], node, None).len();
    let lines: Vec<usize> = (0..ends.len() - 1)
        .filter(|&line| given(line) > line.checked_sub(1).map_or(0, given))
        .collect();
    let drawn = (
        prop::sample::subsequence(lines, 4),
        prop::collection::vec(any::<bool>(), 4),
    );
    let made_then_killed = std::cell::Cell::new(0u32);
    let result = runner.run(&drawn, |(cuts, halves)| {
        case.set(case.get() + 1);
        let folder = home.folder().join(format!("case-{}", case.get()));
        interrupted(&folder, &written, &ends, &cuts, &halves);
        let made_by = |cut: usize| {
            one_pass_of(&written[..ends[cut]], node, None)
                .iter()
                .filter(|event| made(event))
                .count()
        };
        if made_by(cuts[3]) > made_by(cuts[2]) {
            made_then_killed.set(made_then_killed.get() + 1);
        }
        Ok(())
    });
    if let Err(failure) = result {
        panic!("{failure}");
    }
    assert!(
        made_then_killed.get() > 0,
        "a drawn case kills the daemon after a part, not its run's first, that holds a mode"
    );
}

/// One case of [`an_import_interrupted_at_any_line_and_resumed_gives_the_same_log`], in `folder`:
/// the transcript `written`, whose lines end at `ends`, is written up to the end of each line of
/// `cuts`, and half of the next line beside it where `halves` says so. The daemon is stopped after
/// the second part and killed after the fourth.
fn interrupted(folder: &Path, written: &[u8], ends: &[usize], cuts: &[usize], halves: &[bool]) {
    let home = folder.join("hive");
    let projects = folder.join("projects");
    let path = PathBuf::from(transcript_in(&projects, S3_FOLDER, S3));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let errors = |start: usize| folder.join(format!("daemon-{start}.err"));
    let mut starts = 0;
    let mut daemon = Running::start(&home, &errors(starts));
    assert!(folders::add(&home, "claude-code", &projects).unwrap());
    let mut appended = 0;
    let mut append = |to: usize| {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .unwrap();
        file.write_all(&written[appended..to]).unwrap();
        appended = to;
    };
    for (at, &cut) in cuts.iter().enumerate() {
        let whole = ends[cut];
        append(if halves[at] {
            whole + (ends[cut + 1] - whole) / 2
        } else {
            whole
        });
        let log = until_one_pass(&home, &written[..whole]);
        assert!(
            is_one_pass(&log, &written[..whole]),
            "the log holds one pass over the first {} lines: {log:?}",
            cut + 1
        );
        match at {
            1 => daemon.stop(&errors(starts)),
            3 => daemon.kill(),
            _ => continue,
        }
        starts += 1;
        daemon = Running::start(&home, &errors(starts));
    }
    append(written.len());
    let log = until_one_pass(&home, written);
    assert!(
        is_one_pass(&log, written),
        "the log holds one pass over the whole transcript: {log:?}"
    );
    // The last lines give no event, so the daemon may not have read them yet. The stop writes the
    // progress that waited, and the start after it reads on from there to the end.
    daemon.stop(&errors(starts));
    starts += 1;
    let daemon = Running::start(&home, &errors(starts));
    let deadline = Deadline::after(DAEMON_WAIT);
    let mut log = logged(&home);
    while progress_of_s3(&log).last() != Some(&(written.len() as u64)) && !deadline.passed() {
        pause(Duration::from_millis(250));
        log = logged(&home);
    }
    assert!(
        is_one_pass(&log, written),
        "the log holds one pass over the whole transcript: {log:?}"
    );
    let progress = progress_of_s3(&log);
    assert_eq!(
        progress.last(),
        Some(&(written.len() as u64)),
        "the log holds the progress of the import to the end of the transcript"
    );
    assert!(
        progress.is_sorted(),
        "the progress never goes back: {progress:?}"
    );
    let runs = log
        .iter()
        .filter(|event| event["kind"] == "run.started")
        .count();
    assert_eq!(runs, 1, "one run holds the session: {log:?}");
    daemon.stop(&errors(starts));
}

#[test]
fn the_import_of_a_folder_lists_it_once_and_waits_for_no_daemon_where_it_is_told() {
    let home = Home::new("import-command").unwrap();
    let projects = home.folder().join("projects");
    let (path, key) = transcript_files(&projects)[0].clone();
    append(&path, key, &mut (0, None), 2, true);
    let folder = projects.to_str().unwrap();
    let run = |words: &[&str]| {
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = command::run(home.folder(), words, &mut output, &mut errors);
        (
            code,
            String::from_utf8(output).unwrap(),
            String::from_utf8(errors).unwrap(),
        )
    };
    let (code, output, errors) = run(&["transcripts", folder, "--no-wait"]);
    assert_eq!((code, errors.as_str()), (ExitCode::SUCCESS, ""), "{output}");
    assert!(output.contains("is on the list"), "{output}");
    assert!(output.contains("no daemon"), "{output}");
    let (code, output, _) = run(&["transcripts", folder]);
    assert_eq!(
        code,
        ExitCode::FAILURE,
        "without a daemon the import cannot be waited for"
    );
    assert!(output.contains("was on the list"), "{output}");
    assert_eq!(
        folders::listed(home.folder(), "claude-code").unwrap(),
        [std::path::absolute(&projects).unwrap()]
    );
    let none = home.folder().join("none");
    let (code, _, errors) = run(&["transcripts", none.to_str().unwrap(), "--no-wait"]);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(!errors.is_empty());
    assert_eq!(
        folders::listed(home.folder(), "claude-code").unwrap().len(),
        1
    );
}

/// The variable that makes the test executable the program of [`lister`]: what it does.
const LISTER: &str = "HIVE_LIST_CHILD";

/// The bound of a run of the list in the tests that end with the output of the program.
const LIST_WAIT: Duration = Duration::from_secs(60);

/// The test executable started again as the program of [`lister`], doing `what`.
fn lister_command(what: &str) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["lister", "--exact", "--ignored", "--nocapture"])
        .env(LISTER, what)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    command
}

/// Runs a future on a runtime with the timer of the daemon's sources.
fn on_timer<T>(future: impl Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap()
        .block_on(future)
}

#[test]
fn a_script_that_needs_a_shell_is_not_run_for_the_list() {
    let script = Path::new("bin").join("claude.cmd");
    let program = Path::new("bin").join("claude.exe");
    assert!(background::runnable(&program));
    assert_eq!(background::runnable(&script), !cfg!(windows));
    assert_eq!(
        background::runnable(&Path::new("bin").join("claude")),
        !cfg!(windows)
    );
    if cfg!(windows) {
        let refused = on_timer(background::list(&script, None, LIST_WAIT));
        assert!(matches!(refused, Err(background::Unlisted::NotAProgram)));
    }
    let words: Vec<_> = background::command(&program)
        .get_args()
        .map(|word| word.to_string_lossy().into_owned())
        .collect();
    assert_eq!(words, ["agents", "--json"]);
}

#[test]
fn the_output_of_the_list_is_read_to_its_end() {
    let printed = on_timer(background::run(
        lister_command("print"),
        background::OUTPUT_MOST,
        LIST_WAIT,
    ))
    .unwrap();
    let printed = String::from_utf8_lossy(&printed);
    let list = printed
        .lines()
        .find_map(|line| line.split_once("lister: ").map(|(_, list)| list))
        .unwrap_or_else(|| panic!("the program printed its list: {printed}"));
    let listing = hive_claude::background::read(list.as_bytes()).unwrap();
    assert!(listing.holds(&hive_core::id::ExternalId::from_reported("s-1").unwrap()));
}

/// The session that the program of [`lister`] lists in the profile given, by the variable of its
/// environment, as it prints it.
fn listed_in(profile: Option<&Path>) -> String {
    let mut command = lister_command("profile");
    // The daemon was started from a shell of another profile, and its children inherit it.
    command.env(background::PROFILE, "/srv/profile-of-the-daemon");
    background::in_profile(&mut command, profile);
    let printed = on_timer(background::run(command, background::OUTPUT_MOST, LIST_WAIT))
        .unwrap_or_else(|error| panic!("the program printed its list: {error:?}"));
    let printed = String::from_utf8_lossy(&printed);
    let list = printed
        .lines()
        .find_map(|line| line.split_once("lister: ").map(|(_, list)| list))
        .unwrap_or_else(|| panic!("the program printed its list: {printed}"));
    let listing = hive_claude::background::read(list.as_bytes()).unwrap();
    let [entry] = listing.entries.as_slice() else {
        panic!("one session: {listing:?}");
    };
    entry
        .session
        .as_ref()
        .map(|session| session.as_str().to_owned())
        .unwrap_or_default()
}

/// The list of a session is read in the session's profile, and in the default profile of the
/// harness where the session names none, whatever profile the environment of the daemon names
/// (decision D22 of block B13).
#[test]
fn a_list_of_a_session_of_no_profile_is_read_in_the_default_profile() {
    assert_eq!(listed_in(None), "in-the-default-profile");
    assert_eq!(
        listed_in(Some(Path::new("/srv/profile-of-the-session"))),
        "in--srv-profile-of-the-session"
    );
    let mut command = background::command(Path::new("claude"));
    background::in_profile(&mut command, None);
    let removed: Vec<_> = command
        .get_envs()
        .filter(|(key, value)| *key == background::PROFILE && value.is_none())
        .collect();
    assert_eq!(removed.len(), 1, "the variable of the profile is removed");
}

#[test]
fn a_list_that_does_not_end_within_its_bound_is_ended() {
    let late = on_timer(background::run(
        lister_command("stand"),
        background::OUTPUT_MOST,
        Duration::from_millis(200),
    ));
    assert!(
        matches!(late, Err(background::Unlisted::TooLate)),
        "{late:?}"
    );
}

#[test]
fn a_list_longer_than_its_bound_is_refused() {
    let long = on_timer(background::run(lister_command("long"), 1024, LIST_WAIT));
    assert!(
        matches!(long, Err(background::Unlisted::TooLong)),
        "{long:?}"
    );
}

/// The program of the tests of the list, which they start as a process of their own: it prints
/// a list, or a list of one session named after the profile that it runs in, or prints more than
/// a list may be, or stands still until it is ended.
#[test]
#[ignore = "the program of the tests of the list, which they start"]
fn lister() {
    let Some(what) = std::env::var_os(LISTER) else {
        return;
    };
    let mut output = io::stdout().lock();
    match what.to_str() {
        Some("print") => {
            let _ = writeln!(
                output,
                "lister: [{{\"kind\":\"background\",\"sessionId\":\"s-1\",\"state\":\"working\"}}]"
            );
        }
        Some("long") => {
            let _ = output.write_all(&[b'x'; 4096]);
        }
        Some("profile") => {
            let profile = std::env::var(background::PROFILE).map_or_else(
                |_| "the-default-profile".to_owned(),
                |profile| {
                    profile
                        .chars()
                        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                        .collect()
                },
            );
            let _ = writeln!(
                output,
                "lister: [{{\"kind\":\"background\",\"sessionId\":\"in-{profile}\",\"state\":\"working\"}}]"
            );
        }
        _ => {
            let _ = output.flush();
            drop(output);
            loop {
                std::thread::park();
            }
        }
    }
    let _ = output.flush();
}

/// The inputs of the hooks of the first recording at a point, in their order: the hooks of the
/// session of the first recorded transcript.
fn hook_inputs(point: &str) -> Vec<serde_json::Value> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("hive-claude")
        .join("fixtures")
        .join("hooks")
        .join("first-session")
        .join("hooks.jsonl");
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .filter(|line| line["point"] == point)
        .map(|line| line["input"].clone())
        .collect()
}

/// A daemon in memory: the ingest of a home, its store, and the tree caught up after each batch.
struct Daemon {
    ingest: Ingest,
    store: MemoryStore,
    tree: hive_store::projections::tree::Tree,
    reached: Option<hive_store::contract::Position>,
    clock: SimulatedClock,
    entropy: SeededEntropy,
}

impl Daemon {
    fn new() -> Self {
        let clock = SimulatedClock::new(Timestamp::from_unix_millis(1_893_456_000_000).unwrap());
        let entropy = SeededEntropy::new(7);
        let made = || hive_core::clock::draw(&clock, &entropy).unwrap();
        let home = hive_store::ingest::Home {
            node: made().id(NodeId::new),
            person: made().id(hive_core::id::PersonId::new),
            unfiled: made().id(hive_core::id::ProjectId::new),
        };
        let store = MemoryStore::new(StoreId::new(made()));
        Self {
            ingest: Ingest::new(home),
            store,
            tree: hive_store::projections::tree::Tree::default(),
            reached: None,
            clock,
            entropy,
        }
    }

    /// Takes what one observation gave as one batch, as the daemon does.
    fn take(&mut self, observed: Observed) {
        let given = Given {
            events: observed.events,
            seen: observed
                .seen
                .into_iter()
                .map(|seen| hive_store::ingest::Seen {
                    session: seen.session,
                    harness_id: seen.harness_id,
                    folder: seen.folder,
                })
                .collect(),
        };
        let around = Around::bare(&self.clock, &self.entropy);
        self.ingest
            .take_given(given, &self.tree, &mut self.store, &around)
            .unwrap();
        self.reached =
            catch_up(&mut self.tree, &self.store.reader(), self.reached.as_ref()).unwrap();
    }

    /// The agents of the one run of the tree, as their starts and ends say them.
    fn agents(&self) -> Vec<hive_core::spine::Agent> {
        let runs = self.tree.runs();
        assert_eq!(runs.len(), 1, "one session, one run");
        self.tree
            .agents(runs[0].id)
            .iter()
            .map(|node| node.agent.clone())
            .collect()
    }

    /// How many starts of a worker the store holds.
    fn worker_starts(&self) -> usize {
        let page = self
            .store
            .reader()
            .read(&Scope::All, None, core::num::NonZeroUsize::MAX)
            .unwrap();
        page.entries
            .iter()
            .filter(|entry| {
                matches!(entry, Entry::Event(stored) if matches!(
                    &stored.event,
                    ReadEvent::Read(event) if matches!(&event.data, Data::AgentStarted(started) if started.worker.is_some())
                ))
            })
            .count()
    }
}

/// The type of the worker as the recorded call names it, and as a hook and the file of the worker
/// name it in a [`Sitting`].
const CALLED: &str = "dev";
const HOOKED: &str = "named-by-the-hook";
const FILED: &str = "named-by-the-file";

/// The start of a worker as an event tells it: the source, the time, the agent, its parent, its
/// name and its role.
type Told = (
    Source,
    Timestamp,
    Option<hive_core::id::AgentId>,
    Option<hive_core::id::AgentId>,
    String,
    String,
);

/// What an event tells of the start of a worker, or nothing where it is no such start.
fn told(event: &hive_core::event::Event) -> Option<Told> {
    let Data::AgentStarted(started) = &event.data else {
        return None;
    };
    started.worker.as_ref()?;
    Some((
        event.source.clone(),
        event.at,
        event.agent,
        started.parent,
        started.name.to_string(),
        format!("{:?}", started.role),
    ))
}

/// The recorded sitting of a session and the file of its worker, as an import reads them, with the
/// hook `SubagentStart` of the worker.
struct Sitting {
    session: Vec<u8>,
    worker: Vec<u8>,
    hook: Vec<u8>,
}

impl Sitting {
    /// The recording. Where `called` is false the transcript of the session is without the call of
    /// `Agent` and its result, as that of a session that takes up again a worker which an earlier
    /// session started.
    fn recorded(called: bool) -> Self {
        let release = "release-2.1.354";
        let worker = recording(&[release, "i1-sitting-worker", "transcript.jsonl"]);
        let named = worker_of(&worker);
        let whole = recording(&[release, "i1-sitting", "transcript.jsonl"]);
        let of_call = |line: &serde_json::Value| {
            line["toolUseResult"]["agentId"] == named.as_str()
                || line["message"]["content"]
                    .as_array()
                    .is_some_and(|blocks| blocks.iter().any(|block| block["name"] == "Agent"))
        };
        let mut session = Vec::new();
        let mut left_out = 0;
        for line in whole.split_inclusive(|byte| *byte == b'\n') {
            if !called && of_call(&serde_json::from_slice(line).unwrap()) {
                left_out += 1;
            } else {
                session.extend_from_slice(line);
            }
        }
        assert_eq!(
            left_out,
            if called { 0 } else { 2 },
            "the call and its result"
        );
        let hooks = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../hive-claude/fixtures/hooks")
            .join(release)
            .join("i1-sitting/hooks.jsonl");
        let hook = std::fs::read_to_string(hooks)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
            .find(|line| line["point"] == "SubagentStart")
            .expect("the recording starts a worker by hook");
        assert_eq!(hook["input"]["agent_id"], named.as_str());
        // The three name one type in the recording. Here the hook and the worker's own file name
        // another each, so that a start shows which of them it came from.
        let mut hook = hook["input"].clone();
        assert_eq!(hook["agent_type"], CALLED);
        hook["agent_type"] = HOOKED.into();
        let written = std::str::from_utf8(&worker).unwrap();
        let mut worker = Vec::new();
        for line in written.lines() {
            let mut line: serde_json::Value = serde_json::from_str(line).unwrap();
            if let Some(named) = line.get_mut("attributionAgent") {
                assert_eq!(*named, CALLED);
                *named = FILED.into();
            }
            serde_json::to_writer(&mut worker, &line).unwrap();
            worker.push(b'\n');
        }
        Self {
            session,
            worker,
            hook: serde_json::to_vec(&hook).unwrap(),
        }
    }

    /// The requests of the worker's own file, each once.
    fn requests(&self) -> u64 {
        let requests: std::collections::BTreeSet<String> = self
            .worker
            .split(|byte| *byte == b'\n')
            .filter_map(|line| serde_json::from_slice::<serde_json::Value>(line).ok())
            .filter_map(|line| line["requestId"].as_str().map(str::to_owned))
            .collect();
        requests.len() as u64
    }
}

/// The harness's id of the worker of a worker's file.
fn worker_of(file: &[u8]) -> String {
    let first = file.split(|byte| *byte == b'\n').next().unwrap();
    let first: serde_json::Value = serde_json::from_slice(first).unwrap();
    first["agentId"].as_str().unwrap().to_owned()
}

/// What the adapter makes of an input of a source, at `at` where the input states no time.
fn made_of(source: &Source, bytes: &[u8], at: Timestamp) -> Observed {
    let clock = SimulatedClock::new(at);
    let entropy = SeededEntropy::new(7);
    let node = NodeId::new(
        Timestamp::from_unix_millis(1_893_456_000_000).unwrap(),
        [7; RANDOM_BYTES],
    );
    let cx = Cx::new(node, &clock, &entropy, &Nothing);
    ClaudeCode::observing()
        .observe(Input::new(source, bytes), &cx)
        .unwrap()
}

impl Daemon {
    /// The requests that the cost counts under each agent, by the agent's id.
    fn requests_by_agent(&self) -> BTreeMap<hive_core::id::AgentId, u64> {
        use hive_store::projections::cost::{Cost, day::Zone, spine::Spine};
        let mut cost = Cost::new(
            hive_testkit::runner::bench::prices(Timestamp::MIN),
            Zone::utc(),
        );
        hive_store::contract::rebuild(&mut cost, &self.store.reader()).unwrap();
        let lines = cost.lines(&Spine::of(&self.tree), &[]);
        assert_eq!(lines.waiting.requests, 0, "every request counts");
        let mut by_agent = BTreeMap::new();
        for line in lines.lines {
            *by_agent.entry(line.agent).or_default() += line.amounts.requests;
        }
        by_agent
    }

    /// The starts of workers that the store holds.
    fn held_starts(&self) -> Vec<Told> {
        let page = self
            .store
            .reader()
            .read(&Scope::All, None, core::num::NonZeroUsize::MAX)
            .unwrap();
        page.entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Event(stored) => match &stored.event {
                    ReadEvent::Read(event) => told(event),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }
}

/// Every order of the numbers below `count`.
fn orders(count: usize) -> Vec<Vec<usize>> {
    if count == 0 {
        return vec![Vec::new()];
    }
    let last = count - 1;
    orders(last)
        .into_iter()
        .flat_map(|order| {
            (0..count).map(move |at| {
                let mut order = order.clone();
                order.insert(at, last);
                order
            })
        })
        .collect()
}

/// A worker is one agent with its own requests, whatever wrote its start and in whatever order: the
/// file of the session, the worker's own and the hook in each of their orders, and the two files
/// alone in both; where a call of the session names the worker, and where none does, as for a
/// worker that an earlier session started. The store holds one start, whole as its source wrote
/// it: the hook's where there is one, else the call's, else that of the worker's own file.
#[test]
fn a_worker_is_one_agent_with_its_own_requests_whatever_starts_it() {
    for called in [true, false] {
        let sitting = Sitting::recorded(called);
        let clock = Timestamp::from_unix_millis(1_893_456_000_000).unwrap();
        let start = |observed: &Observed| {
            let starts: Vec<Told> = observed.events.iter().filter_map(told).collect();
            assert!(starts.len() < 2, "one source, one start");
            starts.into_iter().next()
        };
        let read = |number: usize| match number {
            0 => made_of(&Source::TranscriptImport, &sitting.session, clock),
            1 => made_of(&Source::TranscriptImport, &sitting.worker, clock),
            // The hook is taken a moment after the first line of the worker's file.
            _ => {
                let first = start(&made_of(&Source::TranscriptImport, &sitting.worker, clock))
                    .unwrap()
                    .1;
                let taken = Timestamp::from_unix_millis(first.unix_millis() + 7).unwrap();
                made_of(&Source::Hook, &sitting.hook, taken)
            }
        };
        let [of_the_call, of_the_file, of_the_hook] = [0, 1, 2].map(|number| start(&read(number)));
        let names = [&of_the_call, &of_the_file, &of_the_hook]
            .map(|start| start.as_ref().map(|start| start.4.as_str()));
        assert_eq!(names, [called.then_some(CALLED), Some(FILED), Some(HOOKED)]);
        if let (Some(call), Some(file)) = (&of_the_call, &of_the_file) {
            assert!(call.1 < file.1, "the harness writes the call first");
        }

        let mut rows = None;
        for with_hook in [false, true] {
            let held = if with_hook {
                &of_the_hook
            } else {
                of_the_call.as_ref().map_or(&of_the_file, |_| &of_the_call)
            };
            let held = held.clone().unwrap();
            let mut shown = None;
            for order in orders(if with_hook { 3 } else { 2 }) {
                let mut daemon = Daemon::new();
                // The second round is an import, and a hook, that comes again.
                for round in ["once", "twice"] {
                    let said = format!("called {called}, the order {order:?}, {round}");
                    for number in &order {
                        daemon.take(read(*number));
                    }
                    assert_eq!(daemon.held_starts(), std::slice::from_ref(&held), "{said}");
                    let agents = daemon.agents();
                    let root = agents
                        .iter()
                        .find(|agent| agent.parent.is_none())
                        .unwrap()
                        .id;
                    let workers: Vec<_> = agents.iter().filter(|agent| agent.id != root).collect();
                    assert_eq!(workers.len(), 1, "{said}: one worker");
                    assert_eq!(
                        (
                            Some(workers[0].id),
                            workers[0].parent,
                            workers[0].name.as_str()
                        ),
                        (held.2, held.3, held.4.as_str()),
                        "{said}: the tree shows the start that is held"
                    );
                    assert_eq!(held.3, Some(root), "{said}");
                    let requests = daemon.requests_by_agent();
                    assert_eq!(
                        requests.get(&workers[0].id),
                        Some(&sitting.requests()),
                        "{said}: the worker's requests are its own"
                    );
                    assert_eq!(
                        rows.get_or_insert_with(|| requests.clone()),
                        &requests,
                        "{said}: the same rows by agent"
                    );
                    assert_eq!(
                        shown.get_or_insert_with(|| agents.clone()),
                        &agents,
                        "{said}: the same agents"
                    );
                }
            }
        }
    }
}

/// Gap recovery for the workers of Claude Code: the first recording, whose hooks and transcript
/// are of one session, read through the ingest into the tree. The reference is the hook
/// `SubagentStart` of each worker, each at a time just after the call that started it, and then
/// the import of the transcript. With every start of a worker by hook dropped, the import alone
/// gives the same agents, each a worker of the session's agent, hosted in its session and named by
/// its type; and with the hooks after the import, the same again. The store holds one start of
/// each worker whichever source came first.
#[test]
fn the_import_alone_gives_the_workers_that_the_hooks_and_the_import_give() {
    let recorded = recording(&["first-session", "transcript.jsonl"]);
    let at = Timestamp::from_unix_millis(1_893_456_000_000).unwrap();
    let node = NodeId::new(at, [7; RANDOM_BYTES]);
    let import = || {
        let clock = SimulatedClock::new(at);
        let entropy = SeededEntropy::new(7);
        let cx = Cx::new(node, &clock, &entropy, &Nothing);
        ClaudeCode::observing()
            .observe(Input::new(&Source::TranscriptImport, &recorded), &cx)
            .unwrap()
    };
    let imported = import();
    let calls: Vec<Timestamp> = imported
        .events
        .iter()
        .filter(|event| event.data.name() == "agent.started")
        .map(|event| event.at)
        .collect();
    let inputs = hook_inputs("SubagentStart");
    assert_eq!(calls.len(), 2, "the transcript starts two workers");
    assert_eq!(inputs.len(), 2, "and the hooks start two");
    let hooks = || {
        inputs
            .iter()
            .zip(&calls)
            .map(|(input, call)| {
                let clock = SimulatedClock::new(*call);
                clock.advance(hive_core::time::Duration::from_millis(60).unwrap());
                let entropy = SeededEntropy::new(7);
                let cx = Cx::new(node, &clock, &entropy, &Nothing);
                let bytes = serde_json::to_vec(input).unwrap();
                ClaudeCode::observing()
                    .observe(Input::new(&Source::Hook, &bytes), &cx)
                    .unwrap()
            })
            .collect::<Vec<Observed>>()
    };

    let mut reference = Daemon::new();
    for observed in hooks() {
        reference.take(observed);
    }
    reference.take(import());
    let mut recovered = Daemon::new();
    recovered.take(import());
    let mut late = Daemon::new();
    late.take(import());
    for observed in hooks() {
        late.take(observed);
    }

    let agents = reference.agents();
    let root = agents
        .iter()
        .find(|agent| agent.parent.is_none())
        .expect("the session's agent")
        .id;
    let workers: Vec<(
        &str,
        Option<hive_core::id::AgentId>,
        hive_core::spine::Hosting,
    )> = agents
        .iter()
        .filter(|agent| agent.parent.is_some())
        .map(|agent| (agent.name.as_str(), agent.parent, agent.hosting))
        .collect();
    assert_eq!(
        workers,
        [
            ("operator", Some(root), hive_core::spine::Hosting::InSession),
            ("dev-2", Some(root), hive_core::spine::Hosting::InSession),
        ],
        "the reference holds both workers under the session's agent"
    );
    assert_eq!(
        recovered.agents(),
        agents,
        "the import alone gives the agents of the hooks and the import"
    );
    assert_eq!(
        late.agents(),
        agents,
        "and so do the hooks after the import"
    );
    for daemon in [&reference, &recovered, &late] {
        assert_eq!(daemon.worker_starts(), 2, "one start of each worker");
    }
}
