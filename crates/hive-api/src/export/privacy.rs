//! What the export never sends, and the door at which what it sends is checked.
//!
//! The export sends names, numbers and durations, and never content
//! (`docs/concepts/observability.md`, Privacy). It holds that by what it builds from: every
//! attribute comes from a typed field of an event of the spine, of a model request or of a tool
//! call, through [`super::conventions`], and none of those fields holds a body. It never reads a
//! body, the text of a brief, a message, a prompt, an output or an artifact, nor the folder of a
//! workspace, and it never writes a key of [`super::conventions::CONTENT_KEYS`]. A key is written
//! only where [`allowed`] allows it, which the wire holds where it writes a batch. A name goes out
//! as the person gave it: the name of a run, of an agent, the path of a project, the name of a node.
//!
//! Every batch passes a door before it leaves the node ([`pass`]). In phase 1 the door is
//! [`Built`], which passes it: what it holds is content-free by its making. From phase 2 the
//! sanitizer stands at the door (B30), at its door `stored`, which covers what Hive publishes. A
//! batch that the door rewrites is sent as rewritten; a batch that it holds, or could not check, is
//! not sent, and the export says so ([`super::Said::Held`]).

use hive_core::event::secret::Door as SanitizerDoor;
use hive_store::contract::{Checked, Sanitizer};

use super::conventions::{CONTENT_KEYS, named};
use super::{Said, Say};

/// The door at which a batch is checked before it is sent.
pub trait Door: Send {
    /// Checks the body of a batch, as it would be sent.
    fn check(&self, body: &[u8]) -> Checked;
}

/// The door of phase 1: it passes every batch, since the export builds no attribute from content.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Built;

impl Door for Built {
    fn check(&self, body: &[u8]) -> Checked {
        let _ = body;
        Checked::Clean
    }
}

/// The door of phase 2: the sanitizer, at its door for what Hive stores and publishes. A batch
/// that it rewrites is sent as rewritten; one that it holds, or could not check, is not sent.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Sanitized<S>(pub S);

/// The door of the sanitizer at which [`Sanitized`] checks a batch: `stored`, which covers what
/// Hive stores and publishes.
const DOOR: SanitizerDoor = SanitizerDoor::Stored {};

impl<S: Sanitizer> Door for Sanitized<S> {
    fn check(&self, body: &[u8]) -> Checked {
        self.0.check(DOOR, body)
    }
}

/// The beginnings of the keys that the export never writes, whatever a later table of the
/// conventions names: keys of the person, of the machine and of the organisation.
pub const NEVER: [&str; 3] = ["user.", "host.", "organization."];

/// Whether a key may be written: a key that [`super::conventions`] names, none of
/// [`super::conventions::CONTENT_KEYS`], and none that begins as one of [`NEVER`].
pub fn allowed(key: &str) -> bool {
    named(key) && !CONTENT_KEYS.contains(&key) && !NEVER.iter().any(|never| key.starts_with(never))
}

