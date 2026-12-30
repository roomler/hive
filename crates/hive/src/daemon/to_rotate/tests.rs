//! What waits to be rotated by the log. The handles are invented.

use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::event::secret::Guard;
use hive_core::time::Timestamp;
use hive_store::contract::{MemoryStore, Position, Store as _, StoreId, Writer as _, catch_up};
use serde_json::value::RawValue;
use serde_json::{Value, json};

use super::*;

/// Where the rules are stated.
const RULES: &str = "the module doc of crates/hive/src/daemon/to_rotate.rs";

const DB: &str = "vault:acme/reports-db";
const TILL: &str = "vault:acme/till";

fn at(second: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_893_456_000_000 + second * 1_000).expect("a time")
}

fn node(n: u8) -> NodeId {
    NodeId::new(at(0), [n; 10])
}

/// The id of the event `n` of a test.
fn id(n: u8) -> EventId {
    EventId::new(at(i64::from(n)), [n; 10])
}

/// The text of the event `n`, at the second `n`, of the kind `secret.<what>` on the first node.
fn event(n: u8, what: &str, data: &Value) -> String {
    on(1, n, i64::from(n), what, data)
}

fn on(of: u8, n: u8, second: i64, what: &str, data: &Value) -> String {
    let person = hive_core::id::PersonId::new(at(0), [9; 10]);
    let is_theirs = ["stored", "rotated", "scoped", "used", "removed"].contains(&what);
    let actor = is_theirs.then(|| json!({ "kind": "person", "person": person }));
    let event = json!({
        "id": id(n), "at": at(second), "node": node(of), "source": "hive",
        "run": null, "agent": null, "session": null, "turn": null, "actor": actor,
        "kind": format!("secret.{what}"), "version": 1, "data": data,
    });
    let text = event.to_string();
    let raw = RawValue::from_string(text.clone()).expect("JSON");
    let read = ReadEvent::from_text(raw).expect("an event of the test");
    assert!(matches!(read, ReadEvent::Read(_)), "{text}");
    text
}

/// A value of `handle` was found in what had passed, where one is named in the event `holds`.
fn passed(handle: &str, holds: Option<u8>) -> Value {
    let secret = json!({ "kind": "handle", "handle": handle });
    json!({ "door": { "kind": "stored" }, "secret": secret, "event": holds.map(id) })
}

/// A model read a value of `handle` in the result of a call.
fn exposed(handle: &str) -> Value {
    let secret = json!({ "kind": "handle", "handle": handle });
    json!({ "secret": secret, "harness_id": "toolu_1", "tool": "Bash" })
}

fn stored(handle: &str) -> Value {
    let every = json!({ "kind": "every" });
    json!({
        "handle": handle, "backend": "system", "delivery": "helper", "guard": Guard::Guarded,
        "scope": { "projects": every, "roles": every, "nodes": every },
    })
}

fn rotated(handle: &str) -> Value {
    json!({ "handle": handle, "guard": Guard::Guarded })
}

fn scoped(handle: &str) -> Value {
    json!({ "handle": handle, "scope": stored(handle)["scope"] })
}

fn used(handle: &str) -> Value {
    json!({ "handle": handle, "delivery": "helper", "answered": null })
}

fn removed(handle: &str) -> Value {
    json!({ "handle": handle })
}

/// A log, and what is followed of it.
struct Log {
    store: MemoryStore,
    waits: ToRotate,
    reached: Option<Position>,
}

impl Log {
    fn new() -> Self {
        let clock = SimulatedClock::new(at(0));
        let drawn = draw(&clock, &SeededEntropy::new(7)).expect("seeded entropy draws");
        Self {
            store: MemoryStore::new(StoreId::new(drawn)),
            waits: ToRotate::default(),
            reached: None,
        }
    }

