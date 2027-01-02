use hive_core::clock::{Draw, SeededEntropy, SimulatedClock};
use hive_core::id::RANDOM_BYTES;
use hive_store::contract::{MemoryStore, Store as _, StoreId, Writer as _};

use super::*;

/// A time of a test, in milliseconds after its start.
fn at(ms: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_893_456_000_000 + ms).expect("a time")
}

fn node(seed: u8) -> NodeId {
    NodeId::new(at(0), [seed; RANDOM_BYTES])
}

fn person() -> PersonId {
    PersonId::new(at(0), [3; RANDOM_BYTES])
}

/// A home at `home` on the machine `machine`.
fn here(machine: &str, home: &str) -> Here {
    Here {
        machine: Some(machine.as_bytes().to_vec()),
        home: Some(home.as_bytes().to_vec()),
    }
}

/// A store that holds nothing.
fn empty() -> MemoryStore {
    MemoryStore::new(StoreId::new(Draw::given(at(0), [1; RANDOM_BYTES])))
}

/// How steer stands in `store` for the node of the seed 1 in `here`.
fn read(store: &MemoryStore, here: &Here) -> Stands {
    stands(&store.reader(), node(1), here).expect("the store reads")
}

/// Turns steer in `store` at the time `now`, with randomness of the seed `seed`, as the daemon of the
/// node of the seed `of` does, and gives what the event says of its time.
fn turned(store: &mut MemoryStore, on: bool, now: i64, of: u8, here: &Here) -> Option<Timestamp> {
    let stands = stands(&store.reader(), node(of), here).expect("the store reads");
    let seed = u64::try_from(now).expect("a time after the start") * 256 + u64::from(of);
    let event = turn(
        on,
        &stands,
        &Turning {
            node: node(of),
            person: person(),
            here,
            clock: &SimulatedClock::new(at(now)),
            entropy: &SeededEntropy::new(seed),
        },
    )
    .expect("steer is turned")?;
    let text = serde_json::to_string(&event).expect("a text");
    store.append(vec![text]).expect("the store takes it");
    Some(event.at)
}

/// Appends the turn that says `on` for `here` at the time `now` of the node of the seed 1, with
/// `change` made to its text.
fn put(store: &mut MemoryStore, now: i64, here: &Here, change: impl Fn(String) -> String) {
    let id = EventId::new(at(now), [u8::try_from(now).expect("a seed"); RANDOM_BYTES]);
    let event = Event::new(EventFields {
        id,
        at: at(now),
        node: node(1),
        source: Source::Hive,
        run: None,
        agent: None,
        session: None,
        turn: None,
        actor: Some(Actor::Person { person: person() }),
        data: Data::SteerSwitched(Switched {
            on: true,
            place: here.mark(id),
        }),
    })
    .expect("an event");
    let text = change(serde_json::to_string(&event).expect("a text"));
    store.append(vec![text]).expect("the store takes it");
}

#[test]
fn steer_is_off_until_the_person_turns_it_on_and_after_they_turned_it_off() {
    let (mut store, here) = (empty(), here("machine", "/home"));
    let never = read(&store, &here);
    assert_eq!((never.off, never.at), (Some(Why::Never), None));
    assert_eq!(
        line(&never),
        None,
        "a home that never heard of steer hears nothing"
    );
    assert_eq!(turned(&mut store, false, 1, 1, &here), None, "it is off");

    assert_eq!(turned(&mut store, true, 2, 1, &here), Some(at(2)));
    let on = read(&store, &here);
    assert!(on.on(), "{on:?}");
    assert_eq!(on.at, Some(at(2)));
    let (holds, said) = at_start(&Ok(on));
    assert!(holds);
    let said = said.expect("a start says that steer is on");
    let whole = format!(
        "steer is on, turned on by the person {} at {}: ",
        person(),
        at(2)
    );
    assert!(said.contains(&whole), "{said}");
    assert_eq!(turned(&mut store, true, 3, 1, &here), None, "it is on");

    assert_eq!(turned(&mut store, false, 4, 1, &here), Some(at(4)));
    assert_eq!(read(&store, &here).off, Some(Why::Off));
    assert_eq!(turned(&mut store, false, 5, 1, &here), None, "it is off");
}

