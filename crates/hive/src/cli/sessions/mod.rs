//! `hive sessions`: the sessions, newest first, each with its agent, its run, its placement, its
//! state and its figures.
//!
//! ```text
//!  #  id        agent        run   harness      gen  node    cost   state
//!  1  9c41be07  editor-1     ep-7  claude-code  g1   laptop  $0.09  waiting 3m
//!  2  5d20f6a1  coordinator  ep-7  claude-code  g2   laptop  $6.10  running 47m
//! ```
//!
//! A session's number is its place on the page, from 1. Its id is said by its last characters, as the
//! web UI says it, and a command that takes a session takes them ([`named`]). Where a row does not fit
//! 80 columns, the harness is left out before a name is cut. Its agent and its run are named by the tree
//! of its run (`runs.tree`, asked once for each run on the page), as the terminal cockpit names
//! them, and by the first characters of their ids where the daemon has no tree of the run. The node
//! is named by `nodes.list`, and is empty where no landscape named it yet. The state is that of the
//! API with how long it has stood, as of the time of the answer, and a session that needs the
//! person says so: `waiting`, or `idle for you`. On a terminal that takes colour, that state is
//! marked ([`Mark::Waiting`]).
//!
//! The title of a session, where its harness keeps one, stands in quotes on a line of its own under the
//! row ([`titles`]).
//!
//! `--run`, `--state` and `--needs-you` narrow as the API does, a run named by its id or its name.
//! The sessions of an empty run, in which nothing was asked, are left out unless `--run` names a
//! run, and a line says how many were; `--empty` shows them too.
//! `--limit` and `--next` page as the API does, and the text says the `--next` of the page after it
//! on its last line, the token whole, as `hive runs` keeps it. With `--json` it prints the page of `GET /v1/sessions` as the daemon gave it,
//! and asks nothing more.

mod titles;

use hive_api::contract::views::{
    IdleFor, NodePage, NodeView, One, RunTree, RunView, SessionState, SessionView, SiftedSessions,
};
use hive_core::id::{AgentId, NodeId, RunId};
use hive_core::placement::PlacementFields;

use super::code::Code;
use super::events::{named_run, no_run, short};
use super::look::{Fault, Look, named};
use super::out::figure;
use super::out::text::{Align, Column, Table, WIDTH, printable};
use super::out::{Mark, Out};
use super::runs::{EMPTY, PAGE, left_out, without_empty};
use super::words::{Call, Command, Kind, Run, Value, Word};

/// The states that `--state` takes, as the API names them.
pub const STATES: &[&str] = &[
    "starting",
    "running",
    "idle",
    "waiting",
    "compacting",
    "ended",
    "lost",
];

/// The command.
pub const COMMAND: Command = Command {
    name: "sessions",
    phase: 1,
    block: "B15",
    kind: Kind::Look,
    about: "The sessions, newest first, with their state and placement.",
    words: &[
        Word {
            name: "--run",
            value: Value::Run,
            many: false,
            required: false,
            about: "Shows the sessions of one run, by its id or its name.",
        },
        Word {
            name: "--state",
            value: Value::ListOf(STATES),
            many: false,
            required: false,
            about: "Shows the sessions in these states, split at commas.",
        },
        Word {
            name: "--needs-you",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Shows the sessions that wait for the person.",
        },
        EMPTY,
        PAGE[0],
        PAGE[1],
    ],
    clashes: &[],
    subcommands: &[],
    run: Run::Parsed(run),
};

/// The routes that it asks: the page, the tree of each of its runs and the nodes for the names,
/// and the run of a name. The titles are not named here, since the list does without them.
pub const ASKS: &[&str] = &["sessions.list", "runs.tree", "nodes.list", "runs.list"];

/// The names that a list of sessions shows: the trees of their runs, and the nodes.
#[derive(Clone, Debug, Default)]
pub struct Names {
    /// The tree of each run of the sessions that the daemon has.
    pub trees: Vec<RunTree>,
    /// The nodes.
    pub nodes: Vec<NodeView>,
}

impl Names {
    /// The names of `sessions`: the tree of each of their runs, asked once for each, and the
    /// nodes where `nodes` says so. A run whose tree the daemon does not have is named by its id.
    pub fn of(look: &Look<'_>, sessions: &[SessionView], nodes: bool) -> Result<Self, Fault> {
        let mut names = Self::of_runs(look, sessions.iter().map(|session| session.run))?;
        if nodes && !sessions.is_empty() {
            names.nodes = look
                .get::<NodePage>("nodes.list", "/v1/nodes", &[])?
                .typed
                .items;
        }
        Ok(names)
    }

