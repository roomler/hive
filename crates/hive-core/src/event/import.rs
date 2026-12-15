//! The import family: how far an import read a transcript of a harness (`docs/concepts/session.md`).
//!
//! A harness writes a transcript for each session, and one more for each worker of the session.
//! An importer reads one in parts of whole lines and hands each part to the adapter of the harness,
//! which gives the events of the part and a resume for the next. The importer appends the events of
//! a part together with one event of this family, in one batch, so that an import stopped at any
//! line goes on where it stopped and writes no event twice: most of what a transcript gives has no
//! key, and the store cannot drop a second copy of an event with a made id. The last event of this
//! family for a transcript is where its import stands, and it is the pointer to the transcript that
//! Hive keeps.
//!
//! An event of this family names the transcript by the ids that its harness gave the session and
//! the worker, and never by its file: it names no place of a machine, and neither does its resume.
//! A transcript is known by the node of the envelope and those ids together, since the ids of some
//! harnesses are unique only on their node.

use core::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, Keying, Kind, Source, Version, Who};
use crate::cost::Count;
use crate::id::{ExternalId, sha256};
use crate::name::HarnessName;

/// Where the import of a transcript goes on from: the resume that the adapter of its harness gave
/// with the part that the import read last, opaque to everyone but that adapter.
///
/// It is the text of the adapter's resume, by its grammar: 1 to [`Resume::MOST`] characters of
/// ASCII letters and digits and `-`, `_`, `.`, `:`, `=` and `,`. So it holds no space and no
/// separator of a path, and no path as it is written. An adapter puts no place of a machine into a
/// resume in any form, and the adapter suite holds it to that. Serialised as the text.
#[derive(
    Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(schema_with = "resume_schema")]
pub struct Resume(String);

impl Resume {
    /// The most characters of a resume.
    pub const MOST: usize = 1024;

    /// The resume of this text, or [`ImportError::Resume`] where the text is not 1 to
    /// [`Resume::MOST`] of the characters that a resume holds.
    pub fn new(text: impl Into<String>) -> Result<Self, ImportError> {
        let text = text.into();
        let sign = |b: u8| matches!(b, b'-' | b'_' | b'.' | b':' | b'=' | b',');
        let fits = (1..=Self::MOST).contains(&text.len())
            && text.bytes().all(|b| b.is_ascii_alphanumeric() || sign(b));
        if fits {
            Ok(Self(text))
        } else {
            Err(ImportError::Resume)
        }
    }

    /// The text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Resume {
    type Error = ImportError;

    fn try_from(text: String) -> Result<Self, ImportError> {
        Self::new(text)
    }
}

impl From<Resume> for String {
    fn from(resume: Resume) -> Self {
        resume.0
    }
}

/// The schema of a resume: 1 to 1024 ASCII letters, digits and `-`, `_`, `.`, `:`, `=` and `,`.
fn resume_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    crate::schema::text("^[A-Za-z0-9_.:=,-]+$", 1, Resume::MOST)
}

/// The head of a transcript: a digest of its first line, by which an importer tells a file that
/// was replaced from a file that was appended to.
///
/// It is the first 8 bytes of the SHA-256 of the first line of the file with its line ending, the
/// byte `\n` and a `\r` before it where there is one, and of a first line longer than
/// [`Head::LINE_MOST`] bytes, the first [`Head::LINE_MOST`] bytes of the file, as 16 lowercase
/// hexadecimal digits. [`Head::of_first_line`] takes those bytes from the start of a file, so that
/// every version of an importer digests the same bytes, and [`Head::of`] digests them. So it says
/// nothing of the line to a reader that does not hold the line, and a text of any other length is
/// no head. Serialised as that text.
#[derive(
    Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(schema_with = "head_schema")]
pub struct Head(String);

impl Head {
    /// The number of hexadecimal digits of every head.
    pub const DIGITS: usize = 16;

    /// The most bytes of the first line that a head digests.
    pub const LINE_MOST: usize = 4096;

    /// The head of a file from the bytes at its start: of its first line with the `\n` that ends
    /// it, or of its first [`Head::LINE_MOST`] bytes where no `\n` comes among them. `None` where
    /// the bytes are fewer than [`Head::LINE_MOST`] and hold no `\n`, so that the bytes of the head
    /// are not all there yet.
    pub fn of_first_line(start: &[u8]) -> Option<Self> {
        let most = &start[..start.len().min(Self::LINE_MOST)];
        match most.iter().position(|byte| *byte == b'\n') {
            Some(end) => Some(Self::of(&most[..=end])),
            None if most.len() == Self::LINE_MOST => Some(Self::of(most)),
            None => None,
        }
    }

