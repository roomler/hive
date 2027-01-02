//! A daemon of a unit test: it answers each target with the answer given for the longest start of
//! it, and records what was asked. [`ran`] runs a look of the table against it, as the dispatcher
//! does once it found the daemon.

use std::cell::RefCell;
use std::io;
use std::path::Path;

use serde_json::{Value, json};

use super::Look;
use crate::cli::client::{Answered, Api};
use crate::cli::code::Code;
use crate::cli::out::{Out, Style};
use crate::cli::words::{Asked, Call, Run, engine};

/// The node of the fake's installation.
pub const NODE: &str = "019af463-8f9b-7001-8203-040506070809";

/// The person of the fake's installation.
pub const PERSON: &str = "019af463-8f9b-7002-8203-040506070809";

/// The time of the fake's answers.
pub const AT: &str = "2030-01-07T08:00:00.000Z";

/// A daemon of a test.
pub struct Fake {
    answers: Vec<(String, u16, Value)>,
    asked: RefCell<Vec<String>>,
}

impl Fake {
    /// A daemon of this revision in the zone `UTC`, which answers every list empty.
    pub fn new() -> Self {
        Self {
            answers: Vec::new(),
            asked: RefCell::new(Vec::new()),
        }
        .with("/v1/installation", installation("UTC"))
        .with("/v1/nodes", page(json!([])))
        .with("/v1/projects", page(json!([])))
        .with("/v1/sessions", page(json!([])))
        .with("/v1/inbox", page(json!([])))
        .with("/v1/runs", page(json!([])))
        .with("/v1/agents", page(json!([])))
        .with("/v1/accounts", page(json!([])))
        .with("/v1/cost", cost(json!([]), json!([]), amounts(0, 0)))
    }

    /// Answers every target that starts with `start` with `answer`, where no longer start given
    /// names it.
    pub fn with(self, start: &str, answer: Value) -> Self {
        self.answering(start, 200, answer)
    }

    /// Refuses every target that starts with `start` with `status` and the problem `error`.
    pub fn refusing(self, start: &str, status: u16, error: &str) -> Self {
        let problem = json!({"error": error, "message": "refused by the test", "parameter": null, "cursor": null});
        self.answering(start, status, problem)
    }

    /// Answers every request to a target that starts with `start` with `status` and `answer`, as `202` to a command
    /// that the daemon took.
    pub fn answering(mut self, start: &str, status: u16, answer: Value) -> Self {
        self.answers.retain(|(given, ..)| given != start);
        self.answers.push((start.to_owned(), status, answer));
        self
    }

    /// The status and the body of its answer to `target`, or `None` where the test gave none.
    pub fn answer(&self, target: &str) -> Option<(u16, Vec<u8>)> {
        let given = self.answers.iter();
        given
            .filter(|(start, ..)| target.starts_with(start.as_str()))
            .max_by_key(|(start, ..)| start.len())
            .map(|(_, status, answer)| (*status, answer.to_string().into_bytes()))
    }

    /// What was asked, in its order.
    pub fn asked(&self) -> Vec<String> {
        self.asked.borrow().clone()
    }
}

impl Default for Fake {
    fn default() -> Self {
        Self::new()
    }
}

impl Api for Fake {
    fn get(&self, target: &str) -> io::Result<Answered> {
        self.asked.borrow_mut().push(target.to_owned());
        let (status, body) = self
            .answer(target)
            .ok_or_else(|| io::Error::other(format!("the test gave no answer for {target}")))?;
        Ok(Answered { status, body })
    }
}

/// An installation of this build in the zone `zone`, which serves every resource that is not
/// reserved.
pub fn installation(zone: &str) -> Value {
    use hive_api::contract::resource::Resource;

    let serves: Vec<Resource> = Resource::ALL
        .into_iter()
        .filter(|resource| !resource.reserved())
        .collect();
    json!({
        "api": {"major": hive_api::contract::MAJOR, "revision": hive_api::contract::REVISION},
        "build": "0.1.0",
        "node": NODE,
        "person": PERSON,
        "zone": zone,
        "serves": serves,
        "reserved": [],
    })
}

/// A page of `items` at [`AT`].
pub fn page(items: Value) -> Value {
    page_at(items, AT)
}

/// A page of `items` at `at`.
pub fn page_at(items: Value, at: &str) -> Value {
    json!({"cursor": "store.1", "at": at, "narrowed": null, "items": items, "next": null})
}

/// One thing at [`AT`].
pub fn one(item: Value) -> Value {
    json!({"cursor": "store.1", "at": AT, "item": item})
}

/// The amounts of a row of cost: `micros` of money and `unpriced` requests of unknown cost.
pub fn amounts(micros: u64, unpriced: u64) -> Value {
    json!({
        "cost": {"money": micros, "unpriced": unpriced},
        "requests": 3,
        "tokens": {"input": 10, "output": 5, "cache_read": 30, "cache_write": []},
        "cold_starts": 1,
        "cold_start_cost": {"money": micros / 2, "unpriced": 0},
    })
}

