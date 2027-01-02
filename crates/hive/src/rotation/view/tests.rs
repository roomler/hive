use core::num::NonZeroU32;
use std::sync::atomic::Ordering;

use hive_claude::launch::rest::Busy;
use hive_core::cost::{CostError, TokenCounts};
use hive_orch::rotation::await_handoff::For;
use serde_json::{Value, json};

use super::super::carry::tests::{Rig, plan};
use super::super::shown;
use super::super::shown::tests::{Log, One};
use super::super::wish::{OUTSIDE, WITH_A_PACK};
use super::*;
use crate::cli::look::fake;

/// The context of the session of the sample after its last request.
const CONTEXT: u64 = 41_000;

/// What its first request read, a little more than these tests give the session now.
const FIRST: u64 = 42_000;

/// What `tokens` tokens cost at so many micro-dollars for a million.
fn at(per_million: u64, tokens: u64) -> u64 {
    per_million * tokens / 1_000_000
}

/// What the fake model costs for a million tokens: read from its cache, written to it, and as output.
const READ: u64 = 100_000;
const WRITTEN: u64 = 1_250_000;
const OUTPUT: u64 = 5_000_000;

/// The session of the rig as the daemon shows it, with a cache that is warm or went cold.
fn one(warm: bool) -> One {
    let mut one = One::new();
    one.session["session"]["id"] = json!(plan().session);
    one.agent["current"] = json!(plan().session);
    one.is_of(plan().agent);
    one.session["context"]["tokens"] = json!(CONTEXT);
    one.session["cache"]["warm"] = json!(warm);
    one
}

/// What a rotation of the session of `one` would do, where a context of `large` tokens is large.
fn viewed(rig: &Rig, one: &One, log: &Log, large: u64) -> RotationView {
    let of = shown::of(
        one,
        (&log.facts(), log.inbox()),
        &one.view(),
        (plan().actor, None),
        large,
    );
    let shown = of.expect("the views read").expect("the session shows");
    let now = "2030-01-09T10:03:00.000Z".parse().expect("a time");
    let priced = Priced::of(log.facts().cost, &shown, now);
    rig.starts()
        .viewed(&shown, &priced)
        .unwrap_or_else(|answer| panic!("it is refused: {}", answer.status))
}

fn on_rotate(view: &RotationView) -> &Onward {
    view.on_rotate.as_ref().expect("the session can rotate")
}

fn on_continue(view: &RotationView) -> &Onward {
    view.on_continue.as_ref().expect("the session can go on")
}

/// The words of what holds a command, and the field of its body that takes them away.
fn held(onward: &Onward) -> Option<(&str, Option<&str>)> {
    let held = onward.held.as_ref()?;
    Some((&held.message, held.parameter.as_deref()))
}

/// A rig whose daemon holds the session, which Hive launched.
fn of_hive(name: &str) -> Rig {
    let rig = Rig::new(name);
    rig.launches();
    rig.sessions.holds.store(true, Ordering::SeqCst);
    rig
}

/// The session of `one` once it was closed.
fn closed(one: &One) -> One {
    ended_by(one, "closed")
}

/// The session of `one` once it ended by `cause`.
fn ended_by(one: &One, cause: &str) -> One {
    let mut one = one.clone();
    one.session["state"] = json!("ended");
    one.session["idle_for"] = Value::Null;
    one.session["session"]["end"] = json!({"at": fake::after(3), "cause": {"kind": cause}});
    one
}

fn money(sum: Option<CostSum>) -> Option<u64> {
    let sum = sum?;
    assert_eq!(sum.unpriced, Count::ZERO);
    Some(sum.money.micros())
}

/// The way is that of a rotation that names none, and the two sums are those of its requests: one that reads
/// the context or writes it again, and for a rotation the first one of the next session, after the turn in
/// which the agent writes its handoff.
#[test]
fn a_rotation_is_shown_with_its_way_and_what_it_costs() {
    let next = at(WRITTEN, CONTEXT + HANDOFF);
    let (cold, warm) = (at(WRITTEN, CONTEXT), at(READ, CONTEXT));
    for (is_warm, large, way, resume, rotation) in [
        (false, 1_000, WayNow::Pack, cold, next),
        (
            true,
            1_000,
            WayNow::Handoff,
            warm,
            warm + at(OUTPUT, HANDOFF) + next,
        ),
        (false, CONTEXT + 1, WayNow::Resume, cold, cold),
    ] {
        let rig = of_hive("rotation-view");
        let one = one(is_warm);
        let view = viewed(&rig, &one, &Log::at_rest(&one), large);
        assert_eq!(view.agent, one.view().session.agent);
        assert_eq!(view.session, Some(plan().session));
        assert_eq!(view.document, DocumentKept::None);
        assert_eq!(money(view.resume), Some(resume), "{way:?}");
        assert!(!view.handing_off);
        assert_eq!(on_rotate(&view).way, way);
        assert_eq!(money(on_rotate(&view).cost), Some(rotation), "{way:?}");
        // A rotation that names no way is refused where the session goes on as cheaply.
        let refused = held(on_rotate(&view)).map(|(_, parameter)| parameter);
        assert_eq!(refused, (way == WayNow::Resume).then_some(Some("way")));
        assert_eq!(view.on_continue, None, "Hive runs the session");
    }
}

