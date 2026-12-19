//! The tests of the jobs that watch the sessions: `handoff`, `cache` and the keep-alive by
//! arithmetic.

use hive_core::clock::{Draw, SeededEntropy, SimulatedClock};
use hive_core::cost::Money;
use hive_core::event::{Data, Event, EventFields, EventId, Source, permission};
use hive_core::id::{ExternalId, NodeId, RANDOM_BYTES, TimerId};
use hive_core::time::Duration;
use hive_store::contract::{MemoryStore, Store as _, StoreId, Writer as _};
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::day::Zone;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::{Activity, Idle, State, StateAt};
use hive_testkit::golden::samples::Sample;
use hive_testkit::runner::bench;
use proptest::prelude::*;

use super::cache::{BEFORE_COLD_MS, Cache};
use super::handoff::{Handoff, IDLE_MS};
use super::keepalive::worth_another;
use super::*;
use crate::timers::plan::{Look, Step, Wish, look};
use crate::timers::record::{CancelWhy, Fired, Place, Record, Set, TimerOutcome};
use crate::timers::write::{self, Writing};

/// A length of time of whole milliseconds.
fn millis(millis: u64) -> Duration {
    Duration::from_millis(millis).expect("a length of time")
}

/// The time `after` past `at`.
fn plus(at: Timestamp, after: u64) -> Timestamp {
    at.checked_add(millis(after)).expect("a time")
}

/// The texts of the sample `cache` whose events are at or before `until`, in the order of the log.
fn cache_until(until: Timestamp) -> Vec<String> {
    Sample::Cache
        .read()
        .expect("the sample reads")
        .texts
        .into_iter()
        .filter(|text| {
            let event: serde_json::Value = serde_json::from_str(text).expect("an event is JSON");
            let at: Timestamp =
                serde_json::from_value(event["at"].clone()).expect("an event has its time");
            at <= until
        })
        .collect()
}

/// The time the sample `cache` starts.
fn start() -> Timestamp {
    "2030-01-09T10:00:00.000Z".parse().expect("a time")
}

/// What the daemon has seen of these texts through the projections that the watching jobs read,
/// and the book of the timers among them, rebuilt from a store in memory.
fn seen_of(texts: Vec<String>) -> Followers {
    let mut store = MemoryStore::new(StoreId::new(Draw::given(start(), [5; RANDOM_BYTES])));
    store.append(texts).expect("the store in memory appends");
    let mut seen = Followers::new();
    seen.add(Tree::default()).expect("one tree");
    seen.add(Activity::default()).expect("one activity");
    seen.add(Cost::new(bench::prices(Timestamp::MIN), Zone::utc()))
        .expect("one cost");
    seen.add(Book::new()).expect("one book");
    seen.rebuild(&store.reader())
        .expect("the store in memory reads");
    seen
}

/// The one session of the sample, where it stands, and the states it went through.
fn the_session(seen: &Followers) -> (Place, Vec<StateAt>) {
    let tree = seen.get::<Tree>().expect("the tree is followed");
    let activity = seen.get::<Activity>().expect("the activity is followed");
    let run = tree.runs()[0];
    let agent = tree.agents(run.id)[0];
    let session = tree.sessions(agent.agent.id)[0].id;
    let place = Place {
        run: Some(run.id),
        agent: Some(agent.agent.id),
        session: Some(session),
    };
    (place, tree.states(session, activity))
}

/// The job of a name, on under a text of `jobs.toml`.
fn on(text: &str, name: &str) -> (Jobs, JobName) {
    let (settings, unread) = Settings::of_home(Some(text));
    assert_eq!(unread, None, "{text}");
    let jobs = Jobs::of(&settings);
    let name: JobName = name.parse().expect("a name of a job");
    assert_eq!(jobs.names(), std::slice::from_ref(&name));
    (jobs, name)
}

/// What a job wants at a look.
fn wants_of(jobs: &Jobs, name: &JobName, book: &Book, seen: &Followers, now: Timestamp) -> Want {
    jobs.wants(book, seen, now)
        .into_iter()
        .find(|(job, _)| job == name)
        .map(|(_, want)| want)
        .expect("the job wants")
}

