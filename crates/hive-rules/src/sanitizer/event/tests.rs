//! The tests of the text of an event. Every value is invented.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::LazyLock;

use hive_core::event::ReadEvent;
use hive_core::handle::Handle;
use hive_core::strategy::{event_of, generators, runner_of};
use proptest::strategy::{Strategy as _, ValueTree as _};
use serde_json::{Value, json};

use super::super::Patterns;
use super::super::mask::{Finder, Masked, Place, Rewritten, WORK, WORK_LEAST, mask};
use super::super::tests::{Planted, handle, pattern};
use super::layout::{Layout, ORDERED};
use super::{Beginnings, Chosen, EventText, MaskedEvent, Masking, Stay, WORD};
use super::{by_fields, event, name_of, stays};

const HANDLE: &str = "vault:acme/reports-db";

fn is_read(text: &str) -> bool {
    matches!(text.parse(), Ok(ReadEvent::Read(_)))
}

/// The value that the test of the fields plants, which a source takes too.
const PLANTED: &str = "planted_value_01";

/// The types whose text is none from outside: an id, a hash, a time, or a word that a closed list
/// names, which the schema calls by its words. A field of another type is read with a value in it, by
/// the test, and masked.
const CLOSED: [&str; 28] = [
    "AccountFingerprint",
    "AccountId",
    "AgentId",
    "BodyRef",
    "ChecklistItemId",
    "CommitId",
    "EventId",
    "FindingId",
    "Head",
    "HomeMark",
    "LoopId",
    "LossMark",
    "NeedsYouId",
    "NodeId",
    "PersonId",
    "ProfileKey",
    "ProjectId",
    "ProposalId",
    "RunId",
    "SessionId",
    "TaskId",
    "TextHash",
    "TimerId",
    "Timestamp",
    "TurnId",
    "WorkspaceId",
    "a word",
    "nothing",
];

/// The kinds that Hive alone writes, whose source is no word from outside.
const BY_HIVE: [&str; 26] = [
    "agent.review_finished",
    "agent.review_started",
    "agent.worker_allowed",
    "agent.worker_messaged",
    "agent.worker_refused",
    "import.progressed",
    "log.loss_accepted",
    "needs_you.rules_confirmed",
    "needs_you.rules_lapsed",
    "run.bounded",
    "run.defined",
    "run.paused",
    "run.resumed",
    "run.stopping",
    "session.instructed",
    "steer.switched",
    "template.confirmed",
    "timer.cancelled",
    "timer.fired",
    "timer.set",
    "workspace.recorded",
    "worktree.kept",
    "worktree.made",
    "worktree.planned",
    "worktree.removed",
    "worktree.removing",
];

fn hive_core(path: &str) -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../hive-core")).join(path)
}

/// The type of each string that the schema of the events names, by the kind and the field.
fn schema() -> BTreeMap<(String, String), BTreeSet<String>> {
    let text = std::fs::read_to_string(hive_core("schema/event.schema.json"));
    let schema: Value = serde_json::from_str(&text.expect("the schema")).expect("JSON");
    let mut fields = BTreeMap::new();
    for kind in schema["oneOf"].as_array().expect("the kinds") {
        let name = kind["properties"]["kind"]["const"]
            .as_str()
            .expect("a kind");
        let mut walk = Walk {
            schema: &schema,
            kind: name,
            fields: &mut fields,
        };
        // A kind names what it narrows of the envelope, and all kinds share the rest.
        let mut whole = kind.clone();
        for (member, node) in schema["properties"].as_object().expect("the envelope") {
            let own = &mut whole["properties"][member];
            if own.is_null() {
                *own = node.clone();
            }
        }
        walk.node(&whole, "", "", &mut Vec::new());
    }
    fields
}

struct Walk<'a> {
    schema: &'a Value,
    kind: &'a str,
    fields: &'a mut BTreeMap<(String, String), BTreeSet<String>>,
}

impl Walk<'_> {
    fn node(&mut self, node: &Value, field: &str, name: &str, within: &mut Vec<String>) {
        if let Some(to) = node["$ref"].as_str() {
            let to = to.trim_start_matches("#/$defs/");
            if within.iter().filter(|other| *other == to).count() < 2 {
                within.push(to.to_owned());
                let schema = self.schema;
                self.node(&schema["$defs"][to], field, to, within);
                within.pop();
            }
        }
        for branches in ["oneOf", "anyOf", "allOf"] {
            for branch in node[branches].as_array().into_iter().flatten() {
                self.node(branch, field, name, within);
            }
        }
        let is = |value: &Value| {
            value == "string"
                || value
                    .as_array()
                    .is_some_and(|of| of.contains(&"string".into()))
        };
        let word = node["const"].is_string() || node["enum"].is_array();
        if word || is(&node["type"]) {
            let at = (self.kind.to_owned(), field.to_owned());
            let of = if word { "a word" } else { name };
            self.fields.entry(at).or_default().insert(of.to_owned());
        }
        for (member, node) in node["properties"].as_object().into_iter().flatten() {
            self.node(node, &format!("{field}/{member}"), name, within);
        }
        if node["items"].is_object() {
            self.node(&node["items"], &format!("{field}/*"), name, within);
        }
        assert!(
            !node["additionalProperties"].is_object(),
            "{field} holds names of its own"
        );
        let is_pair = node["prefixItems"].is_array();
        assert!(!is_pair, "{field} is a pair, which this walk does not read");
    }
}

/// Every string in `value` by its path.
fn strings(value: &Value, path: &str, found: &mut Vec<String>) {
    match value {
        Value::String(_) => found.push(path.to_owned()),
        Value::Array(items) => {
            for (at, item) in items.iter().enumerate() {
                strings(item, &format!("{path}/{at}"), found);
            }
        }
        Value::Object(members) => {
            for (name, member) in members {
                strings(member, &format!("{path}/{name}"), found);
            }
        }
        _ => {}
    }
}

/// The field of a path: `*` for each number of an item.
fn field(path: &str) -> String {
    let parts = path.split('/').map(|part| {
        let item = !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
        if item { "*" } else { part }
    });
    parts.collect::<Vec<_>>().join("/")
}

