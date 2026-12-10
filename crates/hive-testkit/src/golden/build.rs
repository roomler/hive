//! The builder of a golden log, and the one writer of its two files.
//!
//! The builder takes each event as `hive-core` writes it, or as a text where `hive-core` makes no
//! such event (an event of an unknown kind, an event with an unknown field), and holds every text
//! to the reader of `hive-core` as it comes. Its log is the log that its two files read back as,
//! so that what a test builds is what a later build reads.
//!
//! # The form of the two files
//!
//! - `events.jsonl`: each text, then one line feed.
//! - `views.json`: the format and the installation on the first line, then one checkpoint on each
//!   line, each but the last ending with a comma, and the closing `]}` on a line of its own. A
//!   change of a view then shows as the line of the checkpoint that it touches. The seed log of the
//!   mock keeps its indented form, and the reader of the format reads both.
//!
//! The writer writes line feeds and no carriage return, and `.gitattributes` keeps them so.

use std::fs::{File, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use hive_core::event::{Event, ReadEvent};
use serde::Serialize;
use serde_json::value::RawValue;

use super::format::{
    Checkpoint, EVENTS, FORMAT, GoldenLog, GoldenViews, InstallationFacts, LogError, VIEWS,
};

/// A golden log under construction.
pub struct LogBuilder {
    installation: InstallationFacts,
    texts: Vec<String>,
    checkpoints: Vec<Checkpoint>,
    /// How many events the log held when each checkpoint was stated.
    stated: Vec<u32>,
}

impl LogBuilder {
    /// An empty log of this installation.
    pub fn new(installation: InstallationFacts) -> Self {
        Self {
            installation,
            texts: Vec::new(),
            checkpoints: Vec::new(),
            stated: Vec::new(),
        }
    }

    /// Adds an event as `hive-core` writes it, and gives its position.
    pub fn push(&mut self, event: &Event) -> Result<u32, LogError> {
        let text = serde_json::to_string(event).map_err(|why| {
            events_error(
                self.next_line(),
                format!("the event is not written as JSON: {why}"),
            )
        })?;
        self.push_text(text)
    }

    /// Adds a text that `hive-core` does not write: the event of an unknown kind and the event
    /// with an unknown field. It is held to `ReadEvent::from_text` all the same: a text that is
    /// no event, or that is not one line, is refused, and the log stays as it was.
    pub fn push_text(&mut self, text: String) -> Result<u32, LogError> {
        let place = self.next_line();
        if text.is_empty() || text.contains(['\n', '\r']) {
            return Err(events_error(
                place,
                "a text of an event is one line, with no line feed and no carriage return",
            ));
        }
        let raw = RawValue::from_string(text.clone())
            .map_err(|why| events_error(place.clone(), format!("it is no JSON: {why}")))?;
        ReadEvent::from_text(raw).map_err(|why| {
            events_error(
                place.clone(),
                format!("it does not read as an event: {why}"),
            )
        })?;
        let position = u32::try_from(self.texts.len() + 1)
            .map_err(|_| events_error(place, "a log holds at most 2^32 - 1 events"))?;
        self.texts.push(text);
        Ok(position)
    }

    /// How many events the log holds.
    pub fn len(&self) -> u32 {
        u32::try_from(self.texts.len()).unwrap_or(u32::MAX)
    }

    /// Whether the log holds no event.
    pub fn is_empty(&self) -> bool {
        self.texts.is_empty()
    }

    /// States the standing after the events added so far. Its `after` is the number of events
    /// added so far, which [`LogBuilder::finish`] holds.
    pub fn checkpoint(&mut self, checkpoint: Checkpoint) {
        self.stated.push(self.len());
        self.checkpoints.push(checkpoint);
    }

    /// The log, read back from the texts that [`events_text`] and [`views_text`] give of it, so
    /// that a built log is a log that reads. It refuses a checkpoint whose `after` is not the
    /// number of events added before it was stated, and every rule of the format.
    pub fn finish(self) -> Result<GoldenLog, LogError> {
        for (at, (checkpoint, stated)) in self.checkpoints.iter().zip(&self.stated).enumerate() {
            if checkpoint.after != *stated {
                return Err(LogError {
                    file: PathBuf::from(VIEWS),
                    place: format!("checkpoints/{at}/after"),
                    what: format!(
                        "a checkpoint states the standing after the events added before it: {stated} events, where its after is {}",
                        checkpoint.after
                    ),
                });
            }
        }
        let log = GoldenLog {
            texts: self.texts,
            views: GoldenViews {
                format: FORMAT,
                installation: self.installation,
                checkpoints: self.checkpoints,
            },
        };
        GoldenLog::of_texts(&events_text(&log), &views_text(&log))
    }

    /// The place of the next text, as the reader of the format names a line.
    fn next_line(&self) -> String {
        format!("line {}", self.texts.len() + 1)
    }
}

/// An error of the file of the events, at a place of it.
fn events_error(place: String, what: impl Into<String>) -> LogError {
    LogError {
        file: PathBuf::from(EVENTS),
        place,
        what: what.into(),
    }
}

/// The bytes of `events.jsonl`: each text, then one line feed.
pub fn events_text(log: &GoldenLog) -> String {
    let mut out = String::new();
    for text in &log.texts {
        out.push_str(text);
        out.push('\n');
    }
    out
}

/// A value of the views, written as JSON on one line. The values of the format are records with
/// names as keys, which serde writes without fail.
fn line(value: &impl Serialize) -> String {
    serde_json::to_string(value).expect("a value of the format of a golden log is written as JSON")
}

/// The bytes of `views.json`: the format and the installation on the first line, then one line
/// for each checkpoint, so that a change shows as the lines of the checkpoints that it touches.
pub fn views_text(log: &GoldenLog) -> String {
    let views = &log.views;
    let mut out = format!(
        "{{\"format\":{},\"installation\":{},\"checkpoints\":[",
        views.format,
        line(&views.installation)
    );
    for (at, checkpoint) in views.checkpoints.iter().enumerate() {
        out.push_str(if at == 0 { "\n" } else { ",\n" });
        out.push_str(&line(checkpoint));
    }
    out.push_str("\n]}\n");
    out
}

/// Writes the two files of a log into a folder that holds neither. The folder is made where it is
/// missing, and a folder that holds either file is refused with nothing written. A write that
/// fails removes the files that it made, so that it never leaves a folder with one file, which a
/// later write would refuse.
pub fn write(log: &GoldenLog, folder: &Path) -> io::Result<()> {
    write_with(log, folder, &mut |file, bytes| file.write_all(bytes))
}

/// [`write`], with what writes the bytes into each file that it made given: a test gives one that
/// fails.
fn write_with(
    log: &GoldenLog,
    folder: &Path,
    fill: &mut dyn FnMut(&mut File, &[u8]) -> io::Result<()>,
) -> io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let files = [(EVENTS, events_text(log)), (VIEWS, views_text(log))];
    for (name, _) in &files {
        let file = folder.join(name);
        if file.try_exists()? {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!(
                    "{} is there already: a golden log is added once and never written again",
                    file.display()
                ),
            ));
        }
    }
    let mut made: Vec<PathBuf> = Vec::new();
    for (name, text) in &files {
        let path = folder.join(name);
        let written = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .and_then(|mut file| {
                made.push(path.clone());
                fill(&mut file, text.as_bytes())
            });
        // The file is closed by now, so that a system that removes no open file removes it.
        if let Err(why) = written {
            return Err(removed(why, &made));
        }
    }
    Ok(())
}

