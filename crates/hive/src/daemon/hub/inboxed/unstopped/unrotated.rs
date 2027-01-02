//! A rotation that the person asked for and that was let go, in the hub (`inbox/unrotated.rs`): the person has one item
//! about it at the run, with their words whole, and nothing else changes.

use hive_core::id::ExternalId;

use super::*;
use crate::daemon::hub::NotWritten;
use crate::daemon::inbox::unbriefed::STANDS;
use crate::daemon::inbox::unrotated::{GivenBack, NotRotated};

const PROMPTED: &str = "the session was prompted while its handoff was waited for";

/// The file that keeps the words.
const KEPT: &str = "rotations/one.held.json";

/// Whether nobody can say what a text holds, as with a vault that is closed.
static CLOSED: AtomicBool = AtomicBool::new(false);

impl Case {
    /// The carrying says that the rotation whose question ends with `nth` was let go.
    fn not_rotated(&mut self, nth: u8, words: Option<&str>) -> Result<GivenBack, NotWritten> {
        let question = format!("11111111-1111-4111-8111-{nth:012}");
        let told = NotRotated {
            session: self.place("session"),
            run: self.place("run"),
            agent: self.place("agent"),
            question: ExternalId::from_reported(&question).expect("an id"),
            words: words.map(str::to_owned),
            why: PROMPTED.to_owned(),
            kept: KEPT.to_owned(),
        };
        let (waiting, has) = self.hubbed.hub.not_rotated(told)?;
        self.hubbed.hub.written(waiting.kept_now())?;
        let has = *has.lock().expect("one thread");
        Ok(has.expect("the job says it"))
    }

    /// The question of the one item that waits to its end, as a surface reads it before the person answers. The list cuts
    /// it.
    fn whole(&mut self) -> String {
        let items = self.items();
        let item = items[0]["item"].as_str().expect("the id of an item");
        let (status, body) = get(&mut self.hubbed, &format!("/v1/inbox/{item}/words"));
        assert_eq!(status, 200, "{body}");
        asked_of(&body["item"])
    }
}

/// One item of each rotation, at the run, which says why, however often the carrying says it, also after the daemon
/// started again. One with the words of the person gives them back whole and stands until the person answers it, and one
/// without goes by itself after a day.
#[test]
fn a_rotation_that_was_let_go_is_one_item_with_the_words_whole() {
    let mut case = Case::not_stopped(true);
    let words = format!(
        "Count the jars.\n{}And weigh them.",
        "One more row. ".repeat(200)
    );
    let has = case.not_rotated(1, Some(&words)).expect("it is kept");
    assert_eq!(has, GivenBack::Whole);
    let said = case.whole();
    assert!(said.contains(PROMPTED) && said.ends_with(&words), "{said}");
    let raised = of_kind(&case.hubbed, "needs_you.raised").remove(0);
    assert_eq!(
        (&raised["run"], &raised["agent"], &raised["session"]),
        (&case.launch["run"], &Value::Null, &Value::Null)
    );
    assert_eq!(raised["data"]["recommended"], Value::Null);
    let has = case.not_rotated(1, Some(&words)).expect("it is kept");
    assert_eq!(has, GivenBack::Whole, "the item that stands has them");
    case.restarts();
    case.not_rotated(1, None).expect("it is kept");
    assert_eq!(case.items().len(), 1, "one of each rotation");
    case.not_rotated(2, None).expect("it is kept");
    assert_eq!(case.items().len(), 2, "another rotation");
    assert_eq!(case.written(), [0, 2, 0]);

    case.clock.advance(ms(STANDS));
    let waiting = case.hubbed.hub.fall_due().expect("due after the day");
    case.hubbed.hub.fell_due(waiting.kept_now());
    let stand = case.items();
    assert_eq!(stand.len(), 1, "the words wait for the person");
    assert_eq!(stand[0]["item"], raised["data"]["id"]);
}

/// While nobody can say what the words hold, as with a vault that is closed, nothing is raised and whoever holds them is
/// told. The same telling raises the item with the words whole once the vault is open.
#[test]
fn words_that_nobody_can_check_now_are_told_later() {
    let checks = Says(|_| {
        if CLOSED.load(Ordering::SeqCst) {
            Checked::Unchecked
        } else {
            Checked::Clean
        }
    });
    let mut case = Case::guarded(true, Arc::new(checks));
    CLOSED.store(true, Ordering::SeqCst);
    for _ in 0..2 {
        let told = case.not_rotated(1, Some("Count the jars."));
        assert!(told.is_err(), "nobody has the words");
        assert_eq!(case.written(), [0; 3]);
    }
    CLOSED.store(false, Ordering::SeqCst);
    let has = case
        .not_rotated(1, Some("Count the jars."))
        .expect("it is kept");
    assert_eq!((has, case.written()), (GivenBack::Whole, [0, 1, 0]));
    let said = case.words();
    assert!(
        said.contains(PROMPTED) && said.ends_with("\nCount the jars."),
        "{said}"
    );
}

/// Words that no store may have and that cannot be masked stand in no item. It says why all the same, and in which file
/// they stand, also as it is told again.
#[test]
fn words_that_no_store_may_have_are_named_by_their_file() {
    let holds = Says(|text| {
        if String::from_utf8_lossy(text).contains("Count the jars.") {
            Checked::Held
        } else {
            Checked::Clean
        }
    });
    let mut case = Case::guarded(true, Arc::new(holds));
    for _ in 0..2 {
        let has = case
            .not_rotated(1, Some("Count the jars."))
            .expect("it is kept");
        assert_eq!((has, case.written()), (GivenBack::NoWords, [0, 1, 0]));
        let said = case.words();
        assert!(said.contains(PROMPTED) && said.contains(KEPT), "{said}");
    }
    let has = case.not_rotated(2, None).expect("it is kept");
    assert_eq!(has, GivenBack::Whole, "there are no words");
    // One that stands without the words has them no more once the sanitizer lets them through.
    let mut case = Case::guarded(true, Arc::new(Clean));
    case.not_rotated(1, Some("Count the apples."))
        .expect("it is kept");
    let has = case
        .not_rotated(1, Some("Count the jars."))
        .expect("it is kept");
    assert_eq!(has, GivenBack::NoWords, "the item that stands has others");
}

/// With the setting steer off nothing is raised, and whoever says it is told, so that the words are not dropped.
#[test]
fn whoever_holds_the_words_is_told_that_steer_is_off() {
    let mut case = Case::not_stopped(false);
    let told = case.not_rotated(1, Some("Count the jars."));
    assert!(told.is_err(), "nobody has the words");
    assert_eq!(case.written(), [0; 3]);
}