/// `event` with each of `texts` at its path.
fn with(event: &Value, texts: &[(&str, &str)]) -> String {
    let mut event = event.clone();
    for (path, text) in texts {
        *event.pointer_mut(path).expect("a path of the event") = Value::from(*text);
    }
    event.to_string()
}

/// Every line of the golden files that this build reads, and 200 events of each kind as its generator
/// draws them.
static EVENTS: LazyLock<Vec<Value>> = LazyLock::new(events);

/// How often a field is planted, each time in another event, and in how many events it is tried.
const TIMES: (usize, usize) = (4, 40);

fn events() -> Vec<Value> {
    let mut events = Vec::new();
    for kind in std::fs::read_dir(hive_core("golden")).expect("the golden files") {
        let kind = kind.expect("a kind").path();
        for file in std::fs::read_dir(&kind).into_iter().flatten() {
            let text = std::fs::read_to_string(file.expect("a file").path()).expect("a text");
            let lines = text.lines().filter(|line| is_read(line));
            events.extend(lines.map(|line| serde_json::from_str(line).expect("JSON")));
        }
    }
    assert!(
        events.len() > 100,
        "{} lines of the golden files",
        events.len()
    );
    for generator in generators() {
        let mut runner = runner_of(generator.name);
        let drawn = event_of(generator.data);
        for _ in 0..200 {
            let event = drawn.new_tree(&mut runner).expect("an event").current();
            events.push(serde_json::to_value(&event).expect("JSON"));
        }
    }
    events
}

/// The text of an event that holds a value, once it is masked, and what stays in it.
fn given(came: &str, finder: &Planted) -> (EventText, Vec<Stay>) {
    match event(came, finder) {
        MaskedEvent::Clean => panic!("clean: {came}"),
        MaskedEvent::Masked(now) => (now, Vec::new()),
        MaskedEvent::Stays(now, stays) => {
            assert!(!stays.is_empty());
            (now, stays)
        }
    }
}

/// The strings of an event that are handles.
fn handles(event: &str) -> BTreeSet<String> {
    let event: Value = serde_json::from_str(event).expect("JSON");
    let mut paths = Vec::new();
    strings(&event, "", &mut paths);
    let said = paths
        .iter()
        .filter_map(|path| event.pointer(path)?.as_str());
    let handles = said.filter(|said| Handle::try_from((*said).to_owned()).is_ok());
    handles.map(str::to_owned).collect()
}

/// The event that `came` is masked to. It reads as its kind, nothing is found in it but what it says
/// stays, each place says what stands there, and no string of it is the handle of another secret, as one
/// with a number or another word behind a handle would be.
fn masked(came: &str, finder: &Planted) -> (EventText, Vec<Stay>) {
    let (now, stays) = given(came, finder);
    assert!(is_read(&now.text), "reads no more: {}", now.text);
    let known = handles(came);
    for named in handles(&now.text) {
        let put = |place: &Place| now.text[place.at.clone()] == named;
        let is_known = known.contains(&named) || now.places.iter().any(put);
        assert!(is_known, "{came} names {named}");
    }
    if stays.is_empty() {
        assert_eq!(
            mask(now.text.as_bytes(), finder),
            Masked::Clean,
            "{}",
            now.text
        );
    }
    assert!(now.places.is_sorted_by_key(|place| place.at.start));
    for place in &now.places {
        let (was, at) = (&came[place.was.clone()], &now.text[place.at.clone()]);
        let found = mask(was.as_bytes(), finder) != Masked::Clean;
        assert!(found, "{was} became {at}");
        let words = at.trim_start_matches('[');
        assert!(
            ["vault", "maske"].contains(&&words[..5]),
            "{was} became {at}"
        );
    }
    (now, stays)
}

/// Every field of every kind that takes a word from outside gives a value away: each string of the
/// schema is of a type that takes none, or the test reads it with a value in it, and it is masked. So
/// a new kind brings no field unseen. A handle alone stays, which names a secret, and is told.
#[test]
fn no_field_of_any_kind_that_takes_a_word_from_outside_is_left() {
    let finder = Planted::one(PLANTED);
    let mut planted: BTreeMap<(String, String), (usize, usize)> = BTreeMap::new();
    let mut opened = BTreeSet::new();
    let mut left = BTreeSet::new();
    for drawn in &*EVENTS {
        let kind = drawn["kind"].as_str().expect("a kind").to_owned();
        let mut paths = Vec::new();
        strings(drawn, "", &mut paths);
        for path in paths {
            let at = (kind.clone(), field(&path));
            let (times, tried) = planted.entry(at.clone()).or_default();
            if *times >= TIMES.0 || *tried >= TIMES.1 {
                continue;
            }
            *tried += 1;
            let mut reads = false;
            for form in [HANDLE, "vault_acme_reports_db", WORD] {
                if is_read(&with(drawn, &[(&path, form)])) {
                    opened.insert(at.clone());
                }
            }
            for text in [
                PLANTED.to_owned(),
                format!("a {PLANTED} text"),
                format!("{PLANTED}-old"),
                format!("/srv/{PLANTED}/src"),
                format!("connector:{PLANTED}"),
                format!("tool.{PLANTED}"),
                format!("vault:acme/{PLANTED}"),
            ] {
                let came = with(drawn, &[(&path, &text)]);
                if !is_read(&came) {
                    continue;
                }
                reads = true;
                let (now, stays) = masked(&came, &finder);
                assert_eq!(now.text.contains(PLANTED), !stays.is_empty());
                if let Some(stay) = stays.first() {
                    assert_eq!(&now.text[stay.at.clone()], PLANTED);
                    assert_eq!(stay.says, format!("{}, of {HANDLE}", at.1));
                    left.insert(at.clone());
                }
            }
            *times += usize::from(reads);
        }
    }
    let schema = schema();
    let unnamed: Vec<_> = planted
        .keys()
        .filter(|at| !schema.contains_key(at))
        .collect();
    assert!(
        unnamed.is_empty(),
        "the walk of the schema does not name {unnamed:?}"
    );
    let mut unseen = Vec::new();
    for (at, types) in schema {
        let (kind, field) = &at;
        let by_hive = field == "/source" && BY_HIVE.contains(&kind.as_str());
        let closed = by_hive || types.iter().all(|of| CLOSED.contains(&of.as_str()));
        let read = planted.get(&at).is_some_and(|(times, _)| *times > 0);
        if is_refused(field) && !planted.contains_key(&at) {
            continue;
        }
        // The word is one of what a gate does with a text.
        let word = (kind.as_str(), field.as_str()) == ("secret.caught", "/data/action");
        if closed == read || closed && opened.contains(&at) != word {
            unseen.push(format!("{kind} {field} {types:?}"));
        }
        if left.contains(&at) {
            assert!(types.contains("Handle"), "{kind} {field} stays: {types:?}");
        }
    }
    assert!(
        unseen.is_empty(),
        "not as the lists of the test say: {unseen:#?}"
    );
    assert!(!left.is_empty(), "no event with a handle was drawn");
}

