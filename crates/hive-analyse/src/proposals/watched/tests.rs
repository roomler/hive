use hive_core::clock::Draw;
use hive_core::event::session::TextHash;
use hive_core::event::{KindName, ReportKey, Source};
use hive_store::contract::{
    MemoryStore, Reader as _, Scope, Store as _, StoreId, Writer as _, rebuild,
};
use serde_json::{Value, json};

use super::*;

const PROPOSAL: usize = 0x700;
/// The workspace of a session that names no other: a checkout of the shop.
const SHOP: usize = 6;
/// The minute of the acceptance.
const ACCEPTED: i64 = 60 * 24 * 60;

fn made(n: usize) -> String {
    format!("01b90620-0000-7000-8000-{n:012x}")
}

fn minute(minute: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_900_000_000_000 + minute * 60_000).expect("a time")
}

fn text(stands: &str) -> Value {
    json!({ "kind": "text", "hash": TextHash::of(stands).as_str(), "stands": stands })
}

/// A log, written event by event.
struct Log {
    texts: Vec<String>,
    made: usize,
}

impl Log {
    /// A log that says where the workspace of the shop lies.
    fn new() -> Self {
        let mut log = Self {
            texts: Vec::new(),
            made: 0,
        };
        log.recorded(0, SHOP, Some("/srv/shop"), Some("/srv/shop/.git"));
        log
    }

    /// Where a workspace lies: the folder that it resolved to, and the repository that holds it.
    fn recorded(&mut self, at: i64, workspace: usize, folder: Option<&str>, common: Option<&str>) {
        self.made += 1;
        let event = json!({
            "id": made(0x10_0000 + self.made), "at": minute(at), "node": made(8), "source": "hive",
            "run": null, "agent": null, "session": null, "turn": null, "actor": null,
            "kind": "workspace.recorded", "version": 1,
            "data": {
                "workspace": made(workspace), "system": "linux", "folder": folder.unwrap_or("/srv/gone"),
                "resolved": folder, "source": null, "checkout": common.and(folder), "repository": common,
            },
        });
        self.push_text(event.to_string());
    }

    /// The run, its agent and its session have the same number.
    fn push(
        &mut self,
        at: i64,
        kind: &str,
        run: usize,
        session: Option<usize>,
        data: Value,
    ) -> String {
        self.made += 1;
        let id = made(0x10_0000 + self.made);
        self.push_as(&id, at, kind, (run, session), data);
        id
    }

    fn push_as(
        &mut self,
        id: &str,
        at: i64,
        kind: &str,
        (run, session): (usize, Option<usize>),
        data: Value,
    ) {
        let person = json!({ "kind": "person", "person": made(9) });
        let event = json!({
            "id": id, "at": minute(at), "node": made(8), "source": "hive", "run": made(0x1_0000 + run),
            "agent": session.map(|n| made(0x2_0000 + n)), "session": session.map(|n| made(0x3_0000 + n)),
            "turn": kind.starts_with("tool.").then(|| made(7)),
            "actor": (kind == "run.started" || data["outcome"] == "stopped").then_some(person),
            "kind": kind, "version": 1, "data": data,
        });
        self.push_text(event.to_string());
    }

    fn push_text(&mut self, text: String) {
        let read = ReadEvent::from_text(serde_json::from_str(&text).expect("JSON"));
        assert!(matches!(read, Ok(ReadEvent::Read(_))), "{read:?}");
        self.texts.push(text);
    }

    fn run(&mut self, run: usize, project: usize) {
        let data = json!({
            "project": made(project), "name": format!("run-{run}"), "trigger": "person", "parent": null,
            "step": null, "loop": null, "shape": null, "ticket": null, "owner": made(9),
        });
        self.push(0, "run.started", run, None, data);
    }

    /// A session of a run, with what it says of the change.
    fn session(&mut self, at: i64, run: usize, session: usize, held: Option<Value>) {
        self.session_in(SHOP, at, run, session, held);
    }

    /// The same in another workspace.
    fn session_in(
        &mut self,
        workspace: usize,
        at: i64,
        run: usize,
        session: usize,
        held: Option<Value>,
    ) {
        let workspace = made(workspace);
        let data = json!({ "harness": "claude-code", "workspace": workspace, "harness_id": null });
        let start = self.push(at, "session.started", run, Some(session), data);
        let Some(held) = held else { return };
        let key = ReportKey {
            about: start.parse().expect("an id"),
            kind: KindName::try_from("session.instructed".to_owned()).expect("a kind"),
            source: serde_json::from_value::<Source>(json!("hive")).expect("a source"),
        };
        let changes = json!([
            { "proposal": made(PROPOSAL + 1), "held": text("before") },
            { "proposal": made(PROPOSAL), "held": held },
        ]);
        let data = json!({ "about": start, "on": { "kind": "started", "changes": changes } });
        let id = EventId::reported(&key).to_string();
        self.push_as(&id, at, "session.instructed", (run, Some(session)), data);
    }