    /// The names of `runs` and of their agents: the tree of each, asked once. A run whose tree the
    /// daemon does not have is named by its id.
    pub fn of_runs(look: &Look<'_>, runs: impl IntoIterator<Item = RunId>) -> Result<Self, Fault> {
        let mut once: Vec<RunId> = Vec::new();
        for run in runs {
            if !once.contains(&run) {
                once.push(run);
            }
        }
        let mut names = Self::default();
        for run in once {
            match look.get::<One<RunTree>>("runs.tree", &format!("/v1/runs/{run}/tree"), &[]) {
                Ok(tree) => names.trees.push(tree.typed.item),
                Err(fault) if fault.code() == Code::NotThere => {}
                Err(fault) => return Err(fault),
            }
        }
        Ok(names)
    }

    /// The view of a run, where its tree was had.
    pub fn run(&self, run: RunId) -> Option<&RunView> {
        self.trees
            .iter()
            .map(|tree| &tree.run)
            .find(|view| view.run.id == run)
    }

    /// The name of a run, or the first characters of its id.
    pub fn run_name(&self, run: RunId) -> String {
        self.run(run).map_or_else(
            || short(run),
            |view| printable(view.run.name.as_str()).into_owned(),
        )
    }

    /// `<project path>/<run name>`, or the id of the run where its tree was not had.
    pub fn run_path(&self, run: RunId) -> String {
        self.run(run).map_or_else(
            || short(run),
            |view| {
                printable(&format!("{}/{}", view.project_path, view.run.name.as_str())).into_owned()
            },
        )
    }

    /// The name of an agent of a run, or the first characters of its id.
    pub fn agent(&self, run: RunId, agent: AgentId) -> String {
        self.trees
            .iter()
            .filter(|tree| tree.run.run.id == run)
            .flat_map(|tree| &tree.agents)
            .find(|view| view.agent.id == agent)
            .map_or_else(
                || short(agent),
                |view| printable(view.agent.name.as_str()).into_owned(),
            )
    }

    /// The name of a node, or nothing where no landscape named it, as the cockpit writes it.
    pub fn node(&self, node: NodeId) -> String {
        self.nodes
            .iter()
            .find(|view| view.node == node)
            .and_then(|view| view.name.as_ref())
            .map(|name| printable(name.as_str()).into_owned())
            .unwrap_or_default()
    }
}

/// The words of the state of a session: `waiting`, `idle for you` where it waits for the person,
/// or the state of the API.
pub fn state(session: &SessionView) -> &'static str {
    match session.state {
        SessionState::Idle if session.idle_for == Some(IdleFor::Person) => "idle for you",
        SessionState::Starting => "starting",
        SessionState::Running => "running",
        SessionState::Idle => "idle",
        SessionState::Waiting => "waiting",
        SessionState::Compacting => "compacting",
        SessionState::Ended => "ended",
        SessionState::Lost => "lost",
        SessionState::Other => "other",
    }
}

/// The column of the harness, which is that of every session on most nodes. `--json` names it.
const HARNESS: usize = 4;

/// The columns of the list.
const COLUMNS: &[Column] = &[
    Column {
        head: "#",
        align: Align::Right,
        shrinks: false,
    },
    Column {
        head: "id",
        align: Align::Left,
        shrinks: false,
    },
    Column {
        head: "agent",
        align: Align::Left,
        shrinks: true,
    },
    Column {
        head: "run",
        align: Align::Left,
        shrinks: true,
    },
    Column {
        head: "harness",
        align: Align::Left,
        shrinks: true,
    },
    Column {
        head: "gen",
        align: Align::Left,
        shrinks: false,
    },
    Column {
        head: "node",
        align: Align::Left,
        shrinks: true,
    },
    Column {
        head: "cost",
        align: Align::Right,
        shrinks: false,
    },
    Column {
        head: "state",
        align: Align::Left,
        shrinks: false,
    },
];

/// The text of a page of sessions, within 80 columns, with the names of `names`. Its last line
/// says the `--next` of the page after it, where there is one, the token whole as `hive runs`
/// keeps it, since a cut token names no page.
pub fn render(page: &SiftedSessions, names: &Names) -> String {
    let left_out = left_out(page.left_out, "session");
    let mut text = if page.items.is_empty() {
        match left_out {
            Some(_) => "No session to show.\n".to_owned(),
            None => "No session.\n".to_owned(),
        }
    } else {
        let mut table = Table::new(COLUMNS);
        table.give_way(&[HARNESS]);
        for (at, session) in page.items.iter().enumerate() {
            table.row(row(at, session, names, page));
        }
        table.render(WIDTH)
    };
    if let Some(said) = left_out {
        text.push_str(&format!("{said}\n"));
    }
    if let Some(next) = &page.next {
        text.push_str(&format!("--next {} shows the next page.\n", next.as_str()));
    }
    text
}

