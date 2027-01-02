//! The events that more than one source gives. The id of a kind that a harness reports is made from
//! the harness's own id of the occurrence, or from the event that a report is about, so the hook,
//! the telemetry and the transcript of a session give one event, and the transcript gives it once
//! more where it is read again. Such an event comes again all day long, in a session of any length,
//! so the tree, the activity and the decisions take every one of these kinds in place: they read
//! that one event and nothing of its group, and hold what a rebuild gives. Of the kinds that Hive alone
//! writes ([`ONLY_HIVE`]) the one source gives an event again, where the hook
//! asks twice.

use hive_core::event::EventError;
use hive_core::strategy::ONLY_HIVE;
use proptest::prelude::*;
use serde_json::{Value, json};

use super::again::{as_rebuilt, moved, value, world};
use super::*;
use crate::log::follow::counted::{Counted, Read};

/// Where an event of these kinds is taken.
const GIVEN: &str = "takes_again and fact_again in crates/hive-store/src/projections/tree";

/// Where an event of a session is.
fn place(text: &Value) -> Option<Ids> {
    let of = |part: &str| text[part].as_str();
    let (run, agent, session) = (of("run")?, of("agent")?, of("session")?);
    Some((
        run.parse().ok()?,
        agent.parse().ok()?,
        session.parse().ok()?,
    ))
}

/// One event of every kind whose id is made from what a harness reports, in the session that an
/// event starts, which is the first of them, and the others as the transcript gives them, all in
/// one second. A name
/// tells the occurrences of two calls apart. A kind that is new comes in by itself, by its
/// [`Keying`].
fn given(start: &Value, name: &str, second: u64) -> Vec<Value> {
    let (run, agent, session) = place(start).expect("the start of a session names it");
    let examples = hive_core::strategy::examples();
    let of = |keying: Keying| {
        let of_it = move |event: &&Event| event.data.keying() == keying;
        examples.iter().filter(of_it)
    };
    let id = start["id"].as_str().and_then(|id| id.parse().ok());
    let started = (session::Started::NAME.to_owned(), id.expect("an id"));
    let mut made: BTreeMap<String, EventId> = BTreeMap::from([started]);
    let mut texts = vec![start.clone()];
    for example in of(Keying::Occurrence).chain(of(Keying::Report)) {
        let kind = example.data.name();
        if kind == session::Started::NAME {
            continue;
        }
        let (family, _) = kind.split_once('.').expect("a name of two words");
        let mut text = serde_json::to_value(example).expect("an event is written as JSON");
        text["at"] = moved(
            &json!(time(second).to_string()),
            20 * i64::try_from(texts.len()).expect("few"),
        );
        let by_hive = ONLY_HIVE.contains(&kind);
        text["source"] = json!(if by_hive { "hive" } else { "transcript_import" });
        let (mut at_agent, mut in_session) = (agent, Some(session));
        let data = &mut text["data"];
        if example.data.keying() == Keying::Report {
            let about = format!("{family}.{}", data["on"]["kind"].as_str().expect("a kind"));
            data["about"] = json!(made[&about].to_string());
        } else if family == "agent" && !by_hive {
            let id = ExternalId::from_reported(&format!("{name}-worker")).expect("an id");
            (at_agent, in_session) = (AgentId::worker(session, &id), None);
            data["worker"] = json!({"session": session, "harness_id": id});
            if kind == agent::Started::NAME {
                data["parent"] = json!(agent);
                data["hosting"] = json!(Hosting::InSession);
                (data["step"], data["template"]) = (Value::Null, Value::Null);
            } else {
                data["outcome"] = json!(AgentOutcome::Done);
            }
            text["actor"] = Value::Null;
        } else {
            data["harness_id"] = json!(format!("{name}-{kind}"));
        }
        let turn = !text["turn"].is_null() && in_session.is_some();
        let turn = turn.then(|| TurnId::new(time(second), random(9, 1)));
        (text["run"], text["agent"]) = (json!(run), json!(at_agent));
        (text["session"], text["turn"]) = (json!(in_session), json!(turn));
        let event = event_of(&text.to_string()).expect("this build reads what it writes");
        let mut fields = event.into_fields();
        fields.id = match (fields.key(), fields.data.about()) {
            (Some(key), _) => EventId::derived(&key),
            (None, Some(about)) => EventId::reported(&ReportKey {
                about,
                kind: serde_json::from_value(json!(kind)).expect("the name of a kind"),
                source: fields.source.clone(),
            }),
            (None, None) => unreachable!("{kind} is of an occurrence or a report"),
        };
        made.insert(kind.to_owned(), fields.id);
        let event = Event::new(fields).unwrap_or_else(|why: EventError| panic!("{kind}: {why}"));
        texts.push(serde_json::to_value(&event).expect("an event is written as JSON"));
    }
    texts
}

