//! The groups whose rows an earlier run of the daemon wrote long before the hold passed them by the
//! time of the log: a start looks at each once, and again where something changed it, and leaves
//! the rows that a look at every one of them after every page leaves ([`Met`]).

use hive_core::time::Duration;

use super::*;

/// The hub's clock at the starts of this file. The hold passed all of day 0 by it, and a step of
/// day 3 is within the hold.
const NOW: (i64, i64) = (4, 0);

/// The texts of `runs` runs that begin a minute apart on day 0, so that no hold passes one of them
/// by the time of the log. Every fourth run stands for good, and every fifth goes on after its end.
fn one_day(runs: u64) -> Vec<String> {
    let minute = |n: u64| {
        let n = i64::try_from(n).expect("a small number");
        Timestamp::from_unix_millis(at(0, 0).unix_millis() + n * 60_000).expect("a time")
    };
    let mut texts = Vec::new();
    for n in 1..=runs {
        let (of, its) = (Some(run(n)), Some(session(n)));
        texts.push(event(4 * n, minute(n), of, its, "toy.step"));
        texts.push(event(4 * n + 1, minute(n), None, its, "toy.step"));
        if n % 4 != 0 {
            texts.push(event(4 * n + 2, minute(n), of, its, "toy.ended"));
        }
        if n % 5 == 0 && n > 20 {
            let before = Some(session(n - 20));
            texts.push(event(4 * n + 3, minute(n), None, before, "toy.step"));
        }
    }
    texts
}

/// What is written while the daemon is down: a step within the hold of a run that folded, and
/// then the steps of forty runs of day 0, which fill the pages after it.
fn while_down(runs: u64) -> Vec<String> {
    let mut texts = Vec::new();
    for (n, of) in [(1, 1), (2, 7), (3, runs - 1)] {
        let its = Some(session(of));
        texts.push(event(900_000 + n, at(3, 1), None, its, "toy.step"));
    }
    for n in 1..=40 {
        let (of, its) = (Some(run(50_000 + n)), Some(session(50_000 + n)));
        texts.push(event(910_000 + n, at(0, 20), of, its, "toy.step"));
    }
    texts
}

/// The projections of a start, and the answers of a group of them.
#[derive(Clone, Copy)]
struct Kind {
    make: fn() -> Followers,
    answers: fn(&Followers, &Group) -> Result<Vec<Row>, StoreError>,
}

const TOY: Kind = Kind {
    make: || followers(true),
    answers,
};

const SESSIONS: Kind = Kind {
    make: play::sessions_followers,
    answers: session_answers,
};

const LINEAGE: Kind = Kind {
    make: play::lineage_followers,
    answers: play::lineage_answers,
};

/// Agents that work for days, whose sessions fold as parts while they stand.
const DURABLE: Kind = Kind {
    make: || {
        let mut followers = Followers::new();
        (followers.add_parted(durable::Durable::beside_others())).expect("one name");
        followers
    },
    answers: durable::answers,
};

/// What is written while the daemon is down after the last day of an agent: the steps of forty other
/// runs, so that the pass reaches the rows of the agent and spares them, then a step of a part of
/// it, the session of its first day, that names neither the run nor the agent, and forty more.
fn part_named() -> Vec<String> {
    let other = |n: u64| {
        let (of, its) = (
            (run(60_000 + n), durable::agent(60_000 + n)),
            session(60_000 + n),
        );
        durable::event(
            920_000 + n,
            at(2, 14),
            of.0,
            of.1,
            Some(its),
            "durable.step",
        )
    };
    let part = Some(session(1));
    let named = durable::event_with(930_000, at(3, 1), None, part, "durable.step", "{}");
    let (before, after) = ((1..=40).map(other), (41..=80).map(other));
    before.chain([named]).chain(after).collect()
}

/// A store that holds the texts.
fn log_of(texts: &[String]) -> MemoryStore {
    let mut log = store(810);
    log.append(texts.to_vec())
        .expect("the store in memory appends");
    log
}

/// The rows of a daemon that took the texts ten at a time and folded after each ten what had ended
/// by the clock of the starts.
fn kept_up(kind: Kind, texts: &[String]) -> MemoryFolds {
    let (mut log, mut rows) = (store(810), MemoryFolds::default());
    let mut kept = (kind.make)();
    let mut hold = Folding::new(
        Duration::from_millis(24 * 3_600_000).expect("a duration"),
        Duration::from_millis(1).expect("a duration"),
    );
    for (n, ten) in (0..).zip(texts.chunks(10)) {
        log.append(ten.to_vec())
            .expect("the store in memory appends");
        let caught = kept
            .catch_up_folded(&log.reader(), &rows)
            .expect("the projections catch up");
        rows.unfold(&caught.back).expect("the rows go");
        let now = at(NOW.0, NOW.1).unix_millis() + n;
        let clock = SimulatedClock::new(Timestamp::from_unix_millis(now).expect("a time"));
        let build = mark("build-1");
        kept.fold(
            &clock,
            &mut hold,
            &build,
            &log.reader(),
            &mut rows,
            kind.answers,
        )
        .expect("the fold writes");
    }
    rows
}