/// Whether a kind can refuse the field, so that no event of it has one: an actor that is none of the
/// kind, or the pin of a limit that a rule would have lowered.
fn is_refused(field: &str) -> bool {
    field.starts_with("/actor/") || field.ends_with("/lowered/*/pin/rule")
}

/// Whether the types of a field take a word from outside, which a handle does not.
fn is_open(types: &BTreeSet<String>) -> bool {
    let closed = |of: &String| CLOSED.contains(&of.as_str()) || of == "Handle";
    !types.iter().all(closed)
}

/// The list that a string stands in, its item there and the member of the item, for a path of an event:
/// `/data/outputs`, `2` and `/name`.
fn of_list(path: &str) -> Option<(&str, &str, &str)> {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let mut end = path.len();
    while let Some(start) = path[..end].rfind('/') {
        if digits(&path[start + 1..end]) {
            return Some((&path[..start], &path[start + 1..end], &path[end..]));
        }
        end = start;
    }
    None
}

/// Two values in one list, in each two fields of its items that take a word from outside, in one item
/// and in two: the list keeps the order that its reader wants, whichever of its fields the values
/// stand in, and no name stands there twice where it wants none twice, also where both are values of
/// one secret.
#[test]
fn a_list_reads_with_two_values_in_it() {
    let finder = Planted::one(PLANTED);
    let encoded: String = PLANTED.bytes().map(|byte| format!("{byte:02x}")).collect();
    let longer = format!("{PLANTED}_b");
    let twos = [
        (PLANTED, longer.as_str()),
        (&longer, PLANTED),
        (PLANTED, &encoded),
        (&encoded, PLANTED),
    ];
    // The fields of the items of lists that a value can stand in, each with each of its own list.
    let open: Vec<(String, String)> = schema()
        .into_iter()
        .filter(|((_, field), types)| field.contains("/*") && is_open(types) && !is_refused(field))
        .map(|(at, _)| at)
        .collect();
    let list = |field: &str| field.rfind("/*").map(|at| field[..at].to_owned());
    let mut wanted: BTreeMap<(String, String, String), usize> = BTreeMap::new();
    for (kind, one) in &open {
        for (_, other) in open.iter().filter(|(of, _)| of == kind) {
            if list(one) == list(other) {
                wanted.insert((kind.clone(), one.clone(), other.clone()), 0);
            }
        }
    }
    assert!(wanted.len() > 8, "{wanted:?}");
    for drawn in &*EVENTS {
        let kind = drawn["kind"].as_str().expect("a kind");
        let mut paths = Vec::new();
        strings(drawn, "", &mut paths);
        for (n, one) in paths.iter().enumerate() {
            let of = |path: &str| of_list(path).map(|(list, ..)| list.to_owned());
            let beside = paths.iter().enumerate();
            let beside = beside.filter(|(m, other)| *m != n && of(other) == of(one));
            for (_, other) in beside {
                let at = (kind.to_owned(), field(one), field(other));
                let Some(times) = wanted.get_mut(&at) else {
                    continue;
                };
                if *times >= TIMES.0 {
                    continue;
                }
                for (first, second) in twos {
                    let came = with(drawn, &[(one, first), (other, second)]);
                    if is_read(&came) {
                        *times += 1;
                        assert_eq!(masked(&came, &finder).1, [], "{kind} {one} {other}: {came}");
                    }
                }
            }
        }
    }
    // Two values in one field of two items are read in each list. Two fields of one item can be of
    // two forms of it, of which each event holds one.
    let unseen: Vec<_> = wanted
        .iter()
        .filter(|((_, one, other), times)| one == other && **times == 0)
        .collect();
    assert!(unseen.is_empty(), "held no two values: {unseen:#?}");
}

/// The lists that are put in order are those of which a reader refuses two items that changed places,
/// as far as names from outside stand in them.
#[test]
fn the_lists_that_are_ordered_are_those_of_the_readers() {
    let open: BTreeSet<(String, String)> = schema()
        .into_iter()
        .filter(|((_, field), types)| field.contains("/*") && is_open(types))
        .map(|((kind, field), _)| (kind, field))
        .collect();
    let mut ordered = BTreeSet::new();
    for drawn in &*EVENTS {
        let kind = drawn["kind"].as_str().expect("a kind");
        let mut paths = Vec::new();
        strings(drawn, "", &mut paths);
        for path in &paths {
            let Some((list, item, _)) = of_list(path) else {
                continue;
            };
            if !open.contains(&(kind.to_owned(), field(path))) || item == "0" {
                continue;
            }
            let mut turned = drawn.clone();
            let items = turned.pointer_mut(list).and_then(Value::as_array_mut);
            let at: usize = item.parse().expect("a number");
            items.expect("a list").swap(at - 1, at);
            if !is_read(&turned.to_string()) {
                ordered.insert(format!("{}/*", field(list)));
            }
        }
    }
    let named: BTreeSet<String> = ORDERED.iter().map(|order| order.list.to_owned()).collect();
    assert_eq!(ordered, named);
}