/// The cells of the row of a session, at `at` on its page.
fn row(at: usize, session: &SessionView, names: &Names, page: &SiftedSessions) -> Vec<String> {
    let (harness, node) = match &*session.session.placement {
        PlacementFields::Chosen { harness, node, .. }
        | PlacementFields::Observed { harness, node, .. } => {
            (printable(harness.as_str()).into_owned(), names.node(*node))
        }
    };
    vec![
        (at + 1).to_string(),
        named::shown(session.session.id),
        names.agent(session.run, session.session.agent),
        names.run_name(session.run),
        harness,
        format!("g{}", session.session.generation.get()),
        node,
        figure::money(&session.cost),
        format!(
            "{} {}",
            state(session),
            figure::since(session.since, page.at)
        ),
    ]
}

/// The text of the list with the state of each session that needs the person marked, where the
/// output colours: the state is the last cell of its row, so the mark takes the end of the line.
pub fn marked(text: &str, page: &SiftedSessions, out: &Out<'_>) -> String {
    if !out.style.colour || page.items.is_empty() {
        return text.to_owned();
    }
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    for (at, session) in page.items.iter().enumerate() {
        if !session.needs_you() {
            continue;
        }
        let cell = format!(
            "{} {}",
            state(session),
            figure::since(session.since, page.at)
        );
        if let Some(line) = lines.get_mut(at + 1)
            && let Some(rest) = line.strip_suffix(&cell)
        {
            *line = format!("{rest}{}", out.marked(Mark::Waiting, &cell));
        }
    }
    let mut marked = lines.join("\n");
    marked.push('\n');
    marked
}

fn run(call: &mut Call<'_, '_>) -> Code {
    let (Some(look), parsed) = (call.look, call.parsed) else {
        return Code::Failed;
    };
    let mut params: Vec<(&str, String)> = Vec::new();
    if let Some(word) = parsed.one("--run") {
        match named_run(look, word) {
            Ok(Some(run)) => params.push(("run", run)),
            Ok(None) => return no_run(call, word),
            Err(fault) => return call.fault(&fault),
        }
    }
    if let Some(states) = parsed.one("--state") {
        params.push(("state", states.to_owned()));
    }
    if parsed.flag("--needs-you") {
        params.push(("needs_you", "true".to_owned()));
    }
    // The sessions of a run that is named are asked for.
    if !parsed.flag("--empty") && parsed.one("--run").is_none() {
        params.extend(without_empty(look));
    }
    for (word, param) in [("--limit", "limit"), ("--next", "next")] {
        if let Some(value) = parsed.one(word) {
            params.push((param, value.to_owned()));
        }
    }
    let page = match look.get::<SiftedSessions>("sessions.list", "/v1/sessions", &params) {
        Ok(page) => page,
        Err(fault) => return call.fault(&fault),
    };
    if parsed.json() {
        return super::out::shown(call.out.json(&page.raw));
    }
    let names = match Names::of(look, &page.typed.items, true) {
        Ok(names) => names,
        Err(fault) => return call.fault(&fault),
    };
    let titles = titles::of(look, &page.typed.items);
    let text = marked(&render(&page.typed, &names), &page.typed, call.out);
    let text = titles::under(&text, &page.typed.items, &titles);
    super::out::shown(call.out.text(&text))
}

#[cfg(test)]
mod tests {
    use std::process::ExitCode;

    use hive_api::contract::query::EMPTY_FROM;
    use hive_api::contract::views::One;
    use hive_core::cost::Count;
    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::cli::client::{Api as _, Client};
    use crate::cli::events::testing::{mock, ran};
    use crate::cli::look::fake;
    use crate::cli::out::text::width_of;

