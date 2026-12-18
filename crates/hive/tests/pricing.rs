//! Pricing against a reference: the recorded requests of three versions of the harness, read by the
//! importer, are priced to the totals that a reference usage tool gives, within rounding. The
//! fixtures are those of block B10, under `crates/hive-store/fixtures/pricing/`, and the totals
//! are held as its test holds them.
//!
//! Each folder under `fixtures/pricing` of `hive-store` holds one version, named
//! `<harness>-<version>`: its transcripts, each a `transcript.jsonl` at any depth of the folder,
//! `reference.json`, the totals that the tool printed for them, and `prices.json`, the rows of
//! those prices. The test reads every transcript through `ClaudeCode::observe` as the import of
//! the daemon reads it, appends what it writes to a store in memory, where an event of an id that
//! the store holds is kept out as in the daemon's, and prices the requests through the projection
//! of cost. The importer skips no line, the requests priced are the requests that the transcripts
//! hold ([`requests_in`]), no request may be unpriced, and each total, of a model and of the whole,
//! lies within half a micro-dollar a request, and half of the last digit that the tool printed, of
//! the tool's.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use hive_adapter::{Adapter, Cx, Input, Known, Skipped, Tree};
use hive_claude::adapter::ClaudeCode;
use hive_core::clock::{Draw, SeededEntropy, SimulatedClock};
use hive_core::cost::PriceTable;
use hive_core::event::Source;
use hive_core::id::{ExternalId, NodeId, RANDOM_BYTES, SessionId};
use hive_core::spine::EndCause;
use hive_core::time::Timestamp;
use hive_store::contract::{MemoryStore, Store, StoreId, Writer, rebuild};
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::day::Zone;
use serde_json::Value;

/// The totals that the reference tool printed for one version.
#[derive(Debug)]
struct Reference {
    /// The tool's version, as it printed it.
    tool: String,
    /// The date of the prices it used.
    priced: String,
    /// The totals, by model as the transcript names it, in micro-dollars.
    totals: Vec<(String, u64)>,
    /// The total of every model, in micro-dollars.
    total: u64,
    /// The places after the point that the tool printed.
    digits: u32,
}

/// What Hive priced of one model, or of the whole.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Priced {
    /// The requests.
    requests: u64,
    /// The micro-dollars of those whose cost is known.
    money: u128,
    /// Those whose cost is unknown.
    unpriced: u64,
}

/// The folder of the recorded versions, B10's.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("hive-store")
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

/// The time of the import: 2030-01-01T00:00:00Z.
fn start() -> Timestamp {
    Timestamp::from_unix_millis(1_893_456_000_000).expect("a time")
}

/// Hive launched no session of the transcripts, ended none and holds the start of none.
struct Nothing;

impl Known for Nothing {
    fn session(&self, _: &ExternalId) -> Option<Tree> {
        None
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, _: SessionId) -> bool {
        false
    }
}

/// The texts of the events that the importer writes of the transcripts, each read whole, in their
/// order, with what it skipped.
fn imported(transcripts: &[Vec<u8>]) -> (Vec<String>, Vec<Skipped>) {
    let clock = SimulatedClock::new(start());
    let entropy = SeededEntropy::new(13);
    let node = NodeId::new(start(), [1; RANDOM_BYTES]);
    let cx = Cx::new(node, &clock, &entropy, &Nothing);
    let adapter = ClaudeCode::observing();
    let source = Source::TranscriptImport;
    let (mut texts, mut skipped) = (Vec::new(), Vec::new());
    for transcript in transcripts {
        let observed = adapter
            .observe(Input::new(&source, transcript), &cx)
            .expect("the importer reads a transcript");
        texts.extend(
            observed
                .events
                .iter()
                .map(|event| serde_json::to_string(event).expect("an event is written as JSON")),
        );
        skipped.extend(observed.skipped);
    }
    (texts, skipped)
}

