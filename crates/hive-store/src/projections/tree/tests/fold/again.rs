//! An event that comes again with another text, over the tree, the activity and the decisions: what
//! they then hold is what a rebuild from the start gives, whatever the texts said and in whatever
//! order they came, and they read the group of the event at most.

use proptest::prelude::*;
use serde_json::{Value, json};

use hive_core::event::permission;
use hive_core::event::rule::Done;

use super::super::kept::as_all_moves_give;
use super::super::waits::refused;
use super::*;
use crate::contract::{Entry, Scope};
use crate::log::follow::Unequal;
use crate::log::follow::counted::Counted;

/// Where an event that comes again is taken.
const AGAIN: &str = "takes_again and step_back in crates/hive-store/src/projections/tree/fold.rs";

/// A text as JSON.
pub(super) fn value(text: &str) -> Value {
    serde_json::from_str(text).expect("a text of the log is JSON")
}

/// The time that a text states, moved by some milliseconds.
pub(super) fn moved(at: &Value, millis: i64) -> Value {
    let at: Timestamp = (at.as_str().and_then(|at| at.parse().ok())).expect("a text states a time");
    let at = Timestamp::from_unix_millis(at.unix_millis() + millis).expect("a time");
    json!(at.to_string())
}

/// Gives a text what another says of some of its parts.
fn with(text: &Value, other: &Value, parts: &[&str]) -> Value {
    let mut text = text.clone();
    for part in parts {
        text[*part] = other[*part].clone();
    }
    text
}

/// What the kind of an event says.
const SAID: [&str; 3] = ["kind", "version", "data"];

/// Where an event is.
const TREE: [&str; 4] = ["run", "agent", "session", "turn"];

/// The forms of a second text of the event at `of`: the same, a few milliseconds earlier; from
/// another source; of another node; with the data of another event of its kind; of another kind;
/// of another session; of a run alone; of no run; as at first; and in a version that this build
/// does not read. Each states an earlier time than the one before, or a source or a version that
/// comes first, so that it takes the place of the text before it, unless the version of its kind is
/// an earlier one.
fn forms(texts: &[Value], of: usize) -> Vec<(&'static str, Value)> {
    let own = &texts[of];
    let next = |found: &dyn Fn(&Value) -> bool| {
        let after = texts.iter().skip(of + 1).chain(texts.iter().take(of));
        after.clone().find(|text| found(text))
    };
    let mut forms = vec![("a few milliseconds earlier", own.clone())];
    if own["source"] != "hive" {
        let mut text = own.clone();
        text["source"] = json!("hive");
        forms.push(("from Hive", text));
    }
    let mut node = own.clone();
    node["node"] = json!(NodeId::new(time(0), random(4, 77)).to_string());
    forms.push(("of another node", node));
    if let Some(other) = next(&|text| text["kind"] == own["kind"] && text["data"] != own["data"]) {
        forms.push((
            "with the data of another event",
            with(own, other, &["version", "data"]),
        ));
    }
    if let Some(other) = next(&|text| text["kind"] != own["kind"]) {
        forms.push(("of another kind", with(own, other, &SAID)));
    }
    if let Some(other) = next(&|text| {
        text["session"] != own["session"] && !text["session"].is_null() && text["turn"].is_null()
    }) {
        forms.push(("of another session", with(own, other, &TREE)));
    }
    let mut alone = own.clone();
    (TREE[1..].iter()).for_each(|part| alone[*part] = Value::Null);
    forms.push(("of a run alone", alone.clone()));
    alone["run"] = Value::Null;
    forms.push(("of no run", alone));
    forms.push(("as at first", own.clone()));
    let mut unread = own.clone();
    unread["version"] = json!(1_000);
    forms.push(("in a later version", unread));
    let source = if own["source"] == "hive" { 0 } else { 1 };
    for (step, (_, text)) in forms.iter_mut().enumerate() {
        text["at"] = moved(&text["at"], -1 - i64::try_from(step).expect("few forms"));
        if step > source {
            text["source"] = json!("hive");
        }
    }
    forms
}