    fn calls(&mut self, run: usize, session: usize, outcome: &str, many: usize) {
        for _ in 0..many {
            let data = json!({ "harness_id": null, "tool": "Bash", "outcome": outcome });
            self.push(ACCEPTED + 1, "tool.finished", run, Some(session), data);
        }
    }

    fn placed(&mut self, run: usize, tier: &Value, level: &str) {
        let data = json!({
            "placement": {
                "harness": "claude-code", "node": made(8), "workspace": made(6), "tier": "deep",
                "model": "deep-model", "effort": null, "account": null,
                "reason": {
                    "harness": null, "tier": tier, "downgraded_from": null, "account": null, "node": null,
                    "workspace": null,
                },
            },
            "level": level,
        });
        self.push(ACCEPTED + 1, "placement.decided", run, Some(run), data);
    }

    fn ended(&mut self, run: usize, outcome: &str) {
        self.push(
            ACCEPTED + 2,
            "run.ended",
            run,
            None,
            json!({ "outcome": outcome }),
        );
    }

    /// What a reader that follows the log knows, who read it once before the last `later` events and once
    /// behind them.
    fn followed(&self, later: usize) -> Watched {
        let mut store = MemoryStore::new(StoreId::new(Draw::given(minute(0), [7; 10])));
        let (first, rest) = self.texts.split_at(self.texts.len() - later);
        let mut watched = Watched::of_changes_since(minute(ACCEPTED));
        let mut after = None;
        for texts in [first, rest] {
            store.append(texts.to_vec()).expect("it appends");
            let most = std::num::NonZeroUsize::new(100_000).expect("a number");
            let page = store
                .reader()
                .read(&Scope::All, after.as_ref(), most)
                .expect("it reads");
            for event in page.entries.iter().filter_map(|entry| entry.event()) {
                watched.apply(event);
            }
            after = page.until;
        }
        watched
    }

    fn after(&self) -> Option<Aftermath> {
        self.after_of(Some(made(1).parse().expect("an id")))
    }

    /// The same for the file of a project, or the person's own.
    fn after_of(&self, project: Option<ProjectId>) -> Option<Aftermath> {
        let mut store = MemoryStore::new(StoreId::new(Draw::given(minute(0), [7; 10])));
        let mut texts = self.texts.clone();
        // The order of arrival says nothing.
        texts.reverse();
        store.append(texts).expect("the store in memory appends");
        let mut watched = Watched::of_changes_since(minute(ACCEPTED));
        rebuild(&mut watched, &store.reader()).expect("the store in memory reads");
        let proposal = made(PROPOSAL).parse().expect("an id");
        watched.after(proposal, project, minute(ACCEPTED))
    }
}

/// As many runs as wanted from a number on, each with one session after the acceptance and ten calls, of
/// which `failed` failed.
fn runs(log: &mut Log, all: std::ops::Range<usize>, stands: &str, failed: usize) {
    for n in all {
        log.run(n, 1);
        log.session(ACCEPTED + 1, n, n, Some(text(stands)));
        log.calls(n, n, "failed", failed);
        log.calls(n, n, "ok", 10 - failed);
    }
}

fn measure(aftermath: &Aftermath, measure: Measure) -> Compared {
    let all = aftermath.compared.iter();
    let mut its = all.filter(|one| one.measure == measure);
    *its.next().expect("the measure")
}

fn share(draws: u64, hits: u64, of: u64) -> Share {
    Share { draws, hits, of }
}

