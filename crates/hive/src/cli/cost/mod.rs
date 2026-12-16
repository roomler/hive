//! `hive cost`: what the requests cost, grouped by the keys asked for, with the total.
//!
//! ```text
//! $ hive cost --by tier --today
//!  tier      cost                 requests  cold starts
//!  deep      $153.11                   412            3  $8.20
//!  standard  $75.30                    901            1  $2.80
//!  -         $0.51 +1 unpriced           9            0  $0.00
//!  total     $228.92 +1 unpriced      1322            4  $11.00
//! ```
//!
//! `--by` takes one key or several, in their order: `project`, `run`, `agent`, `session`, `tier`,
//! `role`, `account`, `node`, `model`, `harness`, `day`. A key that holds an id is shown by its
//! name, from the list of its kind (`projects.list`, `accounts.list`, `nodes.list`), and a group
//! with no value, as a request whose tier nobody chose, by `-`. `--from` and `--to` bound the days,
//! `--today` is both on the day of the answer in the zone of the installation, and `--run` keeps
//! one run. A parent project stands for its subtree, so `hive cost --project studio` is the sum
//! over everything below `studio`. The total row is the total that the API gives, not a sum of the
//! rows shown. A key that holds an agent or a session is shown by its id, as no list names it
//! cheaply. Where the keys do not fit 80 columns, the cost of the cold starts gives way before a
//! name is cut, and a day is never cut. The lists that name the ids are asked only where a key needs them and the daemon
//! serves them; a key whose list is not asked or does not hold it shows its id. With `--json` it
//! prints the table of `GET /v1/cost` as the daemon gave it.

use hive_api::contract::cost::{CostAmounts, CostKey, CostTable};
use hive_api::contract::query::Paging;
use hive_api::contract::resource::Resource;
use hive_api::contract::views::{
    AccountPage, AccountView, NodePage, NodeView, ProjectPage, ProjectView, RunPage, RunView,
};
use hive_core::id::{NodeId, ProjectId, RunId};
use hive_core::placement::AccountRef;
use hive_tui::page::zone::Zone;
use serde_json::Value as Json;

use super::code::Code;
use super::look::{Fault, Look};
use super::out::Style;
use super::out::figure;
use super::out::text::{Align, Column, Table, WIDTH, printable};
use super::tree::{Found, find};
use super::words::{Call, Command, Kind, Run, Value, Word};

/// The keys that `--by` takes, in the order of the API.
pub const BY: &[&str] = &[
    "project", "run", "agent", "session", "tier", "role", "account", "node", "model", "harness",
    "day",
];

/// The command.
pub const COMMAND: Command = Command {
    name: "cost",
    phase: 1,
    block: "B15",
    kind: Kind::Look,
    about: "What the requests cost, by tier, role, project, account or day.",
    words: &[
        Word {
            name: "--by",
            value: Value::ListOf(BY),
            many: false,
            required: false,
            about: "Groups by these keys, split at commas, in their order.",
        },
        Word {
            name: "--from",
            value: Value::Day,
            many: false,
            required: false,
            about: "Counts from this day on, in the zone of the installation.",
        },
        Word {
            name: "--to",
            value: Value::Day,
            many: false,
            required: false,
            about: "Counts up to this day, included.",
        },
        Word {
            name: "--today",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Counts today alone.",
        },
        Word {
            name: "--run",
            value: Value::Run,
            many: false,
            required: false,
            about: "Counts one run, by its id or its name.",
        },
    ],
    clashes: &[("--today", "--from"), ("--today", "--to")],
    subcommands: &[],
    run: Run::Parsed(run),
};

/// The routes that it asks: the table, and the lists that name the ids of its keys.
pub const ASKS: &[&str] = &[
    "cost.get",
    "projects.list",
    "accounts.list",
    "nodes.list",
    "runs.list",
];

/// What names the ids of the keys: the lists that the command asked, each empty where it was not.
#[derive(Clone, Debug, Default)]
pub struct Names {
    /// The projects, by their path.
    pub projects: Vec<ProjectView>,
    /// The runs, by their name.
    pub runs: Vec<RunView>,
    /// The accounts, by their name.
    pub accounts: Vec<AccountView>,
    /// The nodes, by their name.
    pub nodes: Vec<NodeView>,
}