/// Holds projections equal to a rebuild from the start of the log, and the state that is kept of each
/// session to the one that all its moves give.
pub(super) fn as_rebuilt(kept: &Followers, reader: &dyn Reader, when: &dyn Fn() -> String) {
    let mut rebuilt = followers(true);
    rebuilt.rebuild(reader).expect("the store in memory reads");
    let differs = kept.differs(&rebuilt);
    assert!(
        differs.is_empty(),
        "{}: an event that comes again left what a rebuild does not give: look at {AGAIN}: {}",
        when(),
        Unequal::Projections(differs)
    );
    let (tree, activity, _) = of(kept);
    as_all_moves_give(tree, activity, when);
}

/// Holds projections equal to those to which the events that stand came the other way round: what
/// they hold is a function of the set of events, which a rebuild, in the order of the log, does not
/// show by itself.
fn as_the_other_way_round(kept: &Followers, reader: &dyn Reader, when: &dyn Fn() -> String) {
    let mut texts: Vec<String> = (reader.read(&Scope::All, None, NonZeroUsize::MAX))
        .expect("the store in memory reads")
        .entries
        .iter()
        .filter_map(Entry::event)
        .map(|event| event.text.get().to_owned())
        .collect();
    texts.reverse();
    let mut store = store();
    store.append(texts).expect("the store in memory appends");
    let mut turned = followers(true);
    turned
        .rebuild(&store.reader())
        .expect("the store in memory reads");
    let differs = kept.differs(&turned);
    assert!(
        differs.is_empty(),
        "{}: what is held hangs on the order in which the events came: look at what a fact makes \
         again in crates/hive-store/src/projections/tree/mod.rs: {}",
        when(),
        Unequal::Projections(differs)
    );
}

/// What a session does many times a day, which is taken in place.
const DAILY: [&str; 5] = [
    "tool.called",
    "tool.finished",
    "turn.started",
    "permission.decided",
    "model_request.completed",
];

/// Events of every kind of the golden logs come again in every form, one after the other, and leave
/// what a rebuild gives. No form reads the whole log but one after which some text of the event
/// named neither a run nor a session.
#[test]
fn an_event_of_a_golden_log_that_comes_again_leaves_what_a_rebuild_gives() {
    let mut came = 0;
    for folder in golden() {
        let name = folder.display();
        let log = GoldenLog::read(&folder).unwrap_or_else(|why| panic!("{why}"));
        let mut store = store();
        store
            .append(log.texts.clone())
            .expect("the store in memory appends");
        let reader = store.reader();
        // The log holds some events twice, as a hook and the telemetry gave them: the text that the
        // store holds of each is the one that comes again.
        let texts: Vec<Value> = (reader.read(&Scope::All, None, NonZeroUsize::MAX))
            .expect("the store in memory reads")
            .entries
            .iter()
            .filter_map(Entry::event)
            .map(|event| value(event.text.get()))
            .collect();
        // Every third of the events of a kind in a short log, and one of each kind in a long one,
        // which is compared once for each event.
        let short = texts.len() < 500;
        let mut kinds: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (at, text) in texts.iter().enumerate() {
            let kind = text["kind"].as_str().expect("a text states its kind");
            kinds.entry(kind).or_default().push(at);
        }
        let counted = Counted::new(&reader);
        let mut kept = followers(true);
        kept.catch_up(&counted).expect("the store in memory reads");
        for (kind, events) in kinds {
            let few = if short { events.len().div_ceil(3) } else { 1 };
            for of in events.iter().step_by(events.len().div_ceil(few)) {
                let forms = forms(&texts, *of);
                let last = forms.len() - 1;
                let mut placed = !texts[*of]["run"].is_null() || !texts[*of]["session"].is_null();
                for (step, (form, text)) in forms.into_iter().enumerate() {
                    let when = || format!("{name}: the event {of} of the kind {kind}, {form}");
                    placed &= !text["run"].is_null() || !text["session"].is_null();
                    counted.took();
                    store
                        .append(vec![text.to_string()])
                        .expect("the store in memory appends");
                    kept.catch_up(&counted).expect("the store in memory reads");
                    let read = counted.took();
                    came += usize::from(read.again > 0);
                    assert!(
                        read.passes == 0 || !placed,
                        "{}: the whole log is read for it: look at {AGAIN}",
                        when()
                    );
                    if step < 2 && DAILY.contains(&kind) {
                        assert_eq!(
                            (read.pages, read.events),
                            (1, 1),
                            "{}: more than the event is read: look at {AGAIN}",
                            when()
                        );
                    }
                    if short || step == last {
                        as_rebuilt(&kept, &reader, &when);
                    }
                }
            }
        }
    }
    assert!(came > 1_000, "the golden logs give {came} such texts");
}