/// The texts by which an event comes again in ordinary work, each in place of the one before it:
/// from the hook some milliseconds later, where a second source gives the event under its id, and
/// then twice some milliseconds earlier. A report is that of one source, which gives it again, and so is an
/// event of a kind that Hive alone writes.
fn again_from(text: &Value) -> Vec<Value> {
    let mut texts = Vec::new();
    let mut from = text.clone();
    let of_one = !text["data"]["about"].is_null() || text["source"] == "hive";
    if !of_one && text["source"] != "hook" {
        from["source"] = json!("hook");
        from["at"] = moved(&text["at"], 7);
        texts.push(from.clone());
    }
    for earlier in [5, 9] {
        from["at"] = moved(&text["at"], -earlier);
        texts.push(from.clone());
    }
    texts
}

/// Every event that a second source gives reads that event and nothing else, of whatever kind it
/// is, in a session of two turns as in one of some hundreds. So what is done for it while others
/// wait for the projections does not grow with the length of the run.
#[test]
fn an_event_that_a_second_source_gives_reads_nothing_but_itself() {
    let kinds = hive_core::strategy::examples();
    let kinds = kinds
        .iter()
        .filter(|event| event.data.keying() != Keying::Unkeyed);
    let kinds: BTreeSet<&str> = kinds.map(|event| event.data.name()).collect();
    assert!(kinds.contains(agent::Started::NAME), "{kinds:?}");
    let mut reads: Vec<BTreeMap<String, Vec<Read>>> = Vec::new();
    for turns in [2, 400] {
        let mut log = Log::new();
        let ids = log.by_hand_in(10, "busy", workspace(1));
        let start = (log.texts.iter().map(|text| value(text)))
            .find(|text| text["kind"] == session::Started::NAME);
        let given = given(&start.expect("the session starts"), "busy", 20);
        for turn in 0..turns {
            log.turn(100 + 10 * turn, ids);
            log.call(101 + 10 * turn, ids);
        }
        let mut texts = log.texts.clone();
        texts.extend(given.iter().skip(1).map(Value::to_string));
        let mut store = store();
        let reader = store.reader();
        let counted = Counted::new(&reader);
        let mut kept = followers(true);
        store.append(texts).expect("the store in memory appends");
        kept.catch_up(&counted).expect("the store in memory reads");
        counted.took();
        let mut of_kind: BTreeMap<String, Vec<Read>> = BTreeMap::new();
        for text in &given {
            let kind = text["kind"].as_str().expect("a kind").to_owned();
            for again in again_from(text) {
                store
                    .append(vec![again.to_string()])
                    .expect("the store in memory appends");
                kept.catch_up(&counted).expect("the store in memory reads");
                let read = counted.took();
                assert_eq!(
                    (read.again, read.passes, read.pages, read.events),
                    (1, 0, 1, 1),
                    "{kind} from {} in a session of {turns} turns: more than the event is read: \
                     look at {GIVEN}",
                    again["source"],
                );
                of_kind.entry(kind.clone()).or_default().push(read);
            }
            as_rebuilt(&kept, &reader, &|| {
                format!("{kind} that a second source gives")
            });
        }
        assert!(of_kind.keys().map(String::as_str).eq(kinds.iter().copied()));
        reads.push(of_kind);
    }
    assert_eq!(reads[0], reads[1], "a long run costs more: look at {GIVEN}");
}

/// A drawn text of these events: the event whose id it has, the event of its kind that says what it
/// says, its second, or `None` where it states the time of the event, whether the hook gives it, and
/// whether this build does not read it.
type Drawn = (usize, Option<usize>, Option<i64>, bool, bool);

/// What an end of a session says of its cause in the drawn texts.
const CAUSES: [&str; 3] = ["closed", "lost", "crashed"];

/// What the id of an event is made from, which is the same in each of its texts.
const KEYS: [&str; 3] = ["harness_id", "worker", "about"];