/// A book that holds a live timer of a job for a wish.
fn book_with(name: &JobName, wish: &Wish, timer: TimerId) -> Book {
    let mut book = Book::new();
    let set = Record::Set(Set {
        timer,
        job: name.clone(),
        key: wish.key.clone(),
        due: wish.due,
    });
    book.take(wish.due, wish.place, [3; 16], set);
    book
}

/// A timer id of the tests.
fn timer(n: u8) -> TimerId {
    TimerId::new(start(), [n; RANDOM_BYTES])
}

#[test]
fn worth_another_is_never_true_without_an_open_item() {
    let money = |micros| Money::from_micros(micros).expect("an amount");
    for (made, read, cold) in [(0, 1, 1_000_000), (0, 0, 1), (3, 10, 1_000_000)] {
        assert!(!worth_another(false, made, money(read), money(cold)));
        assert!(worth_another(true, made, money(read), money(cold)));
    }
    // A cold start that costs no more than the read of the resume saves nothing.
    assert!(!worth_another(true, 0, money(10), money(20)));
    assert!(!worth_another(true, 0, money(10), money(5)));
}

proptest! {
    #![proptest_config(hive_core::strategy::config())]

    #[test]
    fn the_pings_for_one_item_never_cost_more_than_the_cold_start_they_save(
        read in 1u64..1_000_000,
        cold in 0u64..100_000_000,
    ) {
        let (read_money, cold_money) = (
            Money::from_micros(read).expect("an amount"),
            Money::from_micros(cold).expect("an amount"),
        );
        // Count the pings one item gets: each is made only while it is worth another.
        let mut made: u32 = 0;
        while worth_another(true, made, read_money, cold_money) {
            made += 1;
            prop_assert!(u64::from(made) <= cold / read, "the pings never end");
        }
        let spent = u128::from(made) * u128::from(read);
        let saved = u128::from(cold).saturating_sub(u128::from(read));
        prop_assert!(made == 0 || spent < saved, "{made} pings of {read} against {cold}");
        // Once one is not worth it, no later one is.
        for later in made..made.saturating_add(3) {
            prop_assert!(!worth_another(true, later, read_money, cold_money));
        }
    }
}

#[test]
fn handoff_wants_a_timer_at_the_end_of_the_idle_time_after_the_last_turn() {
    // At three minutes the session has ended its first turn and waits for the person.
    let now = plus(start(), 180_000);
    let seen = seen_of(cache_until(now));
    let (place, states) = the_session(&seen);
    let idle = *states.last().expect("the session has a state");
    assert_eq!(idle.state, State::Idle(Idle::Person), "{states:?}");
    let key = Handoff::key(idle.since).expect("a key of a time");
    let (jobs, name) = on("[handoff]\non = true\n", handoff::NAME);
    let wish = Wish {
        place,
        key: Some(key.clone()),
        due: plus(idle.since, IDLE_MS),
    };
    let book = Book::new();
    assert_eq!(
        wants_of(&jobs, &name, &book, &seen, now),
        Want::These(vec![wish.clone()])
    );
    let steps = look(
        &book,
        &jobs.wants(&book, &seen, now),
        Look { now, opened: now },
    );
    assert!(
        steps.iter().any(
            |step| matches!(step, Step::Set { job, wish: set } if *job == name && *set == wish)
        ),
        "{steps:?}"
    );
    // The idle time of the settings.
    let (minute, _) = on("[handoff]\non = true\nidle = \"1m\"\n", handoff::NAME);
    let Want::These(wishes) = wants_of(&minute, &name, &book, &seen, now) else {
        panic!("the job wants these timers");
    };
    assert_eq!(wishes[0].due, plus(idle.since, 60_000));
    // When it fires, it asks the daemon for the handoff of its session.
    let mut jobs = jobs;
    let firing = Firing {
        timer: timer(1),
        job: name.clone(),
        place,
        key: Some(key.clone()),
        due: wish.due,
        late: None,
    };
    let session = place.session.expect("the place of a session");
    assert_eq!(
        jobs.run(&firing, &seen, wish.due),
        Run::Outside(Ask::Handoff(session))
    );
    // A timer that fired at the key is the handoff of that idle time: none is wanted again, even
    // where the idle time of the settings moves its due time.
    let mut fired = book_with(&name, &wish, timer(1));
    let record = Record::Fired(Fired {
        timer: timer(1),
        job: name.clone(),
        due: wish.due,
        began: wish.due,
        late: None,
        outcome: TimerOutcome::Idle,
    });
    fired.take(wish.due, place, [4; 16], record);
    assert_eq!(
        wants_of(&minute, &name, &fired, &seen, wish.due),
        Want::These(Vec::new())
    );
    assert_eq!(
        wants_of(&jobs, &name, &fired, &seen, wish.due),
        Want::These(Vec::new())
    );
}