    /// Takes the text on, and gives each handle that waits with the event that holds its value. One that reads the log from
    /// its beginning finds the same.
    fn takes(&mut self, text: String) -> Vec<(String, Option<EventId>)> {
        self.store.append(vec![text]).expect("the store takes it");
        let reader = self.store.reader();
        self.reached =
            catch_up(&mut self.waits, &reader, self.reached.as_ref()).expect("the log reads");
        let mut anew = ToRotate::default();
        catch_up(&mut anew, &reader, None).expect("the log reads");
        assert_eq!(anew.told(), self.waits.told(), "{RULES}");
        let told = self.waits.told();
        let first = told.as_ref().map_or_else(Vec::new, |told| {
            assert_eq!(told.count as usize, told.first.len());
            told.first.clone()
        });
        assert_eq!(told.is_some(), !first.is_empty(), "nothing is left out");
        let of = |one: &SecretToRotate| (one.handle.as_str().to_owned(), one.event);
        first.iter().map(of).collect()
    }
}

fn waits(handle: &str, holds: Option<u8>) -> (String, Option<EventId>) {
    (handle.to_owned(), holds.map(id))
}

/// A secret waits from the event that found it until it is rotated or removed, and once more where it is found again. Several
/// events are one entry, with the first event that one of them names.
#[test]
fn a_secret_waits_until_it_is_rotated_or_removed() {
    let mut log = Log::new();
    let none: [(String, Option<EventId>); 0] = [];
    let steps = [
        (
            event(1, "passed", &passed(TILL, None)),
            vec![waits(TILL, None)],
        ),
        (
            event(2, "passed", &passed(TILL, Some(41))),
            vec![waits(TILL, Some(41))],
        ),
        (
            event(3, "passed", &passed(TILL, Some(40))),
            vec![waits(TILL, Some(41))],
        ),
        (
            event(4, "passed", &passed(DB, Some(42))),
            vec![waits(DB, Some(42)), waits(TILL, Some(41))],
        ),
        (
            event(5, "rotated", &rotated(TILL)),
            vec![waits(DB, Some(42))],
        ),
        (event(6, "removed", &json!({ "handle": DB })), none.to_vec()),
        (
            event(7, "passed", &passed(TILL, None)),
            vec![waits(TILL, None)],
        ),
    ];
    for (n, (text, then)) in steps.into_iter().enumerate() {
        assert_eq!(log.takes(text), then, "step {n}: {RULES}");
    }
}

/// A model read the value. It waits as one that passed does, names no event, and is one entry with it.
#[test]
fn a_secret_that_a_model_read_waits_as_well() {
    let mut log = Log::new();
    let read = |n| event(n, "exposed", &exposed(TILL));
    assert_eq!(log.takes(read(1)), [waits(TILL, None)], "{RULES}");
    let both = log.takes(event(2, "passed", &passed(TILL, Some(40))));
    assert_eq!(both, [waits(TILL, Some(40))]);
    assert_eq!(log.takes(read(3)), [waits(TILL, Some(40))]);
    assert_eq!(log.takes(event(4, "rotated", &rotated(TILL))), []);
    assert_eq!(log.takes(read(5)), [waits(TILL, None)]);
    let gone = json!({ "handle": TILL });
    assert_eq!(log.takes(event(6, "removed", &gone)), []);
    let mut of_a_pattern = exposed(DB);
    of_a_pattern["secret"] = json!({ "kind": "pattern", "pattern": "a-token", "project": null });
    assert_eq!(log.takes(event(7, "exposed", &of_a_pattern)), []);
}

/// What it computes changed once, so a state that is kept under the version before is dropped.
#[test]
fn what_waits_has_its_second_version() {
    assert_eq!(ToRotate::default().version(), 2);
}

