//! A session with which Hive was to go on and did not, in the hub (`inbox/unresumed.rs`): the person has one item about it
//! at the run, with their words, which goes by itself, and nothing else changes.

use hive_store::blobs::clean::passed;
use hive_store::contract::StoreError;

use super::*;
use crate::daemon::inbox::unbriefed::STANDS;
use crate::daemon::inbox::unresumed::{NotResumed, Why};

const OPEN: &str =
    "This session is still open in a terminal. Type /exit there, then continue it here.";

impl Case {
    /// The part says that Hive did not go on with the session at the record of `random`.
    fn not_resumed(&mut self, random: u8, words: Option<BodyRef>, why: Why) {
        let told = NotResumed {
            session: self.place("session"),
            run: self.place("run"),
            agent: self.place("agent"),
            record: EventId::new(Timestamp::MIN, [random; RANDOM_BYTES]),
            words,
            why,
        };
        let waiting = self.hubbed.hub.not_resumed(told);
        let kept = waiting.expect("the writer takes the job").kept_now();
        self.hubbed.hub.written(kept).expect("the job is kept");
    }
}

/// One item of each record, at the run, which says why and repeats the words, however often the part says it, also after
/// the daemon started again, and whether the session ended or the person is in it. It goes by itself after a day.
#[test]
fn a_session_with_which_hive_did_not_go_on_is_one_item_with_the_words() {
    for ended in [true, false] {
        let mut case = Case::not_stopped(true);
        if ended {
            case.ends(false, 0);
        }
        let words = passed(b"Count the jars.");
        let words = (case.hubbed.hub)
            .on_the_writer(move |writer| writer.put(words).map_err(StoreError::new));
        let words = words.expect("the store takes a body");
        let stood = || Why::Stood(OPEN.to_owned());
        case.not_resumed(120, Some(words.clone()), stood());
        let said = case.words();
        for part in [OPEN, "\nYour words did not reach it:\nCount the jars."] {
            assert!(said.contains(part), "{part}: {said}");
        }
        let raised = of_kind(&case.hubbed, "needs_you.raised").remove(0);
        assert_eq!(
            (&raised["run"], &raised["agent"], &raised["session"]),
            (&case.launch["run"], &Value::Null, &Value::Null)
        );
        assert_eq!(raised["data"]["recommended"], Value::Null);
        case.not_resumed(120, Some(words.clone()), stood());
        case.restarts();
        case.not_resumed(120, Some(words), Why::Cut);
        assert_eq!(case.items().len(), 1, "one of each record");
        case.not_resumed(121, None, Why::NotStarted);
        assert_eq!(case.items().len(), 2, "another record");
        assert_eq!(case.written(), [0, 2, 0]);

        case.clock.advance(ms(STANDS));
        let waiting = case.hubbed.hub.fall_due().expect("due after the day");
        case.hubbed.hub.fell_due(waiting.kept_now());
        assert_eq!(case.items(), Vec::<Value>::new());
    }
}

/// With the setting steer off nothing is raised.
#[test]
fn nothing_is_said_of_it_with_steer_off() {
    let mut case = Case::not_stopped(false);
    case.not_resumed(120, None, Why::Cut);
    assert_eq!(case.written(), [0; 3]);
}
