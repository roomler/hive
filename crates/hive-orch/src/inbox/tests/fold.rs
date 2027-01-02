//! The inbox under the fold (`docs/concepts/storage.md`, Retention): once a group folds, the inbox
//! forgets its items that no longer wait and what it holds of its sessions, keeps apart an item
//! that still waits with what its cause needs, and a restart over the log gives what was kept up.

use core::num::NonZeroUsize;
use std::collections::BTreeSet;

use hive_core::clock::{Clock as _, SimulatedClock};
use hive_core::id::{AgentId, RunId};
use hive_core::time::Duration;
use hive_store::contract::{Entry, Projection as _, Reader as _, Scope};
use hive_store::log::fold::{
    EVERY_MS, FoldedWrite, Folding, Group, Key, Mark, MemoryFolds, Parted as _,
};
use hive_store::log::follow::{Followers, Refolding, refolded_as_followed};
use hive_store::projections::tree::Tree;
use serde_json::{Value, json};

use super::*;

/// A day, in minutes.
const DAY: i64 = 24 * 60;

/// An event of the life of run `n`, with its agent and session where they are named.
fn life(
    minute: i64,
    tag: u8,
    n: u8,
    (agent, session): (bool, bool),
    kind: &str,
    data: Value,
) -> String {
    let actor = if kind == "run.started" {
        person()
    } else {
        Value::Null
    };
    json!({
        "id": event_id(minute, tag + n),
        "at": at(minute),
        "node": NodeId::new(at(0), random(1, 1)),
        "source": if kind == "session.started" { "hook" } else { "hive" },
        "run": RunId::new(at(0), random(2, n)),
        "agent": agent.then(|| AgentId::new(at(0), random(7, n))),
        "session": session.then(|| super::session(n)),
        "turn": null,
        "actor": actor,
        "kind": kind,
        "version": 1,
        "data": data,
    })
    .to_string()
}

/// The start of run `n`, its agent and its session.
pub(super) fn started(minute: i64, n: u8) -> Vec<String> {
    vec![
        life(
            minute,
            160,
            n,
            (false, false),
            "run.started",
            json!({"project": "019af463-8f9b-7006-8203-0a0b0c0d0e20", "name": "chores",
                "trigger": "person", "parent": null, "step": null, "loop": null, "shape": null,
                "ticket": null, "owner": PERSON}),
        ),
        life(
            minute,
            170,
            n,
            (true, false),
            "agent.started",
            json!({"parent": null, "step": null, "template": null, "name": "helper", "role": null,
                "hosting": "own_session", "brief": null, "worker": null}),
        ),
        life(
            minute,
            175,
            n,
            (true, true),
            "session.started",
            json!({"harness": "hive-fake", "workspace": "019af463-8f9b-7006-8203-0a0b0c0d0e21",
                "harness_id": null}),
        ),
    ]
}

/// The end of the session of run `n`, and a minute later of the run.
pub(super) fn ended(minute: i64, n: u8) -> Vec<String> {
    vec![
        session_ended(minute, n),
        life(
            minute + 1,
            180,
            n,
            (false, false),
            "run.ended",
            json!({"outcome": "met"}),
        ),
    ]
}

/// An event of the person or of Hive about item `n`, at a place.
fn closing(minute: i64, n: u8, place: At, kind: &str, data: Value) -> String {
    let (tag, actor) = match kind {
        "needs_you.answered" => (100, person()),
        _ => (200, Value::Null),
    };
    text(event_id(minute, tag + n), minute, place, actor, kind, data)
}

/// The answer of the person to item `n`, at a place.
pub(super) fn answered_at(minute: i64, n: u8, place: At) -> String {
    closing(
        minute,
        n,
        place,
        "needs_you.answered",
        json!({"item": item(n), "choice": 0, "text": null}),
    )
}

