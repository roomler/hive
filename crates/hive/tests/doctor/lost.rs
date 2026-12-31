//! What the log of a home lost, as the check of the database says it before and after the word of the person
//! (`hive::daemon::placing::lost`): the doctor asks the daemon, since the quick check of the file reads no text.

use hive::cli::client::{Client, Commanded, WAIT};
use hive::doctor::report::{Id, State};
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::time::Timestamp;
use hive_store::contract::Writer as _;
use hive_store::sqlite::local::Roots;
use hive_store::sqlite::moving::Pause;
use hive_store::sqlite::{FILE, SqliteStore};
use hive_testkit::golden::samples::Sample;
use serde_json::{Value, json};

use super::seeded::{Clean, Put};

/// The first events of the sample that hold a task, for which something waits where one is lost.
const EVENTS: usize = 64;

/// The database passes its quick check while a row of the log does not read. The doctor warns of it all the same, with the
/// number and the command that takes the word, and passes with half a sentence once the person accepted it.
#[test]
fn a_lost_event_warns_until_the_person_accepted_it() {
    let clean = Clean::new(true, Put::Linked);
    clean.done(&clean.program, &["daemon", "stop"], None);
    let mut texts = Sample::Ep7.read().expect("the sample reads").texts;
    texts.truncate(EVENTS);
    // Their one session ends, since a session that runs may have sent the word.
    let mut end: Value = serde_json::from_str(&texts[EVENTS - 1]).expect("a text is JSON");
    assert!(end["session"].is_string(), "it is of the session: {end}");
    end["id"] = json!("01b8fbe5-0000-7000-8000-000000000001");
    end["kind"] = json!("session.ended");
    end["turn"] = json!(null);
    end["data"] = json!({ "cause": { "kind": "closed" }, "harness_id": null });
    texts.push(end.to_string());
    let made = draw(
        &SimulatedClock::new(Timestamp::MIN),
        &SeededEntropy::new(22),
    );
    let made = made.expect("a seeded source never fails");
    let opened = SqliteStore::open(&clean.home(), made, &Roots::default(), Pause::none());
    let mut store = opened.expect("the store opens").store;
    store.append(texts.clone()).expect("the texts are taken");
    store.close().expect("the store closes");
    let task = texts
        .iter()
        .find(|text| text.contains(r#""kind":"task.created""#));
    let task = task.expect("the sample makes a task").as_bytes();
    let file = clean.home().join(FILE);
    let mut bytes = std::fs::read(&file).expect("the file reads");
    let places: Vec<usize> = (bytes.windows(task.len()).enumerate())
        .filter(|(_, window)| *window == task)
        .map(|(at, _)| at)
        .collect();
    assert!(!places.is_empty(), "the text is in the file");
    for at in places {
        bytes[at + task.len() / 2..at + task.len()].fill(0);
    }
    std::fs::write(&file, &bytes).expect("the file is written");

    clean.done(&clean.program, &["daemon", "start"], None);
    let database = || {
        let checks = clean.report().checks;
        let found = checks.into_iter().find(|check| check.id == Id::Database);
        found.expect("each check runs")
    };
    let waits = database();
    assert_eq!(waits.state, State::Warn, "{waits:?}");
    let says = "events. What one event of Hive's log said is lost, and it may have been a stop or a limit of yours (`hive db check` names it).";
    assert!(waits.says.contains(says), "{waits:?}");
    let advice = waits.advice.as_deref().unwrap_or_default();
    assert!(advice.contains("hive db accept"), "{waits:?}");

    let client = Client::find(&clean.home()).expect("the daemon of the home");
    let list = client.ask("GET", "/v1/unknown-events", b"", WAIT);
    let list: Value = serde_json::from_slice(&list.expect("an answer").body).expect("JSON");
    let yes = json!({ "shown": list["item"]["shown"] }).to_string();
    let took = client.command("/v1/unknown-events/accept", yes.as_bytes(), WAIT);
    assert!(
        matches!(took, Ok(Commanded::Accepted(_))),
        "the person says it: {took:?}"
    );
    let after = database();
    assert_eq!(after.state, State::Pass, "{after:?}");
    assert!(
        after
            .says
            .ends_with(" events, and 1 lost event, which you accepted"),
        "{after:?}"
    );
}