proptest! {
    /// The small world stands, in which each of three sessions holds two events of every kind that
    /// more than one source gives, and drawn texts of those events come in drawn batches, at another
    /// time or at the same, from another source, or with what another event of the kind says beside
    /// its key, such as another parent of a worker, another workspace of a start, another lineage or
    /// another cause of an end, and some of them in a form that this build does not read: after
    /// each batch, what is kept up is what a rebuild gives.
    #[test]
    fn drawn_texts_of_a_second_source_leave_what_a_rebuild_gives(
        drawn in proptest::collection::vec(
            (any::<usize>(), proptest::option::weighted(0.4, any::<usize>()),
                proptest::option::weighted(0.7, 0..90_i64), any::<bool>(),
                proptest::bool::weighted(0.1)),
            1..60,
        ),
        batches in proptest::collection::vec(1..4_usize, 1..8),
        whole in any::<bool>(),
    ) {
        let texts = world();
        let starts = texts.iter().filter(|text| text["kind"] == session::Started::NAME);
        let mut again = Vec::new();
        for (number, start) in (0_u64..).zip(starts) {
            again.extend(given(start, "one", 12 + 20 * number));
            again.extend(given(start, "two", 14 + 20 * number));
        }
        let reported = |text: &&Value| text["kind"] == session::Reported::NAME;
        again.extend(texts.iter().filter(reported).cloned());
        let mut store = store();
        let reader = store.reader();
        let mut kept = followers(true);
        let all = texts.iter().chain(&again).map(Value::to_string);
        store
            .append(if whole { all.collect() } else { log_of(&texts) })
            .expect("the store in memory appends");
        kept.catch_up(&reader).expect("the store in memory reads");
        let drawn: Vec<String> = (drawn.into_iter())
            .map(|(of, says, second, hook, unread): Drawn| {
                let own = &again[of % again.len()];
                let mut text = own.clone();
                let alike: Vec<&Value> = (again.iter())
                    .filter(|other| other["kind"] == own["kind"])
                    .collect();
                if let Some(says) = says {
                    text["data"] = alike[says % alike.len()]["data"].clone();
                    for key in KEYS {
                        if !own["data"][key].is_null() {
                            text["data"][key] = own["data"][key].clone();
                        }
                    }
                }
                if let Some(says) = says.filter(|_| own["kind"] == session::Ended::NAME) {
                    text["data"]["cause"] = json!({"kind": CAUSES[says % CAUSES.len()]});
                }
                if let Some(second) = second {
                    text["at"] = moved(&json!(time(10).to_string()), second * 1_000);
                }
                if hook && own["data"]["about"].is_null() && own["source"] != "hive" {
                    text["source"] = json!("hook");
                }
                if unread {
                    text["data"]["later"] = json!(1);
                }
                text.to_string()
            })
            .collect();
        let mut from = 0;
        for size in batches.into_iter().cycle() {
            let batch = &drawn[from..drawn.len().min(from + size)];
            if batch.is_empty() {
                break;
            }
            from += batch.len();
            store.append(batch.to_vec()).expect("the store in memory appends");
            kept.catch_up(&reader).expect("the store in memory reads");
            as_rebuilt(&kept, &reader, &|| format!("the texts up to {from} of {drawn:#?}"));
        }
    }
}

/// The texts of a log.
fn log_of(texts: &[Value]) -> Vec<String> {
    texts.iter().map(Value::to_string).collect()
}

