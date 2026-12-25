//! A step of the fold in its parts (`fold.rs`, What a step holds the hub for): the hub is free while
//! the step makes the rows of its groups and lets the groups go, what a step holds the hub for does
//! not grow with a session, and what comes while a step works changes no answer.

use core::num::NonZeroU64;
use std::sync::{Arc, Mutex, PoisonError, Weak, mpsc};
use std::thread;

use hive_api::contract::door::Token;
use hive_core::clock::Clock as _;
use hive_core::id::{RunId, SessionId};
use hive_store::contract::position::{Position, StoreId};
use hive_store::log::fold::{
    Folded, FoldedRead as _, FoldedWrite as _, Group, Key, Mark, MemoryFolds, Parted as _,
};
use hive_store::log::writer::{Log, Running};
use hive_store::sqlite::SqliteStore;
use serde_json::Value;
use uuid::Uuid;

use super::super::super::turn::{with_the_turn, with_the_turn_kept};
use super::super::super::{Hub, Request, Served, Waiting, lock, tree_of};
use super::super::{Joined, Place, Stepping, step_apart};
use super::before::{first_of, of_the_step};
use super::{
    Bench, DAY_MS, PORT, Replays, Stamp, WRITES, a_new_table, after, answered, appends, asked,
    ended, ended_in_the_writer, fold_all, folded, post, same, session_of_the_week, sessions_of,
    starts_of, targets, texts, tick, unfolds_not,
};
use crate::daemon::bytes::moved_by;
use crate::daemon::keep::QUEUE_OF_JOBS;
use crate::daemon::listen::tick_of_the_ends;
use crate::daemon::served::Writing;
use crate::daemon::stamp::STAMP;

/// The steps of the week whose one session has a prompt and an end: the cases `prompt`, `logout` and
/// `web-search`.
const PROMPTED: [u32; 3] = [0, 6, 24];

/// `count` events of the session and the turn of `text`, the start of a turn, at its time and with
/// ids of their own: requests of a model, calls of a tool and their ends in turn, each of which the
/// projections keep for as long as the session stands. None is later than the end of the session,
/// which it would take back.
fn busy(text: &str, count: usize) -> Vec<String> {
    let mut event: Value = serde_json::from_str(text).expect("an event");
    (0..count)
        .map(|n| {
            let (kind, data) = match n % 3 {
                0 => (
                    "model_request.completed",
                    serde_json::json!({
                        "harness_id": format!("request-{n}"),
                        "model": "fake-model",
                        "tokens": { "input": 10, "output": 5, "cache_read": 0, "cache_write": [] },
                        "billing": { "conditions": [], "uses": [] },
                    }),
                ),
                1 => (
                    "tool.called",
                    serde_json::json!({ "harness_id": format!("call-{n}"), "tool": "Bash", "class": null }),
                ),
                _ => (
                    "tool.finished",
                    serde_json::json!({ "harness_id": format!("call-{}", n - 1), "tool": "Bash", "outcome": "ok" }),
                ),
            };
            event["id"] = Value::String(format!("01b90000-0000-7000-8ffe-{n:012}"));
            event["kind"] = Value::String(kind.to_owned());
            event["version"] = Value::from(1);
            event["data"] = data;
            event.to_string()
        })
        .collect()
}

/// Closes the runs of `hub` that are due, and has its writer search the groups that ended past the
/// hold, so that the next step of the fold takes them.
fn searched(hub: &mut Hub<SqliteStore>) {
    if let Some(waiting) = hub.close_runs() {
        let kept = waiting.kept_now();
        hub.closed(kept);
    }
    let search = hub.find_ended().expect("no round stands");
    assert!(search.kept_now().0.is_ok(), "the search ends");
}

/// The first and the last part of a step hold the hub, and what they take of the heap and give back
/// to it is as much for a session ten times as long. The part between, which makes the rows of the
/// session and lets it go, grows with it, and holds no lock of the hub: a session of 80,256 events
/// held the hub for 0.3 s.
#[test]
fn what_a_step_holds_the_hub_for_does_not_grow_with_the_session() {
    let hooks = session_of_the_week();
    let mut moved = Vec::new();
    for count in [300, 3_000] {
        let mut bench = Bench::new("fold-apart", hooks[0].0.at);
        let mut hub = bench.hub(true);
        let running = (hub.hand_over(|store| Log::start(store, QUEUE_OF_JOBS)))
            .expect("the writer of the store starts");
        for (stamp, input) in &hooks {
            post(&bench, &mut hub, stamp, input);
        }
        let turn = first_of(&hub, "turn.started");
        hub.grow(busy(&turn, count))
            .expect("the log takes more events of the session");
        bench.clock.set(after(bench.clock.now(), 2 * DAY_MS));
        searched(&mut hub);
        let hub = Mutex::new(hub);
        let (mut held, mut apart, mut last) = (0, 0, 0);
        let waiting = with_the_turn_kept(
            &hub,
            |hub| {
                let (begun, bytes) = moved_by(|| hub.begin_step());
                held = bytes;
                begun
            },
            |step: Stepping| {
                let (stepped, bytes) = moved_by(|| step.run());
                apart = bytes;
                stepped
            },
            |hub, stepped| {
                let (waiting, bytes) = moved_by(|| hub.end_step(stepped));
                last = bytes;
                waiting
            },
        );
        let waiting = waiting.expect("the step hands the rows of the session");
        assert!(waiting.kept_now().0.is_ok(), "the rows are kept");
        let hub = hub.into_inner().expect("the hub");
        assert_eq!(folded(&hub), 1, "the session folded");
        moved.push((held + last, apart));
        drop(hub);
        bench.store = Some(running.stop().expect("the writer stops"));
    }
    let (short, long) = (moved[0], moved[1]);
    println!(
        "the bytes that a step moves under the hub and off it, at 300 events and at 3,000: {moved:?}"
    );
    // A count of the row of the session may have a digit more.
    assert!(
        long.0 <= short.0 + 256,
        "what the step does under the hub grows with the session, which every call on the hub waits for: {moved:?} bytes (under the hub, off it), Hub::begin_step and Hub::end_step in crates/hive/src/daemon/hub/fold.rs"
    );
    assert!(
        long.1 > 4 * short.1,
        "the bytes count the work on the session: {moved:?}"
    );
}

