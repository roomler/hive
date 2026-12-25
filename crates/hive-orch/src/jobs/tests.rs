//! The tests of the jobs and their settings.

use hive_analyse::findings::analysed::Analysed;
use hive_analyse::findings::write;
use hive_core::clock::Draw;
use hive_core::event::{Data, Event, EventFields, EventId, Source, turn};
use hive_core::id::{AgentId, NodeId, RANDOM_BYTES, RunId, SessionId, TurnId};
use hive_core::spine::TurnEndCause;
use hive_core::time::Duration;
use hive_store::contract::{MemoryStore, Store as _, StoreId, Writer as _};
use hive_store::projections::tree::Tree;
use hive_testkit::golden::samples::Sample;

use super::retention::{Retention, Turns};
use super::settings::length;
use super::*;
use crate::timers::plan::{Look, Step, Wish, look};
use crate::timers::record::{Place, Record, Set, TimerId, TimerOutcome};
use crate::timers::when::When;

/// The instant `millis` after the start of every test.
fn at(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_765_000_000_000 + millis).unwrap()
}

/// The length of `millis` milliseconds.
fn millis(millis: u64) -> Duration {
    Duration::from_millis(millis).unwrap()
}

/// The job `limits`.
fn limits() -> JobName {
    "limits".parse().unwrap()
}

/// A firing of a timer of `limits`, due at 0.
fn firing() -> Firing {
    Firing {
        timer: TimerId::new(at(0), [1; RANDOM_BYTES]),
        job: limits(),
        place: Place::default(),
        key: None,
        due: at(0),
        late: None,
    }
}

/// A home without `jobs.toml` runs no job: every job is off, and a timer of one that a home held
/// before is cancelled and never fires.
#[test]
fn a_home_without_jobs_toml_runs_no_job() {
    let (settings, unread) = Settings::of_home(None);
    assert_eq!((&settings, unread), (&Settings::default(), None));
    let jobs = Jobs::of(&settings);
    assert_eq!(jobs.names(), []);
    let seen = Followers::new();
    let mut book = Book::new();
    let wants = jobs.wants(&book, &seen, at(0));
    let off = |name: &str| (name.parse::<JobName>().unwrap(), Want::Off);
    assert_eq!(
        wants,
        [
            off("limits"),
            off("retention"),
            off("analysis"),
            off("cache"),
            off("handoff"),
            off("proposals")
        ]
    );
    let set = Record::Set(Set {
        timer: firing().timer,
        job: limits(),
        key: None,
        due: at(0),
    });
    book.take(at(0), Place::default(), [1; 16], set);
    let look_now = Look {
        now: at(1_000),
        opened: at(0),
    };
    let steps = look(&book, &jobs.wants(&book, &seen, at(1_000)), look_now);
    assert!(matches!(&steps[..], [Step::Cancel { .. }]), "{steps:?}");
}

/// A file that does not read keeps every job off, the settings that read in it too, and says why
/// in words that name the file.
#[test]
fn a_file_that_does_not_read_keeps_every_job_off_and_says_why() {
    let on = "[limits]\non = true\n";
    let texts = [
        format!("{on}limits = 3\n"),
        format!("{on}fast = true\n"),
        format!("zone = \"Nowhere/Land\"\n{on}"),
        format!("{on}every = \"5x\"\n"),
        format!("{on}[retention]\nat = \"25:00\"\n"),
        format!("{on}[handoff]\nidle = \"0m\"\n"),
        format!("{on}[proposals]\nevery = \"0m\"\n"),
    ];
    for text in &texts {
        let (settings, unread) = Settings::of_home(Some(text));
        assert_eq!(settings, Settings::default(), "{text}");
        let why = unread.unwrap_or_else(|| panic!("{text} reads"));
        assert!(why.to_string().starts_with("jobs.toml "), "{why}");
        assert_eq!(Jobs::of(&settings).names(), []);
    }
    let (settings, unread) = Settings::of_home(Some(on));
    assert_eq!(unread, None);
    assert_eq!(Jobs::of(&settings).names(), [limits()]);
}

