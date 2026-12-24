//! A sample installation for the tests of the page, the loader and the drawing: the answers of
//! the API to every route of the first screen, as a table that a test asks through [`Table`].
//!
//! The installation has three nodes, three projects (`shop`, `shop/api` under it, `media`), three
//! accounts (two listed, one known by its fingerprint alone), two live runs, one run that ended
//! today and one that ended the day before. Every name is invented. The time of the answers is
//! [`AT`], Friday 4 January 2030 at 10:00 UTC.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::load::{Api, Asked, Loaded, Stale, load};
use hive_api::contract::query::ProjectSet;

/// The time of every answer.
pub const AT: &str = "2030-01-04T10:00:00.000Z";

/// The id of the sample with this number.
pub fn id(n: u16) -> String {
    format!("019af463-8f9b-7{n:03x}-8203-040506070809")
}

/// An id of the sample, read as its type.
pub fn id_of<T: core::str::FromStr>(n: u16) -> T {
    id(n)
        .parse()
        .unwrap_or_else(|_| panic!("the id {n} of the sample reads"))
}

/// The cursor of every answer.
const CURSOR: &str = "m1.ab.7";

/// A page of a list.
fn page(items: Vec<Value>) -> Value {
    json!({"cursor": CURSOR, "at": AT, "narrowed": null, "items": items, "next": null})
}

/// One thing.
fn one(item: Value) -> Value {
    json!({"cursor": CURSOR, "at": AT, "item": item})
}

/// No cost.
fn nothing() -> Value {
    json!({"money": 0, "unpriced": 0})
}

/// Tokens of the classes the sample uses.
fn tokens(input: u64, output: u64, read: u64) -> Value {
    json!({"input": input, "output": output, "cache_read": read, "cache_write": []})
}

/// A placement: chosen with its tier where one is given, else observed with this model.
fn placement(tier: Option<&str>, model: &str, node: u16, account: Option<Value>) -> Value {
    match tier {
        Some(tier) => json!({
            "kind": "chosen", "harness": "claude-code", "node": id(node), "workspace": id(990),
            "tier": tier, "model": model, "effort": null, "account": account,
            "reason": {"harness": {"kind": "default"}, "tier": {"kind": "role", "role": "developer"}, "downgraded_from": null, "account": {"kind": "priority"}, "node": {"kind": "fit"}, "workspace": {"kind": "made"}}
        }),
        None => json!({
            "kind": "observed", "harness": "claude-code", "node": id(node), "workspace": id(990),
            "model": model, "effort": null, "account": account
        }),
    }
}

/// A listed account, as a placement names it.
fn listed(account: u16) -> Value {
    json!({"kind": "listed", "account": id(account)})
}

/// The fingerprint of the account that nobody listed.
pub const PRINT: &str = "3f9a0c12b7e4d561";

/// A run of the sample.
#[allow(clippy::too_many_arguments, reason = "a row of the sample")]
fn run(
    number: u16,
    project: u16,
    path: &str,
    name: &str,
    started: &str,
    end: Option<(&str, &str)>,
    (duration, agent_time): (u64, u64),
    (money, unpriced): (u64, u64),
    needs_you: u32,
    tasks: Option<(u32, u32)>,
) -> Value {
    json!({
        "run": {
            "id": id(number), "project": id(project), "name": name, "trigger": "person",
            "parent": null, "step": null, "loop": null,
            "started_by": {"kind": "person", "person": id(900)}, "owner": id(900),
            "shape": null, "ticket": null, "started_at": started,
            "end": end.map(|(at, outcome)| json!({"at": at, "outcome": outcome})),
        },
        "project_path": path, "duration": duration, "agent_time": agent_time,
        "cost": {"money": money, "unpriced": unpriced}, "requests": 40, "agents": 6,
        "needs_you": needs_you,
        "tasks": tasks.map(|(done, of)| json!({"done": done, "of": of})),
    })
}

