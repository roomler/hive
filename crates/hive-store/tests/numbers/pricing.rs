//! The second line of the checklist: the recorded request lists of three versions of the harness
//! are priced to the totals that a reference usage tool gives, within rounding.
//!
//! Each folder under `fixtures/pricing` holds one version, named `<harness>-<version>`:
//!
//! - its transcripts, each a `transcript.jsonl` at any depth of the folder, recorded by the person
//!   and scrubbed by the kit's scrubber, which keeps the model, the counts of each class, the
//!   conditions and the uses of every request and its id;
//! - `reference.json`, the totals that the tool printed for them, with the tool's version, the
//!   date of its prices and the places that it printed after the point:
//!   `{"tool":"1.0.0","priced":"2026-12-10","digits":2,"totals":{"<model>":"12.34"},"total":"12.34"}`;
//! - `prices.json`, the rows of those prices as a `PriceTable`.
//!
//! The test reads the usage of every answer of the model in the transcripts, once per request as
//! the tool counts it, makes a `model_request.completed` of each, and prices them through the
//! projection of cost. No request may be unpriced, and each total, of a model and of the whole,
//! lies within half a micro-dollar a request, and half of the last digit that the tool printed,
//! of the tool's.
//!
//! The reader here is the test's own, and reads only the usage of an answer. The transcript
//! importer of B13 reads the same fixtures into events, and its step "pricing against a
//! reference" holds them to the same totals from its side: at that join, this reader gives way to
//! the importer.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use hive_core::cost::{Billing, PriceTable, TokenCounts};
use hive_core::event::{Data, Event, EventFields, EventId, Source, model_request};
use hive_core::id::{AgentId, NodeId, RANDOM_BYTES, RunId, SessionId};
use hive_core::placement::DialSetting;
use hive_core::time::Timestamp;
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::day::Zone;
use serde_json::{Value, json};

use super::world;

/// The lifetimes of a write to the cache that a transcript names, in milliseconds.
const FIVE_MINUTES: u64 = 300_000;
const AN_HOUR: u64 = 3_600_000;

/// The conditions of a request that a transcript states, by name, in the order of their names.
const CONDITIONS: [&str; 2] = ["service_tier", "speed"];

/// The totals that the reference tool printed for one version.
#[derive(Debug)]
pub struct Reference {
    /// The tool's version, as it printed it.
    pub tool: String,
    /// The date of the prices it used.
    pub priced: String,
    /// The totals, by model as the transcript names it, in micro-dollars.
    pub totals: Vec<(String, u64)>,
    /// The total of every model, in micro-dollars.
    pub total: u64,
    /// The places after the point that the tool printed.
    pub digits: u32,
}

/// One request of a transcript, as the reader takes it.
#[derive(Debug)]
pub struct Usage {
    /// The model, as the transcript names it.
    pub model: String,
    /// The time of the answer.
    pub at: Timestamp,
    /// Its tokens.
    pub tokens: TokenCounts,
    /// What it was billed under.
    pub billing: Billing,
}

/// What Hive priced of one model, or of the whole.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Priced {
    /// The requests.
    pub requests: u64,
    /// The micro-dollars of those whose cost is known.
    pub money: u128,
    /// Those whose cost is unknown.
    pub unpriced: u64,
}

/// The folder of the recorded versions.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("pricing")
}

/// The folders of the recorded versions, in order: none where the folder does not exist.
fn versions() -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(root()) else {
        return Vec::new();
    };
    let mut folders: Vec<PathBuf> = entries
        .map(|entry| {
            entry
                .expect("an entry of the folder of the versions")
                .path()
        })
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    folders
}

/// The transcripts under a folder, at any depth, in order.
fn transcripts(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut entries: Vec<PathBuf> = std::fs::read_dir(folder)
        .unwrap_or_else(|why| panic!("{}: {why}", folder.display()))
        .map(|entry| entry.expect("an entry of a folder of a version").path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            found.extend(transcripts(&path));
        } else if path
            .file_name()
            .is_some_and(|name| name == "transcript.jsonl")
        {
            found.push(path);
        }
    }
    found
}

