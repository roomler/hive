//! The stretches of a log and the search over them, without a hub. The values are invented.

use std::sync::{Arc, LazyLock};

use hive_core::event::Event;
use hive_core::strategy::examples;
use hive_core::time::Timestamp;
use hive_store::contract::{MemoryStore, Store as _, StoreId, Writer as _};
use hive_store::log::follow::{Followers, rebuilt_as_followed};
use serde_json::{Value, json};
use uuid::Uuid;

use super::*;
use crate::sanitizer::Known;
use crate::sanitizer::tests::{HANDLE, VALUE, guarding};

/// A second secret, whose value stands in no text but where a test puts it.
const OTHER: (&str, &str) = ("vault:shop/till", "planted-till-02");

/// The id of the `n`th event of a log.
fn id(n: usize) -> EventId {
    let at =
        Timestamp::from_unix_millis(i64::try_from(n).expect("a small number")).expect("a time");
    EventId::new(at, [9; hive_core::id::RANDOM_BYTES])
}

/// The example of the event `kind`, as the `n`th of a log.
fn example(n: usize, kind: &str) -> Value {
    // All are made at once, which takes a while.
    static EXAMPLES: LazyLock<Vec<Event>> = LazyLock::new(examples);
    let example = EXAMPLES.iter().find(|event| event.data.name() == kind);
    let mut event = serde_json::to_value(example.expect("an example of every kind")).expect("JSON");
    event["id"] = json!(id(n));
    event
}

/// The `n`th text of a log, whose folder holds `word`.
fn text(n: usize, word: &str) -> String {
    let mut event = example(n, "workspace.recorded");
    event["data"]["folder"] = format!("/srv/{word}").into();
    event.to_string()
}

/// `many` texts from the `n`th on, in which nothing stands.
fn plain(n: usize, many: usize) -> Vec<String> {
    (n..n + many).map(|n| text(n, "src")).collect()
}

/// An event of the sanitizer at the installation, as the `n`th of a log.
fn own(n: usize, kind: &str, data: Value) -> String {
    let mut event = example(n, kind);
    for of in ["run", "agent", "session", "turn", "actor"] {
        event[of] = Value::Null;
    }
    event["data"] = data;
    event.to_string()
}

/// The event which says that texts passed the door `door` unchecked, or that `secret` was found in the event 0.
fn passed(n: usize, door: &str, secret: Option<&str>) -> String {
    let secret = secret.map(|handle| json!({ "kind": "handle", "handle": handle }));
    let event = secret.is_some().then(|| id(0));
    own(
        n,
        "secret.passed",
        json!({ "door": { "kind": door }, "secret": secret, "event": event }),
    )
}

/// The event that begins a stretch.
fn unchecked(n: usize) -> String {
    passed(n, "stored", None)
}

fn searched(n: usize, passed: usize) -> String {
    let data = json!({ "passed": id(passed), "found": 0 });
    own(n, "secret.searched", data)
}

fn store(texts: Vec<String>) -> MemoryStore {
    let mut store = MemoryStore::new(StoreId::from_uuid(Uuid::from_bytes([3; 16])));
    store.append(texts).expect("the store takes the log");
    store
}

/// The projections of a hub that this page is about.
fn followers() -> Followers {
    let mut followers = Followers::new();
    assert!(followers.add(Unsearched::default()).is_ok());
    followers
}

/// The stretches of the log of `store`.
fn stretches(store: &MemoryStore) -> Vec<Stretch> {
    let mut followers = followers();
    (followers.catch_up(&store.reader())).expect("the projection reads the log");
    let unsearched = followers.get::<Unsearched>().expect("it is followed");
    unsearched.open.clone()
}

/// The values that a vault guards now.
fn values(of: &[(&'static str, &'static str)]) -> impl Finder {
    let (sanitizer, told, _) = guarding();
    told.guards(of);
    sanitizer.ready();
    let Known::Now(values) = sanitizer.known() else {
        panic!("it is open");
    };
    Values(values)
}

struct Values(Arc<crate::sanitizer::Values>);

impl Finder for Values {
    fn find(&self, text: &[u8]) -> Vec<hive_rules::sanitizer::Hit> {
        self.0.find(text)
    }

    fn longest(&self) -> usize {
        self.0.longest()
    }

    fn known(&self) -> Option<&dyn Finder> {
        Finder::known(&*self.0)
    }
}

