//! Holding an output to a stored file: a golden file, which is added and never written again, and
//! a snapshot, which a person has written again on purpose.
//!
//! | | A golden file | A snapshot |
//! |---|---|---|
//! | What it is | an input that later builds must still read: a golden log, a fixture | an output that a build gives today: what a command prints, a tree, a page |
//! | Added by | `HIVE_GOLDEN=add` | `HIVE_SNAPSHOT=write` |
//! | Changed by | nothing. A file that is wrong is removed in a commit that says why, and added again | `HIVE_SNAPSHOT=write`, and the commit shows the change line by line |
//! | Without the variable | a file that is missing fails, and a difference fails | the same |
//!
//! Both compare byte for byte. A stored file holds line feeds and no carriage return, and an
//! output that holds a carriage return fails before it is compared. Neither variable does
//! anything where the variable `CI` is set, or under nextest: a run of CI fails on a missing file
//! and on a difference, and adds and writes nothing.
//!
//! A failure names the file, the first line that differs, the column of its first byte that
//! differs, both lines around that byte, and the command that adds or writes the file. A column
//! counts the bytes of its line from 1, so that a line of `views.json`, which holds a whole
//! checkpoint, shows where it differs however long it is.

use std::ffi::OsString;
use std::fmt;
use std::fs::OpenOptions;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

/// The variable that lets [`golden`] add a file that is missing.
pub const GOLDEN_VAR: &str = "HIVE_GOLDEN";

/// The variable that lets [`snapshot`] write a file.
pub const SNAPSHOT_VAR: &str = "HIVE_SNAPSHOT";

/// What holding an output did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Held {
    /// The stored file holds the output.
    Same,
    /// The file was missing and was added.
    Added,
    /// The file differed and was written.
    Written,
}

/// Why an output is not held.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NotHeld {
    /// The file.
    pub file: PathBuf,
    /// What is wrong, with the first line that differs.
    pub what: String,
}

impl fmt::Display for NotHeld {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.file.display(), self.what)
    }
}

impl std::error::Error for NotHeld {}

/// What the environment of a run lets the two helpers do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Purpose {
    /// `HIVE_GOLDEN=add`: a golden file that is missing may be added.
    add: bool,
    /// `HIVE_SNAPSHOT=write`: a snapshot may be written.
    write: bool,
    /// Why neither variable does anything in this run, where one of the two holds it back.
    held_back: Option<&'static str>,
}

impl Purpose {
    /// What the values of the four variables let the helpers do: `HIVE_GOLDEN`, `HIVE_SNAPSHOT`,
    /// `CI` and `NEXTEST`, which nextest sets in every test that it runs.
    fn of(
        golden: Option<OsString>,
        snapshot: Option<OsString>,
        ci: Option<OsString>,
        nextest: Option<OsString>,
    ) -> Self {
        let held_back = if ci.is_some() {
            Some("the variable CI is set, and a run of CI adds and writes nothing")
        } else if nextest.is_some() {
            Some("the test runs under nextest, which adds and writes nothing")
        } else {
            None
        };
        Self {
            add: golden.is_some_and(|value| value == "add"),
            write: snapshot.is_some_and(|value| value == "write"),
            held_back,
        }
    }

    /// What the environment of this run lets the helpers do.
    fn read() -> Self {
        Self::of(
            std::env::var_os(GOLDEN_VAR),
            std::env::var_os(SNAPSHOT_VAR),
            std::env::var_os("CI"),
            std::env::var_os("NEXTEST"),
        )
    }
}

/// Holds bytes to a golden file.
///
/// A file that holds them is [`Held::Same`]. A file that is missing is added with
/// `HIVE_GOLDEN=add`, outside CI and nextest, and fails otherwise. A file that differs fails
/// whatever the variable says: a golden file is never written again.
pub fn golden(file: &Path, bytes: &[u8]) -> Result<Held, NotHeld> {
    golden_for(file, bytes, Purpose::read())
}

/// Holds a text to a snapshot.
///
/// A file that holds it is [`Held::Same`]. With `HIVE_SNAPSHOT=write`, outside CI and nextest, a
/// file that is missing is added and a file that differs is written. Otherwise both fail.
pub fn snapshot(file: &Path, text: &str) -> Result<Held, NotHeld> {
    snapshot_for(file, text, Purpose::read())
}