#[test]
fn the_sessions_are_told_apart_by_the_text_that_they_had_and_not_by_their_time() {
    let mut log = Log::new();
    let day = 24 * 60;
    let absent = |stands: &str| json!({ "kind": "absent", "stands": stands });
    // Those after the acceptance, by what they say: two old, one of them in a checkout without the file as
    // before, three new, and three that say neither or nothing.
    let after = [
        Some(text("before")),
        Some(absent("before")),
        Some(text("after")),
        Some(text("after")),
        Some(absent("after")),
        Some(text("neither")),
        Some(json!({ "kind": "unread" })),
        None,
    ];
    log.run(1, 1);
    for (n, held) in after.into_iter().enumerate() {
        log.session(ACCEPTED + 1, 1, n, held);
    }
    assert_eq!(log.after().map(|one| (one.before, one.after)), Some((2, 3)));
    // Those before it: in the days that count, too long ago, and in a project whose sessions never had the
    // file, or say that they have none.
    log.run(2, 2);
    log.session(ACCEPTED + 1, 2, 20, Some(absent("neither")));
    for (n, (run, at)) in [
        (1, ACCEPTED - 1),
        (1, ACCEPTED - 30 * day),
        (1, ACCEPTED - 30 * day - 1),
        (2, ACCEPTED - 1),
    ]
    .into_iter()
    .enumerate()
    {
        log.session(at, run, 30 + n, None);
    }
    assert_eq!(log.after().map(|one| (one.before, one.after)), Some((4, 3)));
}

/// Nobody asks a session of an acceptance that came after it, and one that starts at that very moment is
/// asked: where it says nothing, it counts nowhere.
#[test]
fn a_session_at_the_moment_of_the_acceptance_is_none_before_it() {
    let mut log = Log::new();
    runs(&mut log, 0..1, "after", 0);
    log.run(1, 1);
    log.session(ACCEPTED, 1, 1, None);
    assert_eq!(log.after().map(|one| (one.before, one.after)), Some((0, 1)));
    log.session(ACCEPTED, 1, 2, Some(text("before")));
    assert_eq!(log.after().map(|one| (one.before, one.after)), Some((1, 1)));
}

/// Runs before the acceptance, each with one session in a workspace and ten calls, of which `failed` failed.
fn earlier(log: &mut Log, workspace: usize, all: std::ops::Range<usize>, failed: usize) {
    for n in all {
        log.run(n, 1);
        log.session_in(workspace, ACCEPTED - 1, n, n, None);
        log.calls(n, n, "failed", failed);
        log.calls(n, n, "ok", 10 - failed);
    }
}

/// A project of two repositories, of which one has the change. What failed in the other before the acceptance
/// or since makes no rise and hides none, whatever a session there says of a file at the same path.
#[test]
fn both_sides_are_of_the_repository_that_has_the_file() {
    const PAGES: usize = 5;
    let absent = |stands: &str| json!({ "kind": "absent", "stands": stands });
    let there = [
        None,
        Some(text("neither")),
        Some(text("before")),
        Some(absent("neither")),
        Some(absent("before")),
    ];
    for (shop, pages, since, is_rise) in [(4, 0, 4, false), (1, 9, 4, true)] {
        for held in &there {
            let mut log = Log::new();
            log.recorded(0, PAGES, Some("/srv/pages"), Some("/srv/pages/.git"));
            earlier(&mut log, SHOP, 0..20, shop);
            earlier(&mut log, PAGES, 20..40, pages);
            runs(&mut log, 40..60, "after", since);
            log.run(60, 1);
            log.session_in(PAGES, ACCEPTED + 1, 60, 60, held.clone());
            log.calls(60, 60, "failed", 10);
            let all = log.after().expect("sessions");
            assert_eq!(
                (all.before, all.after, all.unknown),
                (20, 20, 0),
                "{held:?}"
            );
            let one = measure(&all, Measure::FailedCalls);
            let of = |failed: usize| share(20, 20 * failed as u64, 200);
            assert_eq!((one.before, one.after), (of(shop), of(since)), "{held:?}");
            assert_eq!(one.is_rise, Some(is_rise), "{held:?}");
        }
    }
}

/// A change that takes the file away stands where there is none, and the old text counts beside it.
#[test]
fn a_file_that_the_change_took_away_is_one_with_the_change() {
    let mut log = Log::new();
    earlier(&mut log, SHOP, 0..2, 0);
    runs(&mut log, 2..3, "before", 0);
    log.run(3, 1);
    let absent = json!({ "kind": "absent", "stands": "after" });
    log.session(ACCEPTED + 1, 3, 3, Some(absent));
    let all = log.after().expect("a session");
    assert_eq!((all.before, all.after, all.unknown), (3, 1, 0));
}