impl Names {
    /// The path of a project, or its id.
    fn project(&self, project: ProjectId) -> String {
        self.projects
            .iter()
            .find(|view| view.project.id == project)
            .map_or_else(|| project.to_string(), |view| view.path.clone())
    }

    /// The name of a run, or its id.
    fn run(&self, run: RunId) -> String {
        self.runs
            .iter()
            .find(|view| view.run.id == run)
            .map_or_else(|| run.to_string(), |view| view.run.name.as_str().to_owned())
    }

    /// The name of an account; for one that no list names, the start of its fingerprint, as in
    /// the cockpit, or its id.
    fn account(&self, reference: &AccountRef) -> String {
        let listed = self
            .accounts
            .iter()
            .find(|view| &view.reference == reference)
            .and_then(|view| view.account.as_ref());
        match (listed, reference) {
            (Some(account), _) => account.name.as_str().to_owned(),
            (None, AccountRef::Fingerprint { fingerprint }) => {
                fingerprint.as_str().chars().take(8).collect()
            }
            (None, AccountRef::Listed { account }) => account.to_string(),
        }
    }

    /// The name of a node, or its id.
    fn node(&self, node: NodeId) -> String {
        self.nodes
            .iter()
            .find(|view| view.node == node)
            .and_then(|view| view.name.as_ref())
            .map_or_else(|| node.to_string(), |name| name.as_str().to_owned())
    }
}

/// What a key of a row reads as: a name for an id where a list names it, the value as the API
/// writes it, and `-` for none, as a request whose tier nobody chose.
fn cell(key: &CostKey, names: &Names) -> String {
    let text = match key {
        CostKey::Project { project } => names.project(*project),
        CostKey::Run { run } => names.run(*run),
        CostKey::Account {
            account: Some(account),
        } => names.account(account),
        CostKey::Node { node } => names.node(*node),
        CostKey::Other => "other".to_owned(),
        other => {
            let value = serde_json::to_value(other).unwrap_or(Json::Null);
            let by = value.get("by").and_then(Json::as_str).unwrap_or_default();
            match value.get(by) {
                None | Some(Json::Null) => "-".to_owned(),
                Some(Json::String(text)) => text.clone(),
                Some(value) => value.to_string(),
            }
        }
    };
    printable(&text).into_owned()
}

/// The columns of the amounts, after those of the keys.
const AMOUNTS: [Column; 4] = [
    Column {
        head: "cost",
        align: Align::Left,
        shrinks: false,
    },
    Column {
        head: "requests",
        align: Align::Right,
        shrinks: false,
    },
    Column {
        head: "cold starts",
        align: Align::Right,
        shrinks: false,
    },
    Column {
        head: "",
        align: Align::Left,
        shrinks: false,
    },
];

/// The cells of the amounts of a row.
fn amounts(amounts: &CostAmounts) -> [String; 4] {
    [
        figure::money(&amounts.cost),
        amounts.requests.get().to_string(),
        amounts.cold_starts.get().to_string(),
        figure::money(&amounts.cold_start_cost),
    ]
}

/// The text of a table of cost, within 80 columns, each id shown as it is.
pub fn render(table: &CostTable) -> String {
    render_in(table, &Names::default(), Style::PLAIN)
}