/// A length of time is a whole number above 0 with its unit, so that a test may ask for a second.
#[test]
fn a_length_of_time_reads_with_its_unit() {
    assert_eq!(length("1s"), Ok(millis(1_000)));
    assert_eq!(length("30s"), Ok(millis(30_000)));
    assert_eq!(length("5m"), Ok(millis(300_000)));
    assert_eq!(length("1h"), Ok(millis(3_600_000)));
    for wrong in ["", "s", "5", "0m", "5 m", "-1s", "+1s", "1d", "1.5h", "５m"] {
        assert!(length(wrong).is_err(), "{wrong:?}");
    }
}

/// `limits` wants a timer at its interval, asks the daemon to read the limits when it fires, and
/// is idle while the seam of the limits has not joined.
#[test]
fn limits_asks_at_its_interval_and_is_idle_until_its_seam_joins() {
    let seen = Followers::new();
    let book = Book::new();
    let (settings, _) = Settings::of_home(Some("[limits]\non = true\nevery = \"30s\"\n"));
    let mut jobs = Jobs::of(&settings);
    assert_eq!(
        jobs.wants(&book, &seen, at(0))[0],
        (limits(), Want::Again(When::Every(millis(30_000))))
    );
    let (settings, _) = Settings::of_home(Some("[limits]\non = true\n"));
    assert_eq!(
        Jobs::of(&settings).wants(&book, &seen, at(0))[0],
        (limits(), Want::Again(When::Every(millis(300_000))))
    );
    assert_eq!(jobs.run(&firing(), &seen, at(0)), Run::Outside(Ask::Limits));
    let outcome = |jobs: &mut Jobs, answer| jobs.finish(&firing(), answer, &seen, at(0)).outcome;
    assert_eq!(outcome(&mut jobs, Answer::NotBuilt), TimerOutcome::Idle);
    assert_eq!(outcome(&mut jobs, Answer::Done(0)), TimerOutcome::Idle);
    assert_eq!(outcome(&mut jobs, Answer::Done(2)), TimerOutcome::Ran);
    let failed = Answer::Failed("the account did not answer".to_owned());
    assert_eq!(outcome(&mut jobs, failed), TimerOutcome::Failed);
    // A firing of a job that is not on does nothing.
    let mut none = Jobs::of(&Settings::default());
    assert_eq!(none.run(&firing(), &seen, at(0)), Run::Done(Done::idle()));
}

/// The random part of an id: `a` and `b`, then zeros.
fn random(a: u8, b: u8) -> [u8; RANDOM_BYTES] {
    let mut random = [0; RANDOM_BYTES];
    random[0] = a;
    random[1] = b;
    random
}

/// The turn of the number `n`, of one session of one run.
fn turn_of(n: u16) -> TurnId {
    let [high, low] = n.to_be_bytes();
    TurnId::new(at(0), random(high.saturating_add(10), low))
}

/// The text of the start of the turn `n` at `millis`, or of its end.
fn turn_text(n: u16, millis: i64, ended: bool) -> String {
    let [high, low] = n.to_be_bytes();
    let data = if ended {
        Data::TurnEnded(turn::Ended {
            cause: TurnEndCause::Finished {},
        })
    } else {
        Data::TurnStarted(turn::Started { harness_id: None })
    };
    let id = if ended {
        ended_id(n, millis)
    } else {
        Draw::given(at(millis), random(high.saturating_add(100), low)).id(EventId::new)
    };
    let event = Event::new(EventFields {
        id,
        at: at(millis),
        node: NodeId::new(at(0), random(1, 0)),
        source: Source::Hive,
        run: Some(RunId::new(at(0), random(2, 0))),
        agent: Some(AgentId::new(at(0), random(3, 0))),
        session: Some(SessionId::new(at(0), random(4, 0))),
        turn: Some(turn_of(n)),
        actor: None,
        data,
    })
    .expect("an event of a turn");
    serde_json::to_string(&event).expect("an event is JSON")
}

