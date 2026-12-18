//! The files of the transcripts of Claude Code, by their names: which session and which worker a
//! file is of, read from the name alone and never from where the file lies.
//!
//! The harness keeps the transcript of a session as `<session id>.jsonl` in a folder of its
//! project, and the transcript of each worker of the session as `agent-<agent id>.jsonl` in the
//! folder `<session id>/subagents/` beside it. A path is never the id of a session: the id comes
//! from the name, and the lines of the file say it again ([`names_another`]).
//!
//! A file is a transcript only where its name has the harness's form: the id of a session is a
//! UUID in lowercase hexadecimal digits ([`is_session_id`]), and the id of a worker is `a` and 16
//! lowercase hexadecimal digits ([`is_worker_id`]). So a copy of a transcript under another name,
//! as a file manager names one, the harness's history of prompts and any other file that ends in
//! `.jsonl` are no transcripts, and no name of a file that is not the harness's enters the log as
//! the key of a transcript.

use std::borrow::Cow;

use hive_core::id::ExternalId;
use serde::Deserialize;

/// The ending of the name of a transcript.
pub const ENDING: &str = ".jsonl";

/// The folder of the workers' transcripts under the folder of a session.
pub const WORKERS: &str = "subagents";

/// The start of the name of a worker's transcript.
pub const WORKER_START: &str = "agent-";

/// What a file of transcripts is of.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Of {
    /// The transcript of a session.
    Session {
        /// The harness's id of the session.
        session: ExternalId,
    },
    /// The transcript of a worker of a session.
    Worker {
        /// The harness's id of the session that hosts the worker.
        session: ExternalId,
        /// The harness's id of the worker.
        worker: ExternalId,
    },
}

impl Of {
    /// The key of the transcript in the log: the harness's id of the session, and of the worker
    /// after `.` where it is a worker's. It names no place of a machine.
    pub fn key(&self) -> String {
        match self {
            Self::Session { session } => session.as_str().to_owned(),
            Self::Worker { session, worker } => format!("{}.{}", session.as_str(), worker.as_str()),
        }
    }

    /// The harness's id of the session that the file is of.
    pub fn session(&self) -> &ExternalId {
        match self {
            Self::Session { session } | Self::Worker { session, .. } => session,
        }
    }
}

/// Whether a text has the form of the harness's id of a session: a UUID of 32 lowercase
/// hexadecimal digits in groups of 8, 4, 4, 4 and 12, joined by `-`.
pub fn is_session_id(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(at, byte)| match at {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => is_hex_digit(byte),
        })
}

/// Whether a text has the form of the harness's id of a worker: `a` and 16 lowercase hexadecimal
/// digits.
pub fn is_worker_id(text: &str) -> bool {
    text.len() == 17
        && text
            .strip_prefix('a')
            .is_some_and(|digits| digits.bytes().all(is_hex_digit))
}

/// Whether a byte is a lowercase hexadecimal digit, as the harness writes its ids.
fn is_hex_digit(byte: u8) -> bool {
    byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
}

/// What a file is of, from its name and the names of the two folders above it, nearest first.
/// `None` where the names are not those of a transcript in the harness's form.
pub fn of(name: &str, parent: Option<&str>, grandparent: Option<&str>) -> Option<Of> {
    let stem = name.strip_suffix(ENDING)?;
    if let Some(worker) = stem.strip_prefix(WORKER_START) {
        return match (parent, grandparent) {
            (Some(WORKERS), Some(session)) if is_worker_id(worker) && is_session_id(session) => {
                Some(Of::Worker {
                    session: ExternalId::from_reported(session).ok()?,
                    worker: ExternalId::from_reported(worker).ok()?,
                })
            }
            _ => None,
        };
    }
    is_session_id(stem)
        .then(|| ExternalId::from_reported(stem).ok())
        .flatten()
        .map(|session| Of::Session { session })
}

/// What a line names of its session and its worker, and nothing else of it.
#[derive(Deserialize)]
struct Named<'a> {
    /// `sessionId`.
    #[serde(rename = "sessionId", borrow, default)]
    session: Option<Cow<'a, str>>,
    /// `agentId`.
    #[serde(rename = "agentId", borrow, default)]
    worker: Option<Cow<'a, str>>,
}