fn golden_for(file: &Path, bytes: &[u8], purpose: Purpose) -> Result<Held, NotHeld> {
    let fail = |what: String| {
        Err(NotHeld {
            file: file.to_owned(),
            what,
        })
    };
    if let Some(line) = carriage_return(bytes) {
        return fail(carriage_return_said(line));
    }
    match stored_bytes(file) {
        Err(why) => fail(why),
        Ok(Some(stored)) if stored == bytes => Ok(Held::Same),
        Ok(Some(stored)) => fail(format!(
            "{}. A golden file is never written again, and HIVE_GOLDEN=add adds only a file that is missing: where the file is wrong, remove it in a commit that says why, and add it again with {}",
            differs(&stored, bytes),
            command(GOLDEN_VAR, "add", file)
        )),
        Ok(None) => match (purpose.add, purpose.held_back) {
            (true, None) => {
                put(file, bytes, true).map_err(|why| NotHeld {
                    file: file.to_owned(),
                    what: format!("the file was not added: {why}"),
                })?;
                Ok(Held::Added)
            }
            (true, Some(held_back)) => fail(format!(
                "the golden file is missing, and HIVE_GOLDEN=add adds nothing here: {held_back}. Add it with {} on a machine of your own, and commit it",
                command(GOLDEN_VAR, "add", file)
            )),
            (false, _) => fail(format!(
                "the golden file is missing. Add it on purpose with {}, read it, and commit it",
                command(GOLDEN_VAR, "add", file)
            )),
        },
    }
}

fn snapshot_for(file: &Path, text: &str, purpose: Purpose) -> Result<Held, NotHeld> {
    let fail = |what: String| {
        Err(NotHeld {
            file: file.to_owned(),
            what,
        })
    };
    let bytes = text.as_bytes();
    if let Some(line) = carriage_return(bytes) {
        return fail(carriage_return_said(line));
    }
    let stored = match stored_bytes(file) {
        Err(why) => return fail(why),
        Ok(Some(stored)) if stored == bytes => return Ok(Held::Same),
        Ok(stored) => stored,
    };
    match (purpose.write, purpose.held_back, stored) {
        (true, None, stored) => {
            put(file, bytes, stored.is_none()).map_err(|why| NotHeld {
                file: file.to_owned(),
                what: format!("the snapshot was not written: {why}"),
            })?;
            Ok(if stored.is_some() {
                Held::Written
            } else {
                Held::Added
            })
        }
        (true, Some(held_back), _) => fail(format!(
            "the snapshot is missing or differs, and HIVE_SNAPSHOT=write writes nothing here: {held_back}. Write it with {} on a machine of your own, and read the diff",
            command(SNAPSHOT_VAR, "write", file)
        )),
        (false, _, Some(stored)) => fail(format!(
            "{}. Where the output is meant to change, write the snapshot again with {}, and read the diff",
            differs(&stored, bytes),
            command(SNAPSHOT_VAR, "write", file)
        )),
        (false, _, None) => fail(format!(
            "the snapshot is missing. Write it on purpose with {}, read it, and commit it",
            command(SNAPSHOT_VAR, "write", file)
        )),
    }
}

/// The bytes of a stored file, or `None` where it is missing.
fn stored_bytes(file: &Path) -> Result<Option<Vec<u8>>, String> {
    match std::fs::read(file) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(why) => Err(format!("the stored file does not read: {why}")),
    }
}

/// Writes a file, its folder made where it is missing. A file that is added is made new, so that
/// two tests never write over each other.
fn put(file: &Path, bytes: &[u8], new: bool) -> io::Result<()> {
    if let Some(folder) = file
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
    {
        std::fs::create_dir_all(folder)?;
    }
    let mut options = OpenOptions::new();
    options.write(true);
    if new {
        options.create_new(true);
    } else {
        options.truncate(true);
    }
    options.open(file)?.write_all(bytes)
}

/// The line of the first carriage return of an output, counted from 1.
fn carriage_return(bytes: &[u8]) -> Option<usize> {
    let at = bytes.iter().position(|byte| *byte == b'\r')?;
    Some(bytes[..at].iter().filter(|byte| **byte == b'\n').count() + 1)
}