/// The search of the log of `texts` from its first stretch to its end, for both secrets.
fn search(texts: Vec<String>) -> Pass {
    let store = store(texts);
    let first = *stretches(&store).first().expect("a stretch");
    let values = values(&[(HANDLE, VALUE), OTHER]);
    let mut pass = Pass::begin(first);
    let ends = |pass: &mut Pass| {
        (pass.step(&store.reader(), &values, STEP_BYTES)).expect("the store reads")
    };
    while !ends(&mut pass) {}
    pass
}

/// What the end of `pass` writes, in short, where no session stands: a secret with the number of the event that
/// holds it, and the number of the event whose stretch ends, with its count.
fn told(pass: &Pass) -> Vec<String> {
    let number = |id: EventId| id.made_at().expect("a drawn id").unix_millis();
    (pass.told(|_| None).into_iter())
        .map(|(data, at)| {
            assert_eq!(at, At::default());
            match data {
                Data::SecretPassed(Unchecked {
                    door: OpenDoor::Stored {},
                    secret: Some(SecretRef::Handle { handle }),
                    event: Some(event),
                }) => format!("{} in {}", handle.as_str(), number(event)),
                Data::SecretSearched(searched) => {
                    format!(
                        "{} ends with {}",
                        number(searched.passed),
                        searched.found.get()
                    )
                }
                other => panic!("{other:?}"),
            }
        })
        .collect()
}

/// An event that names a secret, and one of a typed prompt, whose text is not in the log, begin no stretch. The
/// end of one stretch ends no other.
#[test]
fn a_stretch_lasts_from_its_event_to_the_search_that_names_it() {
    let open = |texts: &[String]| -> Vec<EventId> {
        let open = stretches(&store(texts.to_vec()));
        open.iter().map(|open| open.passed).collect()
    };
    let mut log = vec![
        text(0, "src"),
        passed(1, "typed_prompt", None),
        passed(2, "stored", Some(HANDLE)),
    ];
    assert!(open(&log).is_empty());
    log.extend([unchecked(3), unchecked(4)]);
    assert_eq!(open(&log), [id(3), id(4)]);
    log.push(searched(5, 3));
    assert_eq!(open(&log), [id(4)]);
    log.push(searched(6, 4));
    assert!(open(&log).is_empty());
}

/// What stands a few events before the event that tells of a stretch is searched with it, as a job wrote several
/// texts before that event. What stands further back is not, and neither is what a stretch that ended holds.
#[test]
fn a_stretch_begins_a_few_events_before_its_event() {
    for (at, is_found) in [(0, false), (1, true), (BEFORE - 1, true)] {
        let mut log = plain(0, BEFORE);
        log[at] = text(at, VALUE);
        log.push(unchecked(BEFORE));
        let ends = format!("{BEFORE} ends with {}", usize::from(is_found));
        let found = is_found.then(|| format!("{HANDLE} in {at}"));
        let is: Vec<String> = found.into_iter().chain([ends]).collect();
        assert_eq!(told(&search(log)), is, "the text {at}");
    }
    // A log that is shorter is searched from its start.
    let log = vec![text(0, VALUE), text(1, "src"), unchecked(2)];
    assert_eq!(
        told(&search(log)),
        [format!("{HANDLE} in 0"), "2 ends with 1".to_owned()]
    );
    assert_eq!(told(&search(vec![unchecked(0)])), ["0 ends with 0"]);
}

/// What stands before the end of a search was searched, so a stretch that begins right behind it goes back no further,
/// and tells no secret again that the search before it told. So it is in a log that is shorter than the events before
/// it, and in one that is longer.
#[test]
fn a_stretch_begins_behind_the_search_before_it() {
    let last = vec![
        text(0, VALUE),
        unchecked(1),
        passed(2, "stored", Some(HANDLE)),
        searched(3, 1),
        text(4, OTHER.1),
        unchecked(5),
    ];
    for before in [0, 2 * BEFORE] {
        let log = [plain(1_000, before), last.clone()].concat();
        let from = stretches(&store(log.clone()))[0].from;
        let from = from.map(|from| from.change().get());
        assert_eq!(from, Some(before as u64 + 4), "behind {before} events");
        let is = [format!("{} in 4", OTHER.0), "5 ends with 1".to_owned()];
        assert_eq!(told(&search(log)), is, "behind {before} events");
    }
}

