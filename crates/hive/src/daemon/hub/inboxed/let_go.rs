//! A session that Hive launched and holds no more, and of which the log holds no end that stands (`hub/let_go.rs`): when the
//! tick of the ends ends it, and each thing that keeps it.

use std::num::NonZeroUsize;
use std::sync::atomic::AtomicUsize;

use hive_core::clock::Draw;
use hive_core::event::ReadEvent;
use hive_core::event::session::{Compacted, Ended};
use hive_core::spine::EndCause;
use hive_store::contract::{Entry, Reader, Scope, Store};
use serde_json::json;

use super::confirmed::restarted;
use super::*;

const RULE: &str =
    "the module doc of crates/hive/src/daemon/unseen.rs, A session that Hive launched";

/// Where the steps of the tick stand.
const LOOK: &str = "the module doc of crates/hive/src/daemon/hub/let_go.rs";

const HOUR: u64 = 60 * 60_000;
const DAY: u64 = 24 * HOUR;

/// What the launches say of the session of a case.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Says {
    /// The part says what it holds.
    says: bool,
    /// The part holds it, and something may run of it.
    held: bool,
    /// The part holds it in its memory, though its files say that nothing runs of it.
    holds: bool,
    /// Its launch is under way.
    begins: bool,
    /// The folder of the sessions is there.
    kept: bool,
    /// Its own folder is there and keeps nothing of it.
    nothing: bool,
}

/// Hive let it go.
const LET_GO: Says = Says {
    says: true,
    held: false,
    holds: false,
    begins: false,
    kept: true,
    nothing: true,
};

/// The launches of a case, over the one session of it.
struct Part {
    session: SessionId,
    says: Mutex<Says>,
    /// How often they were asked what the part holds.
    asked: AtomicUsize,
    /// The other sessions that Hive let go.
    others: Mutex<BTreeSet<SessionId>>,
    /// How often the folder of the sessions was listed.
    listed: AtomicUsize,
}

impl Part {
    fn says(&self) -> Says {
        *self.says.lock().expect("the launches of the test")
    }

    fn one(&self, is_one: bool) -> impl Iterator<Item = SessionId> {
        is_one.then_some(self.session).into_iter()
    }
}

impl Launches for Part {
    fn version(&self, _: &str, _: &str) -> Option<HarnessVersion> {
        None
    }

    fn held(&self) -> Option<BTreeSet<SessionId>> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let says = self.says();
        says.says.then(|| self.one(says.held).collect())
    }

    fn holds(&self) -> Option<BTreeSet<SessionId>> {
        let holds = self.says().holds;
        Some(self.held()?.into_iter().chain(self.one(holds)).collect())
    }

    fn beginning(&self) -> BTreeMap<SessionId, Begins> {
        let begins = self.one(self.says().begins);
        begins.map(|one| (one, Begins::NotYet)).collect()
    }

    fn are_kept(&self) -> bool {
        self.says().kept
    }

    fn nothing_kept_of(&self, sessions: &BTreeSet<SessionId>) -> BTreeSet<SessionId> {
        self.listed.fetch_add(1, Ordering::SeqCst);
        let others = self.others.lock().expect("the launches of the test");
        let mut let_go = others.clone();
        let_go.extend(self.one(self.says().nothing));
        let_go.intersection(sessions).copied().collect()
    }
}

/// A session that Hive launched at the start of the case and that started then.
struct Case {
    hubbed: Hubbed,
    clock: Arc<SimulatedClock>,
    part: Arc<Part>,
    started: Value,
}