/// Passes the body of a batch through the door: the body to send, as it came or as the door
/// rewrote it, or `None` where the door held it or could not check it. A batch that is not sent
/// is said, with the count of the spans that it held, none for a batch of metrics.
pub fn pass(door: &dyn Door, body: Vec<u8>, spans: usize, say: &mut dyn Say) -> Option<Vec<u8>> {
    match door.check(&body) {
        Checked::Clean => Some(body),
        Checked::Rewritten(rewritten) => Some(rewritten),
        _ => {
            say.say(&Said::Held { spans });
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use hive_core::body::BodyRef;
    use hive_core::time::Timestamp;
    use hive_store::contract::NoSanitizer;
    use sha2::{Digest as _, Sha256};

    use super::super::conventions::KEYS;
    use super::super::measures::at_once;
    use super::super::spans::sample::{Log, Named, golden_logs, seen, tokens};
    use super::super::spans::trace;
    use super::*;

    /// The file of the rules that these tests hold.
    const FILE: &str = "crates/hive-api/src/export/privacy.rs";

    /// What the export said, in order.
    #[derive(Default)]
    struct Heard(Vec<Said>);

    impl Say for Heard {
        fn say(&mut self, said: &Said) {
            self.0.push(said.clone());
        }
    }

    /// A door that answers as it is told.
    struct Answers(Checked);

    impl Door for Answers {
        fn check(&self, _body: &[u8]) -> Checked {
            self.0.clone()
        }
    }

    #[test]
    fn a_held_batch_is_not_sent_and_is_said() {
        for answer in [Checked::Held, Checked::Unchecked] {
            let mut heard = Heard::default();
            let sent = pass(&Answers(answer.clone()), b"batch".to_vec(), 3, &mut heard);
            assert_eq!(
                sent, None,
                "a batch that the door answers {answer:?} is not sent: pass in {FILE}"
            );
            assert_eq!(heard.0, [Said::Held { spans: 3 }], "and the export says so");
        }
        // The sanitizer that no build of phase 1 has checks nothing, so nothing passes it.
        let mut heard = Heard::default();
        assert_eq!(
            pass(&Sanitized(NoSanitizer), b"batch".to_vec(), 0, &mut heard),
            None
        );
        assert_eq!(heard.0, [Said::Held { spans: 0 }]);
    }

    #[test]
    fn a_rewritten_batch_is_sent_as_rewritten() {
        let mut heard = Heard::default();
        let rewritten = Checked::Rewritten(b"masked".to_vec());
        assert_eq!(
            pass(&Answers(rewritten), b"batch".to_vec(), 2, &mut heard),
            Some(b"masked".to_vec()),
            "a batch that the door rewrites is sent as rewritten: pass in {FILE}"
        );
        assert_eq!(
            pass(&Answers(Checked::Clean), b"batch".to_vec(), 2, &mut heard),
            Some(b"batch".to_vec())
        );
        assert_eq!(
            pass(&Built, b"batch".to_vec(), 2, &mut heard),
            Some(b"batch".to_vec()),
            "the door of phase 1 passes every batch as it is"
        );
        assert!(heard.0.is_empty(), "a batch that is sent is not said");
    }

    /// No double of a sanitizer stands here: the test of hive-store
    /// `no_code_outside_the_sanitizer_implements_it` refuses an implementation of `Sanitizer`
    /// outside the sanitizer's folders, since any implementation makes a pass through the gate of
    /// the blob store. The door is the constant that `Sanitized` asks at, and the sanitizer of
    /// phase 1, which checks nothing, shows that the door answers as the sanitizer does.
    #[test]
    fn the_door_of_phase_two_is_the_sanitizers_door_stored() {
        assert_eq!(
            DOOR,
            SanitizerDoor::Stored {},
            "the sanitizer is asked at its door stored: Sanitized in {FILE}"
        );
        assert_eq!(
            Sanitized(NoSanitizer).check(b"batch"),
            Checked::Unchecked,
            "the door answers as the sanitizer does"
        );
        let mut heard = Heard::default();
        assert_eq!(
            pass(&Sanitized(NoSanitizer), b"batch".to_vec(), 4, &mut heard),
            None,
            "a batch that the sanitizer of phase 1 cannot check is not sent"
        );
        assert_eq!(heard.0, [Said::Held { spans: 4 }]);
    }

    #[test]
    fn a_key_is_allowed_only_where_the_conventions_name_it_and_it_holds_no_content() {
        for key in KEYS {
            assert!(
                allowed(key),
                "{key} of the table is allowed: allowed in {FILE}"
            );
        }
        for key in CONTENT_KEYS {
            assert!(!allowed(key), "{key} is a key of content");
        }
        for key in [
            "user.id",
            "user.email",
            "host.name",
            "organization.name",
            "gen_ai.prompt",
            "hive.workspace.folder",
            "",
        ] {
            assert!(!allowed(key), "{key} is never written");
        }
    }

    /// A replay over every golden log of the kit, with a run planted beside its runs: an agent
    /// whose brief is the reference of a body that holds a marker, a workspace whose folder holds
    /// another, and steps. Neither the marker of the folder nor the reference reaches a span or a
    /// metric, and every key written is allowed. The body itself never reaches the builders: they
    /// read the projections alone, which hold no body, and a body enters a store only through the
    /// sanitizer. The values of the headers and the collector are held by the test of the samples
    /// in `tests/export`, where the exporter sends.
    #[test]
    fn no_planted_value_reaches_a_span_or_a_metric() {
        const IN_FOLDER: &str = "planted-folder-8e21";
        let digest: String = Sha256::digest(b"the brief says planted-body-3f9c")
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let brief = BodyRef::try_from(format!("sha256:{digest}")).expect("a reference");
        for (name, texts) in golden_logs() {
            let mut log = Log::new();
            let place = log.place(1);
            log.planted(
                1,
                place,
                brief.clone(),
                &format!("/work/{IN_FOLDER}/repository"),
            );
            log.request_of(
                2,
                place,
                ("opus-5.5", tokens(1, 2, 3, 4)),
                Some("req_planted"),
            );
            log.called(3, place, Some("toolu_planted"), "Read");
            let mut all = texts.clone();
            all.extend(log.texts.iter().cloned());
            let seen = seen(&all);
            let mut written = String::new();
            let mut planted = false;
            for run in seen.tree.runs() {
                let Some(trace) = trace(run.id, &seen, &Named::default()) else {
                    continue;
                };
                planted |= run.id == place.run;
                for span in &trace.spans {
                    for key in span.attributes.keys() {
                        assert!(allowed(key), "{key} of a span of {name} is allowed");
                    }
                }
                written.push_str(&format!("{trace:?}"));
            }
            for metric in at_once(&seen, Timestamp::MIN, Timestamp::MAX) {
                for series in metric.series.keys() {
                    for key in metric.attributes(series).keys() {
                        assert!(allowed(key), "{key} of a metric of {name} is allowed");
                    }
                }
                written.push_str(&format!("{metric:?}"));
            }
            assert!(planted, "the planted run beside {name} has a trace");
            assert!(written.contains("req_planted"), "its steps are written");
            for marker in [IN_FOLDER, digest.as_str()] {
                assert!(
                    !written.contains(marker),
                    "the marker {marker} planted beside {name} reaches no span and no metric: {FILE}"
                );
            }
        }
    }
}