/// The text of a table of cost, with the ids that `names` names shown by their names: a column for
/// each key, then the cost, the requests and the cold starts, and the total of the API last.
pub fn render_in(table: &CostTable, names: &Names, style: Style) -> String {
    let mut columns: Vec<Column> = table
        .by
        .iter()
        .map(|by| {
            // The head is the key as the API names it, which is one of [`BY`]. A day is a figure,
            // and is never cut.
            let named = serde_json::to_value(by).ok();
            let name = named.as_ref().and_then(Json::as_str);
            Column {
                head: BY
                    .iter()
                    .copied()
                    .find(|key| Some(*key) == name)
                    .unwrap_or("other"),
                align: Align::Left,
                shrinks: name != Some("day"),
            }
        })
        .collect();
    if columns.is_empty() {
        columns.push(Column {
            head: " ",
            align: Align::Left,
            shrinks: false,
        });
    }
    let keys = columns.len();
    columns.extend(AMOUNTS);
    let mut text = Table::new(&columns);
    // The cost of the cold starts gives way first where the keys do not fit.
    text.give_way(&[keys + AMOUNTS.len() - 1]);
    if !table.by.is_empty() {
        for row in &table.rows {
            let mut cells: Vec<String> = row.key.iter().map(|key| cell(key, names)).collect();
            cells.resize(keys, String::new());
            cells.extend(amounts(&row.amounts));
            text.row(cells);
        }
    }
    let mut total = vec!["total".to_owned()];
    total.resize(keys, String::new());
    total.extend(amounts(&table.total));
    text.row(total);
    text.render_in(WIDTH, style)
}

/// The keys of `--by`, as given.
fn keys(call: &Call<'_, '_>) -> Vec<String> {
    call.parsed
        .one("--by")
        .map(|by| by.split(',').map(str::to_owned).collect())
        .unwrap_or_default()
}