/// What a start did and left.
struct Start {
    followers: Followers,
    rows: MemoryFolds,
    /// The groups that the rows held at each step of each page.
    seen: Vec<Vec<FoldedAt>>,
    written: usize,
    kept: usize,
    failed: Vec<RunId>,
    looked: usize,
}

/// Starts over the rows of a home, in pages of `page` events. With `every`, it looks at every
/// group met after every page.
fn start(kind: Kind, log: &MemoryStore, home: &MemoryFolds, page: usize, every: bool) -> Start {
    let (mark, mut rows) = (mark("build-1"), home.clone());
    let mut followers = (kind.make)().in_pages(NonZeroUsize::new(page).expect("a page"));
    let mut pass = Pass::new(&mark, folding().before_at(at(NOW.0, NOW.1)), &mut rows);
    pass.hold = Some(folding());
    pass.met.every = every;
    let mut seen = Vec::new();
    LOOKED.set(0);
    followers
        .refold(
            &log.reader(),
            &mut pass,
            &mut |followers, group| (kind.answers)(followers, group),
            &mut |_, rows| seen.push(rows.folded().expect("the rows read")),
        )
        .expect("the rebuild folds");
    let looked = LOOKED.get();
    assert_eq!(pass.met.len(), 0, "a start forgets each group that it met");
    let (written, kept) = (pass.written, pass.kept);
    let failed = pass.failed.keys().copied().collect();
    Start {
        followers,
        rows,
        seen,
        written,
        kept,
        failed,
        looked,
    }
}

/// Holds a start to one that looks at every group met after every page: after each page the rows
/// hold the same groups, and at the end the same contents, and memory holds the same.
fn same_as_every_look(kind: Kind, log: &MemoryStore, home: &MemoryFolds, page: usize, note: &str) {
    let every = start(kind, log, home, page, true);
    let once = start(kind, log, home, page, false);
    for (step, (once, every)) in once.seen.iter().zip(&every.seen).enumerate() {
        assert_eq!(once, every, "{note}: the groups of the rows at step {step}");
    }
    assert!(once.rows == every.rows, "{note}: the contents of the rows");
    let differs = once.followers.differs(&every.followers);
    assert!(
        differs.is_empty(),
        "{note}: {}",
        Unequal::Projections(differs)
    );
    assert_eq!(
        (once.written, once.kept, once.failed),
        (every.written, every.kept, every.failed),
        "{note}: what the start wrote, kept and failed"
    );
}

/// The rows that a first start leaves where a read of the store fails past the half of its calls,
/// once it wrote some of the groups and before it wrote them all, or `None` where no call of this
/// log cuts it off between two writes.
fn cut_off(kind: Kind, log: &MemoryStore) -> Option<MemoryFolds> {
    let run = |fails: usize| {
        let mut breaking = Breaking {
            rows: MemoryFolds::default(),
            calls: Cell::new(0),
            fails,
            refuses: None,
            gave: Vec::new(),
            asked: RefCell::default(),
        };
        let done = (kind.make)()
            .in_pages(NonZeroUsize::new(10).expect("a page"))
            .rebuild_folded(
                &log.reader(),
                &SimulatedClock::new(at(NOW.0, NOW.1)),
                &mut folding(),
                &mark("build-1"),
                &mut breaking,
                kind.answers,
            );
        (breaking, done.is_err())
    };
    let calls = run(usize::MAX).0.calls.get();
    // A write that fails is tried again group by group and ends no start, so it takes a read.
    let near = (calls / 2..calls).take(200).map(run);
    let mut cut = near.filter(|(cut, ended)| *ended && cut.rows != MemoryFolds::default());
    cut.next().map(|(cut, _)| cut.rows)
}