/// The tick of the daemon leaves the hub free while a step makes the rows of its groups and lets the
/// groups go, and keeps the projections from every job of the writer until the step ends.
#[test]
fn the_hub_is_free_while_the_tick_folds_a_group() {
    let hooks = session_of_the_week();
    let mut bench = Bench::new("fold-tick-apart", hooks[0].0.at);
    let mut hub = bench.hub(true);
    let running = (hub.hand_over(|store| Log::start(store, QUEUE_OF_JOBS)))
        .expect("the writer of the store starts");
    for (stamp, input) in &hooks {
        post(&bench, &mut hub, stamp, input);
    }
    bench.clock.set(after(bench.clock.now(), 2 * DAY_MS));
    let hub = Arc::new(Mutex::new(hub));
    let seen = Arc::new(Mutex::new(Vec::new()));
    comes(&hub, {
        let (hub, seen) = (Arc::downgrade(&hub), Arc::clone(&seen));
        move |place| {
            let hub = hub.upgrade().expect("the hub stands");
            let free = hub.try_lock().ok();
            let taken = (free.as_ref()).map(|hub| hub.projections_apart().try_lock().is_none());
            lock(&seen).push((place, taken));
        }
    });
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("a runtime of the test");
    let _ = runtime.block_on(tick_of_the_ends(&hub));
    drop(runtime);
    assert_eq!(
        *lock(&seen),
        [Place::Begun, Place::Made, Place::Gone].map(|place| (place, Some(true))),
        "the hub is free at each place of the one step, None where it is held, and the projections are the step's: tick_of_the_ends in crates/hive/src/daemon/listen.rs"
    );
    let hub = (Arc::into_inner(hub)
        .expect("the test holds the hub alone")
        .into_inner())
    .expect("the hub");
    assert_eq!(folded(&hub), 1, "the session folded");
    drop(hub);
    bench.store = Some(running.stop().expect("the writer stops"));
}

/// Where the writer runs on a thread of its own, the answer of a hook that comes an hour of the clock
/// or more after the last fold, as the first after a sleep of the machine, folds nothing under the
/// lock of the hub: the tick does, with the hub free.
#[test]
fn the_answer_of_a_hook_folds_nothing_where_the_writer_runs_apart() {
    let (hooks, others) = (of_the_step(PROMPTED[0]), of_the_step(PROMPTED[1]));
    let mut bench = Bench::new("fold-not-in-a-hook", hooks[0].0.at);
    let mut hub = bench.hub(true);
    let running = (hub.hand_over(|store| Log::start(store, QUEUE_OF_JOBS)))
        .expect("the writer of the store starts");
    for (stamp, input) in &hooks {
        post(&bench, &mut hub, stamp, input);
    }
    bench.clock.set(after(bench.clock.now(), 2 * 3_600_000));
    tick(&mut hub);
    for (stamp, input) in &others {
        let later = Stamp {
            at: after(stamp.at, 2 * DAY_MS),
            ..*stamp
        };
        post(&bench, &mut hub, &later, input);
    }
    assert!(
        others.len() > 2,
        "a hook hands a search, and a later one would fold"
    );
    assert_eq!(
        folded(&hub),
        0,
        "the answers of the hooks fold no group under the hub: Hub::catch_up_through in crates/hive/src/daemon/hub.rs"
    );
    tick(&mut hub);
    assert_eq!(folded(&hub), 1, "the tick folds the group that ended");
    drop(hub);
    bench.store = Some(running.stop().expect("the writer stops"));
}

/// Has the steps of the fold of `hub` do `between` at each place between their holds of the hub.
fn comes(hub: &Arc<Mutex<Hub<SqliteStore>>>, between: impl Fn(Place) + Send + Sync + 'static) {
    let mut hub = lock(hub);
    let fold = hub.fold.as_mut().expect("the hub folds");
    fold.between = Some(Arc::new(between));
}

/// What comes while a step of the fold works.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Comes {
    /// A late hook of the session that the step folds.
    OfTheGroup,
    /// A hook of a session that stands.
    OfAnother,
    /// A late hook of a session that folded before, whose job brings its group back.
    OfAFolded,
    /// A read of the list of the runs.
    ARead,
}

/// The kinds of what comes, in the order in which [`drawn`] gives each a turn.
const COMES: [Comes; 4] = [
    Comes::OfTheGroup,
    Comes::OfAnother,
    Comes::OfAFolded,
    Comes::ARead,
];

/// The places of a step, in their order.
const PLACES: [Place; 3] = [Place::Begun, Place::Made, Place::Gone];