/// The id of the end of the turn `n` at `millis`.
fn ended_id(n: u16, millis: i64) -> EventId {
    let [high, low] = n.to_be_bytes();
    Draw::given(at(millis), random(high.saturating_add(200), low)).id(EventId::new)
}

/// What the daemon has seen of these texts: the projections given, rebuilt from a store in memory.
fn seen_of(texts: Vec<String>, projections: impl FnOnce(&mut Followers)) -> Followers {
    let mut store = MemoryStore::new(StoreId::new(Draw::given(at(0), [5; RANDOM_BYTES])));
    store.append(texts).expect("the store in memory appends");
    let mut seen = Followers::new();
    projections(&mut seen);
    seen.rebuild(&store.reader())
        .expect("the store in memory reads");
    seen
}

/// What the daemon has seen of these texts, through the turns of retention.
fn turns_seen(texts: Vec<String>) -> Followers {
    seen_of(texts, |seen| {
        seen.add(Turns::default()).expect("one projection of turns");
    })
}

/// A day, in milliseconds.
const DAY: i64 = 86_400_000;

/// Retention takes the turns that ended more than the kept days ago, the oldest end first and of
/// two that ended at once the lesser id first, at most a slice of them, and asks the daemon to
/// roll them up; a turn that ended the kept days ago to the millisecond, or later, stays.
#[test]
fn retention_takes_the_oldest_ended_turns_past_the_kept_days_at_most_a_slice() {
    let (settings, unread) = Settings::of_home(Some("[retention]\non = true\nkeep_days = 1\n"));
    assert_eq!(unread, None);
    let mut retention = Retention::of(&settings).expect("the settings read");
    let count = u16::try_from(retention::SLICE + 10).unwrap();
    let mut texts = Vec::new();
    // Two turns end in each minute, the later id first in the log.
    for n in (0..count).rev() {
        let end = i64::from(n / 2) * 60_000;
        texts.push(turn_text(n, end, false));
        texts.push(turn_text(n, end, true));
    }
    texts.push(turn_text(count, DAY, true));
    let seen = turns_seen(texts);
    let now = at(2 * DAY);
    let due = retention.due_turns(&seen, now).expect("memory reads");
    let oldest: Vec<TurnId> = (0..u16::try_from(retention::SLICE).unwrap())
        .map(turn_of)
        .collect();
    assert_eq!(due, oldest);
    assert_eq!(
        retention.run(&firing(), &seen, now),
        Run::Outside(Ask::RollUp(oldest))
    );
    // At the kept day to the millisecond the first two turns stay, and a millisecond later they go.
    assert_eq!(retention.due_turns(&seen, at(DAY)).unwrap(), []);
    assert_eq!(
        retention.due_turns(&seen, at(DAY + 1)).unwrap(),
        [turn_of(0), turn_of(1)]
    );
    assert_eq!(
        retention.run(&firing(), &seen, at(DAY)),
        Run::Done(Done::idle())
    );
    // Thirty days where the settings give none.
    let (settings, _) = Settings::of_home(Some("[retention]\non = true\n"));
    let thirty = Retention::of(&settings).expect("the settings read");
    assert_eq!(thirty.due_turns(&seen, at(30 * DAY)).unwrap(), []);
    assert_eq!(
        thirty.due_turns(&seen, at(30 * DAY + 1)).unwrap(),
        [turn_of(0), turn_of(1)]
    );
}