/// The proof of the ticket: over a home that was folded, one that was not, one whose fold was cut
/// off half way, one whose every third group is gone, and one that was down while its groups went
/// on, a start leaves the rows of a start that looks at every group after every page, by their
/// contents, over logs with groups that stand for days, go on after their end and come back.
#[test]
fn a_start_leaves_the_rows_that_a_look_at_every_group_after_every_page_leaves() {
    let mut logs = vec![
        ("one day", TOY, one_day(120), while_down(120)),
        ("a lineage", LINEAGE, play::lineage_log(true), Vec::new()),
        (
            "an agent",
            DURABLE,
            durable::durable_log(3, 1).concat(),
            part_named(),
        ),
    ];
    for late in [Late::GoesOn, Late::ComesBack, Late::ComesBackAfterOneAhead] {
        logs.push(("days", SESSIONS, late_days(3, late), Vec::new()));
        logs.push(("more days", SESSIONS, late_days(8, late), Vec::new()));
    }
    for (name, texts) in golden_logs() {
        if texts.len() <= 3_000 {
            logs.push((
                Box::leak(name.into_boxed_str()),
                SESSIONS,
                texts,
                Vec::new(),
            ));
        }
    }
    let mut cuts = 0;
    for (name, kind, texts, down) in logs {
        let whole = log_of(&[texts.clone(), down].concat());
        let folded = kept_up(kind, &texts);
        let mut thinned = folded.clone();
        let groups = folded.folded().expect("the rows read");
        let third: Vec<RunId> = groups.iter().step_by(3).map(|at| at.group).collect();
        thinned.unfold(&third).expect("the rows go");
        let cut = cut_off(kind, &whole);
        cuts += usize::from(cut.is_some());
        let homes = [
            ("folded", folded.clone()),
            ("not folded", MemoryFolds::default()),
            ("cut off", cut.unwrap_or_default()),
            ("thinned", thinned),
            ("behind", kept_up(kind, &texts[..texts.len() / 2])),
        ];
        for (home, rows) in &homes {
            for page in [1, 10, 64] {
                if page == 1 && texts.len() > 400 {
                    continue;
                }
                let note = format!("{name}, {home}, in pages of {page}");
                same_as_every_look(kind, &whole, rows, page, &note);
            }
        }
    }
    assert!(
        cuts >= 6,
        "a start was cut off between two writes of {cuts} logs"
    );
}

/// A group that a start spared keeps its rows while nothing names it, and is looked at again once
/// an event does: its rows go with the page of that event, and those of the others stay.
#[test]
fn a_spared_group_keeps_its_rows_until_an_event_names_it() {
    let texts = one_day(120);
    let home = kept_up(TOY, &texts);
    let log = log_of(&[texts.clone(), while_down(120)].concat());
    let start = start(TOY, &log, &home, 10, false);
    let holds = |seen: &[FoldedAt], n: u64| seen.iter().any(|at| at.group == run(n));
    let named = texts.len() / 10;
    // What is seen of a page is seen before its fold and after it.
    for (step, seen) in start.seen.iter().enumerate() {
        assert_eq!(holds(seen, 7), step <= 2 * named, "run 7 at step {step}");
        assert!(holds(seen, 9), "run 9 at step {step}");
    }
    assert!(start.followers.holds(&Key::Run(run(7))), "run 7 stands");
    let gone = (start.rows).row(&mark("build-1"), "runs", &Key::Run(run(7)).text());
    assert_eq!(gone.expect("the rows read"), None, "its old rows went");
}

/// The runs that a start looks at over the home of a day of `runs` runs, all of whose groups are
/// spared until its last page.
fn looked_over_a_day(runs: u64, every: bool) -> usize {
    let texts = one_day(runs);
    let home = kept_up(TOY, &texts);
    let start = start(TOY, &log_of(&texts), &home, 10, every);
    assert_eq!(start.written, 0, "every group is kept as its rows hold it");
    assert!(start.kept >= usize::try_from(runs / 2).expect("a small number"));
    start.looked
}

/// A start looks at each group whose rows an earlier run wrote about as often as events name it,
/// and not after every page: four times the runs cost four times the looks. A look at every one of
/// them after every page made the time of a start grow with the square of the events of a day.
#[test]
fn a_start_looks_at_a_spared_group_once_and_not_after_every_page() {
    let (short, long) = (looked_over_a_day(200, false), looked_over_a_day(800, false));
    assert!(short <= 4 * 200, "{short} looks over 200 runs");
    assert!(long <= 4 * 800, "{long} looks over 800 runs");
    // The measure tells the two apart.
    let every = looked_over_a_day(800, true);
    assert!(
        every > 40 * 800,
        "{every} looks over 800 runs, after every page"
    );
}

/// A group that comes back beside a spared one has it looked at again: one that shares an agent
/// with it, and the rest of the agent that it is a part of. No other is.
#[test]
fn a_group_that_comes_back_has_the_spared_groups_beside_it_looked_at_again() {
    let (mark, mut rows) = (mark("build-1"), MemoryFolds::default());
    let mut pass = Pass::new(&mark, at(0, 0), &mut rows);
    let of_agent = |n: u64, agent: u64| {
        let mut group = Group::of(run(n));
        group.agents.insert(durable::agent(agent));
        group
    };
    for (n, agent) in [(1, 1), (2, 1), (3, 2)] {
        pass.met.meets(run(n), 5);
        assert_eq!(pass.met.passed(4), BTreeSet::new(), "the pass is before it");
        assert_eq!(pass.met.passed(5), BTreeSet::from([run(n)]));
        pass.met.spares(&of_agent(n, agent));
        assert_eq!(pass.met.passed(5), BTreeSet::new(), "it is looked at once");
    }
    pass.back(&of_agent(9, 1), None);
    assert_eq!(pass.met.passed(5), BTreeSet::from([run(1), run(2)]));
    pass.back(&Group::of(run(9)), Some(durable::agent(2)));
    assert_eq!(pass.met.passed(5), BTreeSet::from([run(3)]));
    for n in 1..=3 {
        pass.met.forgets(&run(n));
    }
    assert_eq!(pass.met.len(), 0);
}