fn carriage_return_said(line: usize) -> String {
    format!(
        "the output holds a carriage return on line {line}, and a stored file holds line feeds alone: the output is refused before it is compared"
    )
}

/// The longest text of a line that a failure shows where it shows a line from its start.
const SHOWN: usize = 160;

/// How many bytes of a line a failure shows on each side of the first byte that differs.
const AROUND: usize = 80;

/// A line that goes on past the other file as a failure shows it: quoted, and cut after
/// [`SHOWN`] characters.
fn shown(line: &[u8]) -> String {
    let text = String::from_utf8_lossy(line);
    let mut chars = text.chars();
    let head: String = chars.by_ref().take(SHOWN).collect();
    if chars.next().is_some() {
        format!("{head:?} (cut)")
    } else {
        format!("{head:?}")
    }
}

/// The lines of bytes, each without its line feed. The line feed that ends the last line starts
/// no line of its own.
fn lines(bytes: &[u8]) -> Vec<&[u8]> {
    if bytes.is_empty() {
        return Vec::new();
    }
    let mut lines: Vec<&[u8]> = bytes.split(|byte| *byte == b'\n').collect();
    if bytes.ends_with(b"\n") {
        lines.pop();
    }
    lines
}

/// Whether a byte continues a character of UTF-8 that an earlier byte starts.
fn continues(byte: u8) -> bool {
    byte & 0b1100_0000 == 0b1000_0000
}

/// The bytes of a line around the byte at `at`, counted from 0, as a failure shows them: quoted
/// whole where the line is short, and otherwise [`AROUND`] bytes on each side of it, widened to
/// whole characters, with the columns that they span.
fn around(line: &[u8], at: usize) -> String {
    let mut start = at.saturating_sub(AROUND).min(line.len());
    while start > 0 && continues(line[start]) {
        start -= 1;
    }
    let mut end = at.saturating_add(AROUND).min(line.len());
    while end < line.len() && continues(line[end]) {
        end += 1;
    }
    let text = String::from_utf8_lossy(&line[start..end]);
    if start == 0 && end == line.len() {
        format!("{text:?}")
    } else {
        format!(
            "{text:?} (columns {} to {end} of {})",
            start + 1,
            line.len()
        )
    }
}

/// Where the stored bytes and the output first differ: the line, the column of its first byte
/// that differs, and both lines around that byte.
fn differs(stored: &[u8], made: &[u8]) -> String {
    let (stored, made) = (lines(stored), lines(made));
    if let Some(at) = stored
        .iter()
        .zip(&made)
        .position(|(one, other)| one != other)
    {
        let (held, given) = (stored[at], made[at]);
        // Where one line is the start of the other, the first byte that differs is the first
        // byte of the longer one past the shorter.
        let column = held
            .iter()
            .zip(given)
            .position(|(one, other)| one != other)
            .unwrap_or_else(|| held.len().min(given.len()));
        return format!(
            "line {} differs at column {}: the file holds {}, and the output {}",
            at + 1,
            column + 1,
            around(held, column),
            around(given, column)
        );
    }
    let common = stored.len().min(made.len());
    match (stored.get(common), made.get(common)) {
        (None, Some(line)) => format!(
            "the file ends after line {common}, and the output goes on with line {}: {}",
            common + 1,
            shown(line)
        ),
        (Some(line), _) => format!(
            "the output ends after line {common}, and the file goes on with line {}: {}",
            common + 1,
            shown(line)
        ),
        (None, None) => {
            "the lines are alike, and one of the two ends its last line without a line feed"
                .to_owned()
        }
    }
}

/// The command that adds or writes a file: the variable, then `cargo test` of the crate that the
/// file lies in where its path names one, filtered to the test that runs it where the test harness
/// names its thread after the test, as the harness of `cargo test` does.
fn command(variable: &str, value: &str, file: &Path) -> String {
    let parts: Vec<&std::ffi::OsStr> = file.iter().collect();
    let crate_name = parts
        .windows(2)
        .rev()
        .find(|pair| pair[0] == std::ffi::OsStr::new("crates"))
        .map(|pair| pair[1].to_string_lossy().into_owned());
    let mut command = format!("`{variable}={value} cargo test");
    if let Some(name) = crate_name {
        command.push_str(" -p ");
        command.push_str(&name);
    }
    match std::thread::current().name().filter(|name| *name != "main") {
        Some(test) => {
            command.push(' ');
            command.push_str(test);
            command.push('`');
        }
        None => command.push_str("` with the name of the test that holds it"),
    }
    command
}

