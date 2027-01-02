//! A session that the person started and that Hive goes on with, and the same one in their terminal again.

use super::*;

/// Where the tree asks it.
const LAST: &str =
    "Tree::launched in crates/hive-store/src/projections/tree/mod.rs, and last.rs beside it";

/// Hive records that the session goes on: at the word of the person where `asked`, and otherwise since a stop was not
/// carried out.
fn goes_on(log: &mut Log, second: u64, (run, agent, session): Ids, asked: bool) {
    let person = log.person;
    let actor = asked.then_some(Actor::Person { person });
    let data = session::Resumed {
        rotation: None,
        placement: None,
    };
    log.push(
        second,
        (run, Some(agent), Some(session)),
        actor,
        data.into(),
    );
}

fn launched(log: &Log, ids: Ids) -> bool {
    let (tree, _) = both(&log.texts);
    tree.launched(ids.2)
}

/// The four cases of #2333, each after the one before it: Hive goes on with a session of the person, they take it back
/// into a terminal, Hive goes on with it a second time. A stop that was not carried out says nothing of a session that
/// Hive did not start.
#[test]
fn a_session_is_hives_while_its_process_is_the_last_one_on_it() {
    let mut log = Log::new();
    let ids = log.by_hand(0, "by-hand");
    log.turn(1, ids);
    log.end(10, ids, EndCause::Closed {}, Source::Hook);
    assert!(!launched(&log, ids), "the person started it: {LAST}");
    goes_on(&mut log, 11, ids, false);
    assert!(!launched(&log, ids), "nobody asked for it: {LAST}");
    log.end(12, ids, EndCause::Closed {}, Source::Hook);

    goes_on(&mut log, 20, ids, true);
    log.resumed(21, ids, None);
    log.turn(22, ids);
    assert!(launched(&log, ids), "Hive goes on with it: {LAST}");
    log.end(30, ids, EndCause::Killed {}, Source::Hive);
    assert!(launched(&log, ids), "nobody took it up since: {LAST}");

    log.resumed(40, ids, None);
    assert!(!launched(&log, ids), "it is in a terminal again: {LAST}");
    log.end(50, ids, EndCause::Closed {}, Source::Hook);
    assert!(!launched(&log, ids), "and ended there: {LAST}");

    goes_on(&mut log, 60, ids, true);
    log.resumed(61, ids, None);
    assert!(launched(&log, ids), "Hive goes on with it again: {LAST}");
    log.resumed(70, ids, None);
    assert!(
        launched(&log, ids),
        "its process runs on beside a terminal: {LAST}"
    );
    log.end(80, ids, EndCause::Killed {}, Source::Hive);
    assert!(!launched(&log, ids), "the terminal is left: {LAST}");
    check_order_of_arrival(store, Tree::default, Tree::clone, &log.texts);
}

/// What the tree keeps of a session grows by one for each time that it was taken up or ended, and the count of what
/// stays in memory says so.
#[test]
fn each_start_and_each_end_counts_in_what_the_tree_holds() {
    let mut log = Log::new();
    let ids = log.by_hand(0, "by-hand");
    for day in 1..4 {
        log.end(day * 10, ids, EndCause::Closed {}, Source::Hook);
        log.resumed(day * 10 + 1, ids, None);
    }
    let (tree, _) = both(&log.texts);
    let mut without = tree.clone();
    without.last.remove(&ids.2);
    assert_eq!(tree.held() - without.held(), 6, "{LAST}");
    assert!(tree.processes(ids.2).is_some() && without.processes(ids.2).is_none());
}

/// A session that Hive launched stays one, whoever takes it up later. The rule says all the same that the last
/// process on it is the one of the person then.
#[test]
fn a_session_that_hive_launched_stays_launched() {
    let mut log = Log::new();
    let ids = log.by_hand(0, "launched");
    log.begins(0, ids);
    log.end(10, ids, EndCause::Killed {}, Source::Hive);
    let is_hives = |log: &Log| {
        let (tree, _) = both(&log.texts);
        tree.run_by_hive(ids.2)
    };
    assert!(is_hives(&log), "nobody took it up since: {LAST}");
    log.resumed(20, ids, None);
    assert!(launched(&log, ids), "{LAST}");
    assert!(!is_hives(&log), "it is in a terminal: {LAST}");
}

/// Hive goes on with a session that it did not launch, as often as it is asked. It goes on with none that it launched,
/// whatever the router said of the launch and whether the log holds what it said.
#[test]
fn hive_goes_on_with_no_session_that_it_launched() {
    const RULE: &str = "Tree::goes_on_in_hive in crates/hive-store/src/projections/tree/mod.rs";
    let mut log = Log::new();
    let own = log.by_hand(0, "by-hand");
    let of = |log: &Log, ids: Ids| {
        let (tree, _) = both(&log.texts);
        let (_, placement) = tree.placements(ids.2).pop().expect("it started");
        (tree.goes_on_in_hive(ids.2), placement.reason().is_some())
    };
    assert_eq!(of(&log, own), (true, false), "{RULE}");
    log.end(10, own, EndCause::Closed {}, Source::Hook);
    goes_on(&mut log, 20, own, true);
    log.end(30, own, EndCause::Killed {}, Source::Hive);
    assert_eq!(of(&log, own), (true, false), "once more: {RULE}");

    let levels = [
        ("nothing", None, false),
        ("shadow", Some(Level::Shadow), false),
        ("advice", Some(Level::Advise), false),
        ("rule", Some(Level::Enforce), true),
    ];
    for (second, (what, level, is_chosen)) in (40..).step_by(10).zip(levels) {
        let ids = log.by_hand(second, what);
        log.begins(second, ids);
        if let Some(level) = level {
            let chosen = log.chosen(None, None, "model-one");
            log.decided(second, ids, chosen, level);
        }
        let said = of(&log, ids);
        assert_eq!(said, (false, is_chosen), "of the router, {what}: {RULE}");
        log.end(second + 1, ids, EndCause::Closed {}, Source::Hook);
        log.resumed(second + 2, ids, None);
        assert!(!of(&log, ids).0, "the person took it up, {what}: {RULE}");
    }

    // A generation that continues another one, and a launch that the log lost.
    let next = log.by_hand(90, "next");
    log.launched(90, next, own.2);
    assert!(!of(&log, next).0, "{RULE}");
    let lost = log.by_hand(100, "lost");
    let chosen = log.chosen(None, None, "model-one");
    log.decided(100, lost, chosen, Level::Enforce);
    assert_eq!(of(&log, lost), (false, true), "{RULE}");
    let (tree, _) = both(&log.texts);
    assert!(!tree.goes_on_in_hive(session_id(99)), "nobody started it");
    check_order_of_arrival(store, Tree::default, Tree::clone, &log.texts);
}