/// A table of cost by `by`, with its rows and its total, at [`AT`].
pub fn cost(by: Value, rows: Value, total: Value) -> Value {
    json!({
        "cursor": "store.1",
        "at": AT,
        "narrowed": null,
        "zone": "UTC",
        "by": by,
        "rows": rows,
        "total": total,
    })
}

/// Runs the look of `words` against `fake`, as the dispatcher does once it found the daemon: the
/// look opened, then the command. Its code, and what it wrote on its standard output and its
/// standard error.
pub fn ran(fake: &Fake, words: &[&str]) -> (Code, String, String) {
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let code = {
        let Ok(Asked::Run(command, parsed)) = engine::read(crate::cli::COMMANDS, words) else {
            panic!("hive {} is a command line of a look", words.join(" "));
        };
        let Run::Parsed(run) = command.run else {
            panic!("hive {} reads its words through the table", command.name);
        };
        let mut out = Out::new(&mut output, Style::PLAIN);
        let mut call = Call {
            home: Path::new("home"),
            parsed: &parsed,
            look: None,
            out: &mut out,
            errors: &mut errors,
            input: &mut io::empty(),
        };
        match Look::open(fake, parsed.one("--project")) {
            Ok(look) => {
                call.look = Some(&look);
                run(&mut call)
            }
            Err(fault) => call.fault(&fault),
        }
    };
    (
        code,
        String::from_utf8_lossy(&output).into_owned(),
        String::from_utf8_lossy(&errors).into_owned(),
    )
}

/// An id of a test, `n` in its middle.
pub fn id<T: core::str::FromStr>(n: u16) -> T {
    format!("019af463-8f9b-7{n:03x}-8203-040506070809")
        .parse()
        .unwrap_or_else(|_| panic!("the id {n} reads"))
}

/// A run of the project `path`, named `name`, as a list of runs gives it: its id is `n`, it took
/// `minutes`, it cost `micros` with `unpriced` requests of unknown cost, it has `agents` agents,
/// `needs_you` of them need the person, and it ended with `outcome` or goes on.
#[allow(clippy::too_many_arguments)]
pub fn run_view(
    n: u16,
    name: &str,
    path: &str,
    minutes: u64,
    (micros, unpriced): (u64, u64),
    agents: u32,
    needs_you: u32,
    outcome: Option<hive_core::spine::RunOutcome>,
) -> Value {
    use hive_api::contract::views::{CostSum, RunView};
    use hive_core::actor::Actor;
    use hive_core::cost::{Count, Money};
    use hive_core::spine::{Run, RunEnd, RunFields, Shape, Trigger};
    use hive_core::time::{Duration, Timestamp};

    let at: Timestamp = AT.parse().expect("a time");
    let person = id(900);
    let view = RunView {
        run: Run::new(RunFields {
            id: id(n),
            project: id(901),
            name: name.parse().expect("a name"),
            trigger: Trigger::Person,
            parent: None,
            step: None,
            r#loop: None,
            started_by: Actor::Person { person },
            owner: person,
            shape: Some(Shape::OneAgent {}),
            ticket: None,
            started_at: at,
            end: outcome.map(|outcome| RunEnd { at, outcome }),
        })
        .expect("a run"),
        project_path: path.to_owned(),
        duration: Duration::from_millis(minutes * 60 * 1000).expect("a span"),
        agent_time: Duration::ZERO,
        cost: CostSum {
            money: Money::from_micros(micros).expect("a sum"),
            unpriced: Count::new(unpriced).expect("a count"),
        },
        requests: Count::ZERO,
        agents,
        needs_you,
        tasks: None,
        quiet_since: None,
        closes_at: None,
    };
    serde_json::to_value(view).expect("a run reads as JSON")
}

/// The time `minutes` after [`AT`], as the API writes it.
pub fn after(minutes: i64) -> String {
    let at: hive_core::time::Timestamp = AT.parse().expect("a time");
    hive_core::time::Timestamp::from_unix_millis(at.unix_millis() + minutes * 60 * 1000)
        .expect("a time of the test")
        .to_string()
}

/// A reading of the window `window` (`five_hour` or `weekly`) of the account `n`, as the list of
/// accounts gives it: used `percent` now, resetting `resets_in` minutes after [`AT`], burning
/// `burn` percent an hour, and used up `used_up_in` minutes after [`AT`].
pub fn limit(
    n: u16,
    window: &str,
    percent: u32,
    resets_in: Option<i64>,
    burn: Option<u32>,
    used_up_in: Option<i64>,
) -> Value {
    let parts = |percent: u32| percent * 100 * 100;
    json!({
        "limit": {
            "account": {"kind": "listed", "account": id::<hive_core::id::AccountId>(n)},
            "window": {"kind": window},
            "used": parts(percent),
            "resets_at": resets_in.map(after),
        },
        "read_at": AT,
        "used_now": parts(percent),
        "burn_per_hour": burn.map(parts),
        "used_up_at": used_up_in.map(after),
    })
}