/// What comes at each place of the step of the order `n`, and the place at which the daemon stops,
/// where it does, after which nothing comes. Each kind comes at each place within twelve orders, and
/// what comes beside it is drawn.
fn drawn(n: usize) -> (Vec<(Place, Comes)>, Option<Place>) {
    let mut state = 0x9e37_79b9_7f4a_7c15_u64.wrapping_mul(n as u64 + 1);
    let mut draw = |most: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        usize::try_from(state % most as u64).expect("a small number")
    };
    let sure = (PLACES[n % 3], COMES[n / 3 % 4]);
    let mut comes = Vec::new();
    for place in PLACES {
        for _ in 0..draw(3) {
            comes.push((place, COMES[draw(COMES.len())]));
        }
        if place == sure.0 {
            comes.insert(comes.len() - draw(comes.len() + 1), sure);
        }
    }
    comes.sort_by_key(|(place, _)| PLACES.iter().position(|one| one == place));
    // Every third order ends with a stop, at the place of what is sure to come or later.
    let stops = (n % 3 == 2 || n % 5 == 4).then(|| PLACES[n % 3..][draw(3 - n % 3)]);
    if let Some(stops) = stops {
        let last = PLACES.iter().position(|one| *one == stops);
        comes.retain(|(place, _)| PLACES.iter().position(|one| one == place) <= last);
    }
    (comes, stops)
}

/// The wait for the job of the hook `input` with the stamp `stamp`, handed to the writer of `hub` as the
/// socket hands it, with no projections.
fn waits_for(hub: &Mutex<Hub<SqliteStore>>, stamp: &Stamp, input: &str) -> Waiting {
    let host = format!("127.0.0.1:{PORT}");
    let bearer = format!("Bearer {}", Token::from_bytes([7; 32]).as_str());
    let text = stamp.text();
    let served = with_the_turn(
        hub,
        |_| false,
        |hub| {
            hub.serve(&Request {
                method: "POST",
                path: "/hooks/claude-code",
                query: "",
                headers: &[
                    ("Host", host.as_str()),
                    ("Authorization", bearer.as_str()),
                    (STAMP, text.as_str()),
                ],
                body: input.as_bytes(),
            })
        },
    );
    let Served::Waits(waiting) = served else {
        panic!("the hook waits for its job");
    };
    waiting
}

/// The hook `input` with the stamp `stamp`, handed as [`waits_for`] hands it, and its answer taken on a
/// thread of its own once the job is kept: the thread, and the channel that says that the job is kept.
fn handed(
    hub: &Arc<Mutex<Hub<SqliteStore>>>,
    stamp: &Stamp,
    input: &str,
) -> (thread::JoinHandle<()>, mpsc::Receiver<()>) {
    let waiting = waits_for(hub, stamp, input);
    let (told, keeps) = mpsc::channel();
    let hub = Arc::clone(hub);
    let answers = thread::spawn(move || {
        let kept = waiting.kept_now();
        let _ = told.send(());
        let answer = with_the_turn(&hub, |_| true, |hub| hub.answer_kept(kept));
        assert_eq!(answer.status, 200, "the hook is taken");
    });
    (answers, keeps)
}

/// The runs that the list of the runs gives, in the order of their ids.
fn runs_of(hub: &mut Hub<SqliteStore>) -> Vec<RunId> {
    let (status, page) = asked(hub, "GET", "/v1/runs?limit=1000", &[], b"");
    assert_eq!(status, 200, "{page}");
    let mut runs: Vec<RunId> = (page["items"]
        .as_array()
        .expect("the items of a page")
        .iter())
    .map(|item| serde_json::from_value(item["run"]["id"].clone()).expect("the id of a run"))
    .collect();
    runs.sort();
    runs
}

/// The late hook of the session of `hooks`, a prompt with an id of its own, as a prompt that came
/// before writes no event, with its stamp `n` milliseconds after the time of the clock.
fn late(bench: &Bench, hooks: &[(Stamp, String)], n: usize) -> (Stamp, String) {
    let (_, input) = (hooks.iter())
        .find(|(_, input)| input.contains("UserPromptSubmit"))
        .expect("the session has a prompt");
    let mut seed = [5; 16];
    seed[0] = u8::try_from(n).expect("a few hooks");
    let millis = i64::try_from(n).expect("a few hooks");
    let at = after(bench.clock.now(), millis);
    let mut input: Value = serde_json::from_str(input).expect("the input of a hook");
    input["prompt_id"] = format!("01b9f000-0000-4000-8000-{n:012}").into();
    (Stamp { at, seed }, input.to_string())
}

/// Holds the writer of `hub` with a job: the channel that lets it go on, and the one that says that the
/// jobs before this one ran.
fn stands(hub: &Mutex<Hub<SqliteStore>>) -> (mpsc::Sender<()>, mpsc::Receiver<()>) {
    let ((go, goes), (ran, runs)) = (mpsc::channel::<()>(), mpsc::channel());
    let holds = move |_: &mut dyn Writing| {
        let _ = ran.send(());
        let _ = goes.recv();
        Ok(())
    };
    let taken = lock(hub).write(Box::new(holds));
    assert!(taken.is_ok(), "the writer takes the job that waits");
    (go, runs)
}

/// A session that folded comes back by an event of before the fold, as one that the importer of its
/// transcript wrote, right after the writer wrote its rows and before it committed them. The rows that
/// waited go, and those of the store are not there yet. A hook of the session whose job comes
/// `behind` that of the rows then is filed under the run that stands, and starts neither a run nor an
/// agent, as one that comes later does. Where it `resumes` the session, the log says that too.
#[test]
fn a_session_that_came_back_before_its_rows_are_committed_is_not_started_again() {
    for (behind, resumes) in [(true, false), (false, false), (true, true)] {
        let (log, runs, _) = goes_on(false, behind, resumes);
        let (of_a_fold, its_runs, stands) = goes_on(true, behind, resumes);
        assert_eq!(its_runs, runs, "behind {behind}: the hook starts no run");
        assert_eq!(of_a_fold, log, "behind {behind}: the log");
        assert!(
            !stands,
            "behind {behind}: the writer's tree was taken again"
        );
    }
}