/// Whether a whole line of `bytes` names another session than the name of its file does: a
/// `sessionId` other than the session of `of`, or in the file of a worker an `agentId` other than
/// its worker. The harness names the session of the file on every line, and a worker on every
/// line of its file, so a file that names another is no transcript of the name it has: a copy of
/// another session's transcript, or a file that someone wrote. A line that names neither, or
/// that does not read, names no other.
pub fn names_another(of: &Of, bytes: &[u8]) -> bool {
    bytes
        .split_inclusive(|byte| *byte == b'\n')
        .filter(|line| line.ends_with(b"\n"))
        .filter_map(|line| serde_json::from_slice::<Named<'_>>(line).ok())
        .any(|named| {
            let session = named
                .session
                .is_some_and(|session| *session != *of.session().as_str());
            let worker = match of {
                Of::Worker { worker, .. } => {
                    named.worker.is_some_and(|named| *named != *worker.as_str())
                }
                Of::Session { .. } => false,
            };
            session || worker
        })
}

/// What the first whole line of `bytes` that names a session says of the file of `of`: `Some(true)`
/// where it names the session of `of`, and in the file of a worker no other worker; `Some(false)`
/// where it names another; `None` where no whole line of `bytes` names a session. The session of a
/// file is the one that its lines name: a name alone is no transcript.
pub fn names_its_own(of: &Of, bytes: &[u8]) -> Option<bool> {
    bytes
        .split_inclusive(|byte| *byte == b'\n')
        .filter(|line| line.ends_with(b"\n"))
        .filter_map(|line| serde_json::from_slice::<Named<'_>>(line).ok())
        .find_map(|named| {
            let session = named.session?;
            let worker = match of {
                Of::Worker { worker, .. } => {
                    named.worker.is_none_or(|named| *named == *worker.as_str())
                }
                Of::Session { .. } => true,
            };
            Some(*session == *of.session().as_str() && worker)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SESSION: &str = "0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a60";

    const WORKER: &str = "a3e81c0d29f4b6a71";

    fn external(text: &str) -> ExternalId {
        ExternalId::from_reported(text).unwrap()
    }

    #[test]
    fn the_file_of_a_session_is_of_its_session() {
        let name = format!("{SESSION}.jsonl");
        let of = of(&name, Some("-work-shop"), Some("projects")).unwrap();
        assert_eq!(
            of,
            Of::Session {
                session: external(SESSION)
            }
        );
        assert_eq!(of.key(), SESSION);
        assert_eq!(of.session(), &external(SESSION));
    }

    #[test]
    fn the_file_of_a_worker_is_of_its_session_and_its_worker() {
        let name = format!("agent-{WORKER}.jsonl");
        let of = of(&name, Some(WORKERS), Some(SESSION)).unwrap();
        assert_eq!(
            of,
            Of::Worker {
                session: external(SESSION),
                worker: external(WORKER)
            }
        );
        assert_eq!(of.key(), format!("{SESSION}.{WORKER}"));
        assert_eq!(of.session(), &external(SESSION));
    }

    #[test]
    fn the_files_beside_a_worker_are_of_nothing() {
        // The worker's description, and the record of the calls of the harness's own model, whose
        // lines name the word `model-calls` as their worker.
        assert_eq!(
            of(
                &format!("agent-{WORKER}.meta.json"),
                Some(WORKERS),
                Some(SESSION)
            ),
            None
        );
        assert_eq!(
            of("calls.jsonl.record", Some("model-calls"), Some(WORKERS)),
            None
        );
    }

    #[test]
    fn a_file_of_another_name_is_of_nothing() {
        assert_eq!(of("notes.md", Some("-work-shop"), None), None);
        assert_eq!(of(".jsonl", Some("-work-shop"), None), None);
        let long = format!("{}.jsonl", "s".repeat(ExternalId::MAX_LEN + 1));
        assert_eq!(of(&long, None, None), None);
        assert_eq!(
            of("agent-.jsonl", Some(WORKERS), Some(SESSION)),
            None,
            "a worker of no id"
        );
    }

    /// A file is a transcript only where its name has the harness's form: a copy under another
    /// name, the history of prompts, a session of another form and a worker of another form, or
    /// one whose folders are not those of a session's workers, are of nothing.
    #[test]
    fn a_name_not_in_the_form_of_the_harness_is_of_nothing() {
        for name in [
            format!("{SESSION}-copy.jsonl"),
            format!("{SESSION} (1).jsonl"),
            SESSION.to_uppercase() + ".jsonl",
            "history.jsonl".to_owned(),
            "s-1.jsonl".to_owned(),
            format!("agent-{WORKER}.jsonl"),
        ] {
            assert_eq!(
                of(&name, Some("-work-shop"), Some("projects")),
                None,
                "{name}"
            );
        }
        for (worker, parent, session) in [
            ("w-1", WORKERS, SESSION),
            ("a3e81c0d29f4b6a7", WORKERS, SESSION),
            ("A3e81c0d29f4b6a71", WORKERS, SESSION),
            (WORKER, "workers", SESSION),
            (WORKER, WORKERS, "s-1"),
        ] {
            let name = format!("agent-{worker}.jsonl");
            assert_eq!(of(&name, Some(parent), Some(session)), None, "{name}");
        }
        assert!(is_session_id(SESSION));
        assert!(!is_session_id(&SESSION.replace('-', "0")));
        assert!(is_worker_id(WORKER));
        assert!(!is_worker_id("b3e81c0d29f4b6a71"));
    }

    #[test]
    fn a_file_whose_lines_name_another_session_names_another() {
        let session = Of::Session {
            session: external(SESSION),
        };
        let worker = Of::Worker {
            session: external(SESSION),
            worker: external(WORKER),
        };
        let own = format!(
            "{{\"type\":\"user\",\"sessionId\":\"{SESSION}\"}}\n{{\"type\":\"mode\"}}\nnot json\n"
        );
        assert!(!names_another(&session, own.as_bytes()));
        let other = "0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a61";
        let copied = format!("{own}{{\"type\":\"user\",\"sessionId\":\"{other}\"}}\n");
        assert!(names_another(&session, copied.as_bytes()));
        assert!(
            !names_another(
                &session,
                format!("{own}{{\"sessionId\":\"{other}\"}}").as_bytes()
            ),
            "a line that is not whole is not read"
        );
        let of_worker =
            format!("{{\"type\":\"user\",\"sessionId\":\"{SESSION}\",\"agentId\":\"{WORKER}\"}}\n");
        assert!(!names_another(&worker, of_worker.as_bytes()));
        assert!(names_another(
            &worker,
            of_worker.replace(WORKER, "a0000000000000000").as_bytes()
        ));
    }

    #[test]
    fn the_first_line_that_names_a_session_says_whose_file_it_is() {
        let session = Of::Session {
            session: external(SESSION),
        };
        let worker = Of::Worker {
            session: external(SESSION),
            worker: external(WORKER),
        };
        let other = "0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a61";
        let snapshot = "{\"type\":\"file-history-snapshot\"}\nnot json\n";
        let own = format!("{{\"type\":\"user\",\"sessionId\":\"{SESSION}\"}}\n");
        let another = format!("{{\"type\":\"user\",\"sessionId\":\"{other}\"}}\n");
        assert_eq!(names_its_own(&session, b""), None);
        assert_eq!(names_its_own(&session, snapshot.as_bytes()), None);
        assert_eq!(
            names_its_own(&session, format!("{snapshot}{own}{another}").as_bytes()),
            Some(true)
        );
        assert_eq!(
            names_its_own(&session, format!("{another}{own}").as_bytes()),
            Some(false)
        );
        assert_eq!(
            names_its_own(&session, own.trim_end().as_bytes()),
            None,
            "a line that is not whole is not read"
        );
        let of_worker =
            format!("{{\"type\":\"user\",\"sessionId\":\"{SESSION}\",\"agentId\":\"{WORKER}\"}}\n");
        assert_eq!(names_its_own(&worker, of_worker.as_bytes()), Some(true));
        assert_eq!(names_its_own(&worker, own.as_bytes()), Some(true));
        assert_eq!(
            names_its_own(
                &worker,
                of_worker.replace(WORKER, "a0000000000000000").as_bytes()
            ),
            Some(false)
        );
    }
}