/// The log in the stages at whose ends the test looks: the runs 1 to 3 end on the first day and
/// run 4 stands. Run 1 closes its permission; run 2 leaves a question and run 3 a failure that
/// wait as their groups fold; an item of the installation waits. Each answer and withdrawal is
/// written at the place of the raise of its item, as Hive writes it. The question is withdrawn
/// later at its session, and the failure is answered by the person at its session: each brings
/// its group back, to fold again at once with nothing that waits.
fn stages() -> (Vec<Vec<String>>, EventId) {
    let request = request_id(3, 1, 1, Some("a1"));
    let mut first = Vec::new();
    for n in 1..=4 {
        first.extend(started(1, n));
    }
    first.extend([
        turn_started(2, (1, 1)),
        called(3, 1, (1, 1), Some("a1"), "Bash"),
        requested(3, 1, (1, 1), Some("a1"), "Bash"),
        raised(
            4,
            1,
            At::Turn(1, 1),
            json!({"kind": "permission", "request": request}),
            None,
        ),
        raised(5, 2, At::Session(2), question(), None),
        decided(5, 1, (1, 1), Some("a1"), "allow"),
        closing(
            6,
            1,
            At::Turn(1, 1),
            "needs_you.withdrawn",
            json!({"item": item(1), "cause": decided_id(5, 1, 1, Some("a1"))}),
        ),
        raised(
            6,
            3,
            At::Session(3),
            json!({"kind": "failure", "cause": {"kind": "crashed"}}),
            None,
        ),
        turn_ended(7, (1, 1)),
        raised(8, 4, At::Session(4), question(), None),
        answered_at(9, 4, At::Session(4)),
        raised(12, 5, At::Installation, question(), None),
    ]);
    first.extend(ended(10, 1));
    first.extend(ended(20, 2));
    first.extend(ended(30, 3));
    // The second day: run 4 works, and the clock passes the hold of the runs that ended.
    let second = vec![turn_started(2 * DAY, (4, 2))];
    // The question is withdrawn at the time of the end of its session, as the daemon writes it,
    // at its session; run 4 works on the third day.
    let third = vec![
        text(
            event_id(20, 202),
            20,
            At::Session(2),
            Value::Null,
            "needs_you.withdrawn",
            json!({"item": item(2), "cause": event_id(20, 222)}),
        ),
        turn_started(3 * DAY, (4, 3)),
    ];
    // The person answers the failure at its session, and the clock passes another hold.
    let fourth = vec![
        answered_at(4 * DAY, 3, At::Session(3)),
        turn_started(5 * DAY, (4, 4)),
    ];
    (vec![first, second, third, fourth], request)
}

/// The fold of the test: a hold of a day, and the rows of no family besides the keys.
fn folding() -> Folding {
    Folding::new(
        Duration::from_millis(24 * 3_600_000).unwrap(),
        Duration::from_millis(EVERY_MS).unwrap(),
    )
}

fn mark() -> Mark {
    Mark::of("build-1", "prices", "utc", &[], &[0; 32])
}

fn followers() -> Followers {
    let mut followers = Followers::new();
    followers.add_parted(Tree::default()).expect("one tree");
    followers.add_parted(Inbox::new()).expect("one inbox");
    followers
}

/// The ids of the items that the inbox holds, and of those that wait.
fn held(inbox: &Inbox) -> (Vec<NeedsYouId>, Vec<NeedsYouId>) {
    let ids = |entries: Vec<super::super::item::Entry>| {
        let mut ids: Vec<NeedsYouId> = entries.iter().map(|entry| entry.raised.id).collect();
        ids.sort_unstable();
        ids
    };
    (ids(inbox.entries()), ids(inbox.waiting()))
}

fn sorted(mut ids: Vec<NeedsYouId>) -> Vec<NeedsYouId> {
    ids.sort_unstable();
    ids
}