/// The error of a write that failed, once the files that it made are removed, with each file that
/// is left where one could not be removed.
fn removed(why: io::Error, made: &[PathBuf]) -> io::Error {
    let left: Vec<String> = made
        .iter()
        .filter_map(|file| {
            let not = std::fs::remove_file(file).err()?;
            Some(format!(
                "{} is left, since it was not removed: {not}",
                file.display()
            ))
        })
        .collect();
    if left.is_empty() {
        why
    } else {
        io::Error::new(why.kind(), format!("{why}, and {}", left.join(", and ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::hold::Scratch;
    use crate::mock_api::seed;

    /// The seed log of the mock, read from its folder.
    fn seed_log() -> GoldenLog {
        GoldenLog::read(&seed::folder()).unwrap_or_else(|why| panic!("the seed log reads: {why}"))
    }

    fn file_text(file: &Path) -> String {
        std::fs::read_to_string(file)
            .unwrap_or_else(|why| panic!("the file {} reads: {why}", file.display()))
    }

    #[test]
    fn the_seed_log_reads_as_before() {
        let log = seed_log();
        assert_eq!(log.texts, seed::events());
        assert_eq!(log.views, seed::views());
        let events = file_text(&seed::folder().join(EVENTS));
        let views = file_text(&seed::folder().join(VIEWS));
        assert_eq!(
            events_text(&log),
            events,
            "the writer writes the events as the seed log holds them"
        );
        assert_eq!(
            views,
            seed::views_text(),
            "the seed log keeps its indented form"
        );
        assert_eq!(
            GoldenLog::of_texts(&events, &views_text(&log)),
            Ok(log),
            "the reader reads the form of the writer as it reads the indented form"
        );
    }

    #[test]
    fn a_built_log_reads_back() {
        let seed = seed_log();
        let mut builder = LogBuilder::new(seed.views.installation.clone());
        let mut checkpoints = seed.views.checkpoints.iter().peekable();
        let mut events = 0;
        for (at, text) in seed.texts.iter().enumerate() {
            while let Some(checkpoint) = checkpoints.next_if(|next| next.after as usize == at) {
                builder.checkpoint(checkpoint.clone());
            }
            let raw = RawValue::from_string(text.clone()).expect("a text of the seed log is JSON");
            let pushed = match ReadEvent::from_text(raw) {
                Ok(ReadEvent::Read(event)) => {
                    events += 1;
                    builder.push(&event)
                }
                _ => builder.push_text(text.clone()),
            };
            assert_eq!(pushed, Ok(u32::try_from(at + 1).expect("a short log")));
        }
        for checkpoint in checkpoints {
            builder.checkpoint(checkpoint.clone());
        }
        assert!(
            events > seed.texts.len() / 2,
            "most texts went in as events: {events}"
        );
        assert_eq!(builder.len(), seed.len());
        let log = builder
            .finish()
            .unwrap_or_else(|why| panic!("the seed log builds: {why}"));
        assert_eq!(
            log, seed,
            "each event that hive-core writes is its text in the seed log"
        );
        let scratch = Scratch::new("built-log");
        let folder = scratch.path().join("seed-again");
        write(&log, &folder).unwrap_or_else(|why| panic!("the log is written: {why}"));
        assert_eq!(GoldenLog::read(&folder), Ok(log));
    }

    #[test]
    fn the_builder_refuses_a_text_that_is_no_event_and_a_checkpoint_out_of_place() {
        let seed = seed_log();
        let first = seed.texts[0].clone();
        let mut builder = LogBuilder::new(seed.views.installation.clone());
        for (text, why) in [
            (
                r#"{"id":1,"kind":"run.started"}"#.to_owned(),
                "does not read as an event",
            ),
            ("not an event".to_owned(), "it is no JSON"),
            (String::new(), "one line"),
            (format!("{first}\n"), "one line"),
            (format!("{first}\r"), "carriage return"),
        ] {
            let refused = builder
                .push_text(text.clone())
                .expect_err("a text that is no event of one line is refused");
            assert_eq!(refused.file, Path::new(EVENTS), "{text:?}");
            assert_eq!(refused.place, "line 1", "{text:?}");
            assert!(refused.what.contains(why), "{text:?}: {refused}");
            assert!(
                builder.is_empty(),
                "a refused text leaves the log as it was"
            );
        }
        assert_eq!(builder.push_text(first.clone()), Ok(1));
        builder.checkpoint(seed.views.checkpoints[0].clone());
        let refused = builder
            .finish()
            .expect_err("a checkpoint after 0 stated after one event is refused");
        assert_eq!(refused.file, Path::new(VIEWS));
        assert_eq!(refused.place, "checkpoints/0/after");
        assert!(refused.what.contains("1 events"), "{refused}");
    }

    #[test]
    fn the_writer_writes_line_feeds_and_one_checkpoint_on_a_line() {
        let log = seed_log();
        let views = views_text(&log);
        assert!(!views.contains('\r'), "{views}");
        let lines: Vec<&str> = views.split('\n').collect();
        let last = log.views.checkpoints.len();
        assert_eq!(
            lines.len(),
            last + 3,
            "the head, each checkpoint, the close and an empty end"
        );
        assert_eq!(
            lines[0],
            format!(
                r#"{{"format":1,"installation":{},"checkpoints":["#,
                line(&log.views.installation)
            )
        );
        for (at, checkpoint) in log.views.checkpoints.iter().enumerate() {
            let text = lines[at + 1];
            let text = if at + 1 < last {
                text.strip_suffix(',')
                    .unwrap_or_else(|| panic!("line {} ends with a comma", at + 2))
            } else {
                text
            };
            let read: Checkpoint = serde_json::from_str(text)
                .unwrap_or_else(|why| panic!("line {} is one checkpoint: {why}", at + 2));
            assert_eq!(&read, checkpoint, "line {}", at + 2);
        }
        assert_eq!(&lines[last + 1..], ["]}", ""]);
        let events = events_text(&log);
        assert!(!events.contains('\r'));
        assert!(events.ends_with('\n'));
        assert_eq!(events.split_terminator('\n').collect::<Vec<_>>(), log.texts);

        let scratch = Scratch::new("writer");
        let folder = scratch.path().join("one");
        write(&log, &folder).unwrap_or_else(|why| panic!("the log is written: {why}"));
        assert_eq!(file_text(&folder.join(VIEWS)), views);
        assert_eq!(file_text(&folder.join(EVENTS)), events);
        let again = write(&log, &folder).expect_err("a log is never written over another");
        assert_eq!(again.kind(), io::ErrorKind::AlreadyExists);
        let half = scratch.path().join("half");
        std::fs::create_dir_all(&half).expect("the folder of the test is made");
        std::fs::write(half.join(VIEWS), "{}\n").expect("the file of the test is written");
        let refused = write(&log, &half).expect_err("a folder that holds views.json is refused");
        assert_eq!(refused.kind(), io::ErrorKind::AlreadyExists);
        assert!(
            !half.join(EVENTS).exists(),
            "nothing is written where one file is there"
        );
        assert_eq!(file_text(&half.join(VIEWS)), "{}\n");
    }

    #[test]
    fn a_write_that_fails_leaves_no_file_and_a_later_write_succeeds() {
        let log = seed_log();
        let scratch = Scratch::new("write-fails");
        let folder = scratch.path().join("log");
        let mut files = 0;
        let failed = write_with(&log, &folder, &mut |file, bytes| {
            files += 1;
            if files == 2 {
                file.write_all(&bytes[..bytes.len() / 2])?;
                return Err(io::Error::other("the disk is full"));
            }
            file.write_all(bytes)
        })
        .expect_err("a write of views.json that fails halfway is an error");
        assert_eq!(files, 2, "events.jsonl was written in full first");
        assert_eq!(failed.to_string(), "the disk is full");
        assert!(
            !folder.join(EVENTS).exists() && !folder.join(VIEWS).exists(),
            "the write that failed left neither file in the folder"
        );
        write(&log, &folder).unwrap_or_else(|why| panic!("a later write succeeds: {why}"));
        assert_eq!(GoldenLog::read(&folder), Ok(log));
    }
}