/// The requests of the transcripts priced through the projection of cost, by model, and the whole.
/// The events are appended to a store in memory in one batch, which keeps out an event of an id
/// that it holds, as the daemon's store does. A request whose model this build does not read is
/// grouped under the model `""`, which no reference names, so that it fails the comparison.
fn priced(transcripts: &[Vec<u8>], prices: PriceTable) -> (BTreeMap<String, Priced>, Priced) {
    let (texts, _) = imported(transcripts);
    let mut store = MemoryStore::new(StoreId::new(Draw::given(
        Timestamp::from_unix_millis(0).expect("a time"),
        [7; RANDOM_BYTES],
    )));
    store.append(texts).expect("the store in memory appends");
    let mut cost = Cost::new(prices, Zone::utc());
    rebuild(&mut cost, &store.reader()).expect("the store in memory reads");
    let mut by_model: BTreeMap<String, Priced> = BTreeMap::new();
    let mut whole = Priced::default();
    for (_, chain) in cost.chains() {
        for request in chain.requests.values() {
            let model = request
                .model
                .as_ref()
                .map(|model| model.as_str().to_owned())
                .unwrap_or_default();
            for sum in [by_model.entry(model).or_default(), &mut whole] {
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

/// The requests that the transcripts hold, counted from their lines with no importer: each request
/// of a session once, of an `assistant` line of the session's own, not a fork's copy of a line of
/// the session that it came from, whose usage counts a token. A count that is absent or null is
/// none.
fn requests_in(transcripts: &[Vec<u8>]) -> u64 {
    let mut requests = std::collections::BTreeSet::new();
    for transcript in transcripts {
        for line in transcript.split(|&byte| byte == b'\n') {
            let Ok(line) = serde_json::from_slice::<Value>(line) else {
                continue;
            };
            let session = line["sessionId"].as_str();
            let own = line["requestSessionId"]
                .as_str()
                .is_none_or(|request| Some(request) == session);
            let usage = &line["message"]["usage"];
            let tokens: u64 = [
                "input_tokens",
                "output_tokens",
                "cache_creation_input_tokens",
                "cache_read_input_tokens",
            ]
            .iter()
            .filter_map(|key| usage[key].as_u64())
            .sum();
            if let (Some("assistant"), Some(session), Some(request), true, true) = (
                line["type"].as_str(),
                session,
                line["requestId"].as_str(),
                own,
                tokens > 0,
            ) {
                requests.insert((session.to_owned(), request.to_owned()));
            }
        }
    }
    requests.len() as u64
}

/// The bytes of the transcripts of one recorded version.
fn read(folder: &Path) -> Vec<Vec<u8>> {
    transcripts(folder)
        .iter()
        .map(|path| std::fs::read(path).unwrap_or_else(|why| panic!("{}: {why}", path.display())))
        .collect()
}

#[test]
#[ignore = "its fixtures, sessions of three versions of the harness and the totals of the reference tool, come in a later change of B10"]
fn the_recorded_requests_of_three_versions_are_priced_to_the_totals_of_the_reference() {
    let folders = versions();
    assert_eq!(
        folders.len(),
        3,
        "three recorded versions under {}",
        root().display()
    );
    for folder in folders {
        let transcripts = read(&folder);
        assert!(
            !transcripts.is_empty(),
            "{} holds transcripts",
            folder.display()
        );
        let (reference, prices) = reference(&folder);
        let (_, skipped) = imported(&transcripts);
        assert_eq!(
            skipped,
            [],
            "{}: the importer skips no line",
            folder.display()
        );
        let hive = priced(&transcripts, prices);
        assert!(hive.1.requests > 0, "{} holds requests", folder.display());
        assert_eq!(
            hive.1.requests,
            requests_in(&transcripts),
            "{}: every request of the transcripts is priced",
            folder.display()
        );
        if let Err(why) = within(&hive, &reference) {
            let (_, skipped) = imported(&transcripts);
            panic!(
                "{}, against the tool {} with the prices of {}: {why}. The importer skipped {skipped:?}",
                folder.display(),
                reference.tool,
                reference.priced
            );
        }
    }
}

/// An invented transcript of one session, written here, with the requests of B10's invented list:
/// lines of no answer, an answer written twice for two parts of it, a write to the cache split by
/// lifetime and one that is not, a web search, an answer of no token, a count that is null, as the
/// API documents a count that it does not give, and a line that ends with a carriage return.
const TRANSCRIPT: &str = concat!(
    r#"{"type":"user","promptId":"p-1","message":{"role":"user","content":"a question"},"sessionId":"s-1","cwd":"/work","version":"2.1.332","timestamp":"2030-01-07T08:00:00.000Z"}"#,
    "\n",
    r#"{"type":"assistant","requestId":"req_1","message":{"model":"model-a","id":"msg_1","content":[{"type":"text","text":"an answer"}],"usage":{"input_tokens":1000,"output_tokens":200,"cache_creation_input_tokens":2000,"cache_read_input_tokens":0,"cache_creation":{"ephemeral_5m_input_tokens":0,"ephemeral_1h_input_tokens":2000},"service_tier":"standard","speed":"standard"}},"sessionId":"s-1","version":"2.1.332","timestamp":"2030-01-07T08:00:01.000Z"}"#,
    "\n",
    r#"{"type":"assistant","requestId":"req_1","message":{"model":"model-a","id":"msg_1","content":[{"type":"text","text":"more of it"}],"usage":{"input_tokens":1000,"output_tokens":200,"cache_creation_input_tokens":2000,"cache_read_input_tokens":0,"cache_creation":{"ephemeral_5m_input_tokens":0,"ephemeral_1h_input_tokens":2000},"service_tier":"standard","speed":"standard"}},"sessionId":"s-1","version":"2.1.332","timestamp":"2030-01-07T08:00:01.500Z"}"#,
    "\n",
    r#"{"type":"assistant","requestId":"req_2","message":{"model":"model-a","id":"msg_2","usage":{"input_tokens":10,"output_tokens":1000,"cache_creation_input_tokens":300,"cache_read_input_tokens":50000,"server_tool_use":{"web_search_requests":2,"web_fetch_requests":0},"service_tier":"standard"}},"sessionId":"s-1","version":"2.1.332","timestamp":"2030-01-07T08:01:00.000Z"}"#,
    "\r\n",
    r#"{"type":"assistant","requestId":"req_3","message":{"model":"model-b","id":"msg_3","usage":{"input_tokens":3,"output_tokens":7,"cache_creation_input_tokens":0,"cache_read_input_tokens":null}},"sessionId":"s-1","version":"2.1.332","timestamp":"2030-01-07T08:02:00.000Z"}"#,
    "\n",
    r#"{"type":"assistant","requestId":"req_4","message":{"model":"a-note","id":"msg_4","usage":{"input_tokens":0,"output_tokens":0}},"sessionId":"s-1","version":"2.1.332","timestamp":"2030-01-07T08:03:00.000Z"}"#,
    "\n",
);

/// The invented prices of B10's test: `model-a` at three dollars a million of input, `model-b` at
/// prices that leave a fraction of a micro-dollar, a web search at a cent, and the standard
/// settings neutral.
const PRICES: &str = r#"{"as_of":"2030-01-01T00:00:00.000Z","neutral":[{"name":"service_tier","setting":"standard"},{"name":"speed","setting":"standard"}],"tokens":[
{"model":"model-a","class":{"kind":"input"},"conditions":[],"prompt_above":null,"from":"2030-01-01T00:00:00.000Z","per_million":3000000},
{"model":"model-a","class":{"kind":"output"},"conditions":[],"prompt_above":null,"from":"2030-01-01T00:00:00.000Z","per_million":15000000},
{"model":"model-a","class":{"kind":"cache_read"},"conditions":[],"prompt_above":null,"from":"2030-01-01T00:00:00.000Z","per_million":300000},
{"model":"model-a","class":{"kind":"cache_write","lifetime":300000},"conditions":[],"prompt_above":null,"from":"2030-01-01T00:00:00.000Z","per_million":3750000},
{"model":"model-a","class":{"kind":"cache_write","lifetime":3600000},"conditions":[],"prompt_above":null,"from":"2030-01-01T00:00:00.000Z","per_million":6000000},
{"model":"model-b","class":{"kind":"input"},"conditions":[],"prompt_above":null,"from":"2030-01-01T00:00:00.000Z","per_million":1234567},
{"model":"model-b","class":{"kind":"output"},"conditions":[],"prompt_above":null,"from":"2030-01-01T00:00:00.000Z","per_million":6172835}
],"uses":[{"unit":"web_search_requests","from":"2030-01-01T00:00:00.000Z","per_million":10000000000}]}"#;

/// The invented totals of B10's test, as a tool prints them to the cent.
const REFERENCE: &str = r#"{"tool":"0.0.1","priced":"2030-01-01","digits":2,"totals":{"model-a":"$0.07","model-b":"0.00"},"total":"$0.07"}"#;

/// The importer, the store and the projection of cost, on an invented transcript and invented
/// totals written here, so that the test runs in every check until the recorded versions come.
#[test]
fn an_invented_transcript_is_priced_by_way_of_the_importer_to_its_invented_totals() {
    let prices: PriceTable = serde_json::from_str(PRICES).expect("the invented prices");
    let reference = reference_of(REFERENCE);
    let transcript = TRANSCRIPT.as_bytes().to_vec();
    let (_, skipped) = imported(std::slice::from_ref(&transcript));
    assert_eq!(skipped, []);
    let hive = priced(std::slice::from_ref(&transcript), prices.clone());
    assert_eq!(
        hive.1.requests,
        requests_in(std::slice::from_ref(&transcript))
    );
    // The totals of B10's reader of the same requests: the first request 18,000 micro-dollars,
    // the second 51,155, and the third 3.703701 and 43.209845 rounded once to 47.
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
    // A transcript read twice, or found twice under a version, writes each request once.
    let twice = priced(&[transcript.clone(), transcript.clone()], prices.clone());
    assert_eq!(twice, hive);
    // A model of no price is refused.
    let unknown = TRANSCRIPT.replace("\"model-b\"", "\"model-c\"");
    let unpriced = priced(&[unknown.into_bytes()], prices);
    assert_eq!(unpriced.1.unpriced, 1);
    assert!(within(&unpriced, &reference).is_err());
    // The bound of B10's test: half a micro-dollar a request and half a cent.
    let off = |by: i64| Reference {
        totals: vec![
            ("model-a".to_owned(), 69_155_u64.saturating_add_signed(by)),
            ("model-b".to_owned(), 47),
        ],
        total: 69_202,
        ..reference_of(REFERENCE)
    };
    assert_eq!(within(&hive, &off(5_001)), Ok(()));
    assert!(within(&hive, &off(-5_002)).is_err());
    assert_eq!(
        (reference.tool.as_str(), reference.priced.as_str()),
        ("0.0.1", "2030-01-01")
    );
    assert_eq!(micros("$1,234.5"), 1_234_500_000);
    // Each recorded version holds transcripts. Until they come, the folder holds none.
    assert!(
        versions()
            .iter()
            .all(|folder| !transcripts(folder).is_empty())
    );
}

/// D32 of block B13. A use whose count the harness gave as null, as `"web_search_requests":null`,
/// is a use that nobody counted: the request that names it, read by way of the importer, has an
/// unknown cost, never the cost of its tokens without the fee of the use, and is read, never
/// missed.
#[test]
fn a_use_of_a_null_count_leaves_the_cost_of_its_request_unknown() {
    let prices: PriceTable = serde_json::from_str(PRICES).expect("the invented prices");
    let uncounted = TRANSCRIPT.replacen(
        r#""web_search_requests":2"#,
        r#""web_search_requests":null"#,
        1,
    );
    assert_ne!(uncounted, TRANSCRIPT);
    let transcript = uncounted.into_bytes();
    let (_, skipped) = imported(std::slice::from_ref(&transcript));
    assert_eq!(skipped, []);
    let (by_model, whole) = priced(std::slice::from_ref(&transcript), prices);
    assert_eq!(whole.requests, 3, "the request is read, never missed");
    assert_eq!(
        by_model["model-a"],
        Priced {
            requests: 2,
            money: 18_000,
            unpriced: 1
        },
        "the second request, of the search that nobody counted, has an unknown cost"
    );
}