/// The word that a group came back stands from the first group on, whether its rows waited or stood in
/// the store, and over every call after it, until the writer's tree is taken again.
#[test]
fn the_word_of_a_group_that_came_back_stands_until_the_tree_is_taken_again() {
    let joined = Joined {
        store: Box::new(MemoryFolds::default()),
        held: Mutex::default(),
        known: Mutex::default(),
        read: Arc::default(),
    };
    let [one, two] = [1, 2].map(|n| {
        let run = format!("01b9f000-0000-7000-8000-{n:012}");
        serde_json::from_value::<RunId>(run.into()).expect("the id of a run")
    });
    let folded = Folded {
        group: Group::of(one),
        mark: Mark::of("a build", "", "UTC", &[], &[0; 32]),
        at: Position::new(StoreId::from_uuid(Uuid::from_u128(7)), NonZeroU64::MIN, 0),
        rows: Vec::new(),
    };
    (joined.held().rows.fold(&[folded])).expect("the rows wait");
    for back in [one, two] {
        joined.let_go(&[]);
        assert!(!joined.is_gone(), "no group came back");
        joined.let_go(&[back]);
        assert!(joined.is_gone(), "the group {back} came back");
        joined.let_go(&[]);
        assert!(joined.is_gone(), "the tree was not taken since");
        joined.taken_again();
    }
    assert!(!joined.is_gone(), "the tree is taken again");
}

/// The hook of a new worker waits for the writer while a step folds its session with another one, which an
/// event of before the fold brings back, so its rows go. The writer's tree still holds the session of the
/// hook, and the projections do not. The job of the hook takes the tree again from them, for the sake of
/// the other session, and has its own brought back with it: it starts the worker in the run that stands,
/// and no second run.
#[test]
fn a_hook_that_waits_while_its_session_folds_finds_it_in_the_tree_that_its_job_takes_again() {
    assert_eq!(starts_a_worker(true), starts_a_worker(false), "the log");
}

/// When a rebuild by a new price table is swapped in beside the job of the rows of a step.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Swapped {
    /// Not at all.
    Never,
    /// While the job waits for the writer.
    Waits,
    /// While the job runs, between the rows that it wrote and the writer's view that it catches up.
    Writes,
}

/// A rebuild by a new price table holds the session of a step whose rows wait for the writer, or are
/// written just then, and the job of the rows leaves it in the writer's view: the rounds that follow fold
/// it under the new mark, out of the projections and out of the writer's view. Without a rebuild the job
/// has the writer's view forget it.
#[test]
fn a_rebuild_beside_the_job_of_a_step_folds_its_groups_again() {
    for swapped in [Swapped::Never, Swapped::Waits, Swapped::Writes] {
        let hooks = of_the_step(0);
        let mut bench = Bench::new("fold-rebuilt-beside", hooks[0].0.at);
        let read = bench.store_reader();
        let mut hub = bench.hub_by(unfolds_not, read);
        let running = (hub.hand_over(|store| Log::start(store, QUEUE_OF_JOBS)))
            .expect("the writer of the store starts");
        for (stamp, input) in &hooks {
            post(&bench, &mut hub, stamp, input);
        }
        bench.clock.set(after(bench.clock.now(), 2 * DAY_MS));
        searched(&mut hub);
        let sessions = sessions_of(tree_of(&hub.projections())).len();
        assert!(sessions > 0, "a session stands");
        let (told, wrote) = mpsc::channel();
        let tells = move |_: &mut dyn Writing| {
            WRITES.set(Some(told));
            Ok(())
        };
        assert!(hub.write(Box::new(tells)).is_ok(), "the writer tells");
        let hub = Mutex::new(hub);
        let (go, ran) = stands(&hub);
        ran.recv().expect("the writer stands");
        let rows = step_apart(&hub).expect("the step folds the session");
        let mut hub = hub.into_inner().unwrap_or_else(PoisonError::into_inner);
        assert!(sessions_of(tree_of(&hub.projections())).is_empty());
        let viewed = Arc::clone(&hub.viewed);
        let mut view = None;
        if swapped == Swapped::Writes {
            view = Some(lock(&viewed));
            go.send(()).expect("the writer waits");
            (wrote.recv_timeout(core::time::Duration::from_secs(60))).expect("the job writes rows");
        }
        if swapped != Swapped::Never {
            hub.define(super::World::default(), Some(a_new_table()));
            let stand = sessions_of(tree_of(&hub.projections())).len();
            assert_eq!(stand, sessions, "the rebuild holds the session");
        }
        drop(view);
        if swapped != Swapped::Writes {
            go.send(()).expect("the writer waits");
        }
        assert!(rows.kept_now().0.is_ok(), "the job of the rows is kept");
        if swapped == Swapped::Never {
            let before = after(bench.clock.now(), -DAY_MS);
            assert_eq!(ended_in_the_writer(&hub, before), 0, "the job forgets it");
        }
        let now = after(bench.clock.now(), 2 * 3_600_000);
        bench.clock.set(now);
        fold_all(&mut hub);
        let before = after(now, -DAY_MS);
        let stand = (ended(&hub, before), ended_in_the_writer(&hub, before));
        drop(hub);
        bench.store = Some(running.stop().expect("the writer stops"));
        assert_eq!(
            stand,
            (0, 0),
            "groups that ended past the hold stand in the projections and in the writer's view: {swapped:?}"
        );
    }
}