/// While groups and parts fold day by day, what more than one source gave in the sessions of this
/// day and of the day before comes again: at the end of each day, before and after the fold, every
/// answer is that of projections that never fold. A worker of a harness holds the session that
/// reported it from folding while its lead stands, so the plays go without them too.
#[test]
fn what_a_second_source_gives_beside_folded_groups_leaves_what_no_fold_gives() {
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
    let both = plays
        .into_iter()
        .flat_map(|play| [(play, false), (play, true)]);
    for ((what, play), workers) in both {
        let mut log = Log::new();
        let (mut folds, mut never) = (Daemon::new(true), Daemon::new(false));
        // Where the events of the day before begin.
        let mut stands = 0;
        for day in 0..7_u8 {
            let from = log.texts.len();
            let second = u64::from(day) * DAY + 100;
            play(&mut log, day, day.checked_sub(1), second);
            let texts: Vec<Value> = log.texts[from..].iter().map(|text| value(text)).collect();
            let starts = texts
                .iter()
                .filter(|text| text["kind"] == session::Started::NAME);
            for (number, start) in starts.enumerate() {
                let given = given(start, &format!("{day}-{number}"), second + 2);
                let given =
                    (given.iter().skip(1)).filter(|text| workers || !text["session"].is_null());
                log.texts.extend(given.map(Value::to_string));
            }
            take_both(&log, from, &mut folds, &mut never);
            let end = time((u64::from(day) + 1) * DAY - 1);
            let world = World::of(&log.texts);
            for (at, text) in log.texts.iter().enumerate().skip(stands) {
                let text = value(text);
                let derived = text["id"]
                    .as_str()
                    .and_then(|id| id.parse::<EventId>().ok());
                if !derived.expect("an id").is_derived() {
                    continue;
                }
                for again in again_from(&text) {
                    let batch = [again.to_string()];
                    folds.take(&batch);
                    never.take(&batch);
                }
                let when = format!(
                    "of {what} on day {day} after {} {at}, workers: {workers}",
                    text["kind"]
                );
                same(&folds, &never, &world, end, &when);
            }
            stands = from;
            folds.fold(end, hold());
            let when = format!("of {what} after the fold of day {day}");
            same(&folds, &never, &world, end, &when);
        }
        assert!(
            workers || folds.folded > 3,
            "{what} folds: {}",
            folds.folded
        );
    }
}

/// A text points by its data at another session than its id says, or at none, which no adapter
/// writes, and comes before the right text of its event or between two of them: what the tree holds
/// together is what a rebuild gives, so it is not taken for the text of the same thing.
#[test]
fn a_text_that_points_elsewhere_than_its_id_says_leaves_what_a_rebuild_gives() {
    let mut log = Log::new();
    for name in ["first", "second"] {
        log.by_hand_in(10, name, workspace(1));
    }
    let texts: Vec<Value> = log.texts.iter().map(|text| value(text)).collect();
    let starts = texts
        .iter()
        .filter(|text| text["kind"] == session::Started::NAME);
    let of: Vec<Vec<Value>> = starts.map(|start| given(start, "one", 20)).collect();
    let points =
        |text: &Value| !(text["data"]["about"].is_null() && text["data"]["worker"].is_null());
    let mut played = 0;
    for (own, other) in of[0].iter().zip(&of[1]).filter(|(own, _)| points(own)) {
        let mut elsewhere = own.clone();
        elsewhere["data"] = other["data"].clone();
        let mut others = vec![elsewhere];
        if !own["data"]["worker"].is_null() {
            let mut nowhere = own.clone();
            nowhere["data"]["worker"] = Value::Null;
            others.push(nowhere);
        }
        let orders = others
            .iter()
            .flat_map(|other| [[other, other], [own, other]]);
        for [first, second] in orders {
            let mut store = store();
            let reader = store.reader();
            let mut kept = followers(true);
            let rest = of.iter().flat_map(|given| given.iter().skip(1));
            // No other event of a worker says what the text says of it.
            let of_it =
                |text: &Value| !own["data"]["worker"].is_null() && text["agent"] == own["agent"];
            let rest = rest.filter(|text| text["id"] != own["id"] && !of_it(text));
            let all = texts.iter().chain(rest).map(Value::to_string).collect();
            store.append(all).expect("the store in memory appends");
            kept.catch_up(&reader).expect("the store in memory reads");
            for (step, text) in (0_i64..).zip([first, second, own, own]) {
                let mut again = text.clone();
                again["at"] = moved(&own["at"], -step);
                store
                    .append(vec![again.to_string()])
                    .expect("the store in memory appends");
                kept.catch_up(&reader).expect("the store in memory reads");
                as_rebuilt(&kept, &reader, &|| {
                    format!("the text {step} of {}", own["kind"])
                });
            }
            played += 1;
        }
    }
    assert!(played > 10, "{played}");
}