/// The events of a small world: two sessions by hand, the second of which goes on from the first,
/// with their turns, their ends, their reports and the closes of their runs; a run that Hive made
/// ([`made`]) whose lead is continued; an item that both sessions raise as a question, answered in
/// a session, in another and at no run, and withdrawn; a request that a rule refused, with the word by which the
/// shim takes that back; the records of two workspaces; two nodes that report; and a
/// meeting of the second session at the time of its start.
pub(super) fn world() -> Vec<Value> {
    let mut log = Log::new();
    let first = log.by_hand_in(10, "first", workspace(1));
    log.record(5, workspace(1), ("/place", "/place"));
    log.record(6, workspace(2), ("/link", "/place"));
    log.turn(12, first);
    log.call(13, first);
    let question = (1, NeedsYouKind::Question {});
    let at = |ids: Ids| (ids.0, Some(ids.1), Some(ids.2));
    let item = raise(&mut log, 14, at(first), question.clone());
    answer(&mut log, 15, at(first), item);
    log.turn_ended(16, first, TurnEndCause::Finished {});
    log.end(20, first, EndCause::Closed {}, Source::Hook);
    log.run_ended(3_700, first.0, RunOutcome::Closed);
    log.node = NodeId::new(time(0), random(4, 2));
    let second = log.by_hand_in(30, "second", workspace(2));
    let resumed = [(DerivedHow::Resumed, "first")];
    let source = Source::TranscriptImport;
    log.report(
        31,
        second,
        source,
        on(Some("model-one"), None, Some(&resumed)),
    );
    raise(&mut log, 32, at(second), question);
    answer(&mut log, 33, at(second), item);
    answer_of_no_run(&mut log, 34, item);
    withdraw(&mut log, 34, at(second), item);
    log.turn(35, second);
    log.push(38, at(second), None, asked_for());
    log.push(38, at(second), None, refused(Done::Applied, false));
    log.push(38, at(second), None, refused(Done::Unable, true));
    log.call(36, second);
    log.read(37, second);
    log.end(40, second, EndCause::Closed {}, Source::Hook);
    log.resumed(50, second, None);
    let run = made(&mut log, 60, 1);
    let later = (run, agent_id(101), session_id(90));
    let chosen = log.chosen(None, None, "model-two");
    log.launched(71, later, first.2);
    log.decided(71, later, chosen, Level::Enforce);
    log.session(72, (run, later.1), later.2);
    log.turn(73, later);
    let met = session::Met {
        harness: log.harness.clone(),
        harness_id: ExternalId::from_reported("second").expect("an id"),
    };
    log.push(
        30,
        (second.0, Some(second.1), Some(second.2)),
        None,
        met.into(),
    );
    log.texts.iter().map(|text| value(text)).collect()
}

/// Withdraws an item in a session.
fn withdraw(
    log: &mut Log,
    second: u64,
    place: (RunId, Option<AgentId>, Option<SessionId>),
    item: NeedsYouId,
) {
    let cause = EventId::new(time(0), random(7, 200));
    log.push(second, place, None, needs::Withdrawn { item, cause }.into());
}

/// The request of a permission that names no call.
fn asked_for() -> Data {
    permission::Requested {
        harness_id: None,
        tool: ExternalId::from_reported("Bash").expect("an id"),
        class: None,
    }
    .into()
}