/// Retention never takes a turn that is still open, and never the start of a run, which stands at
/// no turn; a turn whose end the log holds without its start is taken.
#[test]
fn retention_never_takes_the_start_of_a_run_or_a_turn_still_open() {
    let sample = Sample::NightlyImport
        .read()
        .expect("the sample reads")
        .texts;
    let start = sample
        .iter()
        .find(|text| text.contains("\"run.started\""))
        .expect("the sample starts a run");
    let start: serde_json::Value = serde_json::from_str(start).expect("a text of JSON");
    assert!(
        start["turn"].is_null(),
        "the start of a run stands at no turn"
    );
    let ended_in_sample: Vec<serde_json::Value> = sample
        .iter()
        .filter(|text| text.contains("\"turn.ended\""))
        .map(|text| serde_json::from_str(text).expect("a text of JSON"))
        .collect();
    assert_eq!(ended_in_sample.len(), 1, "the sample ends one turn");
    let mut texts = sample;
    texts.push(turn_text(1, 0, false));
    texts.push(turn_text(2, 0, true));
    let seen = turns_seen(texts);
    let (settings, _) = Settings::of_home(Some("[retention]\non = true\nkeep_days = 1\n"));
    let retention = Retention::of(&settings).expect("the settings read");
    let due = retention
        .due_turns(
            &seen,
            Timestamp::from_unix_millis(4_000_000_000_000).unwrap(),
        )
        .expect("memory reads");
    let due: Vec<String> = due.iter().map(ToString::to_string).collect();
    let sample_turn = ended_in_sample[0]["turn"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(due.contains(&sample_turn), "{due:?}");
    assert!(due.contains(&turn_of(2).to_string()), "{due:?}");
    assert!(
        !due.contains(&turn_of(1).to_string()),
        "the open turn is taken: {due:?}"
    );
    assert_eq!(due.len(), 2, "{due:?}");
}

/// Retention is off until this build reads the kind of the summary, whatever the settings say:
/// a home that switches it on runs no retention, and a timer of it is cancelled as off.
#[test]
fn retention_is_off_until_the_kind_of_the_summary_is_read() {
    assert_eq!(retention::SUMMARY, None);
    assert!(!retention::may_run());
    let (settings, unread) = Settings::of_home(Some("[retention]\non = true\nat = \"02:15\"\n"));
    assert_eq!(unread, None);
    let jobs = Jobs::of(&settings);
    assert_eq!(jobs.names(), []);
    let name: JobName = retention::NAME.parse().unwrap();
    let wants = jobs.wants(&Book::new(), &Followers::new(), at(0));
    assert!(wants.contains(&(name, Want::Off)), "{wants:?}");
    // The job itself reads its settings, for the day it may run.
    let retention = Retention::of(&settings).expect("the settings read");
    let Want::Again(When::Daily(daily)) = retention.want(&Book::new(), &Followers::new(), at(0))
    else {
        panic!("retention comes again daily");
    };
    assert_eq!((daily.hour, daily.minute), (2, 15));
    // A turn is kept a day at the least.
    let (settings, unread) = Settings::of_home(Some("[retention]\non = true\nkeep_days = 0\n"));
    assert_eq!(settings, Settings::default());
    let why = unread.expect("no day is kept").to_string();
    assert!(
        why.starts_with("jobs.toml keeps the steps of a turn for 0 days"),
        "{why}"
    );
}

/// The turns of retention are a function of the set of events the log holds: in any order of
/// arrival a turn ends at the earliest of its ends.
#[test]
fn the_turns_of_retention_do_not_depend_on_the_order_of_arrival() {
    let texts = vec![
        turn_text(1, 0, false),
        turn_text(1, 5 * 60_000, true),
        turn_text(1, 3 * 60_000, true),
        turn_text(2, 60_000, true),
        turn_text(3, 0, false),
    ];
    let forth = turns_seen(texts.clone());
    let back = turns_seen(texts.into_iter().rev().collect());
    assert_eq!(forth.get::<Turns>(), back.get::<Turns>());
    let turns = forth.get::<Turns>().expect("the turns are followed");
    let kept = Duration::from_millis(60_000).unwrap();
    // The first turn ended at its third minute, the earlier of its two ends.
    assert_eq!(
        turns.ended_past(at(4 * 60_000 + 1), kept, 10),
        [turn_of(2), turn_of(1)]
    );
}

/// Analysis wants one timer for each run that ended and that the analyser has not run on, due
/// at its end and standing at the run; a pass written cancels it as unwanted; it wants none where
/// the daemon does not follow the runs analysed; and when one fires it asks for the pass.
#[test]
fn analysis_wants_one_timer_for_each_ended_run_without_a_pass() {
    let texts = Sample::NightlyImport
        .read()
        .expect("the sample reads")
        .texts;
    let both = |seen: &mut Followers| {
        seen.add(Tree::default()).expect("one tree");
        seen.add(Analysed::default())
            .expect("one projection of the runs analysed");
    };
    let seen = seen_of(texts.clone(), both);
    let tree = seen.get::<Tree>().expect("the tree is followed");
    let ended: Vec<(RunId, Timestamp)> = tree
        .runs()
        .iter()
        .filter_map(|run| Some((run.id, run.end.as_ref()?.at)))
        .collect();
    assert_eq!(ended.len(), 1, "the run of nightly-import ends");
    let (run, end) = ended[0];
    let (settings, _) = Settings::of_home(Some("[analysis]\non = true\n"));
    let mut jobs = Jobs::of(&settings);
    let name: JobName = analysis::NAME.parse().unwrap();
    assert_eq!(jobs.names(), std::slice::from_ref(&name));
    let place = Place {
        run: Some(run),
        agent: None,
        session: None,
    };
    let wish = Wish {
        place,
        key: None,
        due: end,
    };
    let book = Book::new();
    let wants = jobs.wants(&book, &seen, end);
    assert!(
        wants.contains(&(name.clone(), Want::These(vec![wish.clone()]))),
        "{wants:?}"
    );
    let steps = look(
        &book,
        &wants,
        Look {
            now: end,
            opened: end,
        },
    );
    assert!(
        steps.iter().any(
            |step| matches!(step, Step::Set { job, wish: set } if *job == name && *set == wish)
        ),
        "{steps:?}"
    );
    // The timer fires, and asks for the pass over the run of its place.
    let fires = Firing {
        job: name.clone(),
        place,
        due: end,
        ..firing()
    };
    assert_eq!(jobs.run(&fires, &seen, end), Run::Outside(Ask::Analyse));
    // A pass written: the run is no longer wanted, and its live timer is cancelled.
    let node = NodeId::new(at(0), random(1, 0));
    let took = Duration::from_millis(250).unwrap();
    let marker = write::marker(run, end, node, Draw::given(end, random(7, 7)), took)
        .expect("the marker is an event");
    let mut marked = texts;
    marked.push(serde_json::to_string(&marker).expect("an event is JSON"));
    let seen = seen_of(marked, both);
    let mut book = Book::new();
    let set = Record::Set(Set {
        timer: fires.timer,
        job: name.clone(),
        key: None,
        due: end,
    });
    book.take(end, place, [2; 16], set);
    let wants = jobs.wants(&book, &seen, end);
    assert!(
        wants.contains(&(name.clone(), Want::These(Vec::new()))),
        "{wants:?}"
    );
    let steps = look(
        &book,
        &wants,
        Look {
            now: end,
            opened: end,
        },
    );
    assert!(matches!(&steps[..], [Step::Cancel { .. }]), "{steps:?}");
    // Without the runs analysed, no run is taken for one without a pass.
    let tree_alone = seen_of(Sample::NightlyImport.read().unwrap().texts, |seen| {
        seen.add(Tree::default()).expect("one tree");
    });
    assert_eq!(
        jobs.wants(&Book::new(), &tree_alone, end)[0],
        (name, Want::These(Vec::new()))
    );
}

/// The book after the timers of `fired` fired at the run of a place, each with its outcome, a
/// timer of its own each, beginning at the time given.
fn fired_at_run(name: &JobName, place: Place, fired: &[(i64, Timestamp, TimerOutcome)]) -> Book {
    let mut book = Book::new();
    for (n, (millis, due, outcome)) in fired.iter().enumerate() {
        let n = u8::try_from(n).unwrap();
        let timer = TimerId::new(at(0), random(50, n));
        let set = Record::Set(Set {
            timer,
            job: name.clone(),
            key: None,
            due: *due,
        });
        book.take(*due, place, [n; 16], set);
        let fired = Record::Fired(crate::timers::record::Fired {
            timer,
            job: name.clone(),
            due: *due,
            began: at(*millis),
            late: None,
            outcome: *outcome,
        });
        book.take(at(*millis), place, [n.saturating_add(100); 16], fired);
    }
    book
}

#[test]
fn a_pass_that_failed_or_did_nothing_is_asked_again_later_and_one_that_ran_is_not() {
    let seen = seen_of(
        Sample::NightlyImport
            .read()
            .expect("the sample reads")
            .texts,
        |seen| {
            seen.add(Tree::default()).expect("one tree");
            seen.add(Analysed::default())
                .expect("one projection of the runs analysed");
        },
    );
    let tree = seen.get::<Tree>().expect("the tree is followed");
    let run = tree.runs()[0];
    let end = run.end.as_ref().expect("the run of nightly-import ends").at;
    let name: JobName = analysis::NAME.parse().unwrap();
    let place = Place {
        run: Some(run.id),
        agent: None,
        session: None,
    };
    let wish_at = |due| {
        Want::These(vec![Wish {
            place,
            key: None,
            due,
        }])
    };
    let job = analysis::Analysis;
    let base = end.unix_millis();
    let after = |millis: i64, again: u64| {
        at(millis)
            .checked_add(Duration::from_millis(again).unwrap())
            .unwrap()
    };
    // Never fired: due at the end of the run.
    assert_eq!(job.want(&Book::new(), &seen, end), wish_at(end));
    // A pass that failed: asked again a quarter of an hour after its firing began.
    let failed = fired_at_run(&name, place, &[(base + 5, end, TimerOutcome::Failed)]);
    let again = after(base + 5, analysis::AGAIN_MS);
    assert_eq!(job.want(&failed, &seen, end), wish_at(again));
    // That timer replaces nothing: the look sets it, since none fired at that due time.
    let steps = look(
        &failed,
        &[(name.clone(), job.want(&failed, &seen, end))],
        Look {
            now: end,
            opened: end,
        },
    );
    assert!(
        matches!(&steps[..], [Step::Set { wish, .. }] if wish.due == again),
        "{steps:?}"
    );
    // A pass that did nothing, as one whose seam is not built, the second time: twice as long.
    let twice = fired_at_run(
        &name,
        place,
        &[
            (base + 5, end, TimerOutcome::Failed),
            (base + 10, again, TimerOutcome::Idle),
        ],
    );
    assert_eq!(
        job.want(&twice, &seen, end),
        wish_at(after(base + 10, 2 * analysis::AGAIN_MS))
    );
    // Never more than a day.
    assert_eq!(
        analysis::again(40),
        Duration::from_millis(analysis::AGAIN_AT_MOST_MS).unwrap()
    );
    // A pass that ran is not asked again, whatever failed before it.
    let ran = fired_at_run(
        &name,
        place,
        &[
            (base + 5, end, TimerOutcome::Failed),
            (base + 10, again, TimerOutcome::Ran),
        ],
    );
    assert_eq!(job.want(&ran, &seen, end), Want::These(Vec::new()));
    // A run asked as many times as it may be, each pass failed or did nothing, is asked no more;
    // one asked a time fewer is asked again.
    let passes = |times: usize| {
        let fired: Vec<(i64, Timestamp, TimerOutcome)> = (0..times)
            .map(|n| {
                let n = i64::try_from(n).unwrap();
                (base + 5 + n, end, TimerOutcome::Failed)
            })
            .collect();
        fired_at_run(&name, place, &fired)
    };
    let fewer = analysis::ASKED_AT_MOST - 1;
    assert!(
        matches!(job.want(&passes(fewer), &seen, end), Want::These(wishes) if wishes.len() == 1)
    );
    assert_eq!(
        job.want(&passes(analysis::ASKED_AT_MOST), &seen, end),
        Want::These(Vec::new())
    );
}

/// A run of a group that folds without a pass is given up: what the jobs say of the fold names it
/// with the count of its asks that failed or did nothing, or says that it was never asked. A run
/// with a pass, or of another group, is named by no line, and a job that is off says nothing. Once
/// the tree has forgotten the run, the job wishes no timer for it, and a firing at it asks for
/// nothing; nor does a firing at no run.
#[test]
fn a_run_that_folds_without_a_pass_is_given_up_with_a_line_and_asked_no_more() {
    let texts = Sample::NightlyImport
        .read()
        .expect("the sample reads")
        .texts;
    let both = |seen: &mut Followers| {
        seen.add_parted(Tree::default()).expect("one tree");
        seen.add(Analysed::default())
            .expect("one projection of the runs analysed");
    };
    let mut seen = seen_of(texts.clone(), both);
    let tree = seen.get::<Tree>().expect("the tree is followed");
    let run = tree.runs()[0];
    let id = run.id;
    let end = run.end.as_ref().expect("the run of nightly-import ends").at;
    let far = Timestamp::from_unix_millis(4_000_000_000_000).unwrap();
    let group = seen
        .ended(far)
        .into_iter()
        .find(|group| group.runs.contains(&id))
        .expect("the group of the run ended");
    let name: JobName = analysis::NAME.parse().unwrap();
    let place = Place {
        run: Some(id),
        agent: None,
        session: None,
    };
    let base = end.unix_millis();
    let book = fired_at_run(
        &name,
        place,
        &[
            (base + 5, end, TimerOutcome::Failed),
            (base + 10, end, TimerOutcome::Idle),
            (base + 15, end, TimerOutcome::Ran),
        ],
    );
    let (settings, _) = Settings::of_home(Some("[analysis]\non = true\n"));
    let mut jobs = Jobs::of(&settings);
    let given_up = format!("the job analysis gives up the run {id}");
    let given_up = format!("{given_up}: it has no pass as its group folds");
    assert_eq!(
        jobs.folding(&group, &book, &seen),
        [format!(
            "{given_up}, after 2 asks that failed or did nothing"
        )]
    );
    assert_eq!(
        jobs.folding(&group, &Book::new(), &seen),
        [format!("{given_up}, and it was never asked")]
    );
    let other = Group::of(RunId::new(at(0), random(9, 9)));
    assert_eq!(jobs.folding(&other, &book, &seen), Vec::<String>::new());
    let off = Jobs::of(&Settings::default());
    assert_eq!(off.folding(&group, &book, &seen), Vec::<String>::new());
    // Before the fold a firing at the run asks for its pass; a firing at no run asks for nothing.
    let fires = Firing {
        job: name.clone(),
        place,
        due: end,
        ..firing()
    };
    assert_eq!(jobs.run(&fires, &seen, end), Run::Outside(Ask::Analyse));
    let nowhere = Firing {
        job: name.clone(),
        ..firing()
    };
    assert_eq!(jobs.run(&nowhere, &seen, end), Run::Done(Done::idle()));
    // A run with a pass is given up by no fold, and a firing at it asks for nothing.
    let node = NodeId::new(at(0), random(1, 0));
    let took = Duration::from_millis(250).unwrap();
    let marker = write::marker(id, end, node, Draw::given(end, random(7, 7)), took)
        .expect("the marker is an event");
    let mut marked = texts;
    marked.push(serde_json::to_string(&marker).expect("an event is JSON"));
    let passed = seen_of(marked, both);
    assert_eq!(jobs.folding(&group, &book, &passed), Vec::<String>::new());
    assert_eq!(jobs.run(&fires, &passed, end), Run::Done(Done::idle()));
    // The group folds: the tree forgets the run, which is wished no timer and asked no more.
    seen.forget_group(&group);
    let tree = seen.get::<Tree>().expect("the tree is followed");
    assert!(tree.run(id).is_none());
    assert_eq!(jobs.run(&fires, &seen, end), Run::Done(Done::idle()));
    assert_eq!(
        jobs.wants(&book, &seen, end)[0],
        (name, Want::These(Vec::new()))
    );
    assert_eq!(jobs.folding(&group, &book, &seen), Vec::<String>::new());
}

/// The job `proposals` wants its first timer now and each further one an interval after the last
/// firing: a week, or the length that the settings give.
#[test]
fn the_proposals_come_at_once_and_then_at_their_interval() {
    let name: JobName = "proposals".parse().unwrap();
    let of = |text: &str| {
        let (settings, unread) = Settings::of_home(Some(text));
        assert_eq!(unread, None, "{text}");
        Jobs::of(&settings)
    };
    let week = 7 * 24 * 3_600_000;
    for (text, every) in [
        ("[proposals]\non = true\n", week),
        ("[proposals]\non = true\nevery = \"2h\"\n", 2 * 3_600_000),
    ] {
        let mut jobs = of(text);
        assert_eq!(jobs.names(), std::slice::from_ref(&name));
        let when = When::Every(millis(every));
        let (seen, mut book) = (Followers::new(), Book::new());
        let want = |jobs: &Jobs, book: &Book| {
            let wants = jobs.wants(book, &seen, at(0));
            wants.into_iter().find(|(job, _)| job == &name).unwrap().1
        };
        assert_eq!(want(&jobs, &book), Want::Now(when.clone()));
        let fires = Firing {
            job: name.clone(),
            ..firing()
        };
        assert_eq!(jobs.run(&fires, &seen, at(0)), Run::Outside(Ask::Propose));
        let set = Record::Set(Set {
            timer: fires.timer,
            job: name.clone(),
            key: None,
            due: at(0),
        });
        book.take(at(0), Place::default(), [1; 16], set);
        let fired = Record::Fired(crate::timers::record::Fired {
            timer: fires.timer,
            job: name.clone(),
            due: at(0),
            began: at(0),
            late: None,
            // One that failed waits for the next interval as well.
            outcome: TimerOutcome::Failed,
        });
        book.take(at(0), Place::default(), [2; 16], fired);
        assert_eq!(want(&jobs, &book), Want::Again(when.clone()));
        jobs.start([name.clone()].into());
        assert_eq!(want(&jobs, &book), Want::Now(when), "started by hand");
        jobs.start(BTreeSet::new());
        assert!(matches!(want(&jobs, &book), Want::Again(_)));
    }
}

/// Only a job that is on and that comes at the times of a rule can be started by hand.
#[test]
fn a_job_is_started_by_hand_where_it_is_on_and_comes_at_a_rule() {
    let text = "[limits]\non = true\n[analysis]\non = true\n[cache]\non = true\n";
    let mut jobs = Jobs::of(&Settings::of_home(Some(text)).0);
    for (name, startable) in [
        ("limits", Ok(())),
        ("analysis", Err(NotStarted::ByItself)),
        ("cache", Err(NotStarted::ByItself)),
        ("proposals", Err(NotStarted::Off)),
        ("nothing", Err(NotStarted::Unknown)),
    ] {
        assert_eq!(jobs.startable(&name.parse().unwrap()), startable, "{name}");
    }
    // Retention, which this build keeps off, comes at a time of day.
    let retention = Retention::of(&Settings::default()).expect("the settings read");
    assert!(retention.by_hand());
    let all: BTreeSet<JobName> = jobs.all().into_iter().collect();
    assert_eq!(all.len(), 6);
    jobs.start(all);
    let now = |(_, want): &(JobName, Want)| matches!(want, Want::Now(_));
    let wants = jobs.wants(&Book::new(), &Followers::new(), at(0));
    assert_eq!(wants.iter().filter(|want| now(want)).count(), 1);
}