/// After each fold the inbox holds what waits and what belongs to a group that stands, and no
/// more: the closed permission of a folded run goes with its request, and the question and the
/// failure that wait stay, with the end of their sessions, until they close. A number never moves.
/// A restart over the log gives the projections and the rows that were kept up.
#[test]
fn the_fold_forgets_what_no_longer_waits_and_keeps_what_waits() {
    let (mut stages, request) = stages();
    // The person confirmed the standing rules, at the installation and so in no group.
    let confirmed = text(
        event_id(0, 199),
        0,
        At::Installation,
        person(),
        "needs_you.rules_confirmed",
        json!({"rules": BODY}),
    );
    stages[0].insert(0, confirmed);
    let whole: Vec<String> = stages.concat();
    let numbers: Vec<_> = (1..=5).map(|n| inbox_of(&whole).number(item(n))).collect();

    let mut log = store();
    let reader = log.reader();
    let (mut followed, mut rows, mut fold) = (followers(), MemoryFolds::default(), folding());
    let clock = SimulatedClock::new(at(0));
    let mut seen = Vec::new();
    for stage in &stages {
        log.append(stage.clone())
            .expect("the store takes the stage");
        let latest = stage
            .iter()
            .map(|text| serde_json::from_str::<Value>(text).unwrap()["at"].clone())
            .map(|at| serde_json::from_value::<Timestamp>(at).unwrap())
            .max()
            .unwrap();
        if latest > clock.now() {
            clock.set(latest);
        }
        let caught = followed
            .catch_up_folded(&reader, &rows)
            .expect("the catch-up reads");
        rows.unfold(&caught.back)
            .expect("the rows of a group back go");
        let folds = followed
            .fold(&clock, &mut fold, &mark(), &reader, &mut rows, |_, _| {
                Ok(Vec::new())
            })
            .expect("the fold reads");
        assert!(folds.failed.is_empty());
        let inbox = followed.get::<Inbox>().expect("the inbox is followed");
        let given = inbox.confirmed(NodeId::new(at(0), random(1, 1)));
        assert_eq!(
            given.map(|given| given.event),
            Some(event_id(0, 199)),
            "the end of a fold forgets what the person confirmed"
        );
        for (n, number) in (1..=5).zip(&numbers) {
            if inbox.entry(item(n)).is_some() {
                assert_eq!(
                    inbox.number(item(n)),
                    *number,
                    "the number of item {n} never moves"
                );
            }
        }
        seen.push((held(inbox), folds.folded.len()));
        if seen.len() == 2 {
            // Runs 1 to 3 folded: the request of run 1 and its session went with item 1; the
            // sessions of the items that wait stay apart, with their ends, and are not held for
            // a group that stands.
            assert_eq!(
                inbox.request(request),
                None,
                "the request of a folded run goes"
            );
            assert_eq!(inbox.session_ended(session(1), at(5 * DAY)), None);
            assert!(
                inbox.session_ended(session(2), at(5 * DAY)).is_some(),
                "a cause stays with its item"
            );
            assert!(!followed.holds(&Key::Session(session(1))));
            assert!(!followed.holds(&Key::Session(session(2))));
            assert!(followed.holds(&Key::Session(session(4))));
        }
    }
    let after = |n: &[u8]| sorted(n.iter().map(|n| item(*n)).collect());
    assert_eq!(seen[0], ((after(&[1, 2, 3, 4, 5]), after(&[2, 3, 5])), 0));
    assert_eq!(
        seen[1],
        ((after(&[2, 3, 4, 5]), after(&[2, 3, 5])), 3),
        "{seen:?}"
    );
    assert_eq!(
        seen[2],
        ((after(&[3, 4, 5]), after(&[3, 5])), 1),
        "the withdrawal brings the group of the question back, and it folds again"
    );
    assert_eq!(
        seen[3].0,
        (after(&[4, 5]), after(&[5])),
        "what closed has gone once its group folded"
    );
    let inbox = followed.get::<Inbox>().unwrap();
    assert_eq!(inbox.session_ended(session(2), at(5 * DAY)), None);
    assert_eq!(inbox.session_ended(session(3), at(5 * DAY)), None);

    // A restart over the log, in batches of one and of more, gives the same projections and rows.
    restarts(&whole);
}

/// A restart over the log, in batches of one and of more, gives the projections and the rows
/// that were kept up.
fn restarts(whole: &[String]) {
    for batch in [1, 3, 64] {
        let refolding = Refolding {
            folding: folding(),
            mark: mark(),
            families: &[],
            answers: &|_, _| Ok(Vec::new()),
        };
        let mut again = store();
        let rows: [&mut dyn FoldedWrite; 2] =
            [&mut MemoryFolds::default(), &mut MemoryFolds::default()];
        let batch = NonZeroUsize::new(batch).unwrap();
        if let Err(unequal) =
            refolded_as_followed(&mut again, rows, followers, whole, batch, &refolding)
        {
            panic!("batches of {batch}: {unequal}");
        }
    }
}