/// An account as the list gives it: listed as `n` with `name` and `order`, or known by the
/// fingerprint `3f9a0c12b7e4d561` alone where it has no name, with its `limits`.
pub fn account(n: u16, name: Option<&str>, order: Option<u32>, limits: Value) -> Value {
    let account = id::<hive_core::id::AccountId>(n);
    let (reference, listed) = match name {
        Some(name) => (
            json!({"kind": "listed", "account": account}),
            json!({
                "id": account,
                "name": name,
                "kind": "subscription",
                "provider": "anthropic",
                "fingerprint": null,
                "tags": [],
            }),
        ),
        None => (
            json!({"kind": "fingerprint", "fingerprint": "3f9a0c12b7e4d561"}),
            Value::Null,
        ),
    };
    json!({
        "reference": reference,
        "account": listed,
        "order": order,
        "limits": limits,
        "live_sessions": 2,
        "today": {"money": 1_840_000, "unpriced": 0},
        "narrowed_today": null,
    })
}

/// A node `n` named `name`, or with no name.
pub fn node(n: u16, name: Option<&str>) -> Value {
    json!({
        "node": id::<hive_core::id::NodeId>(n),
        "name": name,
        "home": n == 902,
        "state": "online",
        "seen_at": AT,
        "live_sessions": 1,
        "narrowed_sessions": null,
        "harnesses": [],
    })
}

/// A project `n` at `path`, with no parent.
pub fn project(n: u16, path: &str) -> Value {
    json!({
        "project": {"id": id::<hive_core::id::ProjectId>(n), "name": path, "parent": null, "sealed": false},
        "path": path,
    })
}

/// A session `n` of the agent `agent` of the run `run`, in `state`, with a cache that goes cold
/// `cold_in` minutes after [`AT`] (warm where that is after it) or none, and a context `ctx`
/// percent full or not known.
pub fn session(
    n: u16,
    (run, agent): (u16, u16),
    state: &str,
    cold_in: Option<i64>,
    ctx: Option<u32>,
) -> Value {
    use hive_api::contract::views::SessionView;
    use hive_core::cost::{Count, TokenCounts};
    use hive_core::id::{AgentId, NodeId, ProjectId, RunId, SessionId, WorkspaceId};
    use hive_core::placement::{Placement, PlacementFields};
    use hive_core::spine::{Generation, Session, SessionFields};

    let at: hive_core::time::Timestamp = AT.parse().expect("a time");
    let node: NodeId = id(902);
    let workspace: WorkspaceId = id(903);
    let view = SessionView {
        session: Session::new(SessionFields {
            id: id::<SessionId>(n),
            agent: id::<AgentId>(agent),
            generation: Generation::new(1).expect("a generation"),
            rotation: None,
            placement: Placement::new(PlacementFields::Observed {
                harness: "claude-code".parse().expect("a harness"),
                node,
                workspace,
                model: None,
                effort: None,
                account: None,
            })
            .expect("a placement"),
            harness_id: None,
            started_at: at,
            end: None,
        })
        .expect("a session"),
        run: id::<RunId>(run),
        project: id::<ProjectId>(901),
        state: serde_json::from_value(json!(state)).expect("a state"),
        since: at,
        idle_for: None,
        cache: None,
        context: None,
        compactions: Count::ZERO,
        cost: hive_api::contract::views::CostSum::default(),
        requests: Count::ZERO,
        tokens: TokenCounts::ZERO,
        run_by_hive: false,
        taken_since: None,
        goes_on_in_hive: false,
    };
    let mut value = serde_json::to_value(view).expect("a session reads as JSON");
    if let Some(minutes) = cold_in {
        value["cache"] = json!({
            "warm": minutes > 0,
            "lifetime": 60 * 60 * 1000,
            "cold_at": after(minutes),
            "cold_start": {"money": 1_800_000, "unpriced": 0},
        });
    }
    if let Some(percent) = ctx {
        value["context"] = json!({"tokens": 2000, "window": 200_000, "share": percent * 100 * 100});
    }
    value
}

/// The agent `n` of the run `run`, named `name`, in a session of its own, as a list of agents
/// gives it.
pub fn agent_view(n: u16, run: u16, name: &str) -> Value {
    use hive_api::contract::views::{AgentTime, AgentView, CostSum};
    use hive_core::cost::{Count, TokenCounts};
    use hive_core::spine::{Agent, AgentFields, Hosting};
    use hive_core::time::Duration;

    let view = AgentView {
        agent: Agent::new(AgentFields {
            id: id(n),
            run: id(run),
            parent: None,
            step: None,
            template: None,
            name: name.parse().expect("a name"),
            role: None,
            hosting: Hosting::OwnSession,
            end: None,
        })
        .expect("an agent"),
        project: id(901),
        started_at: Some(AT.parse().expect("a time")),
        current: None,
        generations: 1,
        time: AgentTime {
            total: Duration::ZERO,
            model: Duration::ZERO,
            tools: Duration::ZERO,
            tools_unknown: false,
            waiting: Duration::ZERO,
        },
        cost: CostSum::default(),
        requests: Count::ZERO,
        tokens: TokenCounts::ZERO,
        tasks: None,
    };
    serde_json::to_value(view).expect("an agent reads as JSON")
}