/// Two sessions raise one item as a question, and the answer moves the one that raised it first. Where
/// its raise comes again as no question, the answer moves the other session, whose state was kept.
#[test]
fn a_raise_that_comes_again_as_no_question_leaves_the_answer_to_the_other_session() {
    let mut log = Log::new();
    let ids = ["first", "second"].map(|name| log.by_hand(10, name));
    let at = |ids: Ids| (ids.0, Some(ids.1), Some(ids.2));
    ids.iter().for_each(|ids| log.turn(12, *ids));
    let of_first = log.texts.len();
    let item = raise(&mut log, 20, at(ids[0]), (1, NeedsYouKind::Question {}));
    raise(&mut log, 30, at(ids[1]), (1, NeedsYouKind::Question {}));
    answer(&mut log, 40, at(ids[0]), item);
    let mut store = store();
    let reader = store.reader();
    let mut kept = followers(true);
    store
        .append(log.texts.clone())
        .expect("the store in memory appends");
    kept.catch_up(&reader).expect("the store in memory reads");
    let states = |kept: &Followers| {
        let (tree, activity, _) = of(kept);
        let last = |ids: Ids| tree.states(ids.2, activity).last().map(|last| last.state);
        ids.map(last)
    };
    as_rebuilt(&kept, &reader, &|| "the raises as they came".to_owned());
    assert_eq!(states(&kept), [Some(State::Running), Some(State::Waiting)]);

    let from = log.texts.len();
    raise(&mut log, 20, at(ids[0]), (1, NeedsYouKind::Plan {}));
    let (first, plan) = (value(&log.texts[of_first]), value(&log.texts[from]));
    let mut again = with(&first, &plan, &["data"]);
    again["at"] = moved(&again["at"], -1);
    store
        .append(vec![again.to_string()])
        .expect("the store in memory appends");
    kept.catch_up(&reader).expect("the store in memory reads");
    as_rebuilt(&kept, &reader, &|| "the first raise as a plan".to_owned());
    assert_eq!(states(&kept), [Some(State::Running), Some(State::Running)]);
}

/// The withdrawal of a question names another item when it comes again, and the refusal of a request is none then:
/// neither leaves what its earlier text said.
#[test]
fn what_closed_or_refused_and_comes_again_as_another_leaves_what_a_rebuild_gives() {
    let mut log = Log::new();
    let ids = log.by_hand(10, "asks");
    let place = (ids.0, Some(ids.1), Some(ids.2));
    let raise_one = |log: &mut Log, item| raise(log, 20, place, (item, NeedsYouKind::Question {}));
    let items = [1, 2].map(|item| raise_one(&mut log, item));
    for item in items {
        withdraw(&mut log, 21, place, item);
    }
    log.push(30, place, None, asked_for());
    log.push(30, place, None, refused(Done::Applied, false));
    log.push(30, place, None, refused(Done::Unable, false));
    let texts: Vec<Value> = log.texts.iter().map(|text| value(text)).collect();
    for kind in ["needs_you.withdrawn", "rule.decided"] {
        let of_it: Vec<&Value> = texts.iter().filter(|text| text["kind"] == kind).collect();
        let [first, other] = of_it[..] else {
            panic!("two of {kind}: {of_it:?}");
        };
        let mut store = store();
        let reader = store.reader();
        let mut kept = followers(true);
        store
            .append(log.texts.clone())
            .expect("the store in memory appends");
        kept.catch_up(&reader).expect("the store in memory reads");
        // The state is asked for, and so kept, before the first text comes again.
        as_rebuilt(&kept, &reader, &|| format!("the first text of {kind}"));
        for (step, says) in (1_i64..).zip([other, first, other]) {
            let mut again = with(first, says, &["data"]);
            again["at"] = moved(&again["at"], -step);
            store
                .append(vec![again.to_string()])
                .expect("the store in memory appends");
            kept.catch_up(&reader).expect("the store in memory reads");
            as_rebuilt(&kept, &reader, &|| format!("the text {step} of {kind}"));
        }
    }
}