    /// The head of these bytes: the first 8 bytes of their SHA-256, as 16 lowercase hexadecimal
    /// digits.
    pub fn of(bytes: &[u8]) -> Self {
        let text: String = sha256(bytes)[..8]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        Self(text)
    }

    /// The head as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Head {
    type Error = ImportError;

    fn try_from(text: String) -> Result<Self, ImportError> {
        let fits = text.len() == Self::DIGITS
            && text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if fits {
            Ok(Self(text))
        } else {
            Err(ImportError::Head)
        }
    }
}

impl From<Head> for String {
    fn from(head: Head) -> Self {
        head.0
    }
}

/// The schema of a head: exactly 16 lowercase hexadecimal digits.
fn head_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    crate::schema::text("^[0-9a-f]{16}$", 16, 16)
}

/// Why a text is no resume or no head.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ImportError {
    /// The text is not 1 to 1024 of the characters that a resume holds.
    Resume,
    /// The text is not exactly 16 lowercase hexadecimal digits.
    Head,
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Resume => {
                "a resume is 1 to 1024 ASCII letters and digits and the signs - _ . : = and ,"
            }
            Self::Head => "a head is exactly 16 lowercase hexadecimal digits",
        })
    }
}

impl core::error::Error for ImportError {}

/// `import.progressed`: how far an import read one transcript of a harness.
///
/// An importer writes one after each part of a transcript that it read, in the batch that holds the
/// events of the part, so that what it read and how far it read are one change of the log. The last
/// of them for a transcript is where its import stands: an importer that starts again reads it and
/// goes on from it, with the resume for the adapter and with the bytes read and the head for the
/// file, which it reads again from its start where the file is now shorter than what was read or
/// begins with another first line. It is the pointer to the transcript that Hive keeps as well: the
/// harness and its ids of the session and the worker name the transcript, and the harness keeps it
/// where it keeps its transcripts.
///
/// The counts are of the file as the importer last read it, from its start: the bytes and the whole
/// lines read, and the readings of those lines that the adapter skipped, each of a shape that it
/// does not know or with an id that does not fit, so that a reader sees how much of a transcript
/// an import could not read. A file read again from its start counts again from none.
///
/// A transcript is known by the node of the envelope and the transcript together, since the ids
/// of some harnesses are unique only on their node: the last progress of a transcript is the last
/// one on its node.
///
/// Every byte read is part of a whole line, and every line holds one byte at least, its `\n`. So
/// the check holds that no more whole lines were read than bytes, that bytes were read only where a
/// whole line was, and that the head is there exactly where a whole line was read. The readings
/// skipped are not bound by the lines, since the adapter may skip several readings of one line.
///
/// It names no place of a machine: no folder, no file and no host. Nobody causes it, and its events
/// name no actor. Only Hive writes the kind, from the source `hive`, which its check holds, in no
/// run, and the kind has no key: each event has a made id. Serialised as
/// `{"harness":"claude-code","transcript":"<session>.<worker>","resume":"v1:l=136","read":48213,"head":"5be20c9d4a71f386","lines":136,"skipped":2}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Progressed {
    /// The harness that wrote the transcript, by the name under which the installation's adapters
    /// know it.
    pub harness: HarnessName,
    /// The transcript, by the harness's own id of its session, and for the transcript of a worker of
    /// the session, a dot and the harness's own id of the worker: `<session>` or
    /// `<session>.<worker>`. It is never a folder or a file of a node: the type takes any
    /// printable text without a space, and the adapter of the harness holds that it names none.
    pub transcript: ExternalId,
    /// Where the import goes on from: the resume that the adapter gave with the last part, or
    /// `None` where it gave none.
    pub resume: Option<Resume>,
    /// The bytes of the transcript read so far, from its start, every one of them part of a whole
    /// line.
    pub read: Count,
    /// The head of the transcript, once its first line was read whole, or `None` before.
    pub head: Option<Head>,
    /// The whole lines of the transcript read so far, from its start.
    pub lines: Count,
    /// The readings of the lines read so far that the adapter skipped.
    pub skipped: Count,
}