/// A text names a call, a turn or an agent by the harness's id, and one of the same event does not, in any order:
/// what the tree holds together is what a rebuild gives. The end of a call moves its session by that id alone.
#[test]
fn a_text_that_names_nothing_after_one_that_did_leaves_what_a_rebuild_gives() {
    let mut log = Log::new();
    log.by_hand_in(10, "first", workspace(1));
    let texts: Vec<Value> = log.texts.iter().map(|text| value(text)).collect();
    let start = (texts.iter())
        .find(|text| text["kind"] == session::Started::NAME)
        .expect("the log starts a session");
    let of = given(start, "one", 20);
    let mut played = BTreeSet::new();
    for own in (of.iter().skip(1)).filter(|text| !text["data"]["harness_id"].is_null()) {
        let mut unnamed = own.clone();
        unnamed["data"]["harness_id"] = Value::Null;
        for order in [
            [own, &unnamed, own, &unnamed],
            [&unnamed, own, own, &unnamed],
        ] {
            let mut store = store();
            let reader = store.reader();
            let mut kept = followers(true);
            let rest = of.iter().skip(1).filter(|text| text["id"] != own["id"]);
            let all = texts.iter().chain(rest).map(Value::to_string).collect();
            store.append(all).expect("the store in memory appends");
            kept.catch_up(&reader).expect("the store in memory reads");
            for (step, text) in (0_i64..).zip(order) {
                let mut again = text.clone();
                again["at"] = moved(&own["at"], -step);
                store
                    .append(vec![again.to_string()])
                    .expect("the store in memory appends");
                kept.catch_up(&reader).expect("the store in memory reads");
                as_rebuilt(&kept, &reader, &|| {
                    format!("the text {step} of {}", own["kind"])
                });
            }
        }
        played.insert(own["kind"].to_string());
    }
    assert!(played.contains("\"tool.finished\""), "{played:?}");
}

/// More sessions of one harness start in one workspace than the starts that are kept of either, and
/// the start of each comes again, the earliest first: an hour later, in another workspace, or from
/// another harness. The first start of the workspace, and whether an event names the harness, are
/// known then, or are read from the log.
#[test]
fn the_first_start_at_a_workspace_is_known_however_many_starts_come_again() {
    let forms: [(&str, i64, Option<&str>, Value); 3] = [
        ("an hour later", 3_600_000, None, Value::Null),
        (
            "in another workspace",
            0,
            Some("workspace"),
            json!(workspace(2)),
        ),
        (
            "from another harness",
            0,
            Some("harness"),
            json!("other-harness"),
        ),
    ];
    for (form, later, part, says) in forms {
        let mut log = Log::new();
        for n in 0..9 {
            log.by_hand_in(10 + n, &format!("many-{n}"), workspace(1));
        }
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
        let starts = texts
            .iter()
            .filter(|text| text["kind"] == session::Started::NAME);
        let again: Vec<String> = (starts.cloned())
            .map(|mut again| {
                again["source"] = json!("launch_stream");
                again["at"] = moved(&again["at"], later);
                if let Some(part) = part {
                    again["data"][part] = says.clone();
                }
                again.to_string()
            })
            .collect();
        let mut alone = 0;
        for (number, again) in again.into_iter().enumerate() {
            store
                .append(vec![again])
                .expect("the store in memory appends");
            kept.catch_up(&counted).expect("the store in memory reads");
            let read = counted.took();
            assert_eq!(read.again, 1, "{read:?}");
            alone += usize::from(read.events == 1);
            as_rebuilt(&kept, &reader, &|| format!("the start {number} {form}"));
        }
        assert!(alone > 5, "{alone} of 9 starts {form} are taken in place");
    }
}

/// A session that a person resumed stands under the agent of the one before it, and its own start
/// comes again at the time that it stated, in another workspace or from another harness, as the
/// stream of a launch gives it in place of the hook: the record of the session says so.
#[test]
fn a_start_of_a_resumed_session_that_says_another_folder_moves_its_record() {
    let forms = [
        ("workspace", json!(workspace(3))),
        ("harness", json!("other-harness")),
    ];
    for (part, says) in forms {
        let mut log = Log::new();
        log.by_hand_in(10, "first", workspace(1));
        let second = log.by_hand_in(30, "second", workspace(1));
        let resumed = [(DerivedHow::Resumed, "first")];
        log.report(31, second, Source::Hook, on(None, None, Some(&resumed)));
        let texts: Vec<Value> = log.texts.iter().map(|text| value(text)).collect();
        let start = (texts.iter().rev()).find(|text| text["kind"] == session::Started::NAME);
        let mut again = start.expect("a session starts").clone();
        again["source"] = json!("launch_stream");
        again["data"][part] = says;
        let mut store = store();
        let reader = store.reader();
        let mut kept = followers(true);
        for batch in [log.texts.clone(), vec![again.to_string()]] {
            store.append(batch).expect("the store in memory appends");
            kept.catch_up(&reader).expect("the store in memory reads");
        }
        as_rebuilt(&kept, &reader, &|| {
            format!("a start that says another {part}")
        });
    }
}