/// A folder of a test's own under the temporary folder of the system, removed when the test ends.
#[cfg(test)]
pub(crate) struct Scratch(PathBuf);

#[cfg(test)]
impl Scratch {
    /// An empty folder, named by the test and the process, so that no two tests share one.
    pub(crate) fn new(test: &str) -> Self {
        let path = std::env::temp_dir().join(format!("hive-testkit-{}-{test}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap_or_else(|why| {
            panic!("the folder {} of the test is made: {why}", path.display())
        });
        Self(path)
    }

    /// The folder.
    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

#[cfg(test)]
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A run on a machine of the person's own, with the variables as given.
    fn own(add: bool, write: bool) -> Purpose {
        Purpose {
            add,
            write,
            held_back: None,
        }
    }

    fn read(file: &Path) -> Option<Vec<u8>> {
        stored_bytes(file).unwrap_or_else(|why| panic!("{}: {why}", file.display()))
    }

    #[test]
    fn a_golden_file_is_added_only_on_purpose() {
        let scratch = Scratch::new("golden-added");
        let file = scratch.path().join("logs").join("one").join("events.jsonl");
        let bytes = b"{\"id\":1}\n{\"id\":2}\n";
        let missing = golden_for(&file, bytes, own(false, true))
            .expect_err("a missing golden file without HIVE_GOLDEN=add fails");
        assert!(missing.what.contains("missing"), "{missing}");
        assert!(missing.what.contains("HIVE_GOLDEN=add"), "{missing}");
        assert_eq!(read(&file), None, "nothing is added without the variable");
        assert_eq!(golden_for(&file, bytes, own(true, false)), Ok(Held::Added));
        assert_eq!(read(&file).as_deref(), Some(&bytes[..]));
        assert_eq!(golden_for(&file, bytes, own(false, false)), Ok(Held::Same));
        assert_eq!(golden_for(&file, bytes, own(true, false)), Ok(Held::Same));
        assert_eq!(
            golden(&file, bytes),
            Ok(Held::Same),
            "a file that holds the output is the same anywhere"
        );
    }