/// A list is ordered by what its reader orders it by, and not by the field that a value stood in: here
/// the setting of the first condition and the name of the second.
#[test]
fn a_list_is_put_in_the_order_of_its_reader() {
    let conditions = [("n1", PLANTED), (PLANTED, "on"), ("r", "on"), ("r!", "on")];
    let conditions: Vec<Value> = conditions
        .iter()
        .map(|(name, setting)| json!({ "name": name, "setting": setting }))
        .collect();
    let billed = EVENTS
        .iter()
        .filter(|event| event["kind"] == "model_request.completed")
        .map(|event| {
            let mut event = event.clone();
            event["data"]["billing"]["conditions"] = conditions.clone().into();
            event.to_string()
        })
        .find(|event| is_read(event))
        .expect("a request with a billing");
    let (now, stays) = masked(&billed, &Planted::one(PLANTED));
    assert_eq!(stays, []);
    let now: Value = serde_json::from_str(&now.text).expect("JSON");
    let names: Vec<&str> = (now["data"]["billing"]["conditions"].as_array())
        .expect("a list")
        .iter()
        .map(|one| one["name"].as_str().expect("a name"))
        .collect();
    assert_eq!(names, ["n1", "r", "r!", HANDLE]);
    assert_eq!(now["data"]["billing"]["conditions"][0]["setting"], HANDLE);
}

/// The definitions of a run are ordered by kind and origin, which no value gives way in, then by role,
/// where there is one, and by version.
#[test]
fn the_definitions_of_a_run_are_put_in_the_order_of_their_reader() {
    let project = json!({ "kind": "project", "project": "0192f0c1-2b3c-7d4e-8f50-61728394a5b6" });
    let other = json!({ "kind": "project", "project": "0192f0c1-2b3c-7d4e-8f50-61728394a5b7" });
    let file = |kind: &str, origin: &Value, version: &str| json!({ "kind": kind, "origin": origin, "version": version });
    let role = |name: &str, version: &str| {
        let mut role = file("role", &json!({ "kind": "installation" }), version);
        role["role"] = name.into();
        role
    };
    let definitions = [
        file("project", &project, PLANTED),
        file("project", &project, "r"),
        file("project", &other, "b"),
        role("planner", "z"),
        role("reviewer", PLANTED),
        role("reviewer", "r"),
        file("prices", &json!({ "kind": "shipped" }), "a"),
    ];
    let mut defined = (EVENTS.iter())
        .find(|event| event["kind"] == "run.defined")
        .expect("the definitions of a run")
        .clone();
    defined["data"]["definitions"] = definitions.to_vec().into();
    let came = defined.to_string();
    assert!(is_read(&came), "{came}");
    let (now, stays) = masked(&came, &Planted::one(PLANTED));
    assert_eq!(stays, []);
    let now: Value = serde_json::from_str(&now.text).expect("JSON");
    let definitions = now["data"]["definitions"].as_array().expect("a list");
    let versions: Vec<&str> = definitions
        .iter()
        .filter_map(|one| one["version"].as_str())
        .collect();
    assert_eq!(versions, ["r", HANDLE, "b", "z", "r", HANDLE, "a"]);
}

/// A number is never that of a name which stands there already.
#[test]
fn a_name_that_was_given_keeps_its_words_and_another_takes_the_next_number() {
    let encoded: String = PLANTED.bytes().map(|byte| format!("{byte:02x}")).collect();
    let own = ["vault_acme_reports_db", "vault_acme_reports_db_2"];
    let came = with_tools(&[PLANTED, &encoded, own[0], own[1]]);
    let (now, stays) = masked(&came, &Planted::one(PLANTED));
    assert_eq!(stays, []);
    let third = "vault_acme_reports_db_3";
    assert_eq!(tools(&now.text), [HANDLE, third, own[0], own[1]]);
}

/// Names that could not be searched to their end hold nothing but the word, and stay two.
#[test]
fn two_names_that_could_not_be_read_to_their_end_stay_two() {
    let deep = |name: &str| format!("{name}\\{}", "x5c".repeat(40));
    let came = with_tools(&[&deep("one"), &deep("two")]);
    let (now, _) = given(&came, &Planted::one(PLANTED));
    assert_eq!(tools(&now.text), [WORD, &format!("{WORD}_2")]);
}

/// A name with no room for the words of the secret, and none for the word in the place of the value,
/// gives way whole.
#[test]
fn a_name_that_has_no_room_takes_the_word_alone() {
    let long = format!("{}k_07", "n".repeat(252));
    let (now, stays) = masked(&with_tools(&[&long, "Read"]), &Planted::one("k_07"));
    assert_eq!(stays, []);
    assert_eq!(tools(&now.text), [WORD, "Read"]);
}

/// A session that was given these tools.
fn with_tools(tools: &[&str]) -> String {
    let mut given = EVENTS
        .iter()
        .find(|event| event["kind"] == "session.given" && event["data"]["on"].is_object())
        .expect("a session that is given something")
        .clone();
    given["data"]["on"]["tools"] = tools.into();
    let came = given.to_string();
    assert!(is_read(&came), "{came}");
    came
}