/// The requests of one version's transcripts, once per request across them all.
fn requests(folder: &Path) -> Vec<Usage> {
    let mut seen = BTreeSet::new();
    transcripts(folder)
        .iter()
        .flat_map(|path| {
            let text = std::fs::read_to_string(path)
                .unwrap_or_else(|why| panic!("{}: {why}", path.display()));
            usages(&text, &mut seen)
        })
        .collect()
}

/// The reference and the prices of one version.
fn reference(folder: &Path) -> (Reference, PriceTable) {
    let read = |name: &str| {
        let path = folder.join(name);
        std::fs::read_to_string(&path).unwrap_or_else(|why| panic!("{}: {why}", path.display()))
    };
    let prices = serde_json::from_str(&read("prices.json"))
        .unwrap_or_else(|why| panic!("prices.json of {}: {why}", folder.display()));
    (reference_of(&read("reference.json")), prices)
}

/// The requests of the lines of a transcript. A request is an answer of a model that states its
/// usage and used a token; one that the transcript writes again, once for each part of the
/// answer, under the same id of the request and of the message, is taken once, the first time,
/// as the tool counts it. A line may end with a carriage return.
fn usages(text: &str, seen: &mut BTreeSet<(Option<String>, Option<String>)>) -> Vec<Usage> {
    let mut found = Vec::new();
    for (place, line) in text.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        let value: Value = serde_json::from_str(line)
            .unwrap_or_else(|why| panic!("line {} of a transcript: {why}", place + 1));
        let message = &value["message"];
        let (Some(model), Some(usage)) = (message["model"].as_str(), message["usage"].as_object())
        else {
            continue;
        };
        let ids = (
            value["requestId"].as_str().map(str::to_owned),
            message["id"].as_str().map(str::to_owned),
        );
        if ids != (None, None) && !seen.insert(ids) {
            continue;
        }
        let count = |of: &Value, key: &str| of[key].as_u64().unwrap_or(0);
        let usage = Value::Object(usage.clone());
        let (input, output, read) = (
            count(&usage, "input_tokens"),
            count(&usage, "output_tokens"),
            count(&usage, "cache_read_input_tokens"),
        );
        let writes = if usage["cache_creation"].is_object() {
            let split = &usage["cache_creation"];
            [
                (FIVE_MINUTES, count(split, "ephemeral_5m_input_tokens")),
                (AN_HOUR, count(split, "ephemeral_1h_input_tokens")),
            ]
        } else {
            [
                (FIVE_MINUTES, count(&usage, "cache_creation_input_tokens")),
                (AN_HOUR, 0),
            ]
        };
        let written: Vec<Value> = writes
            .iter()
            .filter(|(_, tokens)| *tokens > 0)
            .map(|(lifetime, tokens)| json!({"lifetime": lifetime, "tokens": tokens}))
            .collect();
        if input == 0 && output == 0 && read == 0 && written.is_empty() {
            continue;
        }
        let tokens =
            json!({"input": input, "output": output, "cache_read": read, "cache_write": written});
        let conditions: Vec<Value> = CONDITIONS
            .iter()
            .filter_map(|name| {
                let setting = usage[*name].as_str()?;
                Some(json!({"name": name, "setting": setting}))
            })
            .collect();
        let mut uses: Vec<(String, u64)> = usage["server_tool_use"]
            .as_object()
            .map(|counts| {
                counts
                    .iter()
                    .filter_map(|(unit, count)| Some((unit.clone(), count.as_u64()?)))
                    .filter(|(_, count)| *count > 0)
                    .collect()
            })
            .unwrap_or_default();
        uses.sort();
        let uses: Vec<Value> = uses
            .into_iter()
            .map(|(unit, count)| json!({"unit": unit, "count": count}))
            .collect();
        let at = value["timestamp"]
            .as_str()
            .and_then(|text| text.parse().ok())
            .unwrap_or_else(|| panic!("line {} of a transcript states no time", place + 1));
        found.push(Usage {
            model: model.to_owned(),
            at,
            tokens: serde_json::from_value(tokens)
                .unwrap_or_else(|why| panic!("the tokens of line {}: {why}", place + 1)),
            billing: serde_json::from_value(json!({"conditions": conditions, "uses": uses}))
                .unwrap_or_else(|why| panic!("the billing of line {}: {why}", place + 1)),
        });
    }
    found
}