/// The value of a handle that was removed is still found, and no command rotates it then. So it waits again only once the
/// vault of that node holds the handle again. What was found meanwhile stays closed: it was the value from before.
#[test]
fn a_handle_that_was_removed_waits_only_once_it_is_stored_again() {
    let mut log = Log::new();
    let gone = json!({ "handle": DB });
    log.takes(event(1, "stored", &stored(DB)));
    log.takes(event(2, "passed", &passed(DB, None)));
    assert_eq!(log.takes(event(3, "removed", &gone)), []);
    let found = log.takes(event(4, "passed", &passed(DB, Some(40))));
    assert_eq!(found, [], "{RULES}");
    assert_eq!(log.takes(event(5, "exposed", &exposed(DB))), [], "{RULES}");
    // Another node holds it all the while, and its storing says nothing of this one.
    log.takes(on(2, 6, 6, "stored", &stored(DB)));
    assert_eq!(log.takes(event(7, "passed", &passed(DB, None))), []);
    let other = log.takes(on(2, 8, 8, "passed", &passed(DB, None)));
    assert_eq!(other, [waits(DB, None)]);
    assert_eq!(log.takes(on(2, 9, 9, "rotated", &rotated(DB))), []);
    assert_eq!(log.takes(event(10, "stored", &stored(DB))), []);
    let again = log.takes(event(11, "passed", &passed(DB, Some(41))));
    assert_eq!(again, [waits(DB, Some(41))], "{RULES}");
}

/// A vault holds a handle again though no `secret.stored` says so, where the command line took a removal back or the vault
/// was put back from a copy. The next rotation, scope or use says that it does, for its node alone, and what is found from
/// then on waits.
#[test]
fn a_handle_that_the_vault_holds_after_its_removal_waits_again() {
    for (what, data) in [
        ("rotated", rotated(DB)),
        ("scoped", scoped(DB)),
        ("used", used(DB)),
    ] {
        let mut log = Log::new();
        log.takes(event(1, "removed", &removed(DB)));
        log.takes(on(2, 2, 2, what, &data));
        let found = log.takes(event(3, "passed", &passed(DB, None)));
        assert_eq!(found, [], "{what} on another node: {RULES}");
        assert_eq!(log.takes(event(4, what, &data)), [], "{what}");
        let found = log.takes(event(5, "passed", &passed(DB, Some(40))));
        assert_eq!(found, [waits(DB, Some(40))], "{what}: {RULES}");
        // Where the handle was not removed, the word changes nothing but by a rotation.
        let then = if what == "rotated" {
            vec![]
        } else {
            vec![waits(DB, Some(40))]
        };
        assert_eq!(log.takes(event(6, what, &data)), then, "{what}");
    }
}

/// Two nodes hold one handle, and each has an event that holds a value of it. The entry names the first one by its id, whichever
/// node it is of, and once that node rotated it the one of the other.
#[test]
fn the_first_event_of_two_nodes_is_named() {
    let mut log = Log::new();
    log.takes(on(1, 1, 1, "passed", &passed(DB, Some(42))));
    let both = log.takes(on(2, 2, 2, "passed", &passed(DB, Some(41))));
    assert_eq!(both, [waits(DB, Some(41))], "{RULES}");
    let other = log.takes(on(2, 3, 3, "rotated", &rotated(DB)));
    assert_eq!(other, [waits(DB, Some(42))], "{RULES}");
}

/// What names no handle is nothing to rotate here: a text that nobody searched, and what a pattern found. A rotation of a
/// secret that does not wait changes nothing.
#[test]
fn only_a_handle_waits() {
    let mut log = Log::new();
    let unasked = json!({ "door": { "kind": "stored" }, "secret": null, "event": null });
    assert_eq!(log.takes(event(1, "passed", &unasked)), []);
    let mut of_a_pattern = passed(DB, Some(40));
    of_a_pattern["secret"] = json!({ "kind": "pattern", "pattern": "a-token", "project": null });
    assert_eq!(log.takes(event(2, "passed", &of_a_pattern)), []);
    assert_eq!(log.takes(event(3, "rotated", &rotated(DB))), []);
}