/// A late hook of a session whose job comes right behind that of the rows of the session, in one commit,
/// while a rebuild by a new price table is swapped in: the writer's view forgot the session, the rows that
/// waited went, those of the store are not there yet, and nobody told the view of the rebuild. The hook is
/// filed under the run that stands, and the log starts neither that run nor its agent again.
#[test]
fn a_hook_beside_a_rebuild_finds_the_session_that_the_job_before_it_wrote() {
    let [whole, of_a_fold] = [false, true].map(meets_a_rebuild);
    let kinds = |log: &[String]| -> Vec<String> {
        let kind = |text: &String| {
            let event: Value = serde_json::from_str(text).expect("an event");
            event["kind"].to_string()
        };
        log.iter().map(kind).collect()
    };
    assert_eq!(
        kinds(&of_a_fold),
        kinds(&whole),
        "Joined::let_all_go in crates/hive/src/daemon/hub/fold.rs"
    );
    assert_eq!(of_a_fold, whole, "the log");
}

/// The log of a hub, one that `folds` or one that does not, once a hook met a rebuild (the test above).
fn meets_a_rebuild(folds: bool) -> Vec<String> {
    let hooks = of_the_step(0);
    let mut bench = Bench::new("fold-rebuilt-before-a-hook", hooks[0].0.at);
    let mut hub = bench.hub(folds);
    let running = (hub.hand_over(|store| Log::start(store, QUEUE_OF_JOBS)))
        .expect("the writer of the store starts");
    for (stamp, input) in &hooks {
        post(&bench, &mut hub, stamp, input);
    }
    bench.clock.set(after(bench.clock.now(), 2 * DAY_MS));
    if folds {
        searched(&mut hub);
    } else if let Some(waiting) = hub.close_runs() {
        let kept = waiting.kept_now();
        hub.closed(kept);
    }
    let hub = Arc::new(Mutex::new(hub));
    // The writer has the jobs from here on in one commit.
    let (go, _) = stands(&hub);
    let rows = step_apart(&hub);
    assert_eq!(rows.is_some(), folds, "the step folds the session");
    let (goes, ran) = stands(&hub);
    let (stamp, input) = late(&bench, &hooks, 1);
    let hook = waits_for(&hub, &stamp, &input);
    go.send(()).expect("the writer waits");
    ran.recv().expect("the job of the rows ran");
    let (tells, told) = mpsc::channel();
    let waits = Mutex::new(Some((goes, hook, tells)));
    let runs = move || {
        let (goes, hook, tells) = (lock(&waits).take()).expect("one rebuild comes");
        goes.send(()).expect("the writer waits");
        let _ = tells.send(hook.kept_now());
    };
    if folds {
        comes(&hub, move |place| {
            if place == Place::Rebuilt {
                runs();
            }
        });
        lock(&hub).define(super::World::default(), Some(a_new_table()));
    } else {
        lock(&hub).define(super::World::default(), Some(a_new_table()));
        runs();
    }
    let kept = told.try_recv().expect("the job of the hook ran");
    let answer = with_the_turn(&hub, |_| true, |hub| hub.answer_kept(kept));
    assert_eq!(answer.status, 200, "the hook is taken");
    if let Some(rows) = rows {
        assert!(rows.kept_now().0.is_ok(), "the rows are kept");
    }
    let log = texts(&lock(&hub));
    drop(hub);
    bench.store = Some(running.stop().expect("the writer stops"));
    log
}

/// The log of a hub, one that `folds` or one that does not, once a hook started a worker of its second
/// session (the test above).
fn starts_a_worker(folds: bool) -> Vec<String> {
    let (other, own) = (of_the_step(PROMPTED[0]), of_the_step(PROMPTED[1]));
    let mut bench = Bench::new("fold-behind-the-hook", other[0].0.at);
    let mut hub = bench.hub(folds);
    let running = (hub.hand_over(|store| Log::start(store, QUEUE_OF_JOBS)))
        .expect("the writer of the store starts");
    for (stamp, input) in other.iter().chain(&own) {
        post(&bench, &mut hub, stamp, input);
    }
    let event = request_of(&first_of(&hub, "turn.started"));
    bench.clock.set(after(bench.clock.now(), 2 * DAY_MS));
    if folds {
        searched(&mut hub);
    } else if let Some(waiting) = hub.close_runs() {
        let kept = waiting.kept_now();
        hub.closed(kept);
    }
    let hub = Mutex::new(hub);
    let imported = lock(&hub).write(appends(event));
    let imported = (imported.expect("the writer takes the event")).kept_now();

    let (go, ran) = stands(&hub);
    ran.recv().expect("the writer stands");
    let (stamp, prompt) = late(&bench, &own, 1);
    let mut input: Value = serde_json::from_str(&prompt).expect("the input of a hook");
    input["hook_event_name"] = "SubagentStart".into();
    input["agent_id"] = "a-late".into();
    input["agent_type"] = "Explore".into();
    let hook = waits_for(&hub, &stamp, &input.to_string());
    let rows = step_apart(&hub);
    assert_eq!(rows.is_some(), folds, "the step folds the sessions");
    let taken = with_the_turn(&hub, |_| true, |hub| hub.written(imported));
    assert!(taken.is_ok(), "the event of the importer is kept");
    if folds {
        let hub = lock(&hub);
        let stand = sessions_of(tree_of(&hub.projections())).len();
        assert_eq!(
            stand, 1,
            "the other session came back, and that of the hook did not"
        );
        let fold = hub.fold.as_ref().expect("the hub folds");
        assert!(fold.joined.is_gone(), "the word of it stands");
    }
    go.send(()).expect("the writer waits");
    let kept = hook.kept_now();
    let answer = with_the_turn(&hub, |_| true, |hub| hub.answer_kept(kept));
    assert_eq!(answer.status, 200, "the hook is taken");
    if let Some(rows) = rows {
        assert!(rows.kept_now().0.is_ok(), "the job of the rows ends");
    }

    let hub = hub.into_inner().unwrap_or_else(PoisonError::into_inner);
    let log = texts(&hub);
    assert!(
        log.iter().any(|text| text.contains("a-late")),
        "the hook starts its worker"
    );
    drop(hub);
    bench.store = Some(running.stop().expect("the writer stops"));
    log
}