/// An agent of a run.
#[allow(clippy::too_many_arguments, reason = "a row of the sample")]
fn agent(
    number: u16,
    run: u16,
    parent: Option<u16>,
    name: &str,
    role: &str,
    own: bool,
    end: Option<&str>,
    current: Option<u16>,
    generations: u32,
    (total, money): (u64, u64),
) -> Value {
    json!({
        "agent": {
            "id": id(number), "run": id(run), "parent": parent.map(id), "step": null,
            "template": null, "name": name, "role": {"kind": "role", "role": role},
            "hosting": if own { "own_session" } else { "in_session" },
            "end": end.map(|outcome| json!({"at": "2030-01-04T09:00:00.000Z", "outcome": outcome})),
        },
        "project": id(911), "started_at": "2030-01-04T07:00:00.000Z",
        "current": current.map(id), "generations": generations,
        "time": {"total": total, "model": total / 4, "tools": total / 4, "waiting": total - total / 2},
        "cost": {"money": money, "unpriced": 0}, "requests": 12,
        "tokens": tokens(1200, 300, 5000), "tasks": null,
    })
}

/// A session of an agent.
#[allow(clippy::too_many_arguments, reason = "a row of the sample")]
fn session(
    number: u16,
    agent: u16,
    run: u16,
    generation: u32,
    placement: Value,
    state: &str,
    (since, idle_for): (&str, Option<&str>),
    cache: Option<(bool, &str)>,
    share: Option<u32>,
) -> Value {
    json!({
        "session": {
            "id": id(number), "agent": id(agent), "generation": generation, "rotation": null,
            "placement": placement, "harness_id": null, "started_at": since,
            "end": if state == "ended" {
                json!({"at": "2030-01-04T09:00:00.000Z", "cause": {"kind": "closed"}})
            } else {
                Value::Null
            },
        },
        "run": id(run), "project": id(911), "state": state, "since": since, "idle_for": idle_for,
        "cache": cache.map(|(warm, cold_at)| json!({
            "warm": warm, "lifetime": 3_600_000, "cold_at": cold_at, "cold_start": {"money": 60000, "unpriced": 0}
        })),
        "context": share.map(|share| json!({"tokens": 82000, "window": 200_000, "share": share})),
        "compactions": 0, "cost": nothing(), "requests": 3, "tokens": tokens(100, 10, 0),
    })
}

/// The session of the reviewer, which waits for the person.
fn reviewer_session() -> Value {
    session(
        953,
        944,
        930,
        1,
        placement(Some("deep"), "model-large", 903, Some(listed(921))),
        "waiting",
        ("2030-01-04T09:48:00.000Z", None),
        Some((true, "2030-01-04T10:09:00.000Z")),
        Some(620_000),
    )
}

/// The session of the coordinator of `export`, which finished its turn and waits for the person.
fn coordinator_session() -> Value {
    session(
        950,
        940,
        930,
        2,
        placement(Some("deep"), "model-large", 901, Some(listed(920))),
        "idle",
        ("2030-01-04T08:00:00.000Z", Some("person")),
        Some((true, "2030-01-04T10:38:00.000Z")),
        Some(410_000),
    )
}

/// The run `export` and its tree: a coordinator with four workers, one of them with a worker of
/// its own.
fn export() -> Value {
    run(
        930,
        911,
        "shop/api",
        "export",
        "2030-01-04T07:00:00.000Z",
        None,
        (10_800_000, 25_200_000),
        (18_400_000, 0),
        2,
        Some((4, 6)),
    )
}

/// The tree of `export`.
fn export_tree() -> Value {
    json!({
        "run": export(),
        "agents": [
            agent(940, 930, None, "coordinator", "coordinator", true, None, Some(950), 2, (10_800_000, 6_100_000)),
            agent(941, 930, Some(940), "developer-1", "developer", true, Some("done"), Some(951), 1, (2_820_000, 3_200_000)),
            agent(942, 930, Some(940), "developer-2", "developer", true, None, Some(952), 3, (9_060_000, 4_750_000)),
            agent(945, 930, Some(942), "reader", "researcher", false, None, None, 0, (600_000, 0)),
            agent(943, 930, Some(940), "researcher", "researcher", false, Some("done"), None, 0, (360_000, 350_000)),
            agent(944, 930, Some(940), "reviewer", "reviewer", true, None, Some(953), 1, (3_840_000, 4_000_000)),
        ],
        "sessions": [
            coordinator_session(),
            session(951, 941, 930, 1, placement(Some("standard"), "model-medium", 901, Some(listed(920))), "ended", ("2030-01-04T07:10:00.000Z", None), Some((false, "2030-01-04T09:00:00.000Z")), Some(300_000)),
            session(952, 942, 930, 3, placement(Some("standard"), "model-medium", 902, Some(listed(921))), "running", ("2030-01-04T07:29:00.000Z", None), None, None),
            reviewer_session(),
        ],
    })
}