/// A session that ended goes on in its place where that costs little, and in the next one of its agent otherwise, and a
/// rotation never goes on in its place. One that policy ended while it rested never does: it was ended to rotate. The two
/// say what each costs.
#[test]
fn a_session_that_ended_is_shown_with_both_ways_on() {
    let next = at(WRITTEN, CONTEXT + HANDOFF);
    let cold = at(WRITTEN, CONTEXT);
    for (cause, large, way, costs) in [
        ("closed", 1_000, WayNow::Pack, next),
        ("closed", CONTEXT + 1, WayNow::Resume, cold),
        ("rotated", CONTEXT + 1, WayNow::Pack, next),
    ] {
        let rig = Rig::new("rotation-view-ended");
        let ended = ended_by(&one(false), cause);
        let view = viewed(&rig, &ended, &Log::at_rest(&ended), large);
        assert_eq!(
            (on_continue(&view).way, held(on_continue(&view))),
            (way, None)
        );
        assert_eq!(money(on_continue(&view).cost), Some(costs), "{way:?}");
        assert_eq!(on_rotate(&view).way, WayNow::Pack);
        assert_eq!(money(on_rotate(&view).cost), Some(next));
        assert_eq!(held(on_rotate(&view)), None);
    }
}

/// What stands in the way of a command is said in the words and with the field with which it would be refused.
#[test]
fn what_holds_a_session_is_said_as_the_command_is_refused() {
    let rig = of_hive("rotation-view-held");
    rig.says(Some(Busy::Background(1)));
    let one = one(false);
    let view = viewed(&rig, &one, &Log::at_rest(&one), 1_000);
    let (words, parameter) =
        held(on_rotate(&view)).expect("its command in the background holds it");
    assert!(words.contains("has one task in its background"), "{words}");
    assert!(words.ends_with(WITH_A_PACK), "{words}");
    assert_eq!(parameter, Some("way"));
    assert_eq!(on_rotate(&view).way, WayNow::Pack);

    // One that the person has open goes on nowhere else, whatever its size, and both say so.
    const OPEN: &str = "This session is still open in a terminal.";
    let theirs = Rig::new("rotation-view-theirs");
    let word = Some("closed_elsewhere");
    *theirs.sessions.open.lock().expect("one thread") = Some((OPEN, word));
    for (large, way) in [(1_000, WayNow::Pack), (CONTEXT + 1, WayNow::Resume)] {
        let view = viewed(&theirs, &one, &Log::at_rest(&one), large);
        let (words, parameter) = held(on_rotate(&view)).expect("no way goes");
        assert!(words.contains(OUTSIDE) && parameter.is_none(), "{words}");
        assert_eq!(held(on_continue(&view)), Some((OPEN, word)));
        assert_eq!(on_continue(&view).way, way);
    }

    // The events that are not known hold both, and are said last.
    let ended = closed(&one);
    *theirs.unknown.lock().expect("one thread") = NonZeroU32::new(2);
    let view = viewed(&theirs, &ended, &Log::at_rest(&ended), 1_000);
    assert_eq!(held(on_continue(&view)), Some((OPEN, word)));
    assert_eq!(held(on_rotate(&view)), Some((OPEN, None)));
    *theirs.sessions.open.lock().expect("one thread") = None;
    let view = viewed(&theirs, &ended, &Log::at_rest(&ended), 1_000);
    for onward in [on_rotate(&view), on_continue(&view)] {
        let (words, parameter) = held(onward).expect("the events hold it");
        assert!(words.contains("What 2 events"), "{words}");
        assert_eq!(
            (onward.way, parameter),
            (WayNow::Pack, Some("unknown_events"))
        );
    }

    // One that the log holds no end of goes on as one that was closed, once it is proven that nothing runs it.
    *theirs.unknown.lock().expect("one thread") = None;
    for (large, way) in [(1_000, WayNow::Pack), (CONTEXT + 1, WayNow::Resume)] {
        let view = viewed(&theirs, &one, &Log::at_rest(&one), large);
        assert_eq!(held(on_continue(&view)), None);
        assert_eq!(on_continue(&view).way, way);
    }

    // One that policy ended while it rested is said to go on in the next session then too, whatever its size, and so is
    // each other one that Hive launched.
    for cause in ["rotated", "closed"] {
        let rests = ended_by(&one, cause);
        let rig = Rig::new("rotation-view-rests");
        rig.launches();
        *rig.unknown.lock().expect("one thread") = NonZeroU32::new(2);
        let view = viewed(&rig, &rests, &Log::at_rest(&rests), CONTEXT + 1);
        let (words, parameter) = held(on_continue(&view)).expect("the events hold it");
        assert_eq!(parameter, Some("unknown_events"), "{words}");
        assert_eq!(on_continue(&view).way, WayNow::Pack, "{cause}");
    }
}