/// A request of a model in the turn that `started` starts, at its time, as the importer of the transcript
/// writes it: an event of before the fold.
fn request_of(started: &str) -> String {
    let mut event: Value = serde_json::from_str(started).expect("an event");
    event["id"] = "01b90000-0000-7000-8ffb-000000000001".into();
    event["kind"] = "model_request.completed".into();
    event["version"] = 1.into();
    event["data"] = serde_json::json!({
        "harness_id": "r1",
        "model": "fake-model",
        "tokens": { "input": 2000, "output": 800, "cache_read": 0, "cache_write": [] },
        "billing": { "conditions": [], "uses": [] },
    });
    event.to_string()
}

/// The log and the runs of a hub, one that `folds` or one that does not, once its session came back
/// and went on with a hook (the test above), which is a start of the session where it `resumes`, and
/// whether the word that rows went stands after the job that takes the writer's tree again.
fn goes_on(folds: bool, behind: bool, resumes: bool) -> (Vec<String>, Vec<RunId>, bool) {
    let hooks = of_the_step(0);
    let mut bench = Bench::new("fold-before-the-commit", hooks[0].0.at);
    let mut hub = bench.hub(folds);
    let running = (hub.hand_over(|store| Log::start(store, QUEUE_OF_JOBS)))
        .expect("the writer of the store starts");
    for (stamp, input) in &hooks {
        post(&bench, &mut hub, stamp, input);
    }
    let event = request_of(&first_of(&hub, "turn.started"));
    bench.clock.set(after(bench.clock.now(), 2 * DAY_MS));
    if folds {
        searched(&mut hub);
    } else if let Some(waiting) = hub.close_runs() {
        let kept = waiting.kept_now();
        hub.closed(kept);
    }
    let hub = Mutex::new(hub);
    let imported = lock(&hub).write(appends(event));
    let imported = (imported.expect("the writer takes the event")).kept_now();

    // The writer has the jobs from here on in one commit.
    let (go, _) = stands(&hub);
    let rows = step_apart(&hub);
    assert_eq!(rows.is_some(), folds, "the step folds the session");
    let (goes, ran) = stands(&hub);
    let (stamp, mut input) = late(&bench, &hooks, 1);
    if resumes {
        let (_, start) = (hooks.iter())
            .find(|(_, input)| input.contains("SessionStart"))
            .expect("the session has a start");
        let mut start: Value = serde_json::from_str(start).expect("the input of a hook");
        start["source"] = "startup".into();
        input = start.to_string();
    }
    let first = behind.then(|| (waits_for(&hub, &stamp, &input), stands(&hub)));
    go.send(()).expect("the writer waits");
    ran.recv().expect("the job of the rows ran");
    let taken = with_the_turn(&hub, |_| true, |hub| hub.written(imported));
    assert!(taken.is_ok(), "the event of the importer is kept");
    let is_gone = || {
        lock(&hub)
            .fold
            .as_ref()
            .is_some_and(|fold| fold.joined.is_gone())
    };
    assert_eq!(is_gone(), folds, "the rows that waited went");
    goes.send(()).expect("the writer waits");
    let (hook, stands) = if let Some((hook, (on, ran))) = first {
        ran.recv().expect("the job of the hook ran");
        let stands = is_gone();
        on.send(()).expect("the writer waits");
        (hook, stands)
    } else {
        // Behind the job that removes the rows of the session that came back.
        let last = lock(&hub).write(Box::new(|_: &mut dyn Writing| Ok(())));
        let last = last.expect("the writer takes a job").kept_now();
        assert!(last.0.is_ok(), "the jobs before it are kept");
        let stands = is_gone();
        (waits_for(&hub, &stamp, &input), stands)
    };
    let kept = hook.kept_now();
    let answer = with_the_turn(&hub, |_| true, |hub| hub.answer_kept(kept));
    assert_eq!(answer.status, 200, "the hook is taken");
    if let Some(rows) = rows {
        assert!(rows.kept_now().0.is_ok(), "the rows are kept");
    }

    let mut hub = hub.into_inner().unwrap_or_else(PoisonError::into_inner);
    let (log, runs) = (texts(&hub), runs_of(&mut hub));
    drop(hub);
    bench.store = Some(running.stop().expect("the writer stops"));
    (log, runs, stands)
}