/// The tools that an event says a session was given.
fn tools(event: &str) -> Vec<String> {
    let event: Value = serde_json::from_str(event).expect("JSON");
    let tools = event["data"]["on"]["tools"].as_array().expect("a list");
    tools
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

/// Of names that become one word each takes a number in one pass, however many they are, so that all
/// that is written until an event reads is bounded.
#[test]
fn names_by_the_thousand_that_become_one_are_told_apart_in_one_pass() {
    // Each holds the value in another form: a sign of it in turn is written as an address does.
    let names: Vec<String> = (0..4000_usize)
        .map(|n| {
            let signs = PLANTED.bytes().enumerate();
            let signs = signs.map(|(at, sign)| match (n >> at) & 1 {
                0 => char::from(sign).to_string(),
                _ => format!("%{sign:02X}"),
            });
            signs.collect()
        })
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let came = with_tools(&names);
    let reads = |text: &[u8]| std::str::from_utf8(text).is_ok_and(is_read);
    let (now, wrote) = by_fields(came.as_bytes(), &Planted::one(PLANTED), &reads);
    let most = WORK * came.len().max(WORK_LEAST);
    assert!(wrote <= 4 * most, "{wrote} bytes for {}", came.len());
    let names = tools(std::str::from_utf8(&now.text).expect("a text"));
    assert_eq!(names.len(), 4000);
    assert!(names.contains(&"vault_acme_reports_db_2".to_owned()));
    assert!(!names.iter().any(|name| name.contains("planted")));
}

/// A number never stands behind a handle, which would then be that of another secret: the second name
/// takes the form of a name.
#[test]
fn a_number_never_makes_the_handle_of_another_secret() {
    let encoded: String = PLANTED.bytes().map(|byte| format!("{byte:02x}")).collect();
    let third: String = PLANTED.bytes().map(|byte| format!("%{byte:02X}")).collect();
    let mut seen = 0;
    for given in EVENTS
        .iter()
        .filter(|event| event["kind"] == "session.given")
    {
        for list in ["tools", "skills", "servers"] {
            let mut given = given.clone();
            given["data"]["on"][list] = json!([PLANTED, encoded, third]);
            let came = given.to_string();
            if !is_read(&came) {
                continue;
            }
            seen += 1;
            let (now, stays) = masked(&came, &Planted::one(PLANTED));
            assert_eq!(stays, []);
            let now: Value = serde_json::from_str(&now.text).expect("JSON");
            let names = now["data"]["on"][list].as_array().expect("a list");
            let once: BTreeSet<&str> = names.iter().filter_map(Value::as_str).collect();
            assert_eq!(once.len(), 3, "{once:?}");
        }
    }
    assert!(seen > 0, "no session was given a list");
}

/// What a list and the places in it are once its names are put in order again: the word sorts behind
/// what stood after the value, and the second name that it stands for has a number.
#[test]
fn a_list_is_put_in_order_and_its_places_follow() {
    let body = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
    let output = |name: &str| json!({ "name": name, "body": body });
    let finished = |names: &[&str]| {
        let outputs: Vec<Value> = names.iter().map(|name| output(name)).collect();
        drawn("workflow.step_finished", &json!({ "outputs": outputs }))
    };
    let encoded: String = PLANTED.bytes().map(|byte| format!("{byte:02x}")).collect();
    let came = finished(&[&encoded, "a", PLANTED, "q", "zebra"]);
    assert!(is_read(&came), "{came}");
    let (now, stays) = masked(&came, &Planted::one(PLANTED));
    assert_eq!(stays, []);
    let read: Value = serde_json::from_str(&now.text).expect("JSON");
    let names: Vec<&str> = (read["data"]["outputs"].as_array().expect("a list").iter())
        .map(|output| output["name"].as_str().expect("a name"))
        .collect();
    let (one, two) = ("vault_acme_reports_db", "vault_acme_reports_db_2");
    assert_eq!(names, ["a", "q", one, two, "zebra"]);
    let was: Vec<&str> = now
        .places
        .iter()
        .map(|place| &came[place.was.clone()])
        .collect();
    assert_eq!(was, [encoded.as_str(), PLANTED]);
    for place in &now.places {
        assert_eq!(&now.text[place.at.clone()], one);
    }
    // The handles of two secrets stand in another order than their values.
    let other = "planted_value_02";
    let came = finished(&[PLANTED, other]);
    let handles = [(PLANTED, "vault:acme/two"), (other, "vault:acme/one")];
    let (now, stays) = masked(&came, &Planted::new(&handles));
    assert_eq!(stays, []);
    let was = |place: &Place| came[place.was.clone()].to_owned();
    let was: Vec<String> = now.places.iter().map(was).collect();
    assert_eq!(was, [other, PLANTED]);
}

/// Each list of an event that wants an order is put in it.
#[test]
fn two_lists_of_one_event_are_put_in_order() {
    let billing = json!({
        "conditions": [{ "name": PLANTED, "setting": "fast" }, { "name": "q", "setting": "fast" }],
        "uses": [{ "unit": PLANTED, "count": 2 }, { "unit": "q", "count": 3 }],
    });
    let came = drawn("model_request.completed", &json!({ "billing": billing }));
    assert!(is_read(&came), "{came}");
    let (now, stays) = masked(&came, &Planted::one(PLANTED));
    assert_eq!(stays, []);
    let now: Value = serde_json::from_str(&now.text).expect("JSON");
    let billing = &now["data"]["billing"];
    assert_eq!(billing["conditions"][0]["name"], "q");
    assert_eq!(billing["conditions"][1]["name"], HANDLE);
    let uses = json!([{ "unit": "q", "count": 3 }, { "unit": HANDLE, "count": 2 }]);
    assert_eq!(billing["uses"], uses);
}

/// A class and a point take the form of the handle that is a name. A handle stays, and is told.
#[test]
fn a_part_of_a_word_takes_the_name_of_the_secret() {
    let finder = Planted::one(PLANTED);
    let class = format!("connector:{PLANTED}");
    let (now, _) = masked(&drawn("tool.called", &json!({ "class": class })), &finder);
    let read: Value = serde_json::from_str(&now.text).expect("JSON");
    assert_eq!(read["data"]["class"], "connector:vault_acme_reports_db");
    let handle = format!("vault:acme/{PLANTED}");
    let came = drawn("secret.removed", &json!({ "handle": handle }));
    assert!(is_read(&came), "{came}");
    let (now, stays) = masked(&came, &finder);
    assert_eq!((now.text.as_str(), now.places.len()), (came.as_str(), 0));
    assert_eq!(&now.text[stays[0].at.clone()], PLANTED);
    assert_eq!(stays.len(), 1);
    assert_eq!(stays[0].says, format!("/data/handle, of {HANDLE}"));
    // The same, as JSON may write it.
    let came = came.replace("vault:acme/", r"vault:acme\/");
    assert!(is_read(&came), "{came}");
    let (now, stays) = masked(&came, &finder);
    assert_eq!((now.text.as_str(), stays.len()), (came.as_str(), 1));
}

/// A name that spells a handle around a value takes the handle in brackets, or gives way whole: the
/// form of a name would make the handle of another secret of it.
#[test]
fn a_name_that_spells_a_handle_never_becomes_that_of_another_secret() {
    let value = "Planted_value_01";
    let encoded: String = value.bytes().map(|byte| format!("{byte:02x}")).collect();
    let came = with_tools(&[
        &format!("vault:acme/{value}"),
        &format!("vault:acme/{encoded}"),
    ]);
    let (now, stays) = masked(&came, &Planted::one(value));
    assert_eq!(stays, []);
    assert_eq!(tools(&now.text), [&format!("vault:acme/[{HANDLE}]"), WORD]);
}

/// The path of an artifact refuses the colon of a handle, so it takes the form of a name. One that
/// spells the beginning of a handle through the escapes of an address gives way whole.
#[test]
fn a_path_that_spells_a_handle_through_escapes_never_becomes_that_of_another_secret() {
    let path = |path: &str| {
        let workspace = "4a2d1782-69f0-7f59-99ab-c56acf1d4c36";
        let kind = json!({ "kind": "file", "workspace": workspace, "path": path });
        let came = drawn("artifact.produced", &json!({ "kind": kind }));
        assert!(is_read(&came), "{came}");
        let (now, stays) = masked(&came, &Planted::one(PLANTED));
        assert_eq!(stays, []);
        let now: Value = serde_json::from_str(&now.text).expect("JSON");
        now["data"]["kind"]["path"].clone()
    };
    // The word of a handle without its colon begins none.
    for before in ["out/", "vault/"] {
        let named = format!("{before}vault_acme_reports_db");
        assert_eq!(path(&format!("{before}{PLANTED}")), named);
    }
    for begins in [
        "vault%3Aacme%2F",
        "vault%253aacme%252f",
        "v%61ult%3Aacme/",
        "out/vault%3Aacme%2F",
    ] {
        assert_eq!(path(&format!("{begins}{PLANTED}")), WORD, "{begins}");
    }
}

/// What stays is told, also of a string that was not read to its end, and of a value that takes marks of
/// JSON between two strings. The reader of a fallback wants two models that differ, and of two that
/// cannot be read nothing but one word is left.
#[test]
fn what_stays_is_told_whatever_it_stands_in() {
    let deep = |name: &str| format!("{name}\\{}", "x5c".repeat(18));
    let two = json!({ "from": deep("one"), "to": deep("two") });
    let (now, stays) = given(
        &drawn("model_request.fell_back", &two),
        &Planted::one(PLANTED),
    );
    assert!(is_read(&now.text), "{}", now.text);
    let says: Vec<&str> = stays.iter().map(|stay| stay.says.as_str()).collect();
    assert_eq!(says, ["/data/to, which could not be searched to its end"]);
    let came = drawn("secret.removed", &json!({}));
    let marks = "\":{\"";
    assert!(came.contains(marks), "{came}");
    let (now, stays) = given(&came, &Planted::one(marks));
    assert_eq!(now.text, came);
    let says: Vec<&str> = stays.iter().map(|stay| stay.says.as_str()).collect();
    assert_eq!(says, [format!("more than one field, of {HANDLE}")]);
}

/// The texts of two strings that each have few layers, and together too many: an event that holds both is
/// read string by string.
fn few_and_few() -> [String; 2] {
    [
        format!("\\{}", "x5c".repeat(12)),
        format!("%{}", "25".repeat(12)),
    ]
}

/// Where the strings of an event have too many layers together, a value that stands across two of them as
/// it is is told all the same. Where each was read to its end and nothing is left, nothing is told.
#[test]
fn what_stays_across_two_strings_is_told_also_where_the_event_has_too_many_layers() {
    let came = with_tools(&few_and_few().each_ref().map(String::as_str));
    let finder = Planted::one(PLANTED);
    assert!(matches!(mask(came.as_bytes(), &finder), Masked::Held(_)));
    assert_eq!(stays(came.as_bytes(), &finder), []);
    let marks = "\"on\":{\"";
    assert!(came.contains(marks), "{came}");
    let (now, stays) = given(&came, &Planted::one(marks));
    assert_eq!(now.text, came);
    let says: Vec<&str> = stays.iter().map(|stay| stay.says.as_str()).collect();
    assert_eq!(says, [format!("more than one field, of {HANDLE}")]);
}

/// What a pattern finds by chance in the data of an image does not stay there as a secret, however the text was read.
#[test]
fn the_data_of_an_image_holds_nothing_that_stays() {
    let key = format!("AKIA{}", "A2B3C4D5".repeat(2));
    let data = format!("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6/{key}/");
    let of = |kind: &str| json!([few_and_few(), { "type": kind, "data": data }]).to_string();
    let patterns = Patterns::new([]);
    let stays = |kind| stays(of(kind).as_bytes(), &patterns).len();
    assert_eq!((stays("image"), stays("another")), (0, 1));
}

/// The strings of an event share as much work as a text of 64 KB has, however short the event is. So each
/// of many names with some layers is read to its end: the value in it takes its handle, and none is said
/// to be one that could not be searched.
#[test]
fn the_names_of_a_short_event_are_all_read_to_their_end() {
    let names = (0..24).map(|n| {
        let words = "a.word.".repeat(24);
        let layers = format!("\\{}.%{}", "x5c".repeat(3), "25".repeat(3));
        format!("{n}.{words}{PLANTED}.{layers}")
    });
    let names: Vec<String> = names.chain(few_and_few()).collect();
    let came = with_tools(&names.iter().map(String::as_str).collect::<Vec<_>>());
    let (now, stays) = given(&came, &Planted::one(PLANTED));
    assert_eq!(stays, []);
    for (name, came) in tools(&now.text).iter().zip(&names) {
        assert_eq!(*name, came.replace(PLANTED, HANDLE));
    }
}

/// A string that is written in one way, as [`Masking`] tries it.
fn part(text: &str) -> Rewritten {
    Rewritten {
        text: text.into(),
        places: Vec::new(),
    }
}

/// Of strings that are tried together each takes the next of its forms until its last, which it keeps for
/// as long as another has more. No try is made twice, and once as much is written as may be, none is made
/// with a half of them.
#[test]
fn the_forms_of_strings_are_tried_in_their_order_and_each_once() {
    let text = br#"{"a":"one","b":"two"}"#;
    let layout = Layout::of(text).expect("a JSON text");
    // The names of the members have the numbers 0 and 2.
    let forms = BTreeMap::from([
        (1, vec![part("\"A\"")]),
        (3, vec![part("\"B\""), part("\"C\""), part("\"D\"")]),
    ]);
    let first = br#"{"a":"A","b":"B"}"#;
    for (last, chosen) in [("D", 2), ("none", 0)] {
        let tried = RefCell::new(Vec::new());
        let reads = |text: &[u8]| {
            let text = String::from_utf8_lossy(text).into_owned();
            let reads = text.contains(last);
            tried.borrow_mut().push(text);
            reads
        };
        let mut masking = Masking {
            text,
            layout: &layout,
            forms: &forms,
            reads: &reads,
            chosen: BTreeMap::new(),
            mended: BTreeSet::new(),
            of_lists: layout.of_lists(),
            wrote: 0,
            most: first.len(),
        };
        masking.settle(&[1, 3], 0);
        assert_eq!(masking.chosen.len(), chosen);
        let all = ["B", "C", "D"].map(|form| format!("{{\"a\":\"A\",\"b\":\"{form}\"}}"));
        assert_eq!(*tried.borrow(), all);
    }
}

/// Each name that is tried with a number counts as work, so that the tries of a list are bounded.
#[test]
fn a_name_with_a_number_counts_as_work() {
    let text = br#"["one","two"]"#;
    let layout = Layout::of(text).expect("a JSON text");
    let word = || Chosen {
        part: part("\"masked\""),
        counts: true,
    };
    let masking = Masking {
        text,
        layout: &layout,
        forms: &BTreeMap::new(),
        reads: &|_| true,
        chosen: BTreeMap::new(),
        mended: BTreeSet::new(),
        of_lists: layout.of_lists(),
        wrote: 0,
        most: 0,
    };
    let chosen = BTreeMap::from([(0, word()), (1, word())]);
    let (parts, wrote) = masking.numbered(&chosen, &BTreeSet::from([0]));
    let now: Vec<&[u8]> = parts.values().map(|part| &part.text[..]).collect();
    assert_eq!(now, [&b"\"masked\""[..], b"\"masked_2\""]);
    assert_eq!(wrote, "\"masked\"\"masked_2\"".len());
}

/// A secret as a name holds small letters, digits and single underscores, and begins with none.
#[test]
fn a_secret_as_a_name_is_one_that_every_name_takes() {
    assert_eq!(name_of(&handle(HANDLE)), "vault_acme_reports_db");
    assert_eq!(name_of(&pattern("api-key")), "masked_looks_like_api_key");
}

/// Each beginning of a handle is a hit of its own bytes, as every finder gives them.
#[test]
fn the_beginnings_of_handles_are_hits_of_their_own_bytes() {
    let text = b"a vault:b, vault:c";
    let hits = Beginnings(handle(HANDLE)).find(text);
    let hits: Vec<_> = hits.iter().map(|hit| hit.start..hit.end).collect();
    assert_eq!(hits, [2..8, 11..17]);
}

/// Where a name takes the words of a secret, the place that is told is that of these words, also of the
/// second one in a string.
#[test]
fn the_places_of_a_name_are_those_of_the_words_in_it() {
    let called = drawn("tool.called", &json!({}));
    let mut came: Value = serde_json::from_str(&called).expect("JSON");
    came["source"] = format!("a_{PLANTED}_b_{PLANTED}_c").into();
    let (now, stays) = masked(&came.to_string(), &Planted::one(PLANTED));
    assert_eq!(stays, []);
    let name = "vault_acme_reports_db";
    let read: Value = serde_json::from_str(&now.text).expect("JSON");
    assert_eq!(read["source"], format!("a_{name}_b_{name}_c"));
    let words = now.places.iter().map(|place| &now.text[place.at.clone()]);
    assert_eq!(words.collect::<Vec<_>>(), [name; 2]);
}

/// Of one name in four spellings three can give way and still differ. The fourth stays, and what is
/// told of it does not say it.
#[test]
fn a_name_that_holds_a_value_is_not_said() {
    let mut came: Value = serde_json::from_str(&drawn("tool.called", &json!({}))).expect("JSON");
    came[PLANTED] = 1.into();
    for (at, sign) in PLANTED.char_indices().take(3) {
        let written = format!("%{:02X}", u32::from(sign));
        let (before, behind) = (&PLANTED[..at], &PLANTED[at + 1..]);
        came[format!("{before}{written}{behind}")] = 1.into();
    }
    let (now, stays) = given(&came.to_string(), &Planted::one(PLANTED));
    assert_eq!(stays.len(), 1, "{}", now.text);
    let says = format!("a field whose name holds one, of {HANDLE}");
    assert_eq!(stays[0].says, says);
}

/// No answer prints the text, which can hold a value, and what is said of a value that stays holds none,
/// also where the name of the secret holds one.
#[test]
fn what_is_printed_of_an_event_holds_no_value() {
    let now = EventText {
        text: "abc".to_owned(),
        places: Vec::new(),
    };
    assert_eq!(
        format!("{now:?}"),
        "an event of 3 bytes, masked in 0 places"
    );
    let name = format!("vault:acme/{PLANTED}");
    let finder = Planted::new(&[(PLANTED, &name)]);
    for handle in ["vault:acme/other", &name] {
        let came = drawn("secret.removed", &json!({ "handle": handle }));
        let mut came: Value = serde_json::from_str(&came).expect("JSON");
        came["source"] = PLANTED.into();
        let came = came.to_string();
        assert!(is_read(&came), "{came}");
        let now = event(&came, &finder);
        assert!(!format!("{now:?}").contains("planted"), "{now:?}");
        let MaskedEvent::Stays(_, stays) = now else {
            assert_eq!(handle, "vault:acme/other");
            continue;
        };
        assert_eq!(stays.len(), 1);
        assert_eq!(
            stays[0].says,
            "/data/handle, of a secret whose name holds one"
        );
    }
}

/// The text of an event of the kind `kind` as its generator first draws it, with the members
/// of `data` in its data.
fn drawn(kind: &str, data: &Value) -> String {
    let generator = generators()
        .into_iter()
        .find(|generator| generator.name == kind)
        .unwrap_or_else(|| panic!("{kind} has a generator"));
    let mut runner = runner_of(kind);
    let mut event = event_of(generator.data)
        .new_tree(&mut runner)
        .map(|tree| serde_json::to_value(tree.current()))
        .unwrap_or_else(|why| panic!("{kind}: {why}"))
        .unwrap_or_else(|why| panic!("{kind}: {why}"));
    for (name, member) in data.as_object().into_iter().flatten() {
        event["data"][name] = member.clone();
    }
    event.to_string()
}

#[test]
fn a_folder_takes_the_handle_inside_its_path_and_the_place_is_named() {
    let came = drawn(
        "workspace.recorded",
        &json!({"folder": "/srv/planted-value-01/src"}),
    );
    assert!(is_read(&came), "{came}");
    let finder = Planted::one("planted-value-01");
    let (masked, _) = given(&came, &finder);
    for place in &masked.places {
        assert_eq!(&came[place.was.clone()], "planted-value-01");
        assert_eq!(&masked.text[place.at.clone()], format!("[{HANDLE}]"));
    }
    let masked: Value = serde_json::from_str(&masked.text).unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(masked["data"]["folder"], format!("/srv/[{HANDLE}]/src"));
}

#[test]
fn a_text_that_holds_no_value_stands_and_one_that_is_no_event_is_told() {
    let finder = Planted::one("planted-value-01");
    let (none, stays) = given("planted-value-01", &finder);
    assert_eq!((none.text.as_str(), stays.len()), ("planted-value-01", 1));
    // Also one that is not read to its end.
    let deep = format!("a planted\\u002dvalue-01 \\{}", "x5c".repeat(40));
    let (none, stays) = given(&deep, &finder);
    assert_eq!((none.text.as_str(), stays.len()), (deep.as_str(), 1));
    let clean = event(&drawn("tool.called", &json!({})), &finder);
    assert_eq!(clean, MaskedEvent::Clean);
}

/// Of two names of one event, one whose field reads no handle takes it in the form of a name, and the
/// other still takes the handle.
#[test]
fn a_name_takes_its_handle_beside_one_whose_field_reads_none() {
    let called = drawn("tool.called", &json!({"tool": "read_planted_value_01"}));
    let mut came: Value = serde_json::from_str(&called).unwrap_or_else(|why| panic!("{why}"));
    came["source"] = "planted_value_01".into();
    let came = came.to_string();
    assert!(is_read(&came), "{came}");
    let finder = Planted::one("planted_value_01");
    let (masked, _) = given(&came, &finder);
    let mut now = Vec::new();
    for place in &masked.places {
        assert!(came[place.was.clone()].ends_with("planted_value_01"));
        now.push(&masked.text[place.at.clone()]);
    }
    now.sort_unstable();
    assert_eq!(now, [&format!("[{HANDLE}]"), "vault_acme_reports_db"]);
    let masked: Value = serde_json::from_str(&masked.text).unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(masked["source"], "vault_acme_reports_db");
    assert_eq!(masked["data"]["tool"], format!("read_[{HANDLE}]"));
}

/// A name of digits alone is a string all the same, also where each string is masked by itself.
#[test]
fn a_name_of_digits_takes_its_handle_beside_one_whose_field_reads_none() {
    let called = drawn("tool.called", &json!({"tool": "123456789012"}));
    let mut came: Value = serde_json::from_str(&called).unwrap_or_else(|why| panic!("{why}"));
    came["source"] = "planted_value_01".into();
    let came = came.to_string();
    assert!(is_read(&came), "{came}");
    let finder = Planted::new(&[("planted_value_01", HANDLE), ("123456789012", "vault:b/c")]);
    let (masked, _) = given(&came, &finder);
    let masked: Value = serde_json::from_str(&masked.text).unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(masked["source"], "vault_acme_reports_db");
    assert_eq!(masked["data"]["tool"], "vault:b/c");
}

/// An event that this build keeps unread, as one of a later build, is masked and stays unread. A
/// number of it that holds a value becomes a string, as in any text.
#[test]
fn an_event_that_is_kept_unread_is_masked_as_one() {
    for (later, value, masked) in [
        (
            json!("a planted-value-01"),
            "planted-value-01",
            format!("a {HANDLE}"),
        ),
        (
            json!(123_456_789_012_u64),
            "123456789012",
            HANDLE.to_owned(),
        ),
    ] {
        let came = drawn("tool.called", &json!({ "later": later }));
        assert!(!is_read(&came));
        let (event, _) = given(&came, &Planted::one(value));
        let event: Value = serde_json::from_str(&event.text).unwrap_or_else(|why| panic!("{why}"));
        assert_eq!(event["data"]["later"], masked);
    }
}

/// A string whose layers are too many to read gives way whole, and the event stays.
#[test]
fn a_name_that_cannot_be_read_to_its_end_gives_way_whole() {
    let deep = format!("/srv/\\{}", "x5c".repeat(40));
    let came = drawn("workspace.recorded", &json!({"folder": deep}));
    assert!(is_read(&came), "{came}");
    let finder = Planted::one("planted-value-01");
    let (masked, _) = given(&came, &finder);
    assert!(masked.places.iter().all(|place| place.secrets.is_empty()));
    let masked: Value = serde_json::from_str(&masked.text).unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(masked["data"]["folder"], WORD);
    // What was found in it before is named.
    let deep = format!("/srv/planted-value-01/\\{}", "x5c".repeat(40));
    let came = drawn("workspace.recorded", &json!({"folder": deep}));
    let (masked, _) = given(&came, &finder);
    let secrets: Vec<_> = masked.places.iter().flat_map(|one| &one.secrets).collect();
    assert_eq!(secrets, [&handle(HANDLE)]);
}