/// The one event of a session comes with data that this build does not read, and then again with data
/// that it reads: only then does the tree know that the run and the session are of one group.
#[test]
fn an_event_that_is_read_when_it_comes_again_leaves_what_a_rebuild_gives() {
    let turn = (world().into_iter()).find(|text| text["kind"] == "turn.started");
    let turn = turn.expect("a turn starts in the small world");
    let mut unread = turn.clone();
    unread["data"] = json!({"harness_id": 5});
    unread["at"] = moved(&unread["at"], 1);
    let mut store = store();
    let reader = store.reader();
    let counted = Counted::new(&reader);
    let mut kept = followers(true);
    for text in [unread, turn] {
        store
            .append(vec![text.to_string()])
            .expect("the store in memory appends");
        counted.took();
        kept.catch_up(&counted).expect("the store in memory reads");
    }
    let read = counted.took();
    assert_eq!((read.again, read.passes), (1, 0), "{read:?}");
    as_rebuilt(&kept, &reader, &|| "a text that is read at last".to_owned());
}

/// A plan of a run that this build could not read, and that comes again as one that it reads, leaves
/// no close by the hour to a run that a launch opened by itself, as a rebuild says.
#[test]
fn a_plan_that_is_read_when_it_comes_again_leaves_what_a_rebuild_gives() {
    let mut log = Log::new();
    let ids = log.by_launch(0, 1);
    log.end(100, ids, EndCause::Closed {}, Source::Hook);
    log.run_ended(100 + 3600, ids.0, RunOutcome::Closed);
    log.planned(200, ids.0);
    let plan = value(&log.texts.pop().expect("a plan"));
    let mut unread = plan.clone();
    unread["data"] = json!({"edited": 5});
    unread["at"] = moved(&unread["at"], 1);
    let mut store = store();
    let reader = store.reader();
    let mut kept = followers(true);
    let mut take = |texts: Vec<String>| {
        (store.append(texts)).expect("the store in memory appends");
        kept.catch_up(&reader).expect("the store in memory reads");
    };
    take(log.texts);
    take(vec![unread.to_string()]);
    take(vec![plan.to_string()]);
    as_rebuilt(&kept, &reader, &|| "a plan that is read at last".to_owned());
}

/// The raise of a question comes again and names another item: the first one asks nothing any more.
/// The activity takes it in place, and the tree takes its group again, since the item of the earlier
/// text is not kept by the event.
#[test]
fn a_raise_that_names_another_item_takes_its_question_back() {
    let mut log = Log::new();
    let ids = log.by_hand(10, "asks");
    for item in 1..=2 {
        let place = (ids.0, Some(ids.1), Some(ids.2));
        raise(&mut log, 20, place, (item, NeedsYouKind::Question {}));
    }
    let texts: Vec<Value> = log.texts.iter().map(|text| value(text)).collect();
    let raises: Vec<&Value> = (texts.iter())
        .filter(|text| text["kind"] == "needs_you.raised")
        .collect();
    let mut again = with(raises[0], raises[1], &["data"]);
    again["at"] = moved(&again["at"], -1);
    let mut store = store();
    let reader = store.reader();
    let counted = Counted::new(&reader);
    let mut kept = followers(true);
    store
        .append(log.texts.clone())
        .expect("the store in memory appends");
    kept.catch_up(&counted).expect("the store in memory reads");
    counted.took();
    store
        .append(vec![again.to_string()])
        .expect("the store in memory appends");
    kept.catch_up(&counted).expect("the store in memory reads");
    let read = counted.took();
    assert_eq!((read.again, read.passes), (1, 0), "{read:?}");
    as_rebuilt(&kept, &reader, &|| "a raise of another item".to_owned());
}