/// A search that meets the end of another on its way, or its own, holds nothing more of what stands before that, which
/// was told with it. It ends what passed since, and where nothing did, it is over.
#[test]
fn a_search_that_meets_an_end_tells_only_what_came_after_it() {
    let mut log = vec![
        unchecked(0),
        text(1, VALUE),
        passed(2, "stored", Some(HANDLE)),
        searched(3, 0),
    ];
    let values = values(&[(HANDLE, VALUE), OTHER]);
    let first = stretches(&store(log[..2].to_vec()))[0];
    let mut pass = Pass::begin(first);
    let mut goes_to_the_end_of = |log: &[String]| {
        let store = store(log.to_vec());
        let ends = pass.step(&store.reader(), &values, STEP_BYTES);
        assert!(ends.expect("the store reads"));
        (pass.is_over(), pass.finds(), told(&pass))
    };
    let found = vec![format!("{HANDLE} in 1"), "0 ends with 1".to_owned()];
    assert_eq!(goes_to_the_end_of(&log[..2]), (false, true, found));
    assert_eq!(goes_to_the_end_of(&log), (true, false, Vec::new()));
    log.extend([unchecked(4), text(5, OTHER.1)]);
    let found = vec![format!("{} in 5", OTHER.0), "4 ends with 1".to_owned()];
    assert_eq!(goes_to_the_end_of(&log), (false, true, found));
}

/// One search ends each stretch that is open, and tells each secret once, by the first event that holds it. A
/// stretch counts the secrets that stand in it or behind it.
#[test]
fn one_search_ends_every_stretch_and_tells_a_secret_once() {
    let log = [
        vec![unchecked(0), text(1, VALUE)],
        plain(2, 2 * BEFORE),
        vec![unchecked(500), text(501, OTHER.1), text(502, OTHER.1)],
    ]
    .concat();
    let is = [
        format!("{HANDLE} in 1"),
        format!("{} in 501", OTHER.0),
        "0 ends with 2".to_owned(),
        "500 ends with 1".to_owned(),
    ];
    let pass = search(log.clone());
    assert_eq!(told(&pass), is);
    let says = pass.says();
    let named = format!("{HANDLE} in the event {}; ", id(1));
    let twice = format!("{} in 2 events, the first of them {}", OTHER.0, id(501));
    assert!(says.contains(&named) && says.ends_with(&twice), "{says}");
    assert!(!says.contains("plant"), "{says}");

    // The value that the second stretch holds as well counts in both, and is told by the first event all the same.
    let log = [log, vec![text(503, VALUE)]].concat();
    let told_now = told(&search(log));
    assert_eq!(told_now[0], is[0]);
    assert_eq!(told_now[3], "500 ends with 2");
}

/// What a search writes begins no stretch and holds no value, so a search of it finds nothing.
#[test]
fn what_a_search_writes_is_nothing_to_search() {
    let log = vec![unchecked(0), text(1, VALUE)];
    let wrote = search(log.clone()).told(|_| None);
    let wrote = (wrote.iter().zip(2..))
        .map(|((data, _), n)| own(n, data.name(), serde_json::to_value(data).expect("JSON")));
    let log: Vec<String> = log.into_iter().chain(wrote).collect();
    assert_eq!(log.len(), 4);
    assert!(stretches(&store(log.clone())).is_empty());
    let values = values(&[(HANDLE, VALUE), OTHER]);
    assert!(
        log[2..]
            .iter()
            .all(|text| secrets_of(text, &values).is_empty())
    );
}

/// A value is found in a text that cannot be read to its end as well, and an event that holds one twice is one
/// event. What a pattern finds is no value of the vault, and was taken out as it was written.
#[test]
fn a_text_that_is_held_is_searched_and_a_pattern_tells_nothing() {
    let deep = format!("\\{}", "x5c".repeat(40));
    let twice = format!("{VALUE}/{VALUE}");
    for word in [twice.clone(), format!("{twice}/{deep}")] {
        let says = search(vec![unchecked(0), text(1, &word)]).says();
        let named = format!("rotated: {HANDLE} in the event {}", id(1));
        assert!(says.ends_with(&named), "{says}");
    }
    let looks_like_a_token = format!("ghp_{}", "aB3dE6".repeat(6));
    let values = values(&[OTHER]);
    let held = text(1, &looks_like_a_token);
    assert!(
        !matches!(mask(held.as_bytes(), &values), Masked::Clean),
        "the premise"
    );
    let pass = search(vec![unchecked(0), held]);
    assert_eq!(told(&pass), ["0 ends with 0"]);
    assert!(!pass.finds());
}