/// The run `ep-9` and its tree: one agent, observed, idle for its workers.
fn ep9() -> Value {
    run(
        931,
        912,
        "media",
        "ep-9",
        "2030-01-04T09:30:00.000Z",
        None,
        (1_800_000, 1_800_000),
        (510_000, 1),
        0,
        None,
    )
}

/// The tree of `ep-9`.
fn ep9_tree() -> Value {
    json!({
        "run": ep9(),
        "agents": [
            agent(946, 931, None, "coordinator", "coordinator", true, None, Some(954), 1, (1_800_000, 510_000)),
        ],
        "sessions": [
            session(954, 946, 931, 1, placement(None, "local-draft-1", 901, Some(json!({"kind": "fingerprint", "fingerprint": PRINT}))), "idle", ("2030-01-04T09:30:00.000Z", Some("workers")), Some((true, "2030-01-04T10:25:00.000Z")), None),
        ],
    })
}

/// The run `nightly`, which ended today.
fn nightly() -> Value {
    run(
        932,
        910,
        "shop",
        "nightly",
        "2030-01-04T02:00:00.000Z",
        Some(("2030-01-04T02:04:00.000Z", "met")),
        (240_000, 240_000),
        (600_000, 0),
        0,
        None,
    )
}

/// The tree of `nightly`.
fn nightly_tree() -> Value {
    json!({
        "run": nightly(),
        "agents": [
            agent(947, 932, None, "importer", "importer", true, Some("done"), Some(955), 1, (240_000, 600_000)),
        ],
        "sessions": [
            session(955, 947, 932, 1, placement(Some("fast"), "model-small", 901, Some(listed(920))), "ended", ("2030-01-04T02:00:00.000Z", None), Some((false, "2030-01-04T03:04:00.000Z")), None),
        ],
    })
}

/// The run `old`, which ended the day before.
fn old() -> Value {
    run(
        933,
        910,
        "shop",
        "old",
        "2030-01-03T21:00:00.000Z",
        Some(("2030-01-03T22:00:00.000Z", "failed")),
        (3_600_000, 3_600_000),
        (1_000_000, 0),
        0,
        None,
    )
}

/// A limit of an account.
fn limit(
    account: Value,
    window: &str,
    used: u32,
    resets: &str,
    rate: Option<(u32, &str)>,
) -> Value {
    json!({
        "limit": {"account": account, "window": {"kind": window}, "used": used, "resets_at": resets},
        "read_at": "2030-01-04T09:55:00.000Z", "used_now": used,
        "burn_per_hour": rate.map(|(rate, _)| rate),
        "used_up_at": rate.map(|(_, at)| at),
    })
}

/// A listed account.
fn account(number: u16, name: &str, order: u32, limits: Vec<Value>, today: u64) -> Value {
    json!({
        "reference": listed(number),
        "account": {"id": id(number), "name": name, "provider": "anthropic", "kind": "subscription", "fingerprint": null, "tags": []},
        "order": order, "limits": limits, "live_sessions": 2,
        "today": {"money": today, "unpriced": 0}, "narrowed_today": null,
    })
}