/// Two sessions raise one question, and the raise of each comes again as an event of another kind,
/// the later one first: nothing asks the question then.
#[test]
fn a_question_that_two_sessions_raised_goes_with_both_of_its_raises() {
    let mut log = Log::new();
    let question = |log: &mut Log, second, name: &str| {
        let ids = log.by_hand(second, name);
        let place = (ids.0, Some(ids.1), Some(ids.2));
        raise(log, second + 5, place, (1, NeedsYouKind::Question {}));
        log.turn(second + 7, ids);
    };
    question(&mut log, 10, "first");
    question(&mut log, 20, "second");
    let texts: Vec<Value> = log.texts.iter().map(|text| value(text)).collect();
    let of = |kind: &str| -> Vec<&Value> {
        let of_kind = texts.iter().filter(|text| text["kind"] == kind);
        of_kind.collect()
    };
    let (raises, turns) = (of("needs_you.raised"), of("turn.started"));
    let mut store = store();
    let reader = store.reader();
    let mut kept = followers(true);
    store
        .append(log.texts.clone())
        .expect("the store in memory appends");
    kept.catch_up(&reader).expect("the store in memory reads");
    for (raise, turn) in raises.iter().zip(turns).rev() {
        let mut again = with(raise, turn, &SAID);
        again["turn"] = turn["turn"].clone();
        again["at"] = moved(&again["at"], -1);
        store
            .append(vec![again.to_string()])
            .expect("the store in memory appends");
        kept.catch_up(&reader).expect("the store in memory reads");
        as_rebuilt(&kept, &reader, &|| format!("the raise {raise} as {again}"));
    }
}

/// The turns of a session come again one after the other, the latest first, each at a time before
/// all of them: the few that the tree keeps of when the session went on run out, and then it reads
/// the group and not the log.
#[test]
fn when_a_session_went_on_is_known_however_many_of_its_events_come_again() {
    let mut log = Log::new();
    let ids = log.by_hand(10, "busy");
    (2..12).for_each(|turn| log.turn(turn * 10, ids));
    let mut store = store();
    let reader = store.reader();
    let counted = Counted::new(&reader);
    let mut kept = followers(true);
    store
        .append(log.texts.clone())
        .expect("the store in memory appends");
    kept.catch_up(&counted).expect("the store in memory reads");
    counted.took();
    let texts: Vec<Value> = log.texts.iter().map(|text| value(text)).collect();
    let turns = (texts.iter().rev()).filter(|text| text["kind"] == "turn.started");
    let mut groups = 0;
    for (step, turn) in turns.enumerate() {
        let mut again = turn.clone();
        again["at"] = json!(time(5).to_string());
        store
            .append(vec![again.to_string()])
            .expect("the store in memory appends");
        kept.catch_up(&counted).expect("the store in memory reads");
        let read = counted.took();
        assert_eq!((read.again, read.passes), (1, 0), "{read:?}");
        groups += usize::from(read.events > 1);
        as_rebuilt(&kept, &reader, &|| format!("the turn {step} from the last"));
    }
    assert!(
        (1..5).contains(&groups),
        "the group is read {groups} times for ten events"
    );
}

/// Two workspaces are one place, and the record of either comes again and names another folder: the
/// place splits, and the sessions of both are made again without a read of the log.
#[test]
fn a_record_that_names_another_folder_makes_the_sessions_of_its_place_again() {
    for of in 0..2 {
        let mut log = Log::new();
        log.record(1, workspace(1), ("/one", "/place"));
        log.record(2, workspace(2), ("/two", "/place"));
        let first = log.by_hand_in(100, "first", workspace(1));
        let second = log.by_hand_in(200, "second", workspace(2));
        log.turn(300, first);
        log.turn(310, second);
        let mut again = value(&log.texts[of]);
        again["data"]["resolved"] = json!("/elsewhere");
        again["at"] = moved(&again["at"], -1);
        let mut store = store();
        let reader = store.reader();
        let counted = Counted::new(&reader);
        let mut kept = followers(true);
        store
            .append(log.texts.clone())
            .expect("the store in memory appends");
        kept.catch_up(&counted).expect("the store in memory reads");
        counted.took();
        store
            .append(vec![again.to_string()])
            .expect("the store in memory appends");
        kept.catch_up(&counted).expect("the store in memory reads");
        let read = counted.took();
        assert_eq!(read.again, 1, "{read:?}");
        as_rebuilt(&kept, &reader, &|| format!("the record {of} of a place"));
    }
}