/// The micro-dollars of an amount as the tool printed it, such as `12.34` or `$1,234.5`.
fn micros(printed: &str) -> u64 {
    let text: String = printed
        .chars()
        .filter(|character| *character != '$' && *character != ',')
        .collect();
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    assert!(
        fraction.len() <= 6 && fraction.chars().all(|digit| digit.is_ascii_digit()),
        "{printed:?} is an amount of dollars to the micro-dollar"
    );
    let whole: u64 = whole
        .parse()
        .unwrap_or_else(|why| panic!("{printed:?}: {why}"));
    let fraction: u64 = format!("{fraction:0<6}").parse().unwrap_or(0);
    whole * 1_000_000 + fraction
}

/// The reference of the text of `reference.json`.
fn reference_of(text: &str) -> Reference {
    let value: Value = serde_json::from_str(text).expect("reference.json is JSON");
    let field = |key: &str| {
        value[key]
            .as_str()
            .unwrap_or_else(|| panic!("reference.json states {key}"))
            .to_owned()
    };
    let totals = value["totals"]
        .as_object()
        .expect("reference.json states the totals by model")
        .iter()
        .map(|(model, total)| {
            let printed = total.as_str().expect("a total as the tool printed it");
            (model.clone(), micros(printed))
        })
        .collect();
    Reference {
        tool: field("tool"),
        priced: field("priced"),
        totals,
        total: micros(&field("total")),
        digits: value["digits"]
            .as_u64()
            .and_then(|digits| u32::try_from(digits).ok())
            .filter(|digits| *digits <= 6)
            .expect("reference.json states the places printed, at most six"),
    }
}

/// Ten bytes for a made id: a byte for the type, and the number of the thing.
fn random(of: u8, number: u32) -> [u8; RANDOM_BYTES] {
    let mut random = [0; RANDOM_BYTES];
    random[0] = of;
    random[1..5].copy_from_slice(&number.to_be_bytes());
    random
}

/// The texts of the requests, each a `model_request.completed` of one session, as `hive-core`
/// writes it.
fn texts(usages: &[Usage]) -> Vec<String> {
    let start = Timestamp::from_unix_millis(0).expect("a time");
    let node = NodeId::new(start, random(1, 1));
    let run = RunId::new(start, random(2, 1));
    let agent = AgentId::new(start, random(3, 1));
    let session = SessionId::new(start, random(4, 1));
    usages
        .iter()
        .zip(1..)
        .map(|(usage, number)| {
            let completed = model_request::Completed {
                harness_id: None,
                model: DialSetting::from_reported(&usage.model).expect("a model"),
                tokens: usage.tokens.clone(),
                billing: usage.billing.clone(),
            };
            let event = Event::new(EventFields {
                id: EventId::new(usage.at, random(5, number)),
                at: usage.at,
                node,
                source: Source::TranscriptImport,
                run: Some(run),
                agent: Some(agent),
                session: Some(session),
                turn: None,
                actor: None,
                data: Data::from(completed),
            })
            .expect("a request keeps the rules of its kind");
            serde_json::to_string(&event).expect("an event is written as JSON")
        })
        .collect()
}