/// The log is read to its last turn, however many there are.
#[test]
fn the_last_of_many_turns_stands() {
    let (mut store, here) = (empty(), here("machine", "/home"));
    let turns = i64::try_from(2 * PAGE.get()).expect("a number") + 3;
    for n in 1..=turns {
        assert_eq!(turned(&mut store, n % 2 == 1, n, 1, &here), Some(at(n)));
    }
    let on = read(&store, &here);
    assert_eq!((on.off, on.at), (None, Some(at(turns))));
    turned(&mut store, false, turns + 1, 1, &here);
    assert_eq!(read(&store, &here).off, Some(Why::Off));
}

/// Whatever stood before, a log that does not read leaves steer off, and the start says so.
#[test]
fn a_log_that_does_not_read_leaves_steer_off() {
    let (holds, said) = at_start(&Err(ReadError::Store(StoreError::new("a page is broken"))));
    assert!(!holds);
    let said = said.expect("the start says it");
    assert!(
        said.contains("steer is off") && said.contains("a page is broken"),
        "{said}"
    );
}

/// The log and the id of the node are copied with a home, so both read the same turn.
#[test]
fn a_home_that_was_copied_or_moved_is_off_until_it_is_turned_on_there() {
    let (mut store, first) = (empty(), here("machine", "/home"));
    turned(&mut store, true, 1, 1, &first);
    for (case, other) in [
        ("another machine", here("machine-2", "/home")),
        ("another place", here("machine", "/home-2")),
        (
            "a machine that says nothing",
            Here {
                machine: None,
                ..first.clone()
            },
        ),
    ] {
        let stands = read(&store, &other);
        assert_eq!(stands.off, Some(Why::Elsewhere), "{case}");
        let said = line(&stands).expect("a start says it");
        assert!(
            said.contains("hive steer on turns it on here"),
            "{case}: {said}"
        );
    }
    let second = here("machine-2", "/home");
    assert!(turned(&mut store, true, 2, 1, &second).is_some());
    assert!(read(&store, &second).on(), "it was turned on there");
    assert_eq!(
        read(&store, &first).off,
        Some(Why::Elsewhere),
        "one place at a time"
    );
}

/// Off where it reads as off for another reason is written all the same: the home may go back to
/// where it was on.
#[test]
fn off_is_written_where_steer_reads_as_off_for_another_reason() {
    let (mut store, first) = (empty(), here("machine", "/home"));
    turned(&mut store, true, 1, 1, &first);
    assert!(turned(&mut store, false, 2, 1, &here("machine-2", "/home")).is_some());
    assert_eq!(read(&store, &first).off, Some(Why::Off));
}

#[test]
fn a_turn_of_another_node_says_nothing_of_this_one() {
    let (mut store, here) = (empty(), here("machine", "/home"));
    turned(&mut store, true, 1, 2, &here);
    assert_eq!(read(&store, &here).off, Some(Why::Never));
    turned(&mut store, true, 2, 1, &here);
    turned(&mut store, false, 3, 2, &here);
    assert!(read(&store, &here).on());
}

/// A clock that was set back leaves no "on" standing after a later "off", and the person is not kept
/// from turning it on again.
#[test]
fn a_turn_comes_after_the_last_one_where_the_clock_was_set_back() {
    let (mut store, here) = (empty(), here("machine", "/home"));
    turned(&mut store, true, 100, 1, &here);
    assert_eq!(turned(&mut store, false, 5, 1, &here), Some(at(101)));
    assert_eq!(read(&store, &here).off, Some(Why::Off));
    assert_eq!(turned(&mut store, true, 6, 1, &here), Some(at(102)));
    assert!(read(&store, &here).on());
}