/// The accounts: `a` with room, `b` nearly used up, and one known by its fingerprint alone.
fn accounts() -> Vec<Value> {
    vec![
        account(
            920,
            "a",
            1,
            vec![
                limit(
                    listed(920),
                    "five_hour",
                    460_000,
                    "2030-01-04T13:00:00.000Z",
                    None,
                ),
                limit(
                    listed(920),
                    "weekly",
                    700_000,
                    "2030-01-07T09:00:00.000Z",
                    None,
                ),
            ],
            9_000_000,
        ),
        account(
            921,
            "b",
            2,
            vec![
                limit(
                    listed(921),
                    "five_hour",
                    960_000,
                    "2030-01-04T12:00:00.000Z",
                    Some((100_000, "2030-01-04T10:24:00.000Z")),
                ),
                limit(
                    listed(921),
                    "weekly",
                    780_000,
                    "2030-01-07T09:00:00.000Z",
                    Some((10_000, "2030-01-05T08:00:00.000Z")),
                ),
            ],
            9_920_000,
        ),
        json!({
            "reference": {"kind": "fingerprint", "fingerprint": PRINT}, "account": null,
            "order": null, "limits": [], "live_sessions": 1,
            "today": nothing(), "narrowed_today": null,
        }),
    ]
}

/// A row of today's cost by tier.
fn tier_row(tier: Option<&str>, money: u64, unpriced: u64) -> Value {
    json!({
        "key": [{"by": "tier", "tier": tier}],
        "amounts": {
            "cost": {"money": money, "unpriced": unpriced}, "requests": 10,
            "tokens": tokens(0, 0, 0), "cold_starts": 0, "cold_start_cost": nothing(),
        },
    })
}

/// Today's cost by tier.
fn today() -> Value {
    json!({
        "cursor": CURSOR, "at": AT, "narrowed": null, "zone": "UTC", "by": ["tier"],
        "rows": [
            tier_row(Some("deep"), 12_000_000, 0),
            tier_row(Some("standard"), 5_000_000, 0),
            tier_row(None, 1_920_000, 1),
        ],
        "total": {
            "cost": {"money": 18_920_000, "unpriced": 1}, "requests": 30,
            "tokens": {"input": 1000, "output": 500, "cache_read": 97_000, "cache_write": [{"lifetime": 3_600_000, "tokens": 2000}]},
            "cold_starts": 4, "cold_start_cost": {"money": 11_000_000, "unpriced": 0},
        },
    })
}

/// A node.
fn node(number: u16, name: Option<&str>, home: bool, online: bool) -> Value {
    json!({
        "node": id(number), "name": name, "home": home,
        "state": if online { "online" } else { "offline" },
        "seen_at": AT, "live_sessions": 1, "narrowed_sessions": null, "harnesses": [],
    })
}

/// A project.
fn project(number: u16, name: &str, parent: Option<u16>, path: &str) -> Value {
    json!({
        "project": {"id": id(number), "name": name, "parent": parent.map(id), "sealed": false},
        "path": path,
    })
}

/// The answers of the sample, by the start of their target, each with its body.
pub fn answers() -> BTreeMap<String, Value> {
    let mut answers = BTreeMap::new();
    let mut put = |target: String, body: Value| {
        answers.insert(target, body);
    };
    put(
        "/v1/installation".to_owned(),
        json!({
            "api": {"major": 1, "revision": hive_api::contract::REVISION}, "build": "0.0.0", "node": id(901),
            "person": id(900), "zone": "UTC", "serves": [], "reserved": [],
        }),
    );
    put(
        "/v1/nodes".to_owned(),
        page(vec![
            node(901, Some("laptop"), true, true),
            node(902, Some("w2"), false, true),
            node(903, None, false, false),
        ]),
    );
    put(
        "/v1/projects".to_owned(),
        page(vec![
            project(912, "media", None, "media"),
            project(910, "shop", None, "shop"),
            project(911, "api", Some(910), "shop/api"),
        ]),
    );
    put(
        "/v1/sessions?needs_you=true".to_owned(),
        page(vec![reviewer_session(), coordinator_session()]),
    );
    put(
        "/v1/runs?ended=false".to_owned(),
        page(vec![export(), ep9()]),
    );
    put(
        "/v1/runs?ended=true".to_owned(),
        page(vec![nightly(), old()]),
    );
    put(format!("/v1/runs/{}/tree", id(930)), one(export_tree()));
    put(format!("/v1/runs/{}/tree", id(931)), one(ep9_tree()));
    put(format!("/v1/runs/{}/tree", id(932)), one(nightly_tree()));
    put("/v1/accounts".to_owned(), page(accounts()));
    put("/v1/cost".to_owned(), today());
    put(
        format!("/v1/agents/{}/uses", id(944)),
        one(json!({"tools": [
            {"tool": "Read", "class": "read", "calls": 14, "failures": 0, "time": 60_000},
            {"tool": "Bash", "class": "execute", "calls": 3, "failures": 1, "time": 180_000},
        ]})),
    );
    answers
}