/// More sessions start on a node than the reports that are kept of it, and the start of each comes
/// again an hour earlier, all in one batch: which report was the last is not known then, and it is
/// read from the log. The projections follow as those of the daemon do, where one that takes its
/// groups again stands beside another that reads the whole log.
#[test]
fn the_last_report_of_a_node_is_known_once_every_one_that_is_kept_comes_again() {
    let mut log = Log::new();
    for n in 0..70 {
        log.by_hand_in(7_200 + n, &format!("many-{n}"), workspace(1));
    }
    let texts = log.texts.iter().map(|text| value(text));
    let starts = texts.filter(|text| text["kind"] == "session.started");
    let again: Vec<String> = starts
        .map(|mut start| {
            start["at"] = moved(&start["at"], -3_600_000);
            start.to_string()
        })
        .collect();
    assert_eq!(again.len(), 70);
    let mut store = store();
    let reader = store.reader();
    let counted = Counted::new(&reader);
    let (mut kept, rows) = (followers(true), MemoryFolds::default());
    store
        .append(log.texts.clone())
        .expect("the store in memory appends");
    kept.catch_up_folded(&counted, &rows)
        .expect("the store in memory reads");
    counted.took();
    store.append(again).expect("the store in memory appends");
    kept.catch_up_folded(&counted, &rows)
        .expect("the store in memory reads");
    let read = counted.took();
    assert_eq!((read.again, read.passes), (70, 1), "{read:?}");
    as_rebuilt(&kept, &reader, &|| "the starts of a node".to_owned());
}

/// Hive closes the run of a conversation while its session is still at work, and what the session did
/// after the close comes again at a time before it, once an earlier session of the conversation
/// folded: the close stands then, and the fold had let go of it. The same for the session that
/// folded.
#[test]
fn what_a_session_did_last_comes_again_before_a_close_that_a_fold_let_go_of() {
    for (of, earlier) in [(3, 90_000), (1, 90_000), (3, 500), (1, 500)] {
        let mut log = Log::new();
        let (mut folds, mut never) = (Daemon::new(true), Daemon::new(false));
        let mut root = None;
        let mut last = BTreeMap::new();
        for (day, before) in [(0, None), (1, Some(0)), (3, Some(1))] {
            let from = log.texts.len();
            let second = day * DAY + 100;
            let ids = log.by_hand_in(second, &format!("chain-{day}"), workspace(1));
            if let Some(before) = before {
                let before = format!("chain-{before}");
                let resumed = [(DerivedHow::Resumed, before.as_str())];
                let on = on(None, None, Some(&resumed));
                log.report(second + 1, ids, Source::Hook, on);
            }
            log.turn(second + 2, ids);
            let root = *root.get_or_insert(ids.0);
            log.run_ended(second + 150, root, RunOutcome::Closed);
            log.turn(second + 200, ids);
            last.insert(day, log.texts.len() - 1);
            log.end(second + 300, ids, EndCause::Closed {}, Source::Hook);
            take_both(&log, from, &mut folds, &mut never);
            folds.fold(time((day + 1) * DAY - 1), hold());
        }
        assert_eq!(folds.folded, 1, "the session of the day 1 folds as a part");
        let mut again = value(&log.texts[last[&of]]);
        again["at"] = moved(&again["at"], -earlier);
        let batch = [again.to_string()];
        folds.take(&batch);
        never.take(&batch);
        let when = format!("the last turn of the day {of}, {earlier} ms earlier");
        let end = time(4 * DAY - 1);
        same(&folds, &never, &World::of(&log.texts), end, &when);
    }
}

/// A drawn text of the small world: the event whose id it has, the event that says what it says and
/// the one that says where, each itself where `None`, its second, its source, and whether it is in
/// a version that this build does not read.
type Drawn = (usize, Option<usize>, Option<usize>, i64, usize, bool);

/// The drawn texts, of a few ids each time so that most come again and again.
fn drawn() -> impl Strategy<Value = Vec<Drawn>> {
    let any = 0..100_usize;
    (0..100_usize).prop_flat_map(move |from| {
        let text = (
            (from..from + 9),
            proptest::option::weighted(0.1, any.clone()),
            proptest::option::weighted(0.1, any.clone()),
            0..60_i64,
            0..SOURCES.len(),
            proptest::bool::weighted(0.02),
        );
        proptest::collection::vec(text, 1..70)
    })
}

/// The sources of the drawn texts, the one that comes first before the others.
const SOURCES: [&str; 3] = ["hive", "hook", "transcript_import"];