/// The requests priced through the projection of cost, by model, and the whole. A request that this
/// build does not read has no model, so this test alone groups it under the model `""`, which no
/// reference names: such a request then shows as a model of its own and fails the comparison,
/// rather than being lost or counted under a model it may not be of; the projection gives it no
/// such name.
fn priced(usages: &[Usage], prices: PriceTable) -> (BTreeMap<String, Priced>, Priced) {
    let store = world::stored(&texts(usages));
    let cost = world::rebuilt(Cost::new(prices, Zone::utc()), &store);
    let mut by_model: BTreeMap<String, Priced> = BTreeMap::new();
    let mut whole = Priced::default();
    for (_, chain) in cost.chains() {
        for request in chain.requests.values() {
            for sum in [
                by_model
                    .entry(
                        request
                            .model
                            .as_ref()
                            .map(|model| model.as_str().to_owned())
                            .unwrap_or_default(),
                    )
                    .or_default(),
                &mut whole,
            ] {
                sum.requests += 1;
                match &request.cost {
                    Ok(money) => sum.money += u128::from(money.micros()),
                    Err(_) => sum.unpriced += 1,
                }
            }
        }
    }
    (by_model, whole)
}

/// Whether Hive's totals are the reference's within rounding: no request unpriced, the same
/// models, and each total within half a micro-dollar a request and half of the last digit that
/// the tool printed. Says where they are not.
fn within(
    priced: &(BTreeMap<String, Priced>, Priced),
    reference: &Reference,
) -> Result<(), String> {
    let (by_model, whole) = priced;
    if whole.unpriced > 0 {
        return Err(format!(
            "{} requests are unpriced: {by_model:?}",
            whole.unpriced
        ));
    }
    let models: Vec<&String> = by_model.keys().collect();
    let named: Vec<&String> = reference.totals.iter().map(|(model, _)| model).collect();
    if models != named {
        return Err(format!("Hive priced {models:?}, and the tool {named:?}"));
    }
    // In half micro-dollars: a request may round by one, and the tool's last digit by half of it.
    let digit = 10_u128.pow(6 - reference.digits);
    let totals = reference
        .totals
        .iter()
        .map(|(model, total)| (model.as_str(), by_model[model], *total))
        .chain([("the whole", *whole, reference.total)]);
    for (name, hive, tool) in totals {
        let apart = hive.money.abs_diff(u128::from(tool)) * 2;
        let bound = u128::from(hive.requests) + digit;
        if apart > bound {
            return Err(format!(
                "{name}: Hive priced {} micro-dollars over {} requests, and the tool printed {tool}: \
                 {apart} half micro-dollars apart, past {bound}",
                hive.money, hive.requests
            ));
        }
    }
    Ok(())
}

/// The check of the checklist's second line, on the recorded versions.
#[test]
#[ignore = "its fixtures, sessions of three versions of the harness and the totals of the reference tool, come in a later change of B10, which takes this mark away"]
fn three_versions_are_priced_to_the_totals_of_the_reference_within_rounding() {
    let folders = versions();
    assert_eq!(
        folders.len(),
        3,
        "three recorded versions under {}",
        root().display()
    );
    for folder in folders {
        let usages = requests(&folder);
        assert!(!usages.is_empty(), "{} holds requests", folder.display());
        let (reference, prices) = reference(&folder);
        if let Err(why) = within(&priced(&usages, prices), &reference) {
            panic!(
                "{}, against the tool {} with the prices of {}: {why}",
                folder.display(),
                reference.tool,
                reference.priced
            );
        }
    }
}