    /// The sessions in which nothing was asked are left out and counted, and `--empty` asks the
    /// whole list, as `--run` does: the sessions of a run that is named are asked for.
    #[test]
    fn sessions_in_which_nothing_was_asked_are_left_out_and_counted() {
        let mut page = fake::page(serde_json::json!([]));
        page["left_out"] = serde_json::json!(281);
        let daemon = fake::Fake::new().with("/v1/sessions", page);
        let (code, output, errors) = fake::ran(&daemon, &["sessions"]);
        assert_eq!((code, errors.as_str()), (Code::Done, ""));
        assert_eq!(
            output,
            "No session to show.\n281 sessions in which nothing was asked are left out: --empty shows them too.\n"
        );
        assert!(
            output.lines().all(|line| width_of(line) <= WIDTH),
            "{output}"
        );
        let run = "01a1b016-1680-7012-8001-000000000000";
        for (words, target) in [
            (vec!["sessions"], "/v1/sessions?empty=false".to_owned()),
            (vec!["sessions", "--empty"], "/v1/sessions".to_owned()),
            (
                vec!["sessions", "--state", "idle"],
                "/v1/sessions?state=idle&empty=false".to_owned(),
            ),
            (
                vec!["sessions", "--run", run],
                format!("/v1/sessions?run={run}"),
            ),
        ] {
            let daemon = fake::Fake::new();
            let (code, _, errors) = fake::ran(&daemon, &words);
            assert_eq!((code, errors.as_str()), (Code::Done, ""), "{words:?}");
            let asked = daemon.asked();
            assert!(asked.contains(&target), "{words:?}: {asked:?}");
        }
        // A daemon of a revision before the parameter is not asked with it.
        let mut older = fake::installation("UTC");
        older["api"]["revision"] = serde_json::json!(EMPTY_FROM - 1);
        let daemon = fake::Fake::new().with("/v1/installation", older);
        let (code, ..) = fake::ran(&daemon, &["sessions"]);
        assert_eq!(code, Code::Done);
        let asked = daemon.asked();
        assert!(asked.contains(&"/v1/sessions".to_owned()), "{asked:?}");
    }

    /// How many were left out stands under a page of sessions as well, before the page after it.
    #[test]
    fn a_page_of_sessions_says_under_its_rows_how_many_were_left_out() {
        let home = Home::new("cli").expect("a home of the test");
        let _api = mock("export-214", home.folder());
        let (code, all, errors) = ran(&["sessions", "--json"], home.folder());
        assert_eq!(code, ExitCode::SUCCESS, "{errors}");
        let mut page: SiftedSessions = serde_json::from_str(&all).expect("a page of sessions");
        assert!(!page.items.is_empty(), "the log holds sessions");
        page.left_out = Some(Count::new(2).expect("a count"));
        let text = render(&page, &Names::default());
        let last = text.lines().last();
        assert_eq!(
            last,
            Some("2 sessions in which nothing was asked are left out: --empty shows them too.")
        );
    }

    /// The name of a state in the API.
    fn named(state: SessionState) -> String {
        serde_json::to_value(state)
            .ok()
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_default()
    }

    #[test]
    fn sessions_narrow_by_state() {
        let mut narrowed = false;
        for log in ["permission", "export-214", "cache"] {
            narrowed |= narrow_by_state(log);
        }
        assert!(
            narrowed,
            "a state of a golden log narrows the list to some of its sessions"
        );
    }

    /// Holds the list of the golden log `log` narrowed by states, and says whether a state left
    /// some of its sessions out and kept others.
    fn narrow_by_state(log: &str) -> bool {
        let home = Home::new("cli").expect("a home of the test");
        let _api = mock(log, home.folder());
        let (code, all, errors) = ran(&["sessions", "--json"], home.folder());
        assert_eq!(code, ExitCode::SUCCESS, "{errors}");
        let all: SiftedSessions = serde_json::from_str(&all).expect("a page of sessions");
        let mut narrowed = false;
        for asked in ["waiting", "idle", "running", "ended", "waiting,idle"] {
            let wanted: Vec<&SessionView> = all
                .items
                .iter()
                .filter(|view| asked.split(',').any(|state| named(view.state) == state))
                .collect();
            narrowed |= !wanted.is_empty() && wanted.len() < all.items.len();
            let (code, json, errors) =
                ran(&["sessions", "--state", asked, "--json"], home.folder());
            assert_eq!(code, ExitCode::SUCCESS, "{asked}: {errors}");
            let page: SiftedSessions = serde_json::from_str(&json).expect("a page of sessions");
            assert_eq!(
                page.items.iter().collect::<Vec<_>>(),
                wanted,
                "{log}: --state {asked} asks the API for those states"
            );
            let (code, text, errors) = ran(&["sessions", "--state", asked], home.folder());
            assert_eq!(code, ExitCode::SUCCESS, "{asked}: {errors}");
            if wanted.is_empty() {
                assert_eq!(text, "No session.\n");
                continue;
            }
            let lines: Vec<&str> = text.lines().collect();
            assert_eq!(
                lines.len(),
                wanted.len() + 1,
                "a head and a row each: {text}"
            );
            for (at, (row, view)) in lines[1..].iter().zip(&wanted).enumerate() {
                assert!(
                    row.trim_start().starts_with(&format!("{} ", at + 1)),
                    "numbered from 1: {row}"
                );
                assert!(row.contains(state(view)), "{asked}: {row}");
                assert!(width_of(row) <= WIDTH, "{row}");
            }
        }
        narrowed
    }