/// The next session begins with what the first request of this one read, which no rotation takes away, and not with what the
/// session grew to. So the longer a session is, the more a rotation saves.
#[test]
fn the_next_session_is_priced_by_what_the_first_request_read() {
    let rig = of_hive("rotation-view-grown");
    let mut one = one(false);
    one.session["context"]["tokens"] = json!(3 * CONTEXT);
    let view = viewed(&rig, &one, &Log::at_rest(&one), 1_000);
    assert_eq!(money(view.resume), Some(at(WRITTEN, 3 * CONTEXT)));
    let next = at(WRITTEN, FIRST + HANDOFF);
    assert_eq!(money(on_rotate(&view).cost), Some(next));
}

/// The next request is priced at the model that the session ran on last.
#[test]
fn a_session_that_changed_its_model_is_priced_at_the_one_it_has() {
    let rig = Rig::new("rotation-view-model");
    rig.launches();
    let one = one(false);
    let view = viewed(&rig, &one, &Log::of_two_models(&one), 1_000);
    let dearer = hive_testkit::runner::bench::MODELS[1].cache_write;
    assert_eq!(money(view.resume), Some(at(dearer, CONTEXT)));
}

/// A handoff that the session wrote is said to be kept, and to be older than its work once it was prompted
/// since. An agent that writes one is said to be writing it.
#[test]
fn a_handoff_that_is_kept_or_being_written_is_said() {
    let one = one(false);
    let log = Log::at_rest(&one);
    let rig = Rig::new("rotation-view-kept");
    rig.launches();
    rig.asks(&rig.starts(), For::Later);
    rig.finishes(15);
    rig.hands_off(20);
    let view = viewed(&rig, &one, &log, 1_000);
    assert_eq!(view.document, DocumentKept::Current);
    assert_eq!(on_rotate(&view).way, WayNow::Latest);
    let costs = money(on_rotate(&view).cost);
    assert_eq!(costs, Some(at(WRITTEN, CONTEXT + HANDOFF)));
    rig.starts_a_turn(30);
    let view = viewed(&rig, &one, &log, 1_000);
    assert_eq!(view.document, DocumentKept::Behind);
    assert_eq!(on_rotate(&view).way, WayNow::Pack);

    let rig = Rig::new("rotation-view-waits");
    rig.asks(&rig.starts(), For::Person);
    let view = viewed(&rig, &one, &log, 1_000);
    assert!(view.handing_off);
    let (words, parameter) = held(on_rotate(&view)).expect("it is being written");
    assert!(words.contains("is writing its handoff already"), "{words}");
    assert_eq!(parameter, None);
}

/// What is not known has no sum, and a request without a price is counted and never shown as free.
#[test]
fn a_cost_that_is_not_known_is_not_shown_as_nothing() {
    let mut unknown = one(false);
    unknown.session["context"] = Value::Null;
    let ended = closed(&one(false));
    // The log no longer holds a request of a session that ended long ago.
    for (one, log) in [
        (&unknown, Log::at_rest(&unknown)),
        (&ended, Log::before_it(&ended)),
    ] {
        let rig = Rig::new("rotation-view-unknown");
        rig.launches();
        let view = viewed(&rig, one, &log, 1_000);
        assert_eq!(on_rotate(&view).way, WayNow::Pack);
        assert_eq!((view.resume, on_rotate(&view).cost), (None, None));
    }

    let unpriced = price::Cost {
        tokens: TokenCounts::ZERO,
        money: Err(CostError::TooLarge),
    };
    let numbers = Numbers {
        resume: unpriced.clone(),
        rotation: unpriced,
    };
    let priced = Priced(WAYS.map(|way| (way, numbers.clone())).to_vec());
    for (way, requests) in [(Way::Ask, 2), (Way::Pack, 1), (Way::Resume, 1)] {
        let counted = priced.cost(way).map(|sum| (sum.money, sum.unpriced.get()));
        assert_eq!(counted, Some((Money::ZERO, requests)));
    }
}