/// Another checkout of the repository is the same place, one on another node or of another project is not,
/// and where nobody can say it the session counts on no side and is told.
#[test]
fn an_older_session_counts_where_its_repository_is_known_to_have_the_file() {
    let (beside, gone, plain, never) = (0x51, 0x52, 0x53, 0x54);
    let mut log = Log::new();
    let common = Some("/srv/shop/.git");
    log.recorded(0, beside, Some("/srv/beside"), common);
    log.recorded(0, gone, None, None);
    log.recorded(0, plain, Some("/srv/plain"), None);
    runs(&mut log, 0..1, "after", 0);
    let counted = |log: &Log| {
        let all = log.after().expect("a session");
        (all.before, all.unknown)
    };
    assert_eq!(counted(&log), (0, 0));
    earlier(&mut log, beside, 1..2, 0);
    assert_eq!(counted(&log), (1, 0));
    earlier(&mut log, plain, 2..3, 0);
    assert_eq!(counted(&log), (1, 0), "it ran in no repository");
    earlier(&mut log, gone, 3..4, 0);
    earlier(&mut log, never, 4..6, 0);
    assert_eq!(counted(&log), (1, 3));
    // Another project that has a checkout of the same repository was never asked.
    log.run(6, 2);
    log.session(ACCEPTED - 1, 6, 6, None);
    assert_eq!(counted(&log), (1, 3));
    // A record that says more goes before one that says less, whichever came first.
    log.recorded(1, gone, Some("/srv/gone"), common);
    log.recorded(2, gone, None, None);
    assert_eq!(counted(&log), (2, 2));
    // The same folder on another node is another repository.
    let elsewhere = log.texts.iter().find(|text| text.contains("/srv/beside"));
    let elsewhere = elsewhere.expect("the record");
    let node = |n: usize| format!(r#""node":"{}""#, made(n));
    let elsewhere = elsewhere.replace(&node(8), &node(0x18));
    let elsewhere = elsewhere.replace(&made(beside), &made(never));
    log.push_text(elsewhere.replace(&made(0x10_0002), &made(0x11_0002)));
    assert_eq!(counted(&log), (2, 0));
    // The person's own file lies in no repository, and every session of the project carries it.
    let own = |log: &Log| {
        let own = log.after_of(None).expect("a session");
        (own.before, own.after, own.unknown)
    };
    assert_eq!(own(&log), (5, 1, 0));
    // One since with the old text counts for it in any folder, and for the file of a repository in none.
    log.run(7, 1);
    log.session_in(plain, ACCEPTED + 1, 7, 7, Some(text("before")));
    assert_eq!(own(&log), (6, 1, 0));
    assert_eq!(counted(&log), (2, 0));
    // Any text of it makes a project one that carries it, also where the change took the file away.
    log.run(8, 2);
    log.session(ACCEPTED + 1, 8, 8, Some(text("neither")));
    assert_eq!(
        own(&log),
        (7, 1, 0),
        "the older session of the other project"
    );
    assert_eq!(counted(&log), (2, 0));
}

#[test]
fn nothing_is_told_before_a_session_ran_with_the_new_text() {
    let mut log = Log::new();
    runs(&mut log, 0..3, "before", 1);
    assert_eq!(log.after(), None);
    runs(&mut log, 3..4, "after", 1);
    assert_eq!(log.after().map(|one| (one.before, one.after)), Some((3, 1)));
}

#[test]
fn a_rise_of_failed_calls_is_told_with_its_numbers() {
    let mut log = Log::new();
    runs(&mut log, 0..20, "before", 1);
    runs(&mut log, 20..30, "after", 4);
    runs(&mut log, 30..39, "after", 2);
    // A call that never ran, and one that was cut off, are none.
    log.calls(1, 1, "refused", 5);
    log.calls(1, 1, "interrupted", 5);
    let one = measure(&log.after().expect("sessions"), Measure::FailedCalls);
    assert_eq!(
        (one.before, one.after),
        (share(20, 20, 200), share(19, 58, 190))
    );
    assert_eq!(one.is_rise, None, "one session is missing");
    runs(&mut log, 39..40, "after", 2);
    let one = measure(&log.after().expect("sessions"), Measure::FailedCalls);
    assert_eq!(one.after, share(20, 60, 200));
    assert_eq!(one.is_rise, Some(true));
    // No run ended and none was placed, so nothing is said of either.
    assert_eq!(log.after().expect("sessions").compared.len(), 1);
}

/// The daemon reads what comes and not the log anew.
#[test]
fn a_reader_that_follows_the_log_knows_what_one_that_reads_it_anew_does() {
    let mut log = Log::new();
    runs(&mut log, 0..20, "before", 1);
    runs(&mut log, 20..40, "after", 3);
    // A call that came first from another source, and says the same.
    let call = log
        .texts
        .iter()
        .rfind(|text| text.contains("tool.finished"));
    let call = call
        .expect("a call")
        .replace(r#""source":"hive""#, r#""source":"telemetry""#);
    log.texts.insert(0, call);
    // One that is older than the days that count, which a log that is read anew leaves out again.
    let old = json!({ "harness_id": null, "tool": "Bash", "outcome": "failed" });
    log.push(ACCEPTED - 31 * 24 * 60, "tool.finished", 0, Some(0), old);
    let all = log.after();
    let proposal = made(PROPOSAL).parse().expect("an id");
    let project = Some(made(1).parse().expect("an id"));
    for later in [0, 1, 30, 200] {
        let mut watched = log.followed(later);
        let followed = watched.after(proposal, project, minute(ACCEPTED));
        assert_eq!(followed, all, "{later}");
        // It begins anew with nothing, and leaves out what it left out.
        let nothing = Watched::of_changes_since(minute(ACCEPTED));
        assert_ne!(watched, nothing);
        watched.reset();
        assert_eq!(watched, nothing);
    }
    let one = measure(&all.expect("sessions"), Measure::FailedCalls);
    assert_eq!(
        (one.before, one.after),
        (share(20, 20, 200), share(20, 60, 200))
    );
}

/// What was before the days that count is left out, but for the project of a run that began then.
#[test]
fn calls_that_are_older_than_the_days_that_count_are_left_out() {
    let mut log = Log::new();
    runs(&mut log, 0..1, "after", 3);
    let old = json!({ "harness_id": null, "tool": "Bash", "outcome": "failed" });
    log.push(
        ACCEPTED - 30 * 24 * 60,
        "tool.finished",
        0,
        Some(0),
        old.clone(),
    );
    log.push(
        ACCEPTED - 30 * 24 * 60 - 1,
        "tool.finished",
        0,
        Some(0),
        old,
    );
    log.session(ACCEPTED - 1, 0, 1, None);
    log.calls(0, 1, "ok", 1);
    let one = measure(&log.after().expect("sessions"), Measure::FailedCalls);
    assert_eq!((one.before, one.after), (share(1, 0, 1), share(1, 4, 11)));
}

/// All the failures are of one session, whose calls fail together.
#[test]
fn many_failures_of_one_session_are_no_rise() {
    let mut log = Log::new();
    runs(&mut log, 0..30, "before", 0);
    runs(&mut log, 30..60, "after", 0);
    log.calls(30, 30, "failed", 200);
    let one = measure(&log.after().expect("sessions"), Measure::FailedCalls);
    assert_eq!(
        (one.before, one.after),
        (share(30, 0, 300), share(30, 200, 500))
    );
    assert_eq!(one.is_rise, Some(false));
}

#[test]
fn a_difference_of_less_than_a_quarter_is_no_rise_however_many_sessions_ran() {
    for (failed, is_rise) in [(5, true), (4, false)] {
        let mut log = Log::new();
        runs(&mut log, 0..60, "before", 4);
        runs(&mut log, 60..120, "after", failed);
        let one = measure(&log.after().expect("sessions"), Measure::FailedCalls);
        assert_eq!(one.is_rise, Some(is_rise), "{one:?}");
        // Fewer failures are none either.
        let turned = [(Side::Before, 50, 100), (Side::After, 40, 100)];
        let many = turned.iter().cycle().take(100).copied().collect::<Vec<_>>();
        let one = compared(Measure::FailedCalls, &many).expect("both sides");
        assert_eq!(one.is_rise, Some(false));
    }
    // 40 in 100 against 49, with sessions that are all alike.
    let sides = [(Side::Before, 40, 100), (Side::After, 49, 100)];
    let many = sides.iter().cycle().take(200).copied().collect::<Vec<_>>();
    let one = compared(Measure::FailedCalls, &many).expect("both sides");
    assert_eq!(one.is_rise, Some(false), "{one:?}");
}

/// Twenty sessions are a sample, so their spread is reckoned by one less than they are: a difference that is
/// more than twice the error only where they are taken for everything is no rise.
#[test]
fn the_error_is_that_of_a_sample() {
    for (off, is_rise) in [(136, false), (140, true)] {
        let mut draws = vec![(Side::Before, 400, 1_000); 20];
        for n in 0..20 {
            let spread = if n % 2 == 0 { 700 } else { 100 };
            draws.push((Side::After, spread + off, 1_000));
        }
        let one = compared(Measure::FailedCalls, &draws).expect("both sides");
        assert_eq!(one.after.hits, 20 * (400 + off));
        assert_eq!(one.is_rise, Some(is_rise), "{one:?}");
    }
}

/// A run in which one session had another text, or of whose text nobody can say, may have failed by that one.
#[test]
fn a_run_counts_where_every_session_of_it_does() {
    let absent = || Some(json!({ "kind": "absent", "stands": "neither" }));
    let others = [
        ("after", Some(text("after")), true),
        ("after", Some(text("before")), false),
        ("after", Some(text("neither")), false),
        ("after", Some(json!({ "kind": "unread" })), false),
        ("after", absent(), false),
        ("after", None, false),
        ("before", Some(text("before")), true),
        ("before", Some(text("neither")), false),
        ("before", None, false),
    ];
    for (stands, other, counts) in others {
        let mut log = Log::new();
        // One run on each side, and the one that is looked at.
        for (run, stands) in [(0, "before"), (1, "after"), (2, stands)] {
            log.run(run, 1);
            log.session(ACCEPTED + 1, run, run, Some(text(stands)));
            log.ended(run, "met");
        }
        log.session(ACCEPTED + 1, 2, 3, other.clone());
        let one = measure(&log.after().expect("sessions"), Measure::FailedRuns);
        let draws = one.before.draws + one.after.draws;
        assert_eq!(draws, 2 + u64::from(counts), "{stands} beside {other:?}");
    }
}

/// A session that is older than the days that count is on no side, and takes its run out with it: it ran with
/// whatever the file held by then.
#[test]
fn a_run_with_a_session_older_than_the_days_that_count_does_not_count() {
    for (days, counts) in [(29, true), (40, false)] {
        let mut log = Log::new();
        for (run, stands) in [(0, "before"), (1, "after"), (2, "before")] {
            log.run(run, 1);
            log.session(ACCEPTED + 1, run, run, Some(text(stands)));
            log.ended(run, "met");
        }
        log.session(ACCEPTED - days * 24 * 60, 2, 3, None);
        let one = measure(&log.after().expect("sessions"), Measure::FailedRuns);
        assert_eq!(
            (one.before.draws, one.after.draws),
            (1 + u64::from(counts), 1),
            "{days}"
        );
    }
}

#[test]
fn runs_that_failed_and_runs_with_a_retry_at_a_higher_tier_are_compared() {
    let mut log = Log::new();
    runs(&mut log, 0..24, "before", 0);
    runs(&mut log, 24..48, "after", 0);
    let by_rule = json!({ "kind": "rule", "rule": "mechanical", "project": null });
    let escalated = json!({ "kind": "escalation", "rule": "mechanical", "project": null });
    for n in 0..48 {
        let outcome = match n {
            // The person stopped it, or nobody said what became of it.
            0 | 24 => "stopped",
            1 | 25 => "closed",
            2 | 26..=31 => "failed",
            32..=33 => "given_up",
            _ => "met",
        };
        log.ended(n, outcome);
        log.placed(n, &by_rule, "enforce");
        if matches!(n, 3 | 30..=38) {
            log.placed(n, &escalated, "enforce");
        }
        // What shadow mode would have done was not done, and what was advised the person may have left.
        log.placed(n, &escalated, "shadow");
        log.placed(n, &escalated, "advise");
    }
    // One run that had both texts, and two that the router did not place itself.
    log.run(50, 1);
    log.session(ACCEPTED + 1, 50, 50, Some(text("before")));
    log.session(ACCEPTED + 1, 50, 51, Some(text("after")));
    log.ended(50, "failed");
    log.run(52, 1);
    log.session(ACCEPTED + 1, 52, 52, Some(text("after")));
    log.placed(52, &escalated, "shadow");
    log.run(53, 1);
    log.session(ACCEPTED + 1, 53, 53, Some(text("after")));
    log.placed(53, &escalated, "advise");
    let all = log.after().expect("sessions");
    assert_eq!((all.before, all.after), (25, 27));
    let failed = measure(&all, Measure::FailedRuns);
    assert_eq!(
        (failed.before, failed.after),
        (share(22, 1, 22), share(22, 8, 22))
    );
    assert_eq!(failed.is_rise, Some(true));
    let escalated = measure(&all, Measure::EscalatedRuns);
    assert_eq!(
        (escalated.before, escalated.after),
        (share(24, 1, 24), share(24, 9, 24))
    );
    assert_eq!(escalated.is_rise, Some(true));
}