impl Case {
    fn new() -> Self {
        let (mut hubbed, clock) = hubbed(true, None);
        post(&mut hubbed, 0, 1, "SessionStart", r#","source":"startup""#);
        let started = of_kind(&hubbed, "session.started")[0].clone();
        let launch = launch_of(&started, at(0));
        hubbed.hub.grow(vec![launch]).expect("the log grows");
        Self::over(hubbed, clock, started)
    }

    fn over(mut hubbed: Hubbed, clock: Arc<SimulatedClock>, started: Value) -> Self {
        let part = Arc::new(Part {
            session: serde_json::from_value(started["session"].clone()).expect("the session"),
            says: Mutex::new(LET_GO),
            asked: AtomicUsize::new(0),
            others: Mutex::default(),
            listed: AtomicUsize::new(0),
        });
        hubbed
            .hub
            .launched_by(Arc::clone(&part) as Arc<dyn Launches>);
        Self {
            hubbed,
            clock,
            part,
            started,
        }
    }

    /// The daemon starts again so long after the start of the case, over the same log.
    fn starts_again(&self, later: u64) -> Self {
        let (mut hubbed, clock) = restarted(&self.hubbed, ms(later), None, Arc::default());
        hubbed.hub.watch_with(StartedAgo::of(None));
        Self::over(hubbed, clock, self.started.clone())
    }

    fn part_says(&self, says: Says) {
        *self.part.says.lock().expect("the launches of the test") = says;
    }

    /// The tick of the ends so long after the start of the case.
    fn ticks(&mut self, after: u64) {
        self.clock.set(at(after));
        ticks(&mut self.hubbed.hub);
    }

    /// The ends of the log that read: how each says that the session ended, and when.
    fn ends(&self) -> Vec<(String, Value)> {
        let ends = of_kind(&self.hubbed, "session.ended").into_iter();
        let ends = ends.filter(|end| !end["data"].is_null());
        ends.map(|end| {
            let cause = end["data"]["cause"]["kind"].as_str().expect("a cause");
            (cause.to_owned(), end["at"].clone())
        })
        .collect()
    }

    /// An event of the session, so long after the start of the case.
    fn event(&self, after: u64, seed: u8, source: Source, data: Data) -> Value {
        let of = |id: &str| self.started[id].clone();
        let event = Event::new(EventFields {
            id: Draw::given(at(after), [seed; RANDOM_BYTES]).id(EventId::new),
            at: at(after),
            node: serde_json::from_value(of("node")).expect("a node"),
            source,
            run: serde_json::from_value(of("run")).expect("a run"),
            agent: serde_json::from_value(of("agent")).expect("an agent"),
            session: serde_json::from_value(of("session")).expect("a session"),
            turn: None,
            actor: None,
            data,
        });
        serde_json::to_value(event.expect("an event")).expect("JSON")
    }

    fn takes(&mut self, text: String) {
        self.hubbed.hub.grow(vec![text]).expect("the log grows");
    }

    /// Whether the session ended after more than a day in which nothing came of it, from so long after the start on.
    fn ends_from(&mut self, after: u64) -> bool {
        self.ticks(after);
        let before = self.ends();
        for later in [DAY - 1, DAY, DAY + HOUR, 3 * DAY] {
            self.ticks(after + later);
        }
        self.ends() != before
    }
}

/// The tick of the ends, as `listen.rs` takes it.
fn ticks<S: Store>(hub: &mut Hub<S>)
where
    S::Reader: Reader + Send + Sync,
{
    if let Some(waiting) = hub.lose_quiet() {
        hub.lost_quiet(waiting.kept_now());
    }
    let asks = hub.asks_of_the_launched();
    let said = asks.and_then(|asks| asks.run());
    if let Some(waiting) = said.and_then(|said| hub.lose_let_go(said)) {
        hub.lost_quiet(waiting.kept_now());
    }
}

/// A case with a second session that Hive launched and let go, with both of them in the order of their ids.
fn of_two() -> (Case, [SessionId; 2]) {
    let mut case = Case::new();
    let start = r#","source":"startup""#;
    post_of("s2", &mut case.hubbed, 0, 3, "SessionStart", start, None);
    let started = of_kind(&case.hubbed, "session.started");
    let is_other = |one: &&Value| one["session"] != case.started["session"];
    let second = started.iter().find(is_other).expect("the second session");
    let launch = launch_of(second, at(1));
    case.takes(launch);
    let second = serde_json::from_value(second["session"].clone()).expect("a session");
    case.part
        .others
        .lock()
        .expect("the launches of the test")
        .insert(second);
    let mut both = [case.part.session, second];
    both.sort();
    (case, both)
}

/// The sessions that ended, in the order of their ends.
fn over<S: Store>(hubbed: &Hubbed<S>) -> Vec<SessionId>
where
    S::Reader: Reader + Send + Sync,
{
    let page = hubbed.hub.reader_apart();
    let page = page.read(
        &Scope::All,
        None,
        NonZeroUsize::new(1_000).expect("not zero"),
    );
    let entries = page.expect("the log reads").entries;
    let events = entries.iter().filter_map(Entry::event);
    let ends = events.filter(|event| {
        (event.stated.kind.as_ref()).is_some_and(|kind| kind.as_str() == "session.ended")
    });
    ends.filter_map(|end| end.stated.session).collect()
}

/// An event by which a session goes on.
fn compacted() -> Data {
    Data::SessionCompacted(Compacted {
        context_before: None,
        context_after: None,
    })
}

fn ended() -> Data {
    Data::SessionEnded(Ended {
        cause: EndCause::Closed {},
        harness_id: None,
    })
}

/// The text that stands for the row of `event` where nothing is left of it but its place, its session and these `fields`.
fn lost_row(event: &Value, fields: &[&str]) -> String {
    let left = ["id", "session"].iter().chain(fields);
    let left: Vec<String> = left
        .map(|field| format!(r#""{field}":{}"#, event[*field]))
        .collect();
    format!(
        r#"{{"row_damaged":{{"change":1,"why":"its text is no JSON"}},{}}}"#,
        left.join(",")
    )
}

/// The time of so long after the start of the case, as an event states it.
fn stated(after: u64) -> Value {
    serde_json::to_value(at(after)).expect("a time")
}

/// It ends a day after its last event and no tick before that, as lost, at that event, and nobody is named for it.
#[test]
fn a_launched_session_that_lost_its_end_ends_a_day_after_its_last_event() {
    let mut case = Case::new();
    let call = r#","tool_name":"Bash","tool_use_id":"toolu_09","tool_input":{}"#;
    post(&mut case.hubbed, HOUR, 2, "PreToolUse", call);
    for after in [HOUR, DAY, HOUR + DAY - 1] {
        case.ticks(after);
        assert_eq!(case.ends(), [], "{after}: {RULE}");
    }
    case.ticks(HOUR + DAY);
    assert_eq!(case.ends(), [("lost".to_owned(), stated(HOUR))], "{RULE}");
    let end = of_kind(&case.hubbed, "session.ended").remove(0);
    assert_eq!(
        (&end["source"], &end["actor"]),
        (&json!("hive"), &Value::Null)
    );
    case.ticks(HOUR + 2 * DAY);
    assert_eq!(case.ends().len(), 1, "once");
}

/// After a start of the daemon it ends once the spool was taken an hour ago, or where that was not taken a day after the
/// start. Its last event lies a day back all the same.
#[test]
fn a_launched_session_that_lost_its_end_ends_an_hour_after_a_start_at_the_earliest() {
    // How long after the last event the daemon starts, whether it took the spool, and after how long the session ends.
    for (start, spool, ends) in [
        (30 * HOUR, true, 31 * HOUR),
        (10 * HOUR, true, DAY),
        (30 * HOUR, false, 30 * HOUR + DAY),
    ] {
        let mut case = Case::new().starts_again(start);
        let taken = case.hubbed.hub.spool_taken();
        taken.store(spool, Ordering::SeqCst);
        case.ticks(start);
        case.ticks(ends - 1);
        assert_eq!(case.ends(), [], "a start after {start}: {RULE}");
        case.ticks(ends);
        assert_eq!(case.ends().len(), 1, "a start after {start}: {RULE}");
    }
}

/// Holds that the session does not end for days while the launches say `says`, and that it does once they do not.
fn keeps(says: Says) {
    let mut case = Case::new();
    case.part_says(says);
    assert!(!case.ends_from(0), "{says:?}: {RULE}");
    case.part_says(LET_GO);
    case.ticks(3 * DAY + 60_000);
    assert_eq!(case.ends().len(), 1, "the premise: {says:?}");
}

#[test]
fn a_launched_session_that_the_part_holds_does_not_end() {
    keeps(Says {
        held: true,
        ..LET_GO
    });
}

#[test]
fn a_launched_session_does_not_end_while_the_part_does_not_say_what_it_holds() {
    keeps(Says {
        says: false,
        ..LET_GO
    });
}

#[test]
fn a_launched_session_does_not_end_while_it_begins() {
    keeps(Says {
        begins: true,
        ..LET_GO
    });
}

#[test]
fn a_launched_session_does_not_end_while_the_folder_of_the_sessions_is_away() {
    keeps(Says {
        kept: false,
        ..LET_GO
    });
}

/// The memory of the part decides, whatever its files say.
#[test]
fn a_launched_session_that_the_part_holds_in_its_memory_does_not_end() {
    keeps(Says {
        holds: true,
        ..LET_GO
    });
}

/// So it is where its own folder is away (`launching.rs`).
#[test]
fn a_launched_session_does_not_end_while_its_folder_keeps_something_of_it() {
    keeps(Says {
        nothing: false,
        ..LET_GO
    });
}

/// A harness that a hook named runs, whatever the part says.
#[test]
fn a_launched_session_of_which_a_harness_runs_does_not_end() {
    let mut case = Case::new();
    case.hubbed.hub.watch_with(StartedAgo::of(None));
    let resume = r#","tool_name":"Bash","tool_use_id":"toolu_09","tool_input":{}"#;
    post_by(&mut case.hubbed, 1, 2, "PreToolUse", resume, Some("41"));
    assert!(!case.ends_from(1), "{RULE}");
}

/// An end that was taken back: the session went on by hand, where Hive does not hold it. Whatever the end said, one of the
/// tick itself among them, the tick never ends it again, and it asks nobody more about it.
#[test]
fn a_launched_session_whose_end_was_taken_back_is_never_ended() {
    for by_the_tick in [false, true] {
        let mut case = Case::new();
        let ended = if by_the_tick {
            assert!(case.ends_from(0), "the premise");
            4 * DAY
        } else {
            post(&mut case.hubbed, 1, 2, "SessionEnd", r#","reason":"other""#);
            1
        };
        assert_eq!(case.ends().len(), 1, "the premise");
        let call = r#","tool_name":"Bash","tool_use_id":"toolu_09","tool_input":{}"#;
        post(&mut case.hubbed, ended + 1, 3, "PreToolUse", call);
        assert!(
            !case.ends_from(ended + 1),
            "by the tick {by_the_tick}: {RULE}"
        );
        let asked = case.part.asked.load(Ordering::SeqCst);
        case.ticks(ended + 5 * DAY);
        assert_eq!(case.part.asked.load(Ordering::SeqCst), asked, "once");
        // Its next event asks once more, and the answer is the same.
        let call = call.replace("toolu_09", "toolu_10");
        post(&mut case.hubbed, ended + 5 * DAY, 4, "PreToolUse", &call);
        assert!(!case.ends_from(ended + 5 * DAY), "{RULE}");
        assert!(case.part.asked.load(Ordering::SeqCst) > asked);
    }
}

/// Its end is lost, and its harness said that it took the session up again.
#[test]
fn a_launched_session_that_was_taken_up_again_after_a_lost_end_is_never_ended() {
    let mut case = Case::new();
    post(
        &mut case.hubbed,
        1,
        2,
        "SessionStart",
        r#","source":"resume""#,
    );
    assert_eq!(
        of_kind(&case.hubbed, "session.resumed").len(),
        1,
        "the premise"
    );
    assert!(!case.ends_from(1), "{RULE}");
    // So it is where that row is lost too, but for its kind.
    let resumed = of_kind(&case.hubbed, "session.resumed").remove(0);
    let mut case = Case::new();
    case.takes(lost_row(&resumed, &["kind"]));
    assert!(!case.ends_from(1), "{RULE}");
}

/// What the row of a lost end still says decides whether the session went on after it: by its time, and by its place where
/// that is lost.
#[test]
fn a_launched_session_goes_on_after_a_lost_end_by_what_came_after_it_and_not_by_a_late_line() {
    let whole = ["kind", "at", "source"];
    let no_time = ["kind", "source"];
    let (line, hive) = (Source::TranscriptImport, Source::Hive);
    let met = || {
        Data::SessionMet(hive_core::event::session::Met {
            harness: "claude-code".parse().expect("a harness"),
            harness_id: ExternalId::from_reported("s1").expect("an id"),
        })
    };
    // What is left of the end of the second hour, the event that the log holds behind it, and whether the tick ends it.
    type Behind = (u64, Source, Data);
    let cases: [(&[&str], Option<Behind>, bool); 12] = [
        (&whole, None, true),
        (&whole, Some((HOUR, line.clone(), compacted())), true),
        (&whole, Some((2 * HOUR, line.clone(), compacted())), true),
        (
            &whole,
            Some((2 * HOUR + 1, line.clone(), compacted())),
            false,
        ),
        (&no_time, None, true),
        (&no_time, Some((HOUR, line.clone(), compacted())), false),
        (&no_time, Some((HOUR, hive, met())), true),
        // Without its kind it may have been the end.
        (&["source"], None, true),
        (&["source"], Some((HOUR, line.clone(), compacted())), false),
        (&["at"], None, true),
        (&["at"], Some((2 * HOUR, line.clone(), compacted())), true),
        (&["at"], Some((2 * HOUR + 1, line, compacted())), false),
    ];
    for (left, behind, ends) in cases {
        let mut case = Case::new();
        let end = case.event(2 * HOUR, 5, Source::Hook, ended());
        case.takes(lost_row(&end, left));
        let says = format!("{left:?}, then {behind:?}: {RULE}");
        if let Some((after, source, data)) = behind {
            let event = case.event(after, 6, source, data);
            case.takes(event.to_string());
        }
        assert_eq!(case.ends_from(3 * HOUR), ends, "{says}");
    }
}

/// Of a second lost event behind the lost end the tick takes that the session went on by it where its time is lost and
/// nothing says otherwise, also where the time of the end is known. One of a known time counts by that.
#[test]
fn a_launched_session_with_a_second_lost_event_behind_its_lost_end_may_have_gone_on() {
    let ends: [&[&str]; 4] = [&["kind", "at"], &["kind"], &["at"], &[]];
    // What is left of an event of an hour after the end, and whether the session may have gone on by it.
    let behind: [(&[&str], bool); 7] = [
        (&[], true),
        (&["kind"], true),
        (&["source"], true),
        (&["kind", "source"], true),
        (&["at"], true),
        (&["kind", "at"], true),
        (&["kind", "at", "source"], true),
    ];
    for end_left in ends {
        for (left, may_have) in behind {
            let mut case = Case::new();
            let end = case.event(2 * HOUR, 5, Source::Hook, ended());
            case.takes(lost_row(&end, end_left));
            let event = case.event(3 * HOUR, 6, Source::Hook, compacted());
            case.takes(lost_row(&event, left));
            let ends = case.ends_from(4 * HOUR);
            assert_eq!(ends, !may_have, "{end_left:?}, then {left:?}: {RULE}");
        }
        // What Hive wrote is no word of the harness, where its kind says that it is no resume.
        for (left, may_have) in [(&["kind", "source"][..], false), (&["source"], true)] {
            let mut case = Case::new();
            let end = case.event(2 * HOUR, 5, Source::Hook, ended());
            case.takes(lost_row(&end, end_left));
            let told = case.event(HOUR, 6, Source::Hive, compacted());
            case.takes(lost_row(&told, left));
            let ends = case.ends_from(4 * HOUR);
            assert_eq!(
                ends, !may_have,
                "{end_left:?}, then {left:?} of Hive: {RULE}"
            );
        }
    }
}

/// A lost line of before the end that came to the log behind it says nothing, where both keep their time.
#[test]
fn a_launched_session_with_a_lost_line_of_before_its_lost_end_behind_it_ends() {
    let whole = ["kind", "at", "source"];
    for end_left in [&whole[..], &["kind", "at"], &["at"]] {
        let mut case = Case::new();
        let end = case.event(2 * HOUR, 5, Source::Hook, ended());
        case.takes(lost_row(&end, end_left));
        let line = case.event(HOUR, 6, Source::TranscriptImport, compacted());
        case.takes(lost_row(&line, &whole));
        assert!(case.ends_from(3 * HOUR), "{end_left:?}: {RULE}");
    }
}

/// A lost event without its time counts by its place: before the lost end it says nothing.
#[test]
fn a_launched_session_with_a_lost_event_before_its_lost_end_ends() {
    let mut case = Case::new();
    let event = case.event(HOUR, 6, Source::Hook, compacted());
    case.takes(lost_row(&event, &["kind", "source"]));
    let end = case.event(2 * HOUR, 5, Source::Hook, ended());
    case.takes(lost_row(&end, &["kind", "at", "source"]));
    assert!(case.ends_from(3 * HOUR), "{RULE}");
}

/// An end that a later build wrote does not read here, and nobody here knows what it says.
#[test]
fn a_launched_session_with_an_end_of_a_later_build_is_not_ended() {
    let mut case = Case::new();
    let mut end = case.event(HOUR, 5, Source::Hook, ended());
    end["data"]["a_later_field"] = json!(1);
    let text = serde_json::value::to_raw_value(&end).expect("a text");
    let read = ReadEvent::from_text(text).expect("an event");
    assert!(matches!(read, ReadEvent::Unread(_)), "the premise");
    case.takes(end.to_string());
    assert!(!case.ends_from(HOUR), "{RULE}");
}

/// A session with more events than a page of the log holds is read to its end.
#[test]
fn a_launched_session_whose_log_is_long_is_read_whole() {
    for is_taken_back in [false, true] {
        let mut case = Case::new();
        let mut events: Vec<String> = (0..1_100_u64)
            .map(|event| {
                let seed = u8::try_from(event % 250).expect("a byte");
                let event = case.event(event + 10, seed, Source::TranscriptImport, compacted());
                event.to_string()
            })
            .collect();
        if is_taken_back {
            events.push(case.event(5, 251, Source::Hook, ended()).to_string());
        }
        case.hubbed.hub.grow(events).expect("the log grows");
        assert_eq!(case.ends_from(2_000), !is_taken_back, "{RULE}");
    }
}

/// A log that does not read says nothing of a session: it does not end then, and a later tick asks again. A tick reads
/// the events of one session, and one that failed stands behind the others.
#[test]
fn a_launched_session_whose_log_does_not_read_ends_at_a_later_tick_and_behind_the_others() {
    use super::super::testing::{ReadsFail, hub_over};
    use hive_store::contract::Writer as _;

    let (case, [first, second]) = of_two();
    let texts = case.hubbed.texts();
    let node = case.hubbed.hub.installation.node;
    let clock = Arc::new(SimulatedClock::new(at(0)));
    let fails = Arc::new(AtomicUsize::new(0));
    let failing = |store| ReadsFail {
        store,
        fails: Arc::clone(&fails),
        appends_fail: Arc::default(),
        rows: Default::default(),
    };
    let moved = Arc::clone(&clock);
    let mut hubbed = hub_over(11, failing, |mut parts, token| {
        parts.clock = moved;
        parts.installation.node = node;
        parts.store.append(texts).expect("the store takes the log");
        let given = Given {
            token: Some(token),
            ..Given::default()
        };
        Hub::with(parts, given)
    });
    let part = Arc::clone(&case.part) as Arc<dyn Launches>;
    hubbed.hub.launched_by(part);
    ticks(&mut hubbed.hub);
    clock.set(at(DAY));
    fails.store(1, Ordering::SeqCst);
    ticks(&mut hubbed.hub);
    assert_eq!(
        fails.load(Ordering::SeqCst),
        0,
        "the premise: it was read once"
    );
    assert_eq!(over(&hubbed), [], "one read in a tick: {LOOK}");
    ticks(&mut hubbed.hub);
    assert_eq!(
        over(&hubbed),
        [second],
        "not the one that failed again: {LOOK}"
    );
    ticks(&mut hubbed.hub);
    assert_eq!(over(&hubbed), [second, first], "and that one then: {LOOK}");
}

/// The first of two is held for good by its folder. The second ends all the same, and one look into the folder of the
/// sessions is enough for both.
#[test]
fn a_launched_session_that_stays_does_not_stand_before_another() {
    let (mut case, [first, second]) = of_two();
    if first == case.part.session {
        case.part_says(Says {
            nothing: false,
            ..LET_GO
        });
    } else {
        (case.part.others.lock().expect("the launches of the test")).clear();
    }
    case.ticks(1);
    let listed = || case.part.listed.load(Ordering::SeqCst);
    assert_eq!(listed(), 0, "none is due");
    case.ticks(1 + DAY);
    assert_eq!(over(&case.hubbed), [second], "{LOOK}");
    assert_eq!(case.part.listed.load(Ordering::SeqCst), 1, "{LOOK}");
    // Both are due and stay.
    let (mut case, _) = of_two();
    (case.part.others.lock().expect("the launches of the test")).clear();
    case.part_says(Says {
        nothing: false,
        ..LET_GO
    });
    case.ticks(1);
    for tick in 1..3 {
        case.ticks(tick + DAY);
        let listed = case.part.listed.load(Ordering::SeqCst);
        assert_eq!(listed, usize::try_from(tick).expect("a count"), "{LOOK}");
    }
    assert_eq!(over(&case.hubbed), [], "the premise");
}

/// What the log said counts only for the session as it stood then: not where an event of it came since, at whatever time,
/// nor where Hive has it again.
#[test]
fn what_the_log_said_of_a_launched_session_is_void_once_the_session_changed() {
    type Changes = fn(&mut Case);
    let changes: [(&str, Changes); 4] = [
        ("a hook", |case| {
            let call = r#","tool_name":"Bash","tool_use_id":"toolu_09","tool_input":{}"#;
            post(&mut case.hubbed, DAY, 4, "PreToolUse", call);
        }),
        ("a late line", |case| {
            let line = case.event(0, 6, Source::TranscriptImport, compacted());
            case.takes(line.to_string());
        }),
        ("it begins", |case| {
            case.part_says(Says {
                begins: true,
                ..LET_GO
            });
        }),
        ("it is held", |case| {
            case.part_says(Says {
                held: true,
                ..LET_GO
            });
        }),
    ];
    for (what, change) in changes {
        let mut case = Case::new();
        case.ticks(0);
        case.clock.set(at(DAY));
        assert!(case.hubbed.hub.lose_quiet().is_none(), "the premise");
        let asks = case.hubbed.hub.asks_of_the_launched().expect("it is due");
        let said = asks.run().expect("Hive let it go");
        change(&mut case);
        assert!(
            case.hubbed.hub.lose_let_go(said).is_none(),
            "{what}: {LOOK}"
        );
        // It ends once a day passed without a word, and Hive has it no more.
        case.part_says(LET_GO);
        case.ticks(2 * DAY);
        assert_eq!(case.ends().len(), 1, "{what}: {LOOK}");
    }
}