/// Asks the list of `route` at `path` where `asked` and the daemon serves `resource`, and gives
/// its items with the `at` of the answer; none where it is not asked.
fn list<T: serde::de::DeserializeOwned>(
    look: &Look<'_>,
    (route, path, params): (&'static str, &str, &[(&str, String)]),
    resource: Resource,
    asked: bool,
) -> Result<Option<hive_api::contract::views::Page<T>>, Fault> {
    if !asked || !look.serves(resource) {
        return Ok(None);
    }
    look.get(route, path, params).map(|got| Some(got.typed))
}

fn run(call: &mut Call<'_, '_>) -> Code {
    let Some(look) = call.look else {
        return Code::Failed;
    };
    let by = keys(call);
    let has = |key: &str| by.iter().any(|given| given == key);
    let today = call.parsed.flag("--today");
    let run = match call.parsed.one("--run") {
        None => None,
        Some(named) => match find(look, Some(named)) {
            Ok(run) => Some(run),
            Err(Found::Fault(fault)) => return call.fault(&fault),
            Err(Found::Missing(_)) => return super::events::no_run(call, named),
        },
    };
    let mut names = Names::default();
    let mut first: Option<hive_core::time::Timestamp> = None;
    let asked = (|| -> Result<(), Fault> {
        let projects: Option<ProjectPage> = list(
            look,
            ("projects.list", "/v1/projects", &[]),
            Resource::Projects,
            has("project") || today,
        )?;
        if let Some(page) = projects {
            first.get_or_insert(page.at);
            names.projects = page.items;
        }
        let accounts: Option<AccountPage> = list(
            look,
            ("accounts.list", "/v1/accounts", &[]),
            Resource::Accounts,
            has("account"),
        )?;
        if let Some(page) = accounts {
            first.get_or_insert(page.at);
            names.accounts = page.items;
        }
        let nodes: Option<NodePage> = list(
            look,
            ("nodes.list", "/v1/nodes", &[]),
            Resource::Nodes,
            has("node"),
        )?;
        if let Some(page) = nodes {
            first.get_or_insert(page.at);
            names.nodes = page.items;
        }
        let runs: Option<RunPage> = list(
            look,
            (
                "runs.list",
                "/v1/runs",
                &[("limit", Paging::MOST.to_string())],
            ),
            Resource::Runs,
            has("run"),
        )?;
        if let Some(page) = runs {
            first.get_or_insert(page.at);
            names.runs = page.items;
        }
        if today && first.is_none() {
            // The day of today needs the time of an answer: the projects give it, also where the
            // installation does not say that it serves them, so that such a daemon refuses.
            let page = look.get::<ProjectPage>("projects.list", "/v1/projects", &[])?;
            first = Some(page.typed.at);
        }
        Ok(())
    })();
    if let Err(fault) = asked {
        return call.fault(&fault);
    }
    let mut params: Vec<(&str, String)> = Vec::new();
    if let Some(run) = run {
        params.push(("run", run.to_string()));
    }
    if !by.is_empty() {
        params.push(("by", by.join(",")));
    }
    if today {
        // Today is the day of the first answer in the zone of the installation: the command line
        // reads no clock for a figure.
        if let Some(at) = first {
            let day = Zone::or_utc(&look.installation.typed.zone).day(at);
            params.push(("from", day.as_str().to_owned()));
            params.push(("to", day.as_str().to_owned()));
        }
    }
    for word in ["--from", "--to"] {
        if let Some(day) = call.parsed.one(word) {
            params.push((&word[2..], day.to_owned()));
        }
    }
    match look.get::<CostTable>("cost.get", "/v1/cost", &params) {
        Ok(table) => call.show(&table.raw, |style| render_in(&table.typed, &names, style)),
        Err(fault) => call.fault(&fault),
    }
}

#[cfg(test)]
mod tests {
    use hive_core::id::{AccountId, NodeId, ProjectId};
    use serde_json::{Value, json};

    use crate::cli::code::Code;
    use crate::cli::look::fake::{self, Fake, amounts, id, ran};

    /// A row of `key` with `micros` of money and `unpriced` requests of unknown cost.
    fn row(key: Value, micros: u64, unpriced: u64) -> Value {
        json!({"key": key, "amounts": amounts(micros, unpriced)})
    }

    #[test]
    fn cost_groups_show_names_not_ids() {
        let rows = json!([
            row(
                json!([
                    {"by": "project", "project": id::<ProjectId>(901)},
                    {"by": "account", "account": {"kind": "listed", "account": id::<AccountId>(910)}},
                    {"by": "node", "node": id::<NodeId>(902)},
                ]),
                3_100_000,
                0
            ),
            row(
                json!([
                    {"by": "project", "project": id::<ProjectId>(950)},
                    {"by": "account", "account": {"kind": "fingerprint", "fingerprint": "3f9a0c12b7e4d561"}},
                    {"by": "node", "node": id::<NodeId>(903)},
                ]),
                0,
                0
            ),
        ]);
        let daemon = Fake::new()
            .with(
                "/v1/projects",
                fake::page(json!([fake::project(901, "media")])),
            )
            .with(
                "/v1/accounts",
                fake::page(json!([fake::account(
                    910,
                    Some("personal"),
                    Some(1),
                    json!([])
                )])),
            )
            .with(
                "/v1/nodes",
                fake::page(json!([
                    fake::node(902, Some("laptop")),
                    fake::node(903, None)
                ])),
            )
            .with(
                "/v1/cost",
                fake::cost(
                    json!(["project", "account", "node"]),
                    rows,
                    amounts(3_100_000, 0),
                ),
            );
        let (code, output, errors) = ran(&daemon, &["cost", "--by", "project,account,node"]);
        assert_eq!((code, errors.as_str()), (Code::Done, ""));
        let lines: Vec<&str> = output.lines().collect();
        assert_eq!(
            lines.len(),
            4,
            "the heads, two rows and the total: {output}"
        );
        assert!(lines[0].starts_with(" project"), "{output}");
        let first: Vec<&str> = lines[1].split_whitespace().collect();
        assert_eq!(&first[..3], ["media", "personal", "laptop"], "{output}");
        assert!(
            lines[2].contains("3f9a0c12 "),
            "an account known by its fingerprint shows its start: {output}"
        );
        assert!(
            !output.contains(&id::<ProjectId>(901).to_string())
                && !output.contains(&id::<AccountId>(910).to_string())
                && !output.contains(&id::<NodeId>(902).to_string()),
            "{output}"
        );
        assert_eq!(
            daemon.asked(),
            [
                "/v1/installation",
                "/v1/projects",
                "/v1/accounts",
                "/v1/nodes",
                "/v1/cost?by=project,account,node",
            ],
            "the lists that name the keys, and no other"
        );
    }

    #[test]
    fn an_unknown_cost_is_never_shown_as_nothing() {
        let rows = json!([
            row(json!([{"by": "tier", "tier": "deep"}]), 1_500_000, 0),
            row(json!([{"by": "tier", "tier": null}]), 0, 2),
        ]);
        let daemon = Fake::new().with(
            "/v1/cost",
            fake::cost(json!(["tier"]), rows, amounts(1_500_000, 2)),
        );
        let (code, output, _) = ran(&daemon, &["cost", "--by", "tier"]);
        assert_eq!(code, Code::Done);
        let lines: Vec<&str> = output.lines().collect();
        assert_eq!(
            lines[2].split_whitespace().take(4).collect::<Vec<_>>(),
            ["-", "$0.00", "+2", "unpriced"],
            "a tier that nobody chose is -, and its cost says what it does not know: {output}"
        );
        assert!(lines[3].contains("$1.50 +2 unpriced"), "{output}");
    }

    #[test]
    fn the_total_row_is_the_total_of_the_api() {
        // The rows shown add up to $1.00; the total of the API says $9.99, and it is the one shown.
        let rows = json!([
            row(json!([{"by": "day", "day": "2030-01-06"}]), 400_000, 0),
            row(json!([{"by": "day", "day": "2030-01-07"}]), 600_000, 0),
        ]);
        let daemon = Fake::new().with(
            "/v1/cost",
            fake::cost(json!(["day"]), rows, amounts(9_990_000, 0)),
        );
        let (code, output, _) = ran(&daemon, &["cost", "--by", "day"]);
        assert_eq!(code, Code::Done);
        assert_eq!(
            output,
            " day         cost   requests  cold starts\n\
             \x202030-01-06  $0.40         3            1  $0.20\n\
             \x202030-01-07  $0.60         3            1  $0.30\n\
             \x20total       $9.99         3            1  $4.99\n"
        );
        let alone = Fake::new().with(
            "/v1/cost",
            fake::cost(
                json!([]),
                json!([row(json!([]), 9_990_000, 0)]),
                amounts(9_990_000, 0),
            ),
        );
        let (_, output, _) = ran(&alone, &["cost"]);
        assert_eq!(
            output,
            "        cost   requests  cold starts\n\
             \x20total  $9.99         3            1  $4.99\n",
            "with no key, the total alone"
        );
    }

    #[test]
    fn cost_today_is_the_day_of_the_answer_in_the_zone() {
        let daemon = Fake::new()
            .with("/v1/installation", fake::installation("Asia/Tokyo"))
            .with(
                "/v1/projects",
                fake::page_at(json!([]), "2030-01-07T20:00:00.000Z"),
            );
        let (code, _, _) = ran(&daemon, &["cost", "--today", "--by", "tier"]);
        assert_eq!(code, Code::Done);
        assert_eq!(
            daemon.asked().last().map(String::as_str),
            Some("/v1/cost?by=tier&from=2030-01-08&to=2030-01-08")
        );
        let (code, _, errors) =
            crate::cli::tests::ran(&["cost", "--today", "--from", "2030-01-01"], None);
        assert_eq!(
            code,
            std::process::ExitCode::from(Code::Words.number()),
            "{errors}"
        );
    }

    #[test]
    fn cost_of_a_run_named_by_its_name() {
        let run = fake::run_view(7, "ep-7", "media", 60, (0, 0), 1, 0, None);
        let daemon = Fake::new().with("/v1/runs?limit=1&name=ep-7", fake::page(json!([run])));
        let (code, _, _) = ran(&daemon, &["cost", "--run", "ep-7"]);
        assert_eq!(code, Code::Done);
        assert_eq!(
            daemon.asked().last().map(String::as_str),
            Some(format!("/v1/cost?run={}", id::<hive_core::id::RunId>(7)).as_str())
        );
        let (code, _, errors) = ran(&Fake::new(), &["cost", "--run", "nobody"]);
        assert_eq!(
            (code, errors.as_str()),
            (
                Code::NotThere,
                "hive cost: --run names \"nobody\", which is no run of this home.\n"
            )
        );
    }
}