#[test]
fn a_turn_that_comes_cancels_the_idle_timer_as_unwanted() {
    let all = seen_of(cache_until(plus(start(), 3_600_000)));
    let (place, states) = the_session(&all);
    // The first idle time, and the turn that the person's next prompt starts after it.
    let first = states
        .iter()
        .find(|step| matches!(step.state, State::Idle(_)))
        .copied()
        .expect("the session is idle after its first turn");
    let turn = states
        .iter()
        .find(|step| step.state == State::Running && step.since > first.since)
        .copied()
        .expect("a second turn comes");
    let (jobs, name) = on("[handoff]\non = true\n", handoff::NAME);
    let wish = Wish {
        place,
        key: Handoff::key(first.since),
        due: plus(first.since, IDLE_MS),
    };
    let book = book_with(&name, &wish, timer(1));
    let cancelled = |steps: &[Step]| {
        steps.iter().any(|step| {
            matches!(step, Step::Cancel { timer: t, job, why: CancelWhy::Unwanted }
                if *t == timer(1) && *job == name)
        })
    };
    // In the turn, the job wants no timer, and the look cancels the live one as unwanted.
    let running = seen_of(cache_until(turn.since));
    assert_eq!(
        wants_of(&jobs, &name, &book, &running, turn.since),
        Want::These(Vec::new())
    );
    let steps = look(
        &book,
        &jobs.wants(&book, &running, turn.since),
        Look {
            now: turn.since,
            opened: turn.since,
        },
    );
    assert!(cancelled(&steps), "{steps:?}");
    // Once that turn ended, the session is idle again under a key of its own: the timer of the
    // first idle time is cancelled, and one is set for the second.
    let last = *states.last().expect("the session has a state");
    assert!(matches!(last.state, State::Idle(_)), "{states:?}");
    assert_ne!(Handoff::key(last.since), wish.key);
    let now = last.since;
    let steps = look(
        &book,
        &jobs.wants(&book, &all, now),
        Look { now, opened: now },
    );
    assert!(cancelled(&steps), "{steps:?}");
    assert!(
        steps
            .iter()
            .any(|step| matches!(step, Step::Set { wish: set, .. }
            if set.key == Handoff::key(last.since) && set.due == plus(last.since, IDLE_MS))),
        "{steps:?}"
    );
    // A handoff that fired for the first idle time holds back that idle time alone: the second
    // is still set.
    let mut fired = book;
    let ran = Record::Fired(Fired {
        timer: timer(1),
        job: name.clone(),
        due: wish.due,
        began: wish.due,
        late: None,
        outcome: TimerOutcome::Ran,
    });
    fired.take(wish.due, wish.place, [4; 16], ran);
    let steps = look(
        &fired,
        &jobs.wants(&fired, &all, now),
        Look { now, opened: now },
    );
    assert!(
        steps
            .iter()
            .any(|step| matches!(step, Step::Set { wish: set, .. }
            if set.key == Handoff::key(last.since) && set.due == plus(last.since, IDLE_MS))),
        "{steps:?}"
    );
}