/// The event of a secret stands at the first session that still stands and of whose events one holds the value, also
/// where those before it and behind it stand no more, and at the installation where none does. A worker stands in the session that reported it.
#[test]
fn a_secret_is_told_at_a_session_that_stands() {
    let session = |n: u8| -> SessionId {
        let at = Timestamp::from_unix_millis(7).expect("a time");
        SessionId::new(at, [n; hive_core::id::RANDOM_BYTES])
    };
    let of_session = |n: usize, of: u8| {
        let mut event = example(n, "tool.called");
        event["session"] = json!(session(of));
        event["data"]["tool"] = OTHER.1.into();
        event
    };
    let mut worker = example(2, "agent.started");
    let of_the_worker = worker["data"]["worker"].clone();
    assert!(
        of_the_worker.is_object(),
        "the example starts a worker: {worker}"
    );
    worker["session"] = Value::Null;
    worker["turn"] = Value::Null;
    worker["data"]["name"] = OTHER.1.into();
    let reported: SessionId =
        serde_json::from_value(of_the_worker["session"].clone()).expect("a session");
    // The ids of the sessions stand in another order than their events, and the first comes again at the end.
    let calls = [(3, 5), (4, 1), (5, 4), (6, 5)];
    let calls = calls.map(|(n, of)| of_session(n, of).to_string());
    let run: RunId = serde_json::from_value(worker["run"].clone()).expect("a run");
    let agent: AgentId = serde_json::from_value(worker["agent"].clone()).expect("an agent");

    // A folder names no session. The ones that began in it name the folder, and another names another.
    let folder = text(1, OTHER.1);
    let recorded: Value = serde_json::from_str(&folder).expect("JSON");
    let begins = |n: usize, of: u8, is_there: bool| {
        let mut event = example(n, "session.started");
        event["session"] = json!(session(of));
        if is_there {
            event["data"]["workspace"] = recorded["data"]["workspace"].clone();
        }
        event.to_string()
    };
    let elsewhere = begins(2, 3, false);
    assert!(!elsewhere.contains(recorded["data"]["workspace"].as_str().expect("an id")));
    let begun = vec![
        unchecked(0),
        folder.clone(),
        elsewhere,
        begins(3, 5, true),
        begins(4, 1, true),
        begins(5, 4, true),
    ];

    let calls = search([vec![unchecked(0), folder], calls.to_vec()].concat());
    let of_worker = search(vec![unchecked(0), worker.to_string()]);
    let begun = search(begun);
    assert!(
        begun.says().ends_with(&format!("in the event {}", id(1))),
        "a start holds no value"
    );
    for (pass, standing, is) in [
        (
            &calls,
            vec![session(1), session(4), session(5)],
            Some(session(5)),
        ),
        (&calls, vec![session(1), session(4)], Some(session(1))),
        (&calls, vec![session(1)], Some(session(1))),
        (&calls, vec![session(4)], Some(session(4))),
        (&calls, vec![], None),
        (&of_worker, vec![reported], Some(reported)),
        (
            &begun,
            vec![session(1), session(3), session(4), session(5)],
            Some(session(5)),
        ),
        (&begun, vec![session(1), session(3)], Some(session(1))),
        (&begun, vec![session(3), session(4)], Some(session(4))),
        (&begun, vec![session(3)], None),
    ] {
        let told = pass.told(|of| standing.contains(&of).then_some((run, agent)));
        let (_, at) = told.first().expect("it is found");
        assert_eq!(at.session, is, "{standing:?}");
        let around = (at.run, at.agent);
        assert_eq!(around, (is.map(|_| run), is.map(|_| agent)));
        assert_eq!(
            at.turn.is_some(),
            is.is_some() && core::ptr::eq(pass, &calls)
        );
        let (_, ended) = told.last().expect("it ends");
        assert_eq!(*ended, At::default());
    }
}