/// An invented transcript, written here: lines of no answer, an answer written twice for two
/// parts of it, a write to the cache split by lifetime and one that is not, a web search, an
/// answer of no token, and a line that ends with a carriage return.
const TRANSCRIPT: &str = concat!(
    r#"{"type":"user","message":{"role":"user","content":"a question"},"timestamp":"2030-01-07T08:00:00.000Z"}"#,
    "\n",
    r#"{"type":"assistant","requestId":"req_1","message":{"model":"model-a","id":"msg_1","usage":{"input_tokens":1000,"output_tokens":200,"cache_creation_input_tokens":2000,"cache_read_input_tokens":0,"cache_creation":{"ephemeral_5m_input_tokens":0,"ephemeral_1h_input_tokens":2000},"service_tier":"standard","speed":"standard"}},"timestamp":"2030-01-07T08:00:01.000Z"}"#,
    "\n",
    r#"{"type":"assistant","requestId":"req_1","message":{"model":"model-a","id":"msg_1","usage":{"input_tokens":1000,"output_tokens":200,"cache_creation_input_tokens":2000,"cache_read_input_tokens":0,"cache_creation":{"ephemeral_5m_input_tokens":0,"ephemeral_1h_input_tokens":2000},"service_tier":"standard","speed":"standard"}},"timestamp":"2030-01-07T08:00:01.500Z"}"#,
    "\n",
    r#"{"type":"assistant","requestId":"req_2","message":{"model":"model-a","id":"msg_2","usage":{"input_tokens":10,"output_tokens":1000,"cache_creation_input_tokens":300,"cache_read_input_tokens":50000,"server_tool_use":{"web_search_requests":2,"web_fetch_requests":0},"service_tier":"standard"}},"timestamp":"2030-01-07T08:01:00.000Z"}"#,
    "\r\n",
    r#"{"type":"assistant","requestId":"req_3","message":{"model":"model-b","id":"msg_3","usage":{"input_tokens":3,"output_tokens":7,"cache_creation_input_tokens":0,"cache_read_input_tokens":0}},"timestamp":"2030-01-07T08:02:00.000Z"}"#,
    "\n",
    r#"{"type":"assistant","message":{"model":"a-note","id":"msg_4","usage":{"input_tokens":0,"output_tokens":0}},"timestamp":"2030-01-07T08:03:00.000Z"}"#,
    "\n",
);

/// The invented prices: `model-a` at three dollars a million of input, `model-b` at prices that
/// leave a fraction of a micro-dollar, a web search at a cent, and the standard settings neutral.
const PRICES: &str = r#"{"as_of":"2030-01-01T00:00:00.000Z","neutral":[{"name":"service_tier","setting":"standard"},{"name":"speed","setting":"standard"}],"tokens":[
{"model":"model-a","class":{"kind":"input"},"conditions":[],"prompt_above":null,"from":"2030-01-01T00:00:00.000Z","per_million":3000000},
{"model":"model-a","class":{"kind":"output"},"conditions":[],"prompt_above":null,"from":"2030-01-01T00:00:00.000Z","per_million":15000000},
{"model":"model-a","class":{"kind":"cache_read"},"conditions":[],"prompt_above":null,"from":"2030-01-01T00:00:00.000Z","per_million":300000},
{"model":"model-a","class":{"kind":"cache_write","lifetime":300000},"conditions":[],"prompt_above":null,"from":"2030-01-01T00:00:00.000Z","per_million":3750000},
{"model":"model-a","class":{"kind":"cache_write","lifetime":3600000},"conditions":[],"prompt_above":null,"from":"2030-01-01T00:00:00.000Z","per_million":6000000},
{"model":"model-b","class":{"kind":"input"},"conditions":[],"prompt_above":null,"from":"2030-01-01T00:00:00.000Z","per_million":1234567},
{"model":"model-b","class":{"kind":"output"},"conditions":[],"prompt_above":null,"from":"2030-01-01T00:00:00.000Z","per_million":6172835}
],"uses":[{"unit":"web_search_requests","from":"2030-01-01T00:00:00.000Z","per_million":10000000000}]}"#;

/// The invented totals, as a tool prints them to the cent.
const REFERENCE: &str = r#"{"tool":"0.0.1","priced":"2030-01-01","digits":2,"totals":{"model-a":"$0.07","model-b":"0.00"},"total":"$0.07"}"#;