/// Follows the stages with the fold, a fold after each stage at the time of its latest event.
fn follow(stages: &[Vec<String>]) -> Followers {
    let mut log = store();
    let reader = log.reader();
    let (mut followed, mut rows, mut fold) = (followers(), MemoryFolds::default(), folding());
    let clock = SimulatedClock::new(at(0));
    for stage in stages {
        log.append(stage.clone())
            .expect("the store takes the stage");
        let latest = stage
            .iter()
            .map(|text| serde_json::from_str::<Value>(text).unwrap()["at"].clone())
            .map(|at| serde_json::from_value::<Timestamp>(at).unwrap())
            .max()
            .unwrap();
        if latest > clock.now() {
            clock.set(latest);
        }
        let caught = followed
            .catch_up_folded(&reader, &rows)
            .expect("the catch-up reads");
        rows.unfold(&caught.back)
            .expect("the rows of a group back go");
        let folds = followed
            .fold(&clock, &mut fold, &mark(), &reader, &mut rows, |_, _| {
                Ok(Vec::new())
            })
            .expect("the fold reads");
        assert!(folds.failed.is_empty());
    }
    followed
}

/// What a worker of a folded run asked, its end and that the session went on go with the run.
#[test]
fn the_fold_forgets_the_ends_of_the_workers_of_a_run() {
    let (without, _) = stages();
    let mut with = without.clone();
    with[0].extend([
        ends::of_worker(&requested(4, 9, (1, 1), Some("a9"), "Bash"), 1, "w1"),
        ends::finished(5, 1, "w1"),
        ends::resumed(6, 1),
    ]);
    let inbox = |stages: &[Vec<String>]| {
        let followed = follow(stages);
        followed.get::<Inbox>().expect("the inbox").clone()
    };
    assert_ne!(
        inbox(&with[..1]),
        inbox(&without[..1]),
        "it holds them till the fold"
    );
    assert_eq!(inbox(&with), inbox(&without));
    restarts(&with.concat());
}

/// A late event at the session of the failure brings its group back after the failure was
/// answered and forgotten: the failure comes back answered and does not wait again, whether the
/// person answered it at its session, as Hive writes it, or at the installation, which names no
/// group, so that the fold keeps the answer as it forgets the item.
#[test]
fn a_group_that_comes_back_does_not_ask_again_what_was_answered() {
    for place in [At::Session(3), At::Installation] {
        let (mut stages, _) = stages();
        stages[3][0] = answered_at(4 * DAY, 3, place);
        stages.push(vec![turn_started(6 * DAY, (3, 6))]);
        let whole: Vec<String> = stages.concat();
        let followed = follow(&stages);
        let inbox = followed.get::<Inbox>().expect("the inbox is followed");
        let waiting: Vec<NeedsYouId> = inbox
            .waiting()
            .iter()
            .map(|entry| entry.raised.id)
            .collect();
        assert_eq!(
            waiting,
            vec![item(5)],
            "only the item of the installation waits"
        );
        assert_eq!(
            inbox.entry(item(3)).map(|entry| entry.state()),
            inbox_of(&whole).entry(item(3)).map(|entry| entry.state()),
            "the failure stands as the whole log says"
        );
        restarts(&whole);
    }
}

/// Takes the events of these texts as they come after what the inbox holds.
fn takes(inbox: &mut Inbox, texts: &[String]) {
    let mut store = store();
    for text in texts {
        store
            .append(vec![text.clone()])
            .expect("the store takes the text");
    }
    let most = NonZeroUsize::new(100).expect("more than none");
    let page = store.reader().read(&Scope::All, None, most);
    let page = page.expect("the store is read");
    for event in page.entries.iter().filter_map(Entry::event) {
        inbox.apply(event);
    }
}