#[test]
fn of_two_turns_at_one_time_the_one_that_is_off_stands() {
    let first = here("machine", "/home");
    for off_first in [true, false] {
        let mut store = empty();
        let off = |text: String| text.replace(r#""on":true"#, r#""on":false"#);
        // Two ids at one time: the second one is of a seed of its own.
        let later = |text: String| text.replace(&at(8).to_string(), &at(7).to_string());
        if off_first {
            put(&mut store, 7, &first, off);
            put(&mut store, 8, &first, later);
        } else {
            put(&mut store, 7, &first, |text| text);
            put(&mut store, 8, &first, |text| later(off(text)));
        }
        let stands = read(&store, &first);
        assert_eq!(stands.off, Some(Why::Off), "off came first: {off_first}");
        assert_eq!(stands.at, Some(at(7)));
    }
}

/// Two homes that share a node, as after a copy, may be turned at one time: neither is on by it.
#[test]
fn an_on_beside_one_for_elsewhere_at_one_time_does_not_stand() {
    let (first, second) = (here("machine", "/home"), here("machine-2", "/home"));
    let later = |text: String| text.replace(&at(8).to_string(), &at(7).to_string());
    for (one, other) in [(&first, &second), (&second, &first)] {
        let mut store = empty();
        put(&mut store, 7, one, |text| text);
        put(&mut store, 8, other, later);
        assert_eq!(read(&store, &first).off, Some(Why::Elsewhere));
        assert_eq!(read(&store, &second).off, Some(Why::Elsewhere));
    }
}

/// A turn that this build does not read may have turned steer off. So steer is off after it, whatever
/// stood before, until one that this build reads comes later.
#[test]
fn after_a_turn_that_this_build_does_not_read_steer_is_off() {
    let here = here("machine", "/home");
    let version = |text: String| text.replace(r#""version":1"#, r#""version":2"#);
    let (mut store, mut timeless) = (empty(), empty());
    turned(&mut store, true, 1, 1, &here);
    put(&mut store, 2, &here, version);
    let stands = read(&store, &here);
    assert_eq!((stands.off, stands.at), (Some(Why::Unread), Some(at(2))));
    let said = line(&stands).expect("a start says it");
    assert!(said.contains("Update Hive"), "{said}");
    turned(&mut store, true, 3, 1, &here);
    assert!(read(&store, &here).on(), "a later turn that reads stands");
    // One that names no node that reads may be of this one, and one of another node is not.
    let of = |name: &str| node(1).to_string().replace(&node(1).to_string(), name);
    put(&mut store, 4, &here, |text| {
        version(text).replace(&node(1).to_string(), &node(2).to_string())
    });
    assert!(read(&store, &here).on(), "it is of another node");
    put(&mut store, 5, &here, |text| {
        version(text).replace(&node(1).to_string(), &of("nobody"))
    });
    assert_eq!(read(&store, &here).off, Some(Why::Unread), "of any node");

    // One that says no time may be later than any other before it, and is not later than one that came after it.
    turned(&mut timeless, true, 1, 1, &here);
    put(&mut timeless, 2, &here, |text| {
        version(text).replace(&at(2).to_string(), "some day")
    });
    let stands = read(&timeless, &here);
    assert_eq!((stands.off, stands.at), (Some(Why::Unread), None));
    assert_eq!(turned(&mut timeless, true, 9, 1, &here), Some(at(9)));
    assert!(read(&timeless, &here).on(), "the person turned it on since");
    put(&mut timeless, 10, &here, |text| {
        version(text).replace(&at(10).to_string(), "some day")
    });
    assert_eq!(read(&timeless, &here).off, Some(Why::Unread), "once more");
    assert_eq!(turned(&mut timeless, false, 11, 1, &here), Some(at(11)));
    assert_eq!(read(&timeless, &here).off, Some(Why::Off));
}

/// The last turn says no time, and the clock was set back since the one before. The person turns steer off, and that
/// comes after every turn that says its time.
#[test]
fn a_turn_after_one_without_a_time_comes_after_every_time_of_the_log() {
    let here = here("machine", "/home");
    let mut store = empty();
    assert_eq!(turned(&mut store, true, 20, 1, &here), Some(at(20)));
    put(&mut store, 21, &here, |text| {
        text.replace(r#""version":1"#, r#""version":2"#)
            .replace(&at(21).to_string(), "some day")
    });
    let stands = read(&store, &here);
    assert_eq!((stands.off, stands.at), (Some(Why::Unread), None));
    assert_eq!(turned(&mut store, false, 5, 1, &here), Some(at(21)));
    assert_eq!(read(&store, &here).off, Some(Why::Off));
}

/// Neither where the machine is not known nor where the home is not: a copy would be on as well.
#[test]
fn steer_is_not_turned_on_where_the_system_does_not_say_the_place() {
    let whole = here("machine", "/home");
    let stands = Stands {
        off: Some(Why::Never),
        at: None,
        by: None,
        latest: None,
    };
    for here in [
        Here {
            machine: None,
            ..whole.clone()
        },
        Here {
            home: None,
            ..whole
        },
    ] {
        let turning = Turning {
            node: node(1),
            person: person(),
            here: &here,
            clock: &SimulatedClock::new(at(1)),
            entropy: &SeededEntropy::new(1),
        };
        let refused = turn(true, &stands, &turning);
        assert!(matches!(refused, Err(NotTurned::NoPlace)), "{refused:?}");
        let was_on = Stands {
            off: Some(Why::Elsewhere),
            at: Some(at(0)),
            by: Some(person()),
            latest: Some(at(0)),
        };
        let off = turn(false, &was_on, &turning).expect("off needs no place");
        assert!(off.is_some());
    }
}

/// The system of the test names its machine the same each time, and what it says stands in no text of
/// this module.
#[test]
fn the_system_names_this_machine_the_same_each_time() {
    let folder = std::env::temp_dir();
    let (first, second) = (Here::of(&folder), Here::of(&folder));
    assert!(first == second, "{first:?} and {second:?}");
    let said = first
        .machine
        .clone()
        .expect("the system names this machine");
    assert!(!said.is_empty());
    assert_eq!(format!("{first:?}"), "Here { machine: true, home: true }");
    let id = EventId::new(at(1), [1; RANDOM_BYTES]);
    let mark = first.mark(id).expect("a mark");
    let machine = String::from_utf8_lossy(&said).into_owned();
    assert!(!mark.as_str().contains(&machine));
}

/// What a command says of the setting: nothing until the person turned it, and what to do wherever it
/// does not stand as they turned it.
#[test]
fn a_command_tells_how_steer_stands_once_the_person_turned_it() {
    let body = |holds, off| {
        let stands = Stands {
            off,
            at: None,
            by: None,
            latest: None,
        };
        serde_json::to_vec(&said(holds, &stands, None, (&[], Knows::All))).expect("a body")
    };
    let advises = |holds, off| told(&body(holds, off)).map(|told| told.advice.is_some());
    assert_eq!(advises(false, Some(Why::Never)), None);
    assert_eq!(advises(false, Some(Why::Off)), Some(false));
    assert_eq!(advises(true, None), Some(false));
    for off in [Why::Elsewhere, Why::Unread] {
        assert_eq!(advises(false, Some(off)), Some(true), "{off:?}");
    }
    assert_eq!(
        advises(true, Some(Why::Off)),
        Some(true),
        "off from the next start"
    );
    assert_eq!(advises(false, None), Some(true), "on from the next start");
    let on = told(&body(true, None)).expect("it is told");
    assert_eq!(on.says, "steer is on");
    let turned = Stands {
        off: None,
        at: Some(at(2)),
        by: Some(person()),
        latest: Some(at(2)),
    };
    let body = serde_json::to_vec(&said(true, &turned, None, (&[], Knows::All))).expect("a body");
    let on = told(&body).expect("it is told");
    let whole = format!(
        "steer is on, turned on by the person {} at {}",
        person(),
        at(2)
    );
    assert_eq!((on.says, on.advice), (whole, None));
    assert_eq!(told(b"{}"), None, "a body of another daemon says nothing");
}

/// A turn with a field that this build does not know, one that no person made or that Hive did not
/// write, and one that names no node: after each steer is off, whatever stood before.
#[test]
fn after_a_turn_that_breaks_its_kind_steer_is_off() {
    let here = here("machine", "/home");
    for (from, to) in [
        (r#""on":true"#, r#""on":true,"for":"answers""#),
        (r#""source":"hive""#, r#""source":"hook""#),
        (r#""kind":"person""#, r#""kind":"schedule""#),
        (r#""node":""#, r#""node":"none "#),
    ] {
        let mut store = empty();
        turned(&mut store, true, 1, 1, &here);
        put(&mut store, 2, &here, |text| {
            let changed = text.replace(from, to);
            assert_ne!(changed, text, "{to}");
            changed
        });
        assert_eq!(read(&store, &here).off, Some(Why::Unread), "{to}");
    }
}

/// A job by steer is let to the log until steer goes off, and one that was let to it once goes on to its end. Whatever a job
/// makes of a no, it says that it had one. A job that does not hang on steer is never told no.
#[test]
fn a_job_that_acted_goes_on_to_its_end_and_no_other_acts_after_a_turn_off() {
    for (acts_before, by_steer) in [(true, true), (false, true), (false, false)] {
        let steer = Withdrawn::default();
        let last = LastLook::of(by_steer.then(|| steer.clone()));
        assert!(!last.finds_it_off());
        assert!(!acts_before || last.acts().is_ok());
        steer.says();
        let goes_on = acts_before || !by_steer;
        let case = format!("acted {acts_before}, by steer {by_steer}");
        assert_eq!(last.finds_it_off(), !goes_on, "{case}");
        for let_to_it in [last.acts(), last.acts()] {
            assert_eq!(let_to_it.is_ok(), goes_on, "{case}");
            let is_said = let_to_it.err().is_none_or(|error| WentOff::is(&error));
            assert!(is_said, "{case}: why it is not");
        }
        assert_eq!(last.refused(), !goes_on, "{case}");
    }
    assert!(!WentOff::is(&StoreError::new("the disk is full")));
}

/// Each act toward a session has a guard of its own, two toward one session as well. None is given once steer is off, and
/// the wait ends with the last that is out.
#[test]
fn a_guard_is_given_for_each_act_until_steer_goes_off() {
    let steer = Withdrawn::default();
    let session = SessionId::new(Timestamp::MIN, [7; RANDOM_BYTES]);
    let over = || {
        let mut waits = core::pin::pin!(steer.acted());
        let mut looks = core::task::Context::from_waker(core::task::Waker::noop());
        waits.as_mut().poll(&mut looks).is_ready()
    };
    assert!(over(), "nothing is under way");
    std::thread::scope(|scope| {
        let (began, begins) = std::sync::mpsc::channel();
        let goes = [(); 2].map(|()| {
            let (go, goes) = std::sync::mpsc::channel::<()>();
            let (began, steer) = (began.clone(), &steer);
            scope.spawn(move || {
                let acts = steer.acts(session);
                began.send(acts.is_some()).expect("the test waits");
                let _ = goes.recv();
                drop(acts);
                began.send(false).expect("the test waits");
            });
            assert!(begins.recv().expect("it begins"), "steer is on");
            go
        });
        steer.says();
        assert!(steer.acts(session).is_none(), "none begins once it is off");
        for go in goes {
            assert!(!over(), "one is under way");
            assert_eq!(steer.sessions(), BTreeSet::from([session]));
            drop(go);
            begins.recv().expect("it ends");
        }
    });
    assert!(over(), "both are over");
    assert_eq!(still_out(&steer.sessions()), None);
}

/// Acts toward two sessions are under way as steer goes off. The person reads both, and once one is over the other one alone,
/// by its own id.
#[test]
fn what_is_under_way_to_two_sessions_is_told_by_the_id_of_each() {
    let steer = Withdrawn::default();
    let sessions = [7, 8].map(|n| SessionId::new(Timestamp::MIN, [n; RANDOM_BYTES]));
    std::thread::scope(|scope| {
        let (told, tells) = std::sync::mpsc::channel();
        let goes = sessions.map(|session| {
            let (go, goes) = std::sync::mpsc::channel::<()>();
            let (told, steer) = (told.clone(), &steer);
            scope.spawn(move || {
                let acts = steer.acts(session);
                told.send(acts.is_some()).expect("the test waits");
                let _ = goes.recv();
                drop(acts);
                told.send(false).expect("the test waits");
            });
            assert!(tells.recv().expect("it begins"), "steer is on");
            go
        });
        steer.says();
        let [first, second] = sessions;
        let both =
            format!("Some acts were already on their way and may still arrive: {first}, {second}.");
        assert_eq!(still_out(&steer.sessions()), Some(both));
        // The one that began last ends first.
        let [goes_first, goes_second] = goes;
        drop(goes_second);
        tells.recv().expect("it ends");
        let one = format!("One act was already on its way and may still arrive: {first}.");
        assert_eq!(still_out(&steer.sessions()), Some(one));
        drop(goes_first);
        tells.recv().expect("it ends");
    });
    assert_eq!(still_out(&steer.sessions()), None);
}

/// What may still arrive stands beside how steer stands, or behind the message of a problem, and the rest of the answer
/// stays as it is. Nothing is said of an act while steer is on, nor once none is under way.
#[test]
fn what_is_still_out_is_put_beside_the_answer() {
    let steer = Withdrawn::default();
    let session = SessionId::new(Timestamp::MIN, [7; RANDOM_BYTES]);
    let beside = |body: Value| -> Value {
        let mut whole = body.to_string().into_bytes();
        steer.still_out_beside(&mut whole);
        serde_json::from_slice(&whole).expect("a body")
    };
    let stands = json!({"holds": false, "launched": ["one"], "still_out": null});
    let problem = json!({"code": "busy", "message": "The log is late."});
    let as_it_was = || {
        assert_eq!(beside(stands.clone()), stands);
        assert_eq!(beside(problem.clone()), problem);
    };
    let acting = steer.acts(session);
    assert!(acting.is_some(), "steer is on");
    as_it_was();
    steer.says();
    let out = still_out(&BTreeSet::from([session])).expect("one is out");
    assert_eq!(
        beside(stands.clone()),
        json!({"holds": false, "launched": ["one"], "still_out": out})
    );
    assert_eq!(
        beside(problem.clone()),
        json!({"code": "busy", "message": format!("The log is late. {out}")})
    );
    drop(acting);
    as_it_was();
}

/// Whoever acts waits for nothing, and whoever has a lock of the hub begins no act and waits for none to end. The check of
/// the order sees each, in a debug build (`hub/order.rs`).
#[cfg(debug_assertions)]
#[test]
fn an_act_has_its_place_in_the_order_of_the_locks() {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    let steer = Withdrawn::default();
    let session = SessionId::new(Timestamp::MIN, [7; RANDOM_BYTES]);
    let goes = |what: &dyn Fn()| catch_unwind(AssertUnwindSafe(what)).is_ok();
    let (begins, waits) = (|| drop(steer.acts(session)), || comes_to(Rank::Small));
    let hears = || {
        let mut over = core::pin::pin!(steer.acted());
        let mut looks = core::task::Context::from_waker(core::task::Waker::noop());
        let _ = over.as_mut().poll(&mut looks);
    };
    let all = [&begins as &dyn Fn(), &waits, &hears];
    assert_eq!(all.map(goes), [true; 3], "with nothing");
    let acting = steer.acts(session);
    assert_eq!(all.map(goes), [false; 3], "over an act");
    drop(acting);
    let has = Mark::at(Rank::Small);
    assert!(!goes(&begins), "an act under a lock");
    assert!(!goes(&hears), "a wait for the acts under a lock");
    drop(has);
    assert_eq!(all.map(goes), [true; 3], "once both are over");
}