/// The vault is that of a node, so a rotation on one leaves the secret of the same handle on another, which is one entry.
#[test]
fn a_rotation_counts_on_its_node() {
    let mut log = Log::new();
    log.takes(on(1, 1, 1, "passed", &passed(DB, None)));
    let both = log.takes(on(2, 2, 2, "passed", &passed(DB, Some(42))));
    assert_eq!(both, [waits(DB, Some(42))]);
    let other = log.takes(on(2, 3, 3, "rotated", &rotated(DB)));
    assert_eq!(other, [waits(DB, None)], "{RULES}");
    assert_eq!(log.takes(on(1, 4, 4, "rotated", &rotated(DB))), []);
}

/// The clock of the node was set back before the rotation. The log says what came after what.
#[test]
fn the_order_is_that_of_the_log() {
    let mut log = Log::new();
    log.takes(on(1, 1, 3_600, "passed", &passed(DB, None)));
    assert_eq!(log.takes(on(1, 2, 60, "rotated", &rotated(DB))), []);
}

/// An event that comes again under its id takes the place of the one before it, at a later place of the log, and what waits is
/// then what a read of the log from its beginning gives (`Log::takes`).
#[test]
fn an_event_that_comes_again_gives_what_the_log_gives() {
    let mut log = Log::new();
    let of = |handle: &str| vec![(handle.to_owned(), None)];
    log.takes(event(1, "passed", &passed(DB, None)));
    assert_eq!(log.takes(event(2, "rotated", &rotated(DB))), []);
    // The text with the earlier time is the one that the store keeps. It rotates another secret.
    assert_eq!(
        log.takes(on(1, 2, 0, "rotated", &rotated(TILL))),
        of(DB),
        "{RULES}"
    );
    assert_eq!(log.takes(event(3, "rotated", &rotated(DB))), []);
    // The one before was of a kind that is not read here.
    let ended = json!({ "allowed": id(1) });
    assert_eq!(log.takes(event(4, "allowance_ended", &ended)), []);
    assert_eq!(
        log.takes(on(1, 4, 0, "passed", &passed(TILL, None))),
        of(TILL)
    );
    assert_eq!(log.takes(on(1, 4, -1, "allowance_ended", &ended)), []);
    // The word that the vault holds a secret again is another one now, so what is found of it opens nothing.
    log.takes(event(5, "removed", &removed(DB)));
    log.takes(event(6, "stored", &stored(DB)));
    assert_eq!(log.takes(event(7, "passed", &passed(DB, None))), of(DB));
    assert_eq!(log.takes(on(1, 6, 0, "stored", &stored(TILL))), []);
    // So is the word that it was removed, and what was found of it waits after all.
    let other = removed("vault:acme/shop");
    assert_eq!(log.takes(on(1, 5, 0, "removed", &other)), of(DB));
    // What said that a model read a value is another word now.
    assert_eq!(
        log.takes(event(8, "exposed", &exposed(TILL))),
        [of(DB), of(TILL)].concat()
    );
    assert_eq!(log.takes(on(1, 8, 0, "allowance_ended", &ended)), of(DB));
}

/// The answer names the first by the name of the handle, and counts all.
#[test]
fn the_answer_is_bounded() {
    let mut waits = ToRotate::default();
    for n in (0..ROTATE_MOST + 7).rev() {
        let handle = Handle::try_from(format!("vault:acme/key-{n:03}")).expect("a handle");
        waits.waits.entry(handle).or_default().insert(node(1), None);
    }
    let told = waits.told().expect("many wait");
    assert_eq!(told.count as usize, ROTATE_MOST + 7);
    assert_eq!(told.first.len(), ROTATE_MOST);
    assert_eq!(told.first[0].handle.as_str(), "vault:acme/key-000");
    assert_eq!(told.first[49].handle.as_str(), "vault:acme/key-049");
}