/// An API that answers from a table, and keeps the targets that it was asked in their order.
pub struct Table {
    /// The answers, by the start of their target.
    pub answers: BTreeMap<String, Value>,
    /// What was asked.
    pub asked: Vec<String>,
}

/// The targets of the lists, with the accounts and today that come with them.
pub const LISTS: [&str; 7] = [
    "/v1/nodes",
    "/v1/projects",
    "/v1/sessions?needs_you=true",
    "/v1/runs?ended=false",
    "/v1/runs?ended=true",
    "/v1/accounts",
    "/v1/cost",
];

impl Table {
    /// The table of the sample.
    pub fn new() -> Self {
        Self {
            answers: answers(),
            asked: Vec::new(),
        }
    }

    /// Makes the answers to these targets at another time, of another cursor.
    pub fn answered_at(&mut self, targets: &[&str], at: &str, cursor: &str) {
        for target in targets {
            let answer = self
                .answers
                .get_mut(*target)
                .unwrap_or_else(|| panic!("the sample answers {target}"));
            answer["at"] = json!(at);
            answer["cursor"] = json!(cursor);
        }
    }
}

/// The value of the parameter `name` in a target, where it names one.
fn param<'a>(target: &'a str, name: &str) -> Option<&'a str> {
    let (_, query) = target.split_once('?')?;
    query.split('&').find_map(|pair| {
        pair.split_once('=')
            .filter(|(key, _)| *key == name)
            .map(|(_, value)| value)
    })
}

impl Api for Table {
    /// The answer whose target the asked one starts with, the longest. Of a list of runs asked with
    /// `ended_since`, it gives the runs that ended at that time or after it, and of a list asked with
    /// `limit`, no more items than that, with a cursor where it left some out, as the API does.
    fn get(&mut self, target: &str) -> Result<Vec<u8>, Asked> {
        self.asked.push(target.to_owned());
        let path = target.split("&project=").next().unwrap_or(target);
        let path = path.split("?project=").next().unwrap_or(path);
        let found = self
            .answers
            .iter()
            .filter(|(start, _)| path.starts_with(start.as_str()))
            .max_by_key(|(start, _)| start.len())
            .map(|(_, body)| body);
        let found = found.map(|body| {
            let mut body = body.clone();
            let since = param(target, "ended_since").filter(|_| target.starts_with("/v1/runs?"));
            let limit = param(target, "limit").and_then(|limit| limit.parse::<usize>().ok());
            let mut cut = false;
            if let Some(items) = body["items"].as_array_mut() {
                if let Some(since) = since {
                    // Times of one form compare as their texts do.
                    items.retain(|item| {
                        item["run"]["end"]["at"]
                            .as_str()
                            .is_some_and(|at| at >= since)
                    });
                }
                if let Some(limit) = limit.filter(|limit| items.len() > *limit) {
                    items.truncate(limit);
                    cut = true;
                }
            }
            if cut && body["next"].is_null() {
                body["next"] = json!("p2");
            }
            body
        });
        match found {
            Some(body) => Ok(body.to_string().into_bytes()),
            None => Err(Asked::Refused {
                status: 404,
                title: format!("the sample has no answer to {target}"),
            }),
        }
    }
}

/// What a first load of the sample gives.
pub fn loaded() -> Loaded {
    load(
        &mut Table::new(),
        &ProjectSet::default(),
        &Stale::all(),
        None,
    )
    .unwrap_or_else(|why| panic!("the sample loads: {why:?}"))
}

/// An agent of the run `export` with this number, under this parent, as `runs.tree` gives it.
pub fn agent_view(number: u16, parent: Option<u16>) -> hive_api::contract::views::AgentView {
    let value = agent(
        number,
        930,
        parent,
        &format!("agent-{number}"),
        "developer",
        true,
        None,
        None,
        0,
        (0, 0),
    );
    serde_json::from_value(value).unwrap_or_else(|why| panic!("the agent {number} reads: {why}"))
}