/// A step takes a page at the most, and ends after the text that fills its bytes, however long the log is. One
/// text longer than that is a step by itself. The steps together pass over no event.
#[test]
fn a_step_holds_to_its_bounds() {
    let (page, values) = (PAGE.get(), values(&[(HANDLE, VALUE)]));
    let steps = |log: Vec<String>, most: usize| -> Vec<u64> {
        let store = store(log);
        let first = *stretches(&store).first().expect("a stretch");
        let mut pass = Pass::begin(first);
        let mut at = Vec::new();
        loop {
            let ends = pass
                .step(&store.reader(), &values, most)
                .expect("the store reads");
            at.push(pass.at.expect("the log holds texts").change().get());
            if ends {
                return at;
            }
        }
    };
    let long = |n: usize| text(n, &"x".repeat(STEP_BYTES / 2));
    let log = [vec![unchecked(0)], plain(1, 2 * page)].concat();
    let page_of = |n: usize| (n * page) as u64;
    assert_eq!(
        steps(log, STEP_BYTES),
        [page_of(1), page_of(2), page_of(2) + 1]
    );
    let log: Vec<String> = [unchecked(0)].into_iter().chain((1..6).map(long)).collect();
    assert_eq!(steps(log.clone(), STEP_BYTES), [3, 5, 6]);
    assert_eq!(steps(log, END_BYTES), [2, 3, 4, 5, 6]);
}

/// Where the store does not know the place at which the search is, the search begins again at the start of the log,
/// and tells nothing twice.
#[test]
fn a_place_that_the_store_does_not_know_begins_the_search_again() {
    let store = store(vec![text(0, VALUE), unchecked(1), text(2, OTHER.1)]);
    let values = values(&[(HANDLE, VALUE), OTHER]);
    let mut pass = Pass::begin(stretches(&store)[0]);
    let ends = pass.step(&store.reader(), &values, STEP_BYTES);
    assert!(ends.expect("the store reads"));
    let whole = told(&pass);
    let at = pass.at.expect("the log holds texts");
    pass.at = Some(Position::new(at.store(), at.change(), !at.check()));
    for ends in [false, true] {
        let step = pass.step(&store.reader(), &values, STEP_BYTES);
        assert_eq!(step.expect("the store reads"), ends);
    }
    assert_eq!(told(&pass), whole);

    // It meets a stretch then that a search before it ended, and neither ends that nor tells what stands in it.
    let store = self::store(vec![
        text(0, VALUE),
        unchecked(1),
        searched(2, 1),
        unchecked(3),
        text(4, OTHER.1),
    ]);
    let mut pass = Pass::begin(stretches(&store)[0]);
    pass.at = Some(Position::new(at.store(), at.change(), !at.check()));
    for ends in [false, true] {
        let step = pass.step(&store.reader(), &values, STEP_BYTES);
        assert_eq!(step.expect("the store reads"), ends);
    }
    let is = [format!("{} in 4", OTHER.0), "3 ends with 1".to_owned()];
    assert_eq!(told(&pass), is);
}

/// The line for the person names some secrets and says how many more there are. The log names each.
#[test]
fn a_line_names_no_more_secrets_than_a_person_reads() {
    let many: Vec<(&'static str, &'static str)> = (0..=SAID)
        .map(|n| {
            let handle: &str = Box::leak(format!("vault:shop/till-{n}").into_boxed_str());
            let value: &str = Box::leak(format!("planted-{n}-of-many").into_boxed_str());
            (handle, value)
        })
        .collect();
    let log: Vec<String> = [unchecked(0)]
        .into_iter()
        .chain(many.iter().zip(1..).map(|((_, value), n)| text(n, value)))
        .collect();
    let store = store(log);
    let mut pass = Pass::begin(stretches(&store)[0]);
    let ends = pass.step(&store.reader(), &values(&many), STEP_BYTES);
    assert!(ends.expect("the store reads"));
    let says = pass.says();
    let named = (many.iter()).filter(|(handle, _)| says.contains(handle));
    assert_eq!(
        (named.count(), says.ends_with("; and 1 more")),
        (SAID, true),
        "{says}"
    );
    assert_eq!(told(&pass).len(), SAID + 2);
}

/// The projection that followed the log holds what a new reading of the log gives, also where a text before a
/// stretch comes again and stands at the end of the log.
#[test]
fn a_new_start_finds_the_stretches_that_were_followed() {
    let again = {
        let mut event = example(1, "workspace.recorded");
        event["data"]["folder"] = "/srv/other".into();
        event.to_string()
    };
    let log = [
        plain(0, BEFORE + 2),
        vec![unchecked(100), again, unchecked(101), searched(102, 100)],
    ]
    .concat();
    for batch in [1, 7, 500] {
        let batch = NonZeroUsize::new(batch).expect("a batch");
        let mut store = store(Vec::new());
        if let Err(differs) = rebuilt_as_followed(&mut store, followers, &log, batch) {
            panic!("{differs:?}");
        }
        assert_eq!(stretches(&store).len(), 1);
    }
}