    #[test]
    fn a_session_is_named_by_the_tree_of_its_run() {
        let home = Home::new("cli").expect("a home of the test");
        let _api = mock("permission", home.folder());
        let client = Client::find(home.folder()).expect("the api.json of the mock server");
        let (code, json, errors) = ran(&["sessions", "--json"], home.folder());
        assert_eq!(code, ExitCode::SUCCESS, "{errors}");
        let page: SiftedSessions = serde_json::from_str(&json).expect("a page of sessions");
        let (code, text, errors) = ran(&["sessions"], home.folder());
        assert_eq!(code, ExitCode::SUCCESS, "{errors}");
        assert!(!page.items.is_empty(), "the golden log has sessions");
        for (row, view) in text.lines().skip(1).zip(&page.items) {
            let answered = client
                .get(&format!("/v1/runs/{}/tree", view.run))
                .expect("the mock server answers");
            let tree: One<RunTree> =
                serde_json::from_slice(&answered.body).expect("the tree of a run");
            let agent = tree
                .item
                .agents
                .iter()
                .find(|agent| agent.agent.id == view.session.agent)
                .expect("the tree of its run holds the agent of a session");
            let cells: Vec<&str> = row.split_whitespace().collect();
            assert_eq!(
                cells.get(1..4),
                Some(
                    &[
                        named::shown(view.session.id).as_str(),
                        agent.agent.name.as_str(),
                        tree.item.run.run.name.as_str()
                    ][..]
                ),
                "the end of its id, and the agent and the run by their names: {row}"
            );
            assert!(row.contains(&figure::money(&view.cost)), "{row}");
        }
    }

    /// A session started by hand, of the names and figures of a common day: its row is wider than 80 columns.
    #[test]
    fn the_harness_gives_way_before_a_name_is_cut() {
        assert_eq!(COLUMNS[HARNESS].head, "harness");
        let mut view = fake::session(1, (12, 701), "waiting", None, None);
        let id = "5d20f6a1-8f9b-7000-8203-04059c41be07";
        view["session"]["id"] = serde_json::json!(id);
        let of = |name: &str| {
            let run = fake::run_view(12, name, "shop", 5, (0, 0), 1, 0, None);
            let agent = fake::agent_view(701, 12, "coordinator");
            let page = fake::page(serde_json::json!([view]));
            let page: SiftedSessions = serde_json::from_value(page).expect("a page of sessions");
            let tree = serde_json::json!({"run": run, "agents": [agent], "sessions": [view]});
            let names = Names {
                trees: vec![serde_json::from_value(tree).expect("a tree")],
                nodes: vec![
                    serde_json::from_value(fake::node(902, Some("laptop"))).expect("a node"),
                ],
            };
            render(&page, &names)
        };
        assert!(of("ep-7").contains(" harness "));
        let long = of("session-7c1e2f3a");
        assert!(!long.contains(" harness "), "{long}");
        let row = long.lines().nth(1).expect("a row");
        assert!(
            row.starts_with(" 1  9c41be07  coordinator  session-7c1e2f3a  g"),
            "{row}"
        );
        assert!(width_of(row) <= WIDTH, "{row}");
    }

    /// A token of the next page that the API allows, up to 128 characters, stands whole on the
    /// last line, as `hive runs` keeps it whole: a cut token names no page.
    #[test]
    fn the_next_page_of_sessions_is_never_cut() {
        let token = format!("p.1893484800000.{}", "a".repeat(110));
        let page: SiftedSessions = serde_json::from_value(serde_json::json!({
            "cursor": "store.1",
            "at": "2030-01-01T00:00:00.000Z",
            "narrowed": null,
            "items": [],
            "next": token,
        }))
        .expect("a page of sessions");
        let text = render(&page, &Names::default());
        assert!(
            text.ends_with(&format!("--next {token} shows the next page.\n")),
            "the token stands whole: {text:?}"
        );
    }
}