impl Kind for Progressed {
    const NAME: &'static str = "import.progressed";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Installation);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    /// Only Hive records how far an import read, so the source is `hive`. No more whole lines
    /// were read than bytes, bytes were read only with a whole line, and the head is there exactly
    /// where a whole line was read.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        let (read, lines) = (self.read.get(), self.lines.get());
        let more_lines_than_bytes = lines > read;
        let bytes_without_a_line = lines == 0 && read > 0;
        let head_without_a_line = self.head.is_some() != (lines > 0);
        if event.source != Source::Hive
            || more_lines_than_bytes
            || bytes_without_a_line
            || head_without_a_line
        {
            return Err(EventError::Import);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cost::MAX_EXACT;
    use crate::event::tests::{EVENT, PERSON, made, read, round_trip, text};
    use crate::event::{Data, Event};

    const HEAD: &str = "5be20c9d4a71f386";

    /// The counts of a progress that read some whole lines of a transcript.
    const SOME: &str = r#""read":48213,"head":"5be20c9d4a71f386","lines":136"#;

    /// The counts of a progress that read no whole line yet.
    const NONE: &str = r#""read":0,"head":null,"lines":0"#;

    /// The data of a progress of a transcript, with this text of JSON for its resume and these
    /// counts of its bytes read, its head and its whole lines read.
    fn data(transcript: &str, resume: &str, counts: &str) -> String {
        format!(
            r#"{{"harness":"claude-code","transcript":"{transcript}","resume":{resume},{counts},"skipped":2}}"#
        )
    }

    /// The text of a progress of the transcript `3c1f8a2e` with these counts.
    fn counted(read: u64, head: &str, lines: u64) -> String {
        let counts = format!(r#""read":{read},"head":{head},"lines":{lines}"#);
        progressed(&data("3c1f8a2e", "null", &counts))
    }

    /// The text of an event of a progress with this data, actor and depth, from the source `hive`.
    fn by_hive(data: &str, actor: &str, depth: Depth) -> String {
        text(EVENT, "import.progressed", data, actor, depth)
            .replace(r#""source":"hook""#, r#""source":"hive""#)
    }

    /// The text of a progress that Hive wrote outside any run, with no actor, as it is written.
    fn progressed(data: &str) -> String {
        by_hive(data, "null", Depth::Installation)
    }

    /// A progress names the transcript of a session, or of a worker of the session, by the ids of
    /// the harness, and is written by Hive in no run and by nobody, with a made id.
    #[test]
    fn a_progress_is_written_by_hive_outside_any_run() {
        let session = "3c1f8a2e-6d47-4b90-9a15-0e7f2c8d4b61";
        let worker = format!("{session}.agent-a7f3c2e1b9d4");
        let full = data(&worker, r#""v1:l=136,q=0""#, SOME);
        let event = round_trip(&progressed(&full));
        let Data::ImportProgressed(progress) = &event.data else {
            panic!("a progress of an import: {event:?}");
        };
        assert_eq!(progress.harness.as_str(), "claude-code");
        assert_eq!(progress.transcript.as_str(), worker);
        assert_eq!(
            progress.resume.as_ref().map(Resume::as_str),
            Some("v1:l=136,q=0")
        );
        assert_eq!(progress.read.get(), 48_213);
        assert_eq!(progress.head.as_ref().map(Head::as_str), Some(HEAD));
        assert_eq!((progress.lines.get(), progress.skipped.get()), (136, 2));
        assert!(made(&progressed(&full)).is_ok());
        let first = data(session, "null", NONE);
        let event = round_trip(&progressed(&first));
        assert_eq!(event.data.keying(), Keying::Unkeyed);
        assert_eq!(event.data.key(), None);
        let in_run = by_hive(&full, "null", Depth::Run);
        assert_eq!(read(&in_run).unwrap_err(), EventError::TooDeep);
        let by_person = by_hive(&full, PERSON, Depth::Installation);
        assert_eq!(read(&by_person).unwrap_err(), EventError::Actor);
    }

    /// Refusal: a progress that a source other than Hive wrote. Every other source, a named one and
    /// one that a later build may name, is kept unread, and refused when an event is made.
    #[test]
    fn a_progress_that_hive_did_not_write_is_refused() {
        let written = progressed(&data("3c1f8a2e", "null", NONE));
        let mut fields = read(&written).unwrap().into_fields();
        let sources = [
            "launch_stream",
            "hook",
            "telemetry",
            "status_line",
            "transcript_import",
            "api",
        ];
        for source in sources {
            let elsewhere =
                written.replace(r#""source":"hive""#, &format!(r#""source":"{source}""#));
            assert_eq!(
                read(&elsewhere).unwrap_err(),
                EventError::Import,
                "a progress of an import from the source {source} is read. Only Hive records how far an import read: hold that in the check of import.progressed in src/event/import.rs and refuse a breach with EventError::Import"
            );
        }
        fields.source = Source::TranscriptImport;
        assert_eq!(Event::new(fields).unwrap_err(), EventError::Import);
    }

    /// Refusal: a progress without one of the facts that it always holds, with a count that is no
    /// count, with a field that the kind does not hold, or with a transcript that is no id of a
    /// harness, such as one with a space or none at all. A resume and a head of `null` may be left
    /// out, as in the data of every kind.
    #[test]
    fn a_progress_holds_its_facts_and_nothing_else() {
        let good = data("3c1f8a2e", "null", NONE);
        let left_out = good
            .replace(r#""resume":null,"#, "")
            .replace(r#""head":null,"#, "");
        assert_eq!(
            read(&progressed(&left_out)).unwrap(),
            read(&progressed(&good)).unwrap()
        );
        for field in [
            r#""harness":"claude-code","#,
            r#""transcript":"3c1f8a2e","#,
            r#""read":0,"#,
            r#""lines":0,"#,
            r#","skipped":2"#,
        ] {
            let without = good.replace(field, "");
            assert_ne!(without, good, "{field}");
            let refused = read(&progressed(&without));
            assert!(
                matches!(
                    refused,
                    Err(EventError::Data {
                        kind: "import.progressed",
                        ..
                    })
                ),
                "{field}: {refused:?}"
            );
        }
        for changed in [
            good.replace(r#""read":0"#, r#""read":-1"#),
            good.replace(r#""lines":0"#, r#""lines":1.5"#),
            good.replace(r#""skipped":2"#, r#""skipped":9007199254740992"#),
            good.replace(
                r#""transcript":"3c1f8a2e""#,
                r#""transcript":"3c1f8a2e 9b""#,
            ),
            good.replace(r#""transcript":"3c1f8a2e""#, r#""transcript":"""#),
            good.replace(r#""harness":"claude-code""#, r#""harness":"Claude Code""#),
            good.replace(r#""skipped":2"#, r#""skipped":2,"folder":"/srv/work""#),
        ] {
            let refused = read(&progressed(&changed));
            assert!(
                matches!(
                    refused,
                    Err(EventError::Data {
                        kind: "import.progressed",
                        ..
                    })
                ),
                "{changed}: {refused:?}"
            );
        }
    }

    /// Refusal: a progress whose counts no import gives: more whole lines than bytes, bytes and no
    /// whole line, a head before the first whole line, or no head after it. Bytes past the whole
    /// lines and any number of readings skipped are read.
    #[test]
    fn a_progress_counts_its_bytes_its_lines_and_its_head_as_an_import_reads_them() {
        let digest = format!(r#""{HEAD}""#);
        for (bytes, head, lines) in [
            (0, "null", 0),
            (1, digest.as_str(), 1),
            (48_213, digest.as_str(), 136),
            (MAX_EXACT, digest.as_str(), 1),
            (MAX_EXACT, digest.as_str(), MAX_EXACT),
        ] {
            let text = counted(bytes, head, lines);
            assert!(read(&text).is_ok(), "{text}");
        }
        let many =
            counted(1, &digest, 1).replace(r#""skipped":2"#, r#""skipped":9007199254740991"#);
        assert!(read(&many).is_ok());
        for (bytes, head, lines, why) in [
            (135, digest.as_str(), 136, "more whole lines than bytes"),
            (0, digest.as_str(), MAX_EXACT, "more whole lines than bytes"),
            (48_213, "null", 0, "bytes and no whole line"),
            (MAX_EXACT, "null", 0, "bytes and no whole line"),
            (0, digest.as_str(), 0, "a head before the first whole line"),
            (48_213, "null", 136, "no head after the first whole line"),
        ] {
            let text = counted(bytes, head, lines);
            assert_eq!(
                read(&text).unwrap_err(),
                EventError::Import,
                "a progress with {why} is read: {text}. Hold the counts in the check of import.progressed in src/event/import.rs and refuse a breach with EventError::Import"
            );
        }
        assert_eq!(
            EventError::Import.to_string(),
            "only Hive records how far an import read a transcript, with no more whole lines than bytes, bytes only with a whole line, and a head exactly where a whole line was read"
        );
    }

    /// A resume is the text of an adapter's resume, by its grammar: no space and no separator of a
    /// path, and at most 1024 characters.
    #[test]
    fn a_resume_holds_the_characters_of_a_resume_and_no_separator_of_a_path() {
        let longest = "v".repeat(Resume::MOST);
        for text in [
            "v1:l=136,q=0,r=req_01.req_02",
            "a",
            "-_.:=,",
            "A9",
            longest.as_str(),
        ] {
            let resume = Resume::new(text).unwrap();
            assert_eq!(resume.as_str(), text);
            let written = serde_json::to_string(&resume).unwrap();
            assert_eq!(serde_json::from_str::<Resume>(&written).unwrap(), resume);
        }
        let past = "v".repeat(Resume::MOST + 1);
        for text in [
            "",
            "a b",
            "a/b",
            "a\\b",
            "~",
            "é",
            "a\nb",
            "lines=3;",
            past.as_str(),
        ] {
            assert_eq!(Resume::new(text), Err(ImportError::Resume), "{text:?}");
        }
        for text in [r#""""#, r#""/home/dev""#, "7", "null"] {
            assert!(serde_json::from_str::<Resume>(text).is_err(), "{text}");
        }
        assert_eq!(
            ImportError::Resume.to_string(),
            "a resume is 1 to 1024 ASCII letters and digits and the signs - _ . : = and ,"
        );
    }

    /// The head of a file digests its first line with its line ending, or its first 4096 bytes
    /// where the line is longer, and there is none while neither is there.
    #[test]
    fn a_head_digests_the_first_line_with_its_ending_or_the_start_of_a_long_one() {
        assert_eq!(
            Head::of_first_line(b"{\"a\":1}\n{\"b\":2}\n"),
            Some(Head::of(b"{\"a\":1}\n"))
        );
        assert_eq!(
            Head::of_first_line(b"{\"a\":1}\r\n{\"b\""),
            Some(Head::of(b"{\"a\":1}\r\n"))
        );
        assert_eq!(Head::of_first_line(b"\n"), Some(Head::of(b"\n")));
        assert_eq!(Head::of_first_line(b""), None);
        assert_eq!(Head::of_first_line(b"{\"a\":1}"), None);
        let most = Head::LINE_MOST;
        let mut ended = vec![b'x'; most - 1];
        ended.push(b'\n');
        assert_eq!(Head::of_first_line(&ended), Some(Head::of(&ended)));
        assert_eq!(Head::of_first_line(&ended[..most - 1]), None);
        let mut long = vec![b'x'; most];
        assert_eq!(Head::of_first_line(&long), Some(Head::of(&long)));
        long.extend_from_slice(b"x\ny\n");
        assert_eq!(Head::of_first_line(&long), Some(Head::of(&long[..most])));
        assert_eq!(most, 4096);
    }

    /// A head is the first 8 bytes of the SHA-256 of what was digested, as 16 lowercase
    /// hexadecimal digits, and every other length is refused, by the type and by the exported
    /// schema alike.
    #[test]
    fn a_head_is_sixteen_lowercase_hex_digits_of_a_digest() {
        // The SHA-256 of no bytes begins with e3b0c44298fc1c14.
        assert_eq!(Head::of(b"").as_str(), "e3b0c44298fc1c14");
        assert_ne!(Head::of(b"abc"), Head::of(b"abcd"));
        let head = Head::try_from(HEAD.to_owned()).unwrap();
        assert_eq!(
            serde_json::to_string(&head).unwrap(),
            format!(r#""{HEAD}""#)
        );
        assert_eq!(String::from(head), HEAD);
        for text in ["5BE20C9D4A71F386", "5be20c9d4a71f38g", "5be20c9d 4a71f386"] {
            assert_eq!(
                Head::try_from(text.to_owned()),
                Err(ImportError::Head),
                "{text}"
            );
        }
        assert_eq!(
            ImportError::Head.to_string(),
            "a head is exactly 16 lowercase hexadecimal digits"
        );
        let schema = crate::schema::event().to_value();
        let def = &schema["$defs"]["Head"];
        let pattern = regex::Regex::new(def["pattern"].as_str().unwrap()).unwrap();
        for length in 0..=80 {
            let text = "a".repeat(length);
            let reads = Head::try_from(text.clone()).is_ok();
            let schema_reads = pattern.is_match(&text)
                && def["minLength"].as_u64() <= Some(length as u64)
                && Some(length as u64) <= def["maxLength"].as_u64();
            assert_eq!(reads, length == Head::DIGITS, "{length}");
            assert_eq!(schema_reads, reads, "the schema at {length}");
        }
    }
}