    #[test]
    fn a_golden_file_that_differs_fails_whatever_the_variable_says() {
        let scratch = Scratch::new("golden-differs");
        let file = scratch
            .path()
            .join("crates")
            .join("hive-x")
            .join("logs")
            .join("events.jsonl");
        let held = b"{\"id\":1}\n{\"id\":2}\n";
        assert_eq!(golden_for(&file, held, own(true, false)), Ok(Held::Added));
        let made = b"{\"id\":1}\n{\"id\":3}\n";
        for purpose in [
            own(false, false),
            own(true, false),
            own(true, true),
            own(false, true),
        ] {
            let differs =
                golden_for(&file, made, purpose).expect_err("a golden file that differs fails");
            assert!(differs.what.contains("line 2 differs"), "{differs}");
            assert!(differs.what.contains(r#""{\"id\":2}""#), "{differs}");
            assert!(differs.what.contains(r#""{\"id\":3}""#), "{differs}");
            assert!(
                differs.what.contains(
                    "HIVE_GOLDEN=add cargo test -p hive-x golden::hold::tests::a_golden_file_that_differs"
                ),
                "the failure names the command of the crate of the file and of the test: {differs}"
            );
            assert_eq!(
                read(&file).as_deref(),
                Some(&held[..]),
                "{purpose:?} wrote the file"
            );
        }
        let longer = b"{\"id\":1}\n{\"id\":2}\n{\"id\":3}\n";
        let past = golden_for(&file, longer, own(true, false))
            .expect_err("a golden file that the output goes past fails");
        assert!(
            past.what.contains(
                r#"the file ends after line 2, and the output goes on with line 3: "{\"id\":3}""#
            ),
            "{past}"
        );
        let shorter = golden_for(&file, b"{\"id\":1}\n", own(true, false))
            .expect_err("a golden file that goes past the output fails");
        assert!(
            shorter.what.contains("the output ends after line 1"),
            "{shorter}"
        );
        let unended = golden_for(&file, b"{\"id\":1}\n{\"id\":2}", own(true, false))
            .expect_err("a golden file whose output lacks the last line feed fails");
        assert!(unended.what.contains("without a line feed"), "{unended}");
        assert_eq!(read(&file).as_deref(), Some(&held[..]));
    }

    /// A line of `views.json` holds a whole checkpoint, tens of thousands of bytes, so the two
    /// lines are shown around their first byte that differs, however far into the line it lies.
    #[test]
    fn a_line_that_differs_far_into_it_is_shown_around_its_first_byte_that_differs() {
        let scratch = Scratch::new("golden-column");
        let file = scratch.path().join("views.json");
        let head = "a".repeat(300);
        let tail = "z".repeat(200);
        let held = format!("{{\"format\":1}}\n{head}held{tail}\n");
        assert_eq!(
            golden_for(&file, held.as_bytes(), own(true, false)),
            Ok(Held::Added)
        );
        let made = format!("{{\"format\":1}}\n{head}made{tail}\n");
        let differs = golden_for(&file, made.as_bytes(), own(false, false))
            .expect_err("a golden file that differs past column 160 fails");
        let window = |word: &str| {
            format!(
                "\"{}{word}{}\" (columns 221 to 380 of 504)",
                "a".repeat(80),
                "z".repeat(76)
            )
        };
        assert!(
            differs.what.contains("line 2 differs at column 301:")
                && differs.what.contains(&window("held"))
                && differs.what.contains(&window("made")),
            "the failure names the column of the first byte that differs and shows both lines around it: {differs}"
        );

        // A window that starts or ends inside a character of three bytes is widened to whole
        // characters, so that no text is shown broken.
        let wide = scratch.path().join("wide.txt");
        let euros = "\u{20ac}".repeat(100);
        let held = format!("{euros}x{euros}\n");
        assert_eq!(
            snapshot_for(&wide, &held, own(false, true)),
            Ok(Held::Added)
        );
        let differs = snapshot_for(&wide, &format!("{euros}y{euros}\n"), own(false, false))
            .expect_err("a snapshot that differs fails");
        let window = |letter: char| {
            format!(
                "\"{}{letter}{}\" (columns 220 to 382 of 601)",
                "\u{20ac}".repeat(27),
                "\u{20ac}".repeat(27)
            )
        };
        assert!(
            differs.what.contains("line 1 differs at column 301:")
                && differs.what.contains(&window('x'))
                && differs.what.contains(&window('y'))
                && !differs.what.contains('\u{fffd}'),
            "the window is widened to whole characters: {differs}"
        );

        // Where one line is the start of the other, the column is the first byte past the
        // shorter one.
        let prefix = scratch.path().join("prefix.txt");
        let short = format!("{head}\n");
        assert_eq!(
            snapshot_for(&prefix, &short, own(false, true)),
            Ok(Held::Added)
        );
        let differs = snapshot_for(&prefix, &format!("{head}{tail}\n"), own(false, false))
            .expect_err("a snapshot that differs fails");
        assert!(
            differs.what.contains("line 1 differs at column 301:")
                && differs.what.contains(&format!(
                    "\"{}\" (columns 221 to 300 of 300)",
                    "a".repeat(80)
                )),
            "the shorter line is shown to its end: {differs}"
        );
    }

    #[test]
    fn a_snapshot_is_written_only_on_purpose() {
        let scratch = Scratch::new("snapshot-written");
        let file = scratch.path().join("snapshots").join("tree.txt");
        let first = "ep-7\n  coordinator\n";
        let missing =
            snapshot_for(&file, first, own(true, false)).expect_err("a missing snapshot fails");
        assert!(missing.what.contains("HIVE_SNAPSHOT=write"), "{missing}");
        assert_eq!(read(&file), None, "HIVE_GOLDEN writes no snapshot");
        assert_eq!(
            snapshot_for(&file, first, own(false, true)),
            Ok(Held::Added)
        );
        assert_eq!(
            snapshot_for(&file, first, own(false, false)),
            Ok(Held::Same)
        );
        let second = "ep-7\n  coordinator\n  editor-1\n";
        let differs = snapshot_for(&file, second, own(false, false))
            .expect_err("a snapshot that differs fails without the variable");
        assert!(
            differs.what.contains("goes on with line 3: \"  editor-1\""),
            "{differs}"
        );
        assert_eq!(read(&file).as_deref(), Some(first.as_bytes()));
        assert_eq!(
            snapshot_for(&file, second, own(false, true)),
            Ok(Held::Written)
        );
        assert_eq!(read(&file).as_deref(), Some(second.as_bytes()));
        assert_eq!(
            snapshot_for(&file, second, own(false, false)),
            Ok(Held::Same)
        );
        assert_eq!(
            snapshot(&file, second),
            Ok(Held::Same),
            "a file that holds the output is the same anywhere"
        );
    }

    #[test]
    fn nothing_is_added_or_written_under_ci() {
        let set = |value: &str| Some(OsString::from(value));
        let both = |ci, nextest| Purpose::of(set("add"), set("write"), ci, nextest);
        assert_eq!(both(None, None), own(true, true));
        assert_eq!(
            Purpose::of(set("1"), set("yes"), None, None),
            own(false, false),
            "only the words add and write let the helpers write"
        );
        let scratch = Scratch::new("held-back");
        let golden_file = scratch.path().join("golden.jsonl");
        let snapshot_file = scratch.path().join("snapshot.txt");
        assert_eq!(
            snapshot_for(&snapshot_file, "before\n", own(false, true)),
            Ok(Held::Added)
        );
        for (purpose, why) in [
            (both(set("true"), None), "CI"),
            (both(None, set("1")), "nextest"),
            (both(set("true"), set("1")), "CI"),
        ] {
            assert!(
                purpose.held_back.is_some(),
                "{why} holds the variables back"
            );
            let missing = golden_for(&golden_file, b"x\n", purpose)
                .expect_err("a missing golden file fails under CI and nextest");
            assert!(missing.what.contains(why), "{missing}");
            assert_eq!(
                read(&golden_file),
                None,
                "a golden file was added under {why}"
            );
            let written = snapshot_for(&snapshot_file, "after\n", purpose)
                .expect_err("a snapshot that differs fails under CI and nextest");
            assert!(written.what.contains(why), "{written}");
            assert_eq!(read(&snapshot_file).as_deref(), Some(&b"before\n"[..]));
            let new = scratch.path().join("new.txt");
            assert!(snapshot_for(&new, "x\n", purpose).is_err());
            assert_eq!(read(&new), None, "a snapshot was added under {why}");
        }
    }

    #[test]
    fn an_output_with_a_carriage_return_fails() {
        let scratch = Scratch::new("carriage-return");
        let golden_file = scratch.path().join("golden.jsonl");
        let snapshot_file = scratch.path().join("snapshot.txt");
        let crlf = "one\r\ntwo\r\n";
        let golden = golden_for(&golden_file, crlf.as_bytes(), own(true, true))
            .expect_err("a golden output with a carriage return fails");
        assert!(
            golden.what.contains("carriage return on line 1"),
            "{golden}"
        );
        let late = golden_for(&golden_file, b"one\ntwo\rthree\n", own(true, true))
            .expect_err("a carriage return anywhere fails");
        assert!(late.what.contains("carriage return on line 2"), "{late}");
        let snapshot = snapshot_for(&snapshot_file, crlf, own(true, true))
            .expect_err("a snapshot with a carriage return fails");
        assert!(snapshot.what.contains("carriage return"), "{snapshot}");
        assert_eq!(read(&golden_file), None, "nothing is added");
        assert_eq!(read(&snapshot_file), None, "nothing is written");
        assert_eq!(
            snapshot_for(&snapshot_file, "one\ntwo\n", own(false, true)),
            Ok(Held::Added)
        );
        let held = snapshot_for(&snapshot_file, crlf, own(false, true))
            .expect_err("an output with a carriage return fails before it is compared");
        assert!(held.what.contains("carriage return"), "{held}");
        assert_eq!(read(&snapshot_file).as_deref(), Some(&b"one\ntwo\n"[..]));
    }
}