#[test]
fn cache_wants_a_timer_shortly_before_each_warm_cache_goes_cold() {
    let (jobs, name) = on("[cache]\non = true\nkeep_warm = true\n", cache::NAME);
    // At three minutes the cache is warm from the read of the second request.
    let now = plus(start(), 180_000);
    let seen = seen_of(cache_until(now));
    let (place, _) = the_session(&seen);
    let session = place.session.expect("the place of a session");
    let warm = seen
        .get::<Cost>()
        .and_then(|cost| cost.cache(session, now))
        .expect("the session has a cache");
    assert!(warm.warm);
    let wish = Wish {
        place,
        key: None,
        due: Cache::due(warm.cold_at),
    };
    assert_eq!(warm.cold_at.since(wish.due), Some(millis(BEFORE_COLD_MS)));
    let book = Book::new();
    assert_eq!(
        wants_of(&jobs, &name, &book, &seen, now),
        Want::These(vec![wish.clone()])
    );
    // Where the settings do not allow it to keep a cache warm, it wants no timer at all.
    for text in [
        "[cache]\non = true\n",
        "[cache]\non = true\nkeep_warm = false\n",
    ] {
        let (off, _) = on(text, cache::NAME);
        assert_eq!(
            wants_of(&off, &name, &book, &seen, now),
            Want::These(Vec::new())
        );
    }
    // Once it has gone cold, no timer is wanted, and the live one is cancelled as unwanted.
    let book = book_with(&name, &wish, timer(2));
    let later = plus(warm.cold_at, 1_000);
    let cold = seen_of(cache_until(later));
    assert_eq!(
        wants_of(&jobs, &name, &book, &cold, later),
        Want::These(Vec::new())
    );
    let steps = look(
        &book,
        &jobs.wants(&book, &cold, later),
        Look {
            now: later,
            opened: later,
        },
    );
    assert!(
        matches!(
            &steps[..],
            [Step::Cancel {
                why: CancelWhy::Unwanted,
                ..
            }]
        ),
        "{steps:?}"
    );
    // A cache written again later is warm until a time of its own: a timer at that time.
    let all = seen_of(cache_until(plus(start(), 3_600_000)));
    let last = all
        .get::<Cost>()
        .and_then(|cost| cost.cache(session, plus(start(), 3_600_000)))
        .expect("the session has a cache");
    assert!(last.cold_at > warm.cold_at);
    let before = Timestamp::from_unix_millis(last.cold_at.unix_millis() - 60_000).expect("a time");
    assert_eq!(
        wants_of(&jobs, &name, &Book::new(), &all, before),
        Want::These(vec![Wish {
            place,
            key: None,
            due: Cache::due(last.cold_at),
        }])
    );
}

/// The event of a permission that the session of a place asks for at `at`, in the turn of the
/// event `like` and at its node: an open needs-you item, so the session waits on the person.
fn asks_permission(place: Place, at: Timestamp, like: &str) -> String {
    let like: serde_json::Value = serde_json::from_str(like).expect("an event is JSON");
    let node: NodeId = serde_json::from_value(like["node"].clone()).expect("a node");
    let source: Source = serde_json::from_value(like["source"].clone()).expect("a source");
    let event = Event::new(EventFields {
        id: Draw::given(at, [9; RANDOM_BYTES]).id(EventId::new),
        at,
        node,
        source,
        run: place.run,
        agent: place.agent,
        session: place.session,
        turn: serde_json::from_value(like["turn"].clone()).expect("a turn"),
        actor: None,
        data: Data::PermissionRequested(permission::Requested {
            harness_id: None,
            tool: ExternalId::from_reported("Bash").expect("an id of the harness"),
            class: None,
        }),
    })
    .expect("an event of a permission");
    serde_json::to_string(&event).expect("an event is JSON")
}