/// A body of telemetry names two sessions, of which one folded long ago. While it waits for the writer,
/// a step folds the other as well, so the writer's tree holds that one still, and the projections do
/// not. The job of the body brings the first back and takes the tree again from the projections. It has
/// the second brought back with it, and so starts no run a second time.
#[test]
fn a_session_that_folds_while_a_body_that_names_it_waits_is_not_started_again() {
    let (old, new) = (of_the_step(PROMPTED[0]), of_the_step(PROMPTED[1]));
    let mut bench = Bench::new("fold-behind-the-body", old[0].0.at);
    let mut hub = bench.hub(true);
    hub.receiving(Arc::new(Replays));
    for (stamp, input) in &old {
        post(&bench, &mut hub, stamp, input);
    }
    let first = first_of(&hub, "turn.started");
    bench.clock.set(after(bench.clock.now(), 2 * DAY_MS));
    tick(&mut hub);
    let folds = folded(&hub);
    assert!(folds > 0, "the first session folded");
    let running = (hub.hand_over(|store| Log::start(store, QUEUE_OF_JOBS)))
        .expect("the writer of the store starts");
    for (stamp, input) in &new {
        let stamp = Stamp {
            at: after(stamp.at, 5 * DAY_MS),
            seed: stamp.seed,
        };
        post(&bench, &mut hub, &stamp, input);
    }
    let second = (texts(&hub).into_iter().rev())
        .find(|text| text.contains("\"kind\":\"turn.started\""))
        .expect("a turn of the second session");
    assert_ne!(first, second, "the turns are of two sessions");
    bench.clock.set(after(bench.clock.now(), 2 * DAY_MS));
    searched(&mut hub);
    assert_eq!(folded(&hub), folds, "the second session stands");
    let (runs, starts) = (runs_of(&mut hub), starts_of(&texts(&hub)));
    let hub = Mutex::new(hub);

    let (go, ran) = stands(&hub);
    ran.recv().expect("the writer stands");
    let again: Vec<String> = [first, second]
        .iter()
        .enumerate()
        .map(|(n, text)| {
            let mut event: Value = serde_json::from_str(text).expect("an event");
            event["id"] = format!("01b90000-0000-7000-8ffa-{n:012}").into();
            event.to_string()
        })
        .collect();
    let telemetering = {
        let served = lock(&hub).telemetry(
            "POST",
            "claude-code",
            "logs",
            &Request {
                method: "POST",
                path: "/telemetry/claude-code/v1/logs",
                query: "",
                headers: &[("Content-Type", "application/json")],
                body: &[],
            },
        );
        let Served::Telemetry(telemetering) = served else {
            panic!("the hub takes the body");
        };
        telemetering
    };
    let body = (lock(&hub).telemetry_part(&telemetering, again.join("\n").into_bytes(), true))
        .expect("the writer takes the body");
    let rows = step_apart(&hub).expect("the step folds the second session");
    go.send(()).expect("the writer waits");
    let kept = body.kept_now();
    let answer = with_the_turn(&hub, |_| true, |hub| hub.answer_kept(kept));
    assert_eq!(answer.status, 200, "the body is taken");
    assert!(rows.kept_now().0.is_ok(), "the job of the rows ends");

    let mut hub = hub.into_inner().unwrap_or_else(PoisonError::into_inner);
    let log = texts(&hub);
    for n in 0..again.len() {
        let id = format!("01b90000-0000-7000-8ffa-{n:012}");
        assert!(log.iter().any(|text| text.contains(&id)), "the event {n}");
    }
    assert_eq!(starts_of(&log), starts, "no run is started again");
    assert_eq!(runs_of(&mut hub), runs, "the runs stand");
    drop(hub);
    bench.store = Some(running.stop().expect("the writer stops"));
}

/// What a step of the fold is played beside: the hub, its writer until the stop, and the threads that
/// wait for the turn at its projections.
struct Beside {
    hub: Weak<Mutex<Hub<SqliteStore>>>,
    running: Mutex<Option<Running>>,
    waits: Mutex<Vec<thread::JoinHandle<()>>>,
    /// The writer, where it stopped, on the thread that waits for its last job.
    stopped: Mutex<Option<thread::JoinHandle<SqliteStore>>>,
}