/// The index of the items about a limit follows a fold and a group that comes back: an item that went stands in
/// it once, by the raise that is left or by the one that comes again, and never by one that went with its group.
#[test]
fn the_items_about_a_limit_follow_the_fold() {
    let limit = || json!({"kind": "limit", "used_up": null, "move_to": null, "window": null});
    let raise = |minute, n, place| raised(minute, n, place, limit(), None);
    let log = [
        raise(1, 1, At::Session(1)),
        raise(2, 2, At::Session(1)),
        raise(3, 2, At::Installation),
        raise(4, 3, At::Session(2)),
        raise(5, 4, At::Installation),
        answered_at(6, 1, At::Session(1)),
        answered_at(7, 3, At::Session(2)),
    ];
    let limits = |inbox: &Inbox| {
        let limits = inbox.limits();
        let ids = limits.iter().map(|entry| entry.raised.id);
        ids.collect::<Vec<_>>()
    };
    let mut inbox = inbox_of(&log);
    assert_eq!(limits(&inbox), [1, 2, 3, 4].map(item));
    let mut group = Group::of(RunId::new(at(0), random(2, 1)));
    group.sessions = [session(1), session(2)].into();
    inbox.forget(&group);
    inbox.folded();
    assert_eq!(limits(&inbox), [2, 4].map(item), "those that wait stay");
    // The items that went are raised again, each at a later time than before.
    takes(
        &mut inbox,
        &[raise(8, 1, At::Installation), raise(9, 3, At::Installation)],
    );
    assert_eq!(limits(&inbox), [2, 4, 1, 3].map(item));

    // The group of a raise comes back, so that the raise goes until it is taken again.
    let mut inbox = inbox_of(&log);
    assert!(inbox.step_back(&group, &BTreeSet::new()));
    assert_eq!(limits(&inbox), [2, 4].map(item), "by what is left of each");
    takes(&mut inbox, &log);
    assert_eq!(limits(&inbox), [1, 2, 3, 4].map(item));
}

/// What was found of a secret goes with the item about it, which the person closed, while another item
/// keeps its session apart. The session that comes back brings both, so nothing is raised again.
#[test]
fn a_secret_whose_item_was_closed_raises_none_as_its_session_folds_and_comes_back() {
    let db = exposed::handle(exposed::HANDLE);
    let id = super::super::exposed::item(session(3), &db).unwrap();
    let (mut stages, _) = stages();
    stages[0].extend([
        exposed::in_a_result(3, 31, 3, &db),
        exposed::in_a_result(4, 32, 3, &db),
        exposed::raised_for(4, 33, 3, &db),
        closing(
            5,
            34,
            At::Session(3),
            "needs_you.withdrawn",
            json!({"item": id, "cause": event_id(4, 32)}),
        ),
    ]);
    let kept = follow(&stages[..2]);
    let kept = kept.get::<Inbox>().expect("the inbox is followed");
    assert!(kept.entry(item(3)).is_some(), "the failure waits still");
    assert!(kept.entry(id).is_none(), "the closed item is forgotten");
    assert_eq!(kept.exposed(), []);
    let left = format!("{kept:?}");
    assert!(!left.contains(exposed::HANDLE), "what was found is kept");
    stages.push(vec![turn_started(6 * DAY, (3, 6))]);
    let back = follow(&stages);
    let back = back.get::<Inbox>().expect("the inbox is followed");
    assert_eq!(back.exposed(), []);
    let entry = back.entry(id).expect("it came back");
    assert_eq!((entry.found, entry.state().waits()), (2, false));
    restarts(&stages.concat());
}

/// A permission item raised at the installation about a request of a session keeps that session
/// apart as its group folds, with the request and the end of the session, while it waits.
#[test]
fn an_item_raised_elsewhere_keeps_the_session_of_its_request() {
    let (mut stages, _) = stages();
    let request = request_id(4, 2, 2, None);
    stages[0].extend([
        requested(4, 2, (2, 1), None, "Bash"),
        raised(
            5,
            6,
            At::Installation,
            json!({"kind": "permission", "request": request}),
            None,
        ),
    ]);
    let whole: Vec<String> = stages.concat();
    let followed = follow(&stages);
    let inbox = followed.get::<Inbox>().expect("the inbox is followed");
    assert!(inbox.request(request).is_some(), "the request stays");
    assert_eq!(inbox.outcome(request), Outcome::Undecided);
    assert!(inbox.session_ended(session(2), at(5 * DAY)).is_some());
    assert!(!followed.holds(&Key::Session(session(2))));
    restarts(&whole);
}

/// An answer at the installation to an item that the fold already forgot, which Hive's writers do
/// not make, leaves an entry that no read shows; a restart over the log gives the same.
#[test]
fn an_answer_to_an_item_already_forgotten_holds_a_restart() {
    let (mut stages, _) = stages();
    stages[3].push(answered(4 * DAY + 1, 1, person(), 0));
    let whole: Vec<String> = stages.concat();
    let followed = follow(&stages);
    let inbox = followed.get::<Inbox>().expect("the inbox is followed");
    assert_eq!(inbox.entry(item(1)), None, "no read shows it");
    restarts(&whole);
}