proptest! {
    /// The world of the tests stands, and then drawn texts of its events come in drawn batches, the
    /// later ones most often at an earlier time, so that they take the place of those before them:
    /// after each batch, what is kept up is what a rebuild gives, however often the text of one
    /// event was taken back, and at the end also what the events give the other way round. The whole
    /// world comes first in one half of the cases, and in the other the events come only as they are
    /// drawn.
    #[test]
    fn drawn_texts_leave_what_a_rebuild_gives(
        drawn in drawn(),
        batches in proptest::collection::vec(1..5_usize, 1..8),
        whole in any::<bool>(),
    ) {
        let events = world();
        let mut store = store();
        let reader = store.reader();
        let mut kept = followers(true);
        if whole {
            let texts = events.iter().map(Value::to_string).collect();
            store.append(texts).expect("the store in memory appends");
            kept.catch_up(&reader).expect("the store in memory reads");
        }
        let get = |at: usize| &events[at % events.len()];
        let texts: Vec<String> = (drawn.iter().enumerate())
            .map(|(step, (of, says, place, second, source, unread))| {
                let mut text = get(*of).clone();
                if let Some(says) = says {
                    text = with(&text, get(*says), &SAID);
                }
                if let Some(place) = place {
                    text = with(&text, get(*place), &TREE);
                }
                let step = i64::try_from(step).expect("few texts");
                text["at"] = json!(time(100).to_string());
                text["at"] = moved(&text["at"], (second - 2 * step) * 1_000);
                text["source"] = json!(SOURCES[*source]);
                if *unread {
                    text["version"] = json!(1_000);
                }
                text.to_string()
            })
            .collect();
        let mut from = 0;
        for size in batches.into_iter().cycle() {
            let batch = &texts[from..texts.len().min(from + size)];
            if batch.is_empty() {
                break;
            }
            from += batch.len();
            store.append(batch.to_vec()).expect("the store in memory appends");
            kept.catch_up(&reader).expect("the store in memory reads");
            as_rebuilt(&kept, &reader, &|| format!("the texts up to {from} of {texts:#?}"));
        }
        as_the_other_way_round(&kept, &reader, &|| format!("the texts {texts:#?}"));
    }
}

/// While groups and parts fold day by day, the events of this day and of the day before, whose
/// sessions stand, come again, each some time earlier than it was: at the end of each day, before
/// and after the fold, every answer is that of projections that never fold.
#[test]
fn an_event_that_comes_again_beside_folded_groups_leaves_what_no_fold_gives() {
    let plays: [(&str, Play); 5] = [
        ("an agent that works daily", daily),
        ("a lead whose workers come over days", lead),
        ("a chain of resumed sessions", chain),
        (
            "an agent with a session that ends late",
            daily_with_a_late_end,
        ),
        ("an agent beside a chain", daily_beside_a_chain),
    ];
    for (what, play) in plays {
        for earlier in [500, 90_000] {
            let mut log = Log::new();
            let (mut folds, mut never) = (Daemon::new(true), Daemon::new(false));
            // Where the events of the day before begin.
            let mut stands = 0;
            for day in 0..9_u8 {
                let from = log.texts.len();
                let before = day.checked_sub(1);
                play(&mut log, day, before, u64::from(day) * DAY + 100);
                take_both(&log, from, &mut folds, &mut never);
                let end = time((u64::from(day) + 1) * DAY - 1);
                let world = World::of(&log.texts);
                for (at, text) in log.texts.iter().enumerate().skip(stands) {
                    let mut again = value(text);
                    let step = earlier + i64::from(day) + 1;
                    again["at"] = moved(&again["at"], -step);
                    let batch = [again.to_string()];
                    folds.take(&batch);
                    never.take(&batch);
                    let when = format!("of {what} on day {day} after the event {at} came again");
                    same(&folds, &never, &world, end, &when);
                }
                stands = from;
                folds.fold(end, hold());
                let when = format!("of {what} after the fold of day {day}");
                same(&folds, &never, &world, end, &when);
            }
            assert!(folds.folded > 3, "{what} folds: {}", folds.folded);
        }
    }
}