/// Whatever comes while a step of the fold works, in whatever order and at whichever place of the
/// step, and wherever a stop of the daemon cuts it, after which another starts over its store: the
/// log takes what a hub that never folded takes of the same hooks, every answer is the same, a read
/// that came meanwhile gives each run once, and no group stands both in memory and in the rows.
#[test]
fn what_comes_while_a_step_works_changes_no_answer() {
    for n in 0..24 {
        let (comes, stops) = drawn(n);
        let what = format!("order {n}: {comes:?}, a stop at {stops:?}");
        let sessions = PROMPTED.map(of_the_step);
        let first = sessions[0][0].0.at;
        let hours = |hours: i64| after(first, hours * 3_600_000);
        let (mut logs, mut answers, mut asks) = (Vec::new(), Vec::new(), Vec::new());
        for folds in [false, true] {
            let mut bench = Bench::new("fold-beside", first);
            let mut hub = bench.hub(folds);
            let running = (hub.hand_over(|store| Log::start(store, QUEUE_OF_JOBS)))
                .expect("the writer of the store starts");
            let mut held: Vec<Vec<SessionId>> = Vec::new();
            for (day, hooks) in sessions.iter().enumerate() {
                for (stamp, input) in hooks {
                    let shift = i64::try_from(day).expect("three sessions") * 12 * 3_600_000;
                    let later = Stamp {
                        at: after(stamp.at, shift),
                        ..*stamp
                    };
                    post(&bench, &mut hub, &later, input);
                }
                let all = sessions_of(tree_of(&hub.projections()));
                let before = held.concat();
                held.push(
                    all.into_iter()
                        .filter(|one| !before.contains(one))
                        .collect(),
                );
                bench.clock.set(hours(
                    12 * (i64::try_from(day).expect("three sessions") + 1) - 1,
                ));
                tick(&mut hub);
            }
            // The first session is folded, the second is past the hold, and the third stands.
            let runs = runs_of(&mut hub);
            bench.clock.set(hours(35));
            tick(&mut hub);
            bench.clock.set(hours(40));
            let hooks: Vec<(Comes, Stamp, String)> = (comes.iter().enumerate())
                .filter_map(|(n, (_, comes))| {
                    let of = match comes {
                        Comes::OfTheGroup => &sessions[1],
                        Comes::OfAnother => &sessions[2],
                        Comes::OfAFolded => &sessions[0],
                        Comes::ARead => return None,
                    };
                    let (stamp, input) = late(&bench, of, n);
                    Some((*comes, stamp, input))
                })
                .collect();
            let (mut hub, running) = if folds {
                assert_eq!(folded(&hub), 1, "{what}: the first session folded");
                searched(&mut hub);
                let hub = Arc::new(Mutex::new(hub));
                let beside = Arc::new(Beside {
                    hub: Arc::downgrade(&hub),
                    running: Mutex::new(Some(running)),
                    waits: Mutex::default(),
                    stopped: Mutex::default(),
                });
                self::comes(&hub, {
                    let (beside, comes, runs) = (Arc::clone(&beside), comes.clone(), runs.clone());
                    let hooks = Mutex::new((hooks.into_iter(), false));
                    move |place| play(&beside, (&comes, stops), &hooks, &runs, place)
                });
                if let Some(waiting) = step_apart(&hub) {
                    let kept = waiting.kept_now().0.is_ok();
                    assert!(kept || stops.is_some(), "{what}: the rows are kept");
                }
                for waits in core::mem::take(&mut *lock(&beside.waits)) {
                    waits.join().expect("what waited for the step ends");
                }
                let store = (lock(&beside.stopped).take())
                    .map(|stopped| stopped.join().expect("the writer stops"));
                let running = lock(&beside.running).take();
                lock(&hub).fold.as_mut().expect("the hub folds").between = None;
                let hub = (Arc::into_inner(hub)
                    .expect("the test holds the hub alone")
                    .into_inner())
                .expect("the hub");
                match store {
                    None => (hub, running),
                    Some(store) => {
                        drop(hub);
                        bench.store = Some(store);
                        let mut hub = bench.hub(true);
                        let running = (hub.hand_over(|store| Log::start(store, QUEUE_OF_JOBS)))
                            .expect("the writer of the store starts again");
                        (hub, Some(running))
                    }
                }
            } else {
                if let Some(waiting) = hub.close_runs() {
                    let kept = waiting.kept_now();
                    hub.closed(kept);
                }
                let hub = Arc::new(Mutex::new(hub));
                for (_, stamp, input) in &hooks {
                    (handed(&hub, stamp, input).0.join()).expect("the hook is answered");
                }
                let hub = (Arc::into_inner(hub)
                    .expect("the test holds the hub alone")
                    .into_inner())
                .expect("the hub");
                (hub, Some(running))
            };
            // The jobs that remove the rows of a group that came back stand before this one.
            tick(&mut hub);
            assert_eq!(runs_of(&mut hub), runs, "{what}: each run once");
            if folds {
                let fold = hub.fold.as_ref().expect("the hub folds");
                let followers = hub.projections();
                for sessions in &held {
                    let key = Key::Session(sessions[0]);
                    let rows = fold.joined.found(&key).expect("the rows read").len();
                    let stands = usize::from(tree_of(&followers).holds(&key));
                    assert_eq!(
                        rows + stands,
                        1,
                        "{what}: a group stands once, {rows} in the rows"
                    );
                }
            }
            if asks.is_empty() {
                asks = targets(&mut hub);
            }
            answers.push(answered(&mut hub, &asks));
            logs.push(texts(&hub));
            drop(hub);
            bench.store = running.map(|running| running.stop().expect("the writer stops"));
        }
        assert_eq!(logs[0], logs[1], "{what}: the log");
        same(&answers[1], &answers[0], &format!("{what}: every answer"));
    }
}

/// The hooks that are still to come, in their order, and whether one of a folded session came.
type Hooks = (std::vec::IntoIter<(Comes, Stamp, String)>, bool);

/// Plays what comes at `place` of a step: hands each hook to the writer and waits for its job where
/// no job before it waits for the step, asks for each read on a thread of its own, and stops the
/// writer where the daemon stops there.
fn play(
    beside: &Arc<Beside>,
    (comes, stops): (&[(Place, Comes)], Option<Place>),
    hooks: &Mutex<Hooks>,
    runs: &[RunId],
    place: Place,
) {
    let hub = beside.hub.upgrade().expect("the hub stands");
    let mut hooks = lock(hooks);
    for (_, comes) in comes.iter().filter(|(at, _)| *at == place) {
        if *comes == Comes::ARead {
            let (hub, runs) = (Arc::clone(&hub), runs.to_vec());
            lock(&beside.waits).push(thread::spawn(move || {
                let read = with_the_turn(&hub, |_| true, runs_of);
                assert_eq!(read, runs, "a read beside a step gives each run once");
            }));
            continue;
        }
        let (_, stamp, input) = hooks.0.next().expect("a hook for each that comes");
        let (answers, keeps) = handed(&hub, &stamp, &input);
        // The job of a hook of a folded session waits for the projections, and so for the step.
        hooks.1 |= *comes == Comes::OfAFolded;
        if !hooks.1 {
            keeps.recv().expect("the job is kept beside the step");
        }
        lock(&beside.waits).push(answers);
    }
    if stops == Some(place)
        && let Some(running) = lock(&beside.running).take()
    {
        *lock(&beside.stopped) = Some(thread::spawn(move || {
            running.stop().expect("the writer stops")
        }));
    }
}