/// The code of the second line, on an invented request list and invented totals written here, so
/// that it runs in every check until the recorded versions come.
#[test]
fn an_invented_request_list_is_priced_to_its_invented_totals_within_rounding() {
    let list = usages(TRANSCRIPT, &mut BTreeSet::new());
    let models: Vec<&str> = list.iter().map(|usage| usage.model.as_str()).collect();
    assert_eq!(models, ["model-a", "model-a", "model-b"]);
    let prices: PriceTable = serde_json::from_str(PRICES).expect("the invented prices");
    let reference = reference_of(REFERENCE);
    assert_eq!(
        (
            reference.tool.as_str(),
            reference.priced.as_str(),
            reference.digits
        ),
        ("0.0.1", "2030-01-01", 2)
    );
    assert_eq!(
        reference.totals,
        [("model-a".to_owned(), 70_000), ("model-b".to_owned(), 0)]
    );
    let hive = priced(&list, prices.clone());
    // The first request: 1,000 of input, 200 of output and 2,000 written for an hour are 3,000,
    // 3,000 and 12,000 micro-dollars. The second: 10 of input, 1,000 of output, 50,000 read, 300
    // written for five minutes and two searches are 30, 15,000, 15,000, 1,125 and 20,000. The
    // third: 3.703701 and 43.209845, rounded once to 47.
    let (by_model, whole) = &hive;
    assert_eq!(
        by_model["model-a"],
        Priced {
            requests: 2,
            money: 18_000 + 51_155,
            unpriced: 0
        }
    );
    assert_eq!(by_model["model-b"].money, 47);
    assert_eq!((whole.requests, whole.money), (3, 69_202));
    assert_eq!(within(&hive, &reference), Ok(()));
    // The bound: half a micro-dollar a request and half a cent. The two requests of `model-a`
    // may lie 5,001 micro-dollars from the tool's total, and no more.
    let off = |by: i64| Reference {
        totals: vec![
            ("model-a".to_owned(), 69_155_u64.saturating_add_signed(by)),
            ("model-b".to_owned(), 47),
        ],
        total: 69_202,
        ..reference_of(REFERENCE)
    };
    assert_eq!(within(&hive, &off(5_001)), Ok(()));
    assert_eq!(within(&hive, &off(-5_001)), Ok(()));
    assert!(within(&hive, &off(5_002)).is_err());
    assert!(within(&hive, &off(-5_002)).is_err());
    // Printed to the micro-dollar, the whole of three requests may lie two micro-dollars off.
    let exact = |total: u64| Reference {
        digits: 6,
        totals: vec![("model-a".to_owned(), 69_155), ("model-b".to_owned(), 47)],
        total,
        ..reference_of(REFERENCE)
    };
    assert_eq!(within(&hive, &exact(69_204)), Ok(()));
    assert!(within(&hive, &exact(69_205)).is_err());
    // A model that the tool did not name, or a request of no price, is refused.
    let missing = Reference {
        totals: vec![("model-a".to_owned(), 70_000)],
        ..reference_of(REFERENCE)
    };
    assert!(within(&hive, &missing).is_err());
    let unknown = TRANSCRIPT.replace("\"model-b\"", "\"model-c\"");
    let unpriced = priced(&usages(&unknown, &mut BTreeSet::new()), prices);
    assert_eq!(unpriced.1.unpriced, 1);
    assert!(within(&unpriced, &reference).is_err());
    // A request is taken once across the transcripts of a version.
    let mut seen = BTreeSet::new();
    assert_eq!(usages(TRANSCRIPT, &mut seen).len(), 3);
    assert_eq!(usages(TRANSCRIPT, &mut seen).len(), 0);
    // Each recorded version holds transcripts. Until they come, the folder holds none.
    assert!(
        versions()
            .iter()
            .all(|folder| !transcripts(folder).is_empty())
    );
    assert_eq!(micros("$1,234.5"), 1_234_500_000);
}