/// The texts of `n` firings of the job `cache` at a place, each with the outcome `outcome`,
/// from `from` on, a second apart.
fn pings(
    name: &JobName,
    place: Place,
    from: Timestamp,
    (n, outcome): (u8, TimerOutcome),
) -> Vec<String> {
    let mut texts = Vec::new();
    for i in 0..n {
        let at = plus(from, 1_000 * u64::from(i));
        let writing = Writing {
            node: NodeId::new(start(), [8; RANDOM_BYTES]),
            at,
        };
        let wish = Wish {
            place,
            key: None,
            due: at,
        };
        let (clock, entropy) = (SimulatedClock::new(at), SeededEntropy::new(u64::from(i)));
        let (timer, set) = write::set(writing, name, &wish, &clock, &entropy).expect("a set");
        texts.push(set);
        let firing = Firing {
            timer,
            job: name.clone(),
            place,
            key: None,
            due: at,
            late: None,
        };
        let batch =
            write::firing(writing, &firing, at, (outcome, Vec::new()), None).expect("a firing");
        texts.extend(batch.texts);
    }
    texts
}

#[test]
fn cache_never_keeps_warm_where_the_settings_do_not_allow_it() {
    let now = plus(start(), 180_000);
    let texts = cache_until(now);
    let plain = seen_of(texts.clone());
    let (place, _) = the_session(&plain);
    let session = place.session.expect("the place of a session");
    let mut waiting = texts.clone();
    let like = texts
        .iter()
        .rev()
        .find(|text| text.contains("\"turn\":\""))
        .expect("an event of a turn")
        .clone();
    waiting.push(asks_permission(place, now, &like));
    let waits = seen_of(waiting.clone());
    let (_, states) = the_session(&waits);
    assert_eq!(
        states.last().map(|last| last.state),
        Some(State::Waiting),
        "{states:?}"
    );
    let fires = |name: &JobName| Firing {
        timer: timer(3),
        job: name.clone(),
        place,
        key: None,
        due: now,
        late: None,
    };
    let idle = Run::Done(Done::idle());
    // Where the settings do not allow it, no cache is kept warm, even of a session that waits.
    let (mut watch, name) = on("[cache]\non = true\n", cache::NAME);
    assert_eq!(watch.run(&fires(&name), &waits, now), idle);
    let (mut no, _) = on("[cache]\non = true\nkeep_warm = false\n", cache::NAME);
    assert_eq!(no.run(&fires(&name), &waits, now), idle);
    // Where they do, the cache of a session that waits on the person is kept warm.
    let (mut keep, _) = on("[cache]\non = true\nkeep_warm = true\n", cache::NAME);
    assert_eq!(
        keep.run(&fires(&name), &waits, now),
        Run::Outside(Ask::KeepWarm(session))
    );
    // A session that waits for nothing of the person's is not.
    assert_eq!(keep.run(&fires(&name), &plain, now), idle);
    // Nor once the pings for the wait would cost more than the cold start they save.
    let mut made = 1;
    while made < 64 {
        let mut texts = waiting.clone();
        texts.extend(pings(
            &name,
            place,
            plus(now, 1_000),
            (made, TimerOutcome::Ran),
        ));
        if keep.run(&fires(&name), &seen_of(texts), plus(now, 70_000)) == idle {
            break;
        }
        made += 1;
    }
    assert!(
        (2..64).contains(&made),
        "the pings for one wait end after {made}"
    );
    // Nor do the firings that did not keep it warm: as many that failed or did nothing as end
    // the pings above count for nothing.
    for outcome in [TimerOutcome::Failed, TimerOutcome::Idle] {
        let mut texts = waiting.clone();
        texts.extend(pings(&name, place, plus(now, 1_000), (made, outcome)));
        assert_eq!(
            keep.run(&fires(&name), &seen_of(texts), plus(now, 70_000)),
            Run::Outside(Ask::KeepWarm(session)),
            "{outcome:?}"
        );
    }
    // The pings before the wait count for nothing.
    let mut before = texts;
    before.extend(pings(
        &name,
        place,
        plus(start(), 1_000),
        (64, TimerOutcome::Ran),
    ));
    before.push(asks_permission(place, now, &like));
    let seen = seen_of(before);
    assert_eq!(
        keep.run(&fires(&name), &seen, now),
        Run::Outside(Ask::KeepWarm(session))
    );
}
