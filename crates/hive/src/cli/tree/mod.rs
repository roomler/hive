//! `hive tree [<run>] [--mermaid]`: the tree of one run, as text.
//!
//! The run is named by its id, or by its name, the newest run of that name, which
//! `GET /v1/runs?name=<name>&limit=1` gives; with no run named, the newest run of
//! `GET /v1/runs?limit=1&empty=false`, which is no run in which nothing was asked. The command asks
//! `GET /v1/runs/<run>/tree`, then the lists that name its nodes and accounts, and prints a line
//! for the run and a row for each card:
//!
//! ```text
//! export-214 · shop-backend · needs you · 3h12m · $18.39 · agents 7h40m · tasks 4/6
//!  #  agent           state         took  cost    req  tier      account  node    gen
//!  1  coordinator     running      3h12m  $6.10   212  deep      a        laptop  g2
//!  2  |- developer-1  done           47m  $3.19    96  standard  a        laptop  g1
//!  5  `- reviewer     WAITING 12m  1h04m  $4.00    58  deep      c        laptop  g1
//! ```
//!
//! The figures are the cockpit's: the command makes the cockpit's page of its answers
//! ([`cockpit`]), so a card's number, branch, words and figures are those of the terminal cockpit.
//! A card's number is its place in the order of the tree that the API gives, from 1. Each row
//! carries the agent's duration beside its cost: time does not add up along the tree, cost does.
//! The line of a run started by hand whose sessions all ended says `quiet since 14:02, closes
//! 15:02` for its state, and once it closed `closed 15:02`, in the zone of the installation.
//! A span that runs to now runs to the `at` of the answer, as the command line reads no clock for a
//! figure. An observed placement has no tier, and the row shows its model in its place; an agent
//! inside its parent's session has no generation. Where the cards do not fit 80 columns whole, the
//! node, then the requests, then the generation give way before a name is cut. A column that no
//! card fills is left out: the node and the account where the daemon does not serve the lists that
//! name them, as the walking skeleton's. `--mermaid` prints the same tree as Mermaid text
//! ([`mermaid::of`]), and clashes with `--json`, which prints `GET /v1/runs/<run>/tree` as the
//! daemon gave it.
//!
//! A run that the name or the id does not find ends the command with 4, as does a log with no
//! run yet where no run is named, or none but empty ones, which it counts.

pub mod mermaid;

use std::collections::BTreeMap;

use hive_api::contract::resource::Resource;
use hive_api::contract::views::{
    AccountPage, AccountView, AgentView, Installation, NodePage, NodeView, One, RunTree, RunView,
    SessionState, SessionView, SiftedRuns,
};
use hive_core::cost::Count;
use hive_core::id::{AgentId, RunId};
use hive_core::placement::PlacementFields;
use hive_core::spine::{AgentOutcome, Hosting};

use super::code::Code;
use super::look::cockpit::{self, card_word, row_word};
use super::look::{Fault, Look};
use super::out::Style;
use super::out::text::{Align, Column, Table, WIDTH, cut, printable};
use super::runs::without_empty;
use super::words::{Call, Command, Kind, Run, Value, Word};

/// The most that a command waits for each step of a request, by the name that the walking skeleton
/// gave it here: [`super::client::WAIT`]. `hive open` (B17) asks with it by this name.
pub use super::client::WAIT;

/// The command.
pub const COMMAND: Command = Command {
    name: "tree",
    phase: 1,
    block: "B15",
    kind: Kind::Look,
    about: "One run as a tree of cards, with their durations and cost.",
    words: &[
        Word {
            name: "<run>",
            value: Value::Run,
            many: false,
            required: false,
            about: "The run, by its id or its name: the newest run where none is named.",
        },
        Word {
            name: "--mermaid",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Prints the tree as Mermaid text, for a ticket.",
        },
    ],
    clashes: &[("--mermaid", "--json")],
    subcommands: &[],
    run: Run::Parsed(run),
};

/// The routes that it asks: the run of a name, its tree, and the lists that name its nodes and
/// accounts.
pub const ASKS: &[&str] = &["runs.list", "runs.tree", "nodes.list", "accounts.list"];

/// What `hive tree` read: the tree, and what names its nodes and accounts.
#[derive(Clone, Debug)]
pub struct Read {
    /// `GET /v1/installation`, whose zone the page takes.
    pub installation: Installation,
    /// `GET /v1/runs/<run>/tree`.
    pub tree: One<RunTree>,
    /// The items of `GET /v1/nodes`.
    pub nodes: Vec<NodeView>,
    /// The items of `GET /v1/accounts`.
    pub accounts: Vec<AccountView>,
}

/// The columns of the cards.
const COLUMNS: [Column; 10] = [
    Column {
        head: "#",
        align: Align::Right,
        shrinks: false,
    },
    Column {
        head: "agent",
        align: Align::Left,
        shrinks: true,
    },
    Column {
        head: "state",
        align: Align::Left,
        shrinks: false,
    },
    Column {
        head: "took",
        align: Align::Right,
        shrinks: false,
    },
    Column {
        head: "cost",
        align: Align::Left,
        shrinks: false,
    },
    Column {
        head: "req",
        align: Align::Right,
        shrinks: false,
    },
    Column {
        head: "tier",
        align: Align::Left,
        shrinks: true,
    },
    Column {
        head: "account",
        align: Align::Left,
        shrinks: true,
    },
    Column {
        head: "node",
        align: Align::Left,
        shrinks: true,
    },
    Column {
        head: "gen",
        align: Align::Left,
        shrinks: false,
    },
];

/// The column of the state, which is marked where a card waits for the person.
const STATE: usize = 2;

/// The columns that give way, in this order, where a tree does not fit 80 columns whole: the
/// node, then the requests, then the generation, so that the names stand whole.
const GIVE_WAY: [usize; 3] = [8, 5, 9];

/// The text of `hive tree`: a line for the run, then the heads and a row for each card, within 80
/// columns.
pub fn page(read: &Read) -> String {
    page_in(read, Style::PLAIN)
}

/// [`page`], with the marks coloured where `style` colours.
pub fn page_in(read: &Read, style: Style) -> String {
    let tree = &read.tree;
    let mut loaded = cockpit::answered(&read.installation, &tree.cursor, tree.at);
    loaded.nodes.clone_from(&read.nodes);
    loaded.accounts.clone_from(&read.accounts);
    let run = &tree.item.run;
    if run.run.end.is_none() {
        loaded.live.push(run.clone());
    } else {
        loaded.ended_today.push(run.clone());
    }
    loaded.trees = BTreeMap::from([(run.run.id, tree.clone())]);
    let page = cockpit::page(&loaded);
    let Some(block) = page.runs.first() else {
        return String::new();
    };
    let row = &block.row;
    let (state, mark) = row_word(row);
    let mut head = vec![
        printable(&row.name).into_owned(),
        printable(&row.project).into_owned(),
        state.clone(),
        row.duration.clone(),
        row.cost.clone(),
        format!("agents {}", row.agent_time),
    ];
    if let Some(tasks) = &row.tasks {
        head.push(format!("tasks {tasks}"));
    }
    let line = head.join(" \u{b7} ");
    let line = cut(&line, WIDTH).into_owned();
    let mut text = match mark {
        Some(mark) if style.colour => line.replacen(&state, &style.marked(mark, &state), 1),
        _ => line,
    };
    text.push('\n');
    let mut table = Table::new(&COLUMNS);
    table.give_way(&GIVE_WAY);
    for (card, view) in block.cards.iter().zip(&tree.item.agents) {
        let (state, mark) = card_word(&card.state);
        table.row(vec![
            card.branch.number.to_string(),
            printable(&format!("{}{}", card.branch.prefix, card.name)).into_owned(),
            state,
            card.duration.clone(),
            card.cost.clone(),
            view.requests.get().to_string(),
            printable(&card.tier).into_owned(),
            printable(&card.account).into_owned(),
            printable(&card.node).into_owned(),
            card.generation.clone(),
        ]);
        if let Some(mark) = mark {
            table.mark(STATE, mark);
        }
    }
    if !table.is_empty() {
        text.push_str(&table.render_in(WIDTH, style));
    }
    text
}

/// What the row of an agent says of its state: its outcome where it ended, else the state of its
/// current session, else `running`.
fn state(tree: &RunTree, view: &AgentView) -> &'static str {
    if let Some(end) = &view.agent.end {
        return match end.outcome {
            AgentOutcome::Done => "done",
            AgentOutcome::Stopped => "stopped",
            AgentOutcome::Closed => "closed",
        };
    }
    let session = tree
        .sessions
        .iter()
        .find(|session| Some(session.session.id) == view.current);
    match session.map(|session| session.state) {
        None | Some(SessionState::Running) => "running",
        Some(SessionState::Starting) => "starting",
        Some(SessionState::Idle) => "idle",
        Some(SessionState::Waiting) => "waiting",
        Some(SessionState::Compacting) => "compacting",
        Some(SessionState::Ended) => "ended",
        Some(SessionState::Lost) => "lost",
        Some(SessionState::Other) => "other",
    }
}

/// The bare text of a tree, as the walking skeleton printed it (B07): one line for the run, and one
/// row for each agent in the order of the tree, a child under its parent with the branches that
/// lead to it, its harness, its generation and its state. `hive tree` prints [`page`]; the bare
/// text stays for the tests of other blocks that read a tree through it: those of the daemon
/// (`daemon/hub.rs`), and the cockpit's test that its branches are those of `hive tree`
/// (`tests/tui/snapshot.rs`), which [`page`] draws by the same rule (`hive_tui::page::tree`).
pub fn render(tree: &RunTree) -> String {
    let mut rows: Vec<[String; 4]> = Vec::new();
    // The agents above the row, from the top, each with whether it is the last of its siblings.
    let mut open: Vec<(AgentId, bool)> = Vec::new();
    for (at, view) in tree.agents.iter().enumerate() {
        while open
            .last()
            .is_some_and(|(parent, _)| Some(*parent) != view.agent.parent)
        {
            open.pop();
        }
        let last = !tree.agents[at + 1..]
            .iter()
            .any(|later| later.agent.parent == view.agent.parent);
        let mut label = String::new();
        for (_, ended) in open.iter().skip(1) {
            label.push_str(if *ended { "   " } else { "|  " });
        }
        if !open.is_empty() {
            label.push_str(if last { "`- " } else { "|- " });
        }
        label.push_str(view.agent.name.as_str());
        open.push((view.agent.id, last));
        let session = tree
            .sessions
            .iter()
            .find(|session| Some(session.session.id) == view.current);
        let (harness, generation) = match (view.agent.hosting, session) {
            (Hosting::OwnSession, Some(session)) => (
                harness_of(session).to_owned(),
                format!("g{}", view.generations),
            ),
            (Hosting::InSession, _) => ("in-session".to_owned(), String::new()),
            (Hosting::OwnSession, None) => (String::new(), String::new()),
        };
        rows.push([label, harness, generation, state(tree, view).to_owned()]);
    }
    let mut text = header(&tree.run);
    let mut widths = [0; 4];
    for row in &rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }
    for row in &rows {
        let mut line = String::from(" ");
        for (width, cell) in widths.iter().zip(row) {
            line.push(' ');
            line.push_str(cell);
            line.extend(core::iter::repeat_n(' ', width - cell.chars().count() + 1));
        }
        text.push_str(line.trim_end());
        text.push('\n');
    }
    text
}

fn harness_of(session: &SessionView) -> &str {
    match &*session.session.placement {
        PlacementFields::Observed { harness, .. } | PlacementFields::Chosen { harness, .. } => {
            harness.as_str()
        }
    }
}

fn header(run: &RunView) -> String {
    let agents = match run.agents {
        1 => "1 agent".to_owned(),
        n => format!("{n} agents"),
    };
    format!(
        "{} · {} · {agents} · needs you: {}\n",
        run.run.name.as_str(),
        run.project_path,
        run.needs_you
    )
}

/// The id of the run that `named` names: an id as it is, a name as the newest run of that name,
/// and none as the newest run. `Err` holds the code and the sentence where none is found.
pub(crate) fn find(look: &Look<'_>, named: Option<&str>) -> Result<RunId, Found> {
    if let Some(id) = named.and_then(|text| text.parse::<RunId>().ok()) {
        return Ok(id);
    }
    let mut params = vec![("limit", "1".to_owned())];
    if let Some(name) = named {
        params.push(("name", name.to_owned()));
    } else {
        params.extend(without_empty(look));
    }
    let page = look
        .get::<SiftedRuns>("runs.list", "/v1/runs", &params)
        .map_err(Found::Fault)?;
    page.typed
        .items
        .first()
        .map(|view| view.run.id)
        .ok_or_else(|| {
            Found::Missing(named.map_or_else(
                || match page.typed.left_out.map_or(0, Count::get) {
                    0 => "The log holds no run yet.".to_owned(),
                    left_out => format!(
                        "The log holds no run in which something was asked, and {left_out} in which nothing was: hive runs --empty lists them."
                    ),
                },
                |name| format!("No run is named \"{}\".", printable(name)),
            ))
        })
}

/// Why no run was found.
pub(crate) enum Found {
    /// An ask failed.
    Fault(Fault),
    /// No run has the name, or there is no run.
    Missing(String),
}

fn run(call: &mut Call<'_, '_>) -> Code {
    let Some(look) = call.look else {
        return Code::Failed;
    };
    let id = match find(look, call.parsed.one("<run>")) {
        Ok(id) => id,
        Err(Found::Fault(fault)) => return call.fault(&fault),
        Err(Found::Missing(sentence)) => {
            let _ = writeln!(call.errors, "{}: {sentence}", call.command());
            return Code::NotThere;
        }
    };
    let tree = match look.get::<One<RunTree>>("runs.tree", &format!("/v1/runs/{id}/tree"), &[]) {
        Ok(tree) => tree,
        Err(fault) => return call.fault(&fault),
    };
    if call.parsed.json() {
        return call.show(&tree.raw, |_| String::new());
    }
    if call.parsed.flag("--mermaid") {
        let text = mermaid::of(&tree.typed.item);
        return call.show(&tree.raw, |_| text);
    }
    // The lists that name the nodes and the accounts, where the daemon serves them: a card of a
    // node or an account that no list names shows its id, as in the cockpit.
    let nodes = if look.serves(Resource::Nodes) {
        match look.get::<NodePage>("nodes.list", "/v1/nodes", &[]) {
            Ok(nodes) => nodes.typed.items,
            Err(fault) => return call.fault(&fault),
        }
    } else {
        Vec::new()
    };
    let accounts = if look.serves(Resource::Accounts) {
        match look.get::<AccountPage>("accounts.list", "/v1/accounts", &[]) {
            Ok(accounts) => accounts.typed.items,
            Err(fault) => return call.fault(&fault),
        }
    } else {
        Vec::new()
    };
    let read = Read {
        installation: look.installation.typed.clone(),
        tree: tree.typed,
        nodes,
        accounts,
    };
    call.show(&tree.raw, |style| page_in(&read, style))
}

#[cfg(test)]
mod tests {
    use std::process::ExitCode;

    use hive_api::contract::views::{
        AgentTime, AgentView, CostSum, Installation, One, RunTree, RunView, SessionState,
        SessionView,
    };
    use hive_core::actor::Actor;
    use hive_core::cost::{Count, Money, TokenCounts};
    use hive_core::id::{AgentId, NodeId, PersonId, ProjectId, RunId, SessionId, WorkspaceId};
    use hive_core::placement::{Placement, PlacementFields};
    use hive_core::spine::{
        Agent, AgentEnd, AgentFields, AgentOutcome, EndCause, Generation, Hosting, Run, RunEnd,
        RunFields, RunOutcome, Session, SessionEnd, SessionFields, Shape, Trigger,
    };
    use hive_core::time::{Duration, Timestamp};
    use serde_json::json;

    use super::{Read, mermaid, page, render};
    use crate::cli::code::Code;
    use crate::cli::look::fake::{self, Fake, ran};
    use crate::cli::tests::ran as dispatched;

    fn id<T: core::str::FromStr>(n: u16) -> T {
        format!("019af463-8f9b-7{n:03x}-8203-040506070809")
            .parse()
            .unwrap_or_else(|_| panic!("the id {n} reads"))
    }

    fn at() -> Timestamp {
        Timestamp::from_unix_millis(1_893_484_800_000).expect("a time")
    }

    fn run_view(agents: u32) -> RunView {
        let person: PersonId = id(900);
        let project: ProjectId = id(901);
        RunView {
            run: Run::new(RunFields {
                id: id::<RunId>(1),
                project,
                name: "session-coordina".parse().expect("a name"),
                trigger: Trigger::Person,
                parent: None,
                step: None,
                r#loop: None,
                started_by: Actor::Person { person },
                owner: person,
                shape: Some(Shape::OneAgent {}),
                ticket: None,
                started_at: at(),
                end: None,
            })
            .expect("a run"),
            project_path: "unfiled".to_owned(),
            duration: Duration::ZERO,
            agent_time: Duration::ZERO,
            cost: CostSum::default(),
            requests: Count::ZERO,
            agents,
            needs_you: 0,
            tasks: None,
            quiet_since: None,
            closes_at: None,
        }
    }

    /// An agent of run 1, named, under its parent, hosted so, ended with `outcome` or not, with
    /// `generations` sessions whose last is its current one.
    fn agent(
        number: u16,
        parent: Option<u16>,
        name: &str,
        hosting: Hosting,
        outcome: Option<AgentOutcome>,
        generations: u32,
    ) -> AgentView {
        let fields = AgentFields {
            id: id(number),
            run: id(1),
            parent: parent.map(id),
            step: None,
            template: None,
            name: name.parse().expect("a name"),
            role: None,
            hosting,
            end: outcome.map(|outcome| AgentEnd { at: at(), outcome }),
        };
        AgentView {
            agent: Agent::new(fields).expect("an agent"),
            project: id(901),
            started_at: Some(at()),
            current: (generations > 0).then(|| id(number + 100 * generations as u16)),
            generations,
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
        }
    }

    /// The session of generation `generation` of the agent `number`, ended or not.
    fn session(number: u16, generation: u32, ended: bool) -> SessionView {
        let node: NodeId = id(902);
        let workspace: WorkspaceId = id(903);
        let fields = SessionFields {
            id: id::<SessionId>(number + 100 * generation as u16),
            agent: id::<AgentId>(number),
            generation: Generation::new(generation).expect("a generation"),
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
            started_at: at(),
            end: ended.then(|| SessionEnd {
                at: at(),
                cause: EndCause::Closed {},
            }),
        };
        SessionView {
            session: Session::new(fields).expect("a session"),
            run: id(1),
            project: id(901),
            state: if ended {
                SessionState::Ended
            } else {
                SessionState::Starting
            },
            since: at(),
            idle_for: None,
            cache: None,
            context: None,
            compactions: Count::ZERO,
            cost: CostSum::default(),
            requests: Count::ZERO,
            tokens: TokenCounts::ZERO,
            run_by_hive: false,
            taken_since: None,
            goes_on_in_hive: false,
        }
    }

    /// A coordinator with two workers, the first with two workers of its own and the second with
    /// one: three levels, with a branch that goes on past a row and one that has ended.
    fn three_levels() -> RunTree {
        let agents = vec![
            agent(1, None, "coordinator", Hosting::OwnSession, None, 1),
            agent(2, Some(1), "explore", Hosting::InSession, None, 0),
            agent(
                3,
                Some(2),
                "reader",
                Hosting::InSession,
                Some(AgentOutcome::Done),
                0,
            ),
            agent(4, Some(2), "writer", Hosting::InSession, None, 0),
            agent(5, Some(1), "reviewer", Hosting::OwnSession, None, 2),
            agent(
                6,
                Some(5),
                "checker",
                Hosting::InSession,
                Some(AgentOutcome::Stopped),
                0,
            ),
        ];
        RunTree {
            run: run_view(6),
            agents,
            sessions: vec![
                session(1, 1, false),
                session(5, 1, true),
                session(5, 2, true),
            ],
        }
    }

    /// What the command read of `tree`, at the time of the tree, with the node of its sessions
    /// named and no account listed.
    fn read(tree: RunTree) -> Read {
        let installation: Installation =
            serde_json::from_value(fake::installation("UTC")).expect("an installation");
        Read {
            installation,
            tree: One {
                cursor: "store.1".parse().expect("a cursor"),
                at: at(),
                item: tree,
            },
            nodes: vec![
                serde_json::from_value(json!({
                    "node": id::<NodeId>(902),
                    "name": "laptop",
                    "home": true,
                    "state": "online",
                    "seen_at": null,
                    "live_sessions": 1,
                    "narrowed_sessions": null,
                    "harnesses": [],
                }))
                .expect("a node"),
            ],
            accounts: Vec::new(),
        }
    }

    /// A fake daemon that holds the run of `three_levels` by its id and by its name.
    fn daemon() -> Fake {
        let tree = three_levels();
        let run = tree.run.clone();
        let one = json!({"cursor": "store.1", "at": fake::AT, "item": tree});
        Fake::new()
            .with(
                "/v1/runs?limit=1",
                fake::page(json!([serde_json::to_value(&run).expect("a run")])),
            )
            .with("/v1/runs?limit=1&name=nobody", fake::page(json!([])))
            .with(&format!("/v1/runs/{}/tree", id::<RunId>(1)), one)
    }

    #[test]
    fn render_draws_the_branches_of_three_levels() {
        assert_eq!(
            render(&three_levels()),
            "session-coordina · unfiled · 6 agents · needs you: 0\n\
             \x20 coordinator    claude-code  g1  starting\n\
             \x20 |- explore     in-session       running\n\
             \x20 |  |- reader   in-session       done\n\
             \x20 |  `- writer   in-session       running\n\
             \x20 `- reviewer    claude-code  g2  ended\n\
             \x20    `- checker  in-session       stopped\n"
        );
    }

    #[test]
    fn render_ends_each_line_with_a_line_feed_and_no_space() {
        let mut alone = three_levels();
        alone.agents.truncate(1);
        alone.run.agents = 1;
        // An agent of its own session before its first session leaves its harness and its
        // generation empty.
        let mut waiting = three_levels();
        waiting
            .agents
            .push(agent(7, Some(1), "waiting", Hosting::OwnSession, None, 0));
        waiting.run.agents = 7;
        for tree in [three_levels(), alone.clone(), waiting] {
            let text = render(&tree);
            assert!(text.ends_with('\n'), "{text:?} ends with a line feed");
            assert!(!text.contains('\r'), "{text:?} holds no carriage return");
            for line in text.split_terminator('\n') {
                assert_eq!(
                    line.trim_end(),
                    line,
                    "the line {line:?} ends with no space"
                );
            }
            assert_eq!(
                text.lines().count(),
                tree.agents.len() + 1,
                "one line for the run and one for each agent"
            );
        }
        assert!(
            render(&three_levels()).starts_with("session-coordina · unfiled · 6 agents ·"),
            "the line of the run counts its agents"
        );
        assert!(
            render(&alone).starts_with("session-coordina · unfiled · 1 agent ·"),
            "one agent is one agent"
        );
    }

    #[test]
    fn the_text_is_the_cockpits_page_of_the_run() {
        assert_eq!(
            page(&read(three_levels())),
            "session-coordina \u{b7} unfiled \u{b7} running \u{b7} <1m \u{b7} $0.00 \u{b7} agents <1m\n\
             \x20#  agent          state       took  cost   req  node    gen\n\
             \x201  coordinator    starting     <1m  $0.00    0  laptop  g1\n\
             \x202  |- explore     running      <1m  $0.00    0\n\
             \x203  |  |- reader   done         <1m  $0.00    0\n\
             \x204  |  `- writer   running      <1m  $0.00    0\n\
             \x205  `- reviewer    no session   <1m  $0.00    0  laptop  g2\n\
             \x206     `- checker  stopped      <1m  $0.00    0\n"
        );
    }

    /// The line of a run started by hand says where it stands: quiet since the last end of its
    /// sessions and when it closes, and once it closed, when, in the zone of the installation.
    #[test]
    fn the_line_of_a_run_started_by_hand_says_when_it_went_quiet_and_when_it_closes() {
        let hour = Duration::from_millis(3_600_000).expect("an hour");
        let closes = at().checked_add(hour).expect("a time");
        let mut quiet = three_levels();
        quiet.run.quiet_since = Some(at());
        quiet.run.closes_at = Some(closes);
        let mut closed = quiet.clone();
        let mut fields = closed.run.run.clone().into_fields();
        fields.end = Some(RunEnd {
            at: closes,
            outcome: RunOutcome::Closed,
        });
        closed.run.run = Run::new(fields).expect("a run");
        let heads: Vec<String> = [quiet, closed]
            .into_iter()
            .map(|tree| {
                page(&read(tree))
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .to_owned()
            })
            .collect();
        assert_eq!(
            heads,
            [
                // The line holds 80 columns, and the time of the agents gives way at its end.
                "session-coordina \u{b7} unfiled \u{b7} quiet since 08:00, closes 09:00 \u{b7} <1m \u{b7} $0.00 \u{b7} ag~",
                "session-coordina \u{b7} unfiled \u{b7} closed 09:00 \u{b7} <1m \u{b7} $0.00 \u{b7} agents <1m",
            ]
        );
    }

    #[test]
    fn the_text_ends_each_line_with_a_line_feed_and_fits_80_columns() {
        let mut alone = three_levels();
        alone.agents.truncate(1);
        alone.run.agents = 1;
        // An agent of its own session before its first session leaves its generation empty.
        let mut waiting = three_levels();
        waiting
            .agents
            .push(agent(7, Some(1), "waiting", Hosting::OwnSession, None, 0));
        waiting.run.agents = 7;
        for tree in [three_levels(), alone, waiting] {
            let cards = tree.agents.len();
            let text = page(&read(tree));
            assert!(text.ends_with('\n'), "{text:?} ends with a line feed");
            assert!(!text.contains('\r'), "{text:?} holds no carriage return");
            for line in text.split_terminator('\n') {
                assert_eq!(
                    line.trim_end(),
                    line,
                    "the line {line:?} ends with no space"
                );
                assert!(
                    crate::cli::out::text::width_of(line) <= crate::cli::out::text::WIDTH,
                    "{line:?} fits 80 columns"
                );
            }
            assert_eq!(
                text.lines().count(),
                cards + 2,
                "one line for the run, one for the heads and one for each card"
            );
        }
    }

    #[test]
    fn tree_numbers_cards_in_the_order_of_the_api() {
        // The API gives a child after its parent, and a later sibling after the subtree of the
        // one before it: the number is the place in that order, whatever the ids say.
        let text = page(&read(three_levels()));
        let rows: Vec<(String, String)> = text
            .lines()
            .skip(2)
            .map(|line| {
                let mut words = line.split_whitespace();
                let number = words.next().unwrap_or_default().to_owned();
                let name = words
                    .find(|word| word.chars().all(|c| c.is_ascii_lowercase()))
                    .unwrap_or_default()
                    .to_owned();
                (number, name)
            })
            .collect();
        let names = [
            "coordinator",
            "explore",
            "reader",
            "writer",
            "reviewer",
            "checker",
        ];
        assert_eq!(
            rows,
            names
                .iter()
                .enumerate()
                .map(|(at, name)| ((at + 1).to_string(), (*name).to_owned()))
                .collect::<Vec<_>>()
        );
        let mermaid = mermaid::of(&three_levels());
        assert_eq!(
            mermaid,
            "flowchart TB\n\
             \x20   a1[\"coordinator<br/>#lt;1m \u{b7} $0.00\"]\n\
             \x20   a2[\"explore<br/>#lt;1m \u{b7} $0.00\"]\n\
             \x20   a3[\"reader<br/>#lt;1m \u{b7} $0.00\"]\n\
             \x20   a4[\"writer<br/>#lt;1m \u{b7} $0.00\"]\n\
             \x20   a5[\"reviewer<br/>#lt;1m \u{b7} $0.00\"]\n\
             \x20   a6[\"checker<br/>#lt;1m \u{b7} $0.00\"]\n\
             \x20   a1 --> a2\n\
             \x20   a2 --> a3\n\
             \x20   a2 --> a4\n\
             \x20   a1 --> a5\n\
             \x20   a5 --> a6\n",
            "Mermaid numbers its nodes as the text numbers its cards"
        );
    }

    #[test]
    fn tree_rows_carry_duration_beside_cost() {
        let mut tree = three_levels();
        tree.agents[1].time.total = Duration::from_millis(47 * 60 * 1000).expect("a span");
        tree.agents[1].cost = CostSum {
            money: Money::from_micros(3_190_000).expect("a sum"),
            unpriced: Count::new(1).expect("a count"),
        };
        tree.agents[1].requests = Count::new(96).expect("a count");
        let text = page(&read(tree));
        // The run, the heads, the coordinator, then explore.
        let row = text.lines().nth(3).expect("the row of explore");
        assert!(row.starts_with(" 2  |- "), "{text}");
        assert!(
            row.contains("47m  $3.19 +1 unpriced   96"),
            "the duration stands beside the cost, and the requests after: {row:?}"
        );
        let heads = text.lines().nth(1).expect("the heads");
        assert!(heads.contains("took  cost"), "{heads:?}");
    }

    #[test]
    fn a_run_is_named_by_its_id_or_its_newest_name() {
        let tree = format!("/v1/runs/{}/tree", id::<RunId>(1));
        let id_text = id::<RunId>(1).to_string();
        for (words, asked) in [
            (vec!["tree", id_text.as_str()], vec![tree.clone()]),
            (
                vec!["tree", "session-coordina"],
                vec![
                    "/v1/runs?limit=1&name=session-coordina".to_owned(),
                    tree.clone(),
                ],
            ),
            (
                vec!["tree"],
                vec!["/v1/runs?limit=1&empty=false".to_owned(), tree.clone()],
            ),
        ] {
            let daemon = daemon().with(
                "/v1/runs?limit=1&name=session-coordina",
                fake::page(json!([
                    serde_json::to_value(three_levels().run).expect("a run")
                ])),
            );
            let (code, output, errors) = ran(&daemon, &words);
            assert_eq!((code, errors.as_str()), (Code::Done, ""), "{words:?}");
            assert!(output.starts_with("session-coordina \u{b7} "), "{output}");
            let mut seen = daemon.asked();
            seen.retain(|target| !target.starts_with("/v1/installation"));
            seen.truncate(asked.len());
            assert_eq!(seen, asked, "hive {}", words.join(" "));
        }
        let (code, output, errors) = ran(&daemon(), &["tree", "nobody"]);
        assert_eq!(code, Code::NotThere);
        assert_eq!(code.number(), 4);
        assert!(output.is_empty());
        assert_eq!(errors, "hive tree: No run is named \"nobody\".\n");
        let empty = Fake::new();
        let (code, _, errors) = ran(&empty, &["tree"]);
        assert_eq!(
            (code, errors.as_str()),
            (Code::NotThere, "hive tree: The log holds no run yet.\n")
        );
        let mut page = fake::page(json!([]));
        page["left_out"] = json!(281);
        let (code, _, errors) = ran(&Fake::new().with("/v1/runs", page), &["tree"]);
        assert_eq!(
            (code, errors.as_str()),
            (
                Code::NotThere,
                "hive tree: The log holds no run in which something was asked, and 281 in which nothing was: hive runs --empty lists them.\n"
            )
        );
        // A daemon of a revision before the parameter is not asked with it.
        let mut older = fake::installation("UTC");
        older["api"]["revision"] = json!(hive_api::contract::query::EMPTY_FROM - 1);
        let older = Fake::new().with("/v1/installation", older);
        let _ = ran(&older, &["tree"]);
        assert_eq!(older.asked(), ["/v1/installation", "/v1/runs?limit=1"]);
        let missing = daemon().refusing(&tree, 404, "not_found");
        let (code, _, errors) = ran(&missing, &["tree", &id_text]);
        assert_eq!(code, Code::NotThere, "{errors}");
    }

    #[test]
    fn tree_asks_no_list_that_the_daemon_does_not_serve() {
        let id_text = id::<RunId>(1).to_string();
        let (code, _, _) = ran(&daemon(), &["tree", &id_text]);
        assert_eq!(code, Code::Done);
        assert!(daemon().asked().is_empty(), "a new fake has asked nothing");
        let full = daemon();
        let _ = ran(&full, &["tree", &id_text]);
        assert_eq!(
            full.asked()[2..],
            ["/v1/nodes", "/v1/accounts"],
            "the lists that name the nodes and the accounts"
        );
        // The walking skeleton serves the installation and the runs alone.
        let mut installation = fake::installation("UTC");
        installation["serves"] = json!(["installation", "runs"]);
        let skeleton = daemon().with("/v1/installation", installation);
        let (code, output, errors) = ran(&skeleton, &["tree", &id_text]);
        assert_eq!((code, errors.as_str()), (Code::Done, ""));
        assert_eq!(skeleton.asked().len(), 2, "{:?}", skeleton.asked());
        assert!(output.contains("coordinator"), "{output}");
    }

    #[test]
    fn mermaid_and_json_clash() {
        let (code, output, errors) = dispatched(&["tree", "--mermaid", "--json"], None);
        assert_eq!(code, ExitCode::from(Code::Words.number()));
        assert!(output.is_empty());
        assert!(
            errors.contains("--mermaid") && errors.contains("--json"),
            "{errors}"
        );
        let (code, output, _) = ran(&daemon(), &["tree", "--mermaid"]);
        assert_eq!(code, Code::Done);
        assert!(
            output.starts_with("flowchart TB\n    a1[\"coordinator<br/>"),
            "{output}"
        );
        let (code, output, _) = ran(&daemon(), &["tree", "--json"]);
        assert_eq!(code, Code::Done);
        let value: serde_json::Value = serde_json::from_str(&output).expect("one line of JSON");
        assert_eq!(value["item"]["run"]["run"]["name"], "session-coordina");
    }

    /// The tree shows the total of an agent alone, so `--json` is where the command line says that the
    /// time of its tools is not known.
    #[test]
    fn json_says_of_which_agent_the_time_of_the_tools_is_not_known() {
        let mut tree = three_levels();
        tree.agents[0].time.tools_unknown = true;
        let one = json!({"cursor": "store.1", "at": fake::AT, "item": tree});
        let daemon = daemon().with(&format!("/v1/runs/{}/tree", id::<RunId>(1)), one);
        let (code, output, _) = ran(&daemon, &["tree", "--json"]);
        assert_eq!(code, Code::Done);
        let value: serde_json::Value = serde_json::from_str(&output).expect("one line of JSON");
        assert_eq!(value["item"]["agents"][0]["time"]["tools_unknown"], true);
        assert_eq!(
            value["item"]["agents"][1]["time"].get("tools_unknown"),
            None,
            "it is left out where the time is known"
        );
    }

    #[test]
    fn tree_without_a_daemon_says_so_and_ends_with_3() {
        let home = hive_testkit::runner::home::Home::new("tree").expect("a home of the test");
        let (code, output, errors) = dispatched(&["tree"], Some(home.folder()));
        assert_eq!(code, ExitCode::from(Code::NoDaemon.number()));
        assert_eq!(Code::NoDaemon.number(), 3);
        assert!(output.is_empty(), "nothing is printed");
        assert_eq!(
            errors,
            format!(
                "hive tree: No daemon runs in the home {}: start it with hive daemon start.\n",
                home.folder().display()
            )
        );
    }

    #[test]
    fn tree_says_that_a_server_without_the_proof_is_not_the_daemon_of_its_home() {
        use std::io::{Read as _, Write as _};
        use std::net::{Ipv4Addr, TcpListener};

        use hive_api::contract::MAJOR;
        use hive_api::contract::door::{ApiFile, Token};
        use hive_api::contract::proof::ProofKey;
        use hive_testkit::runner::home::Home;

        use crate::daemon::home::write_api_file;

        let home = Home::new("tree").expect("a home of the test");
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("the test binds a port");
        let port = listener.local_addr().expect("a bound port").port();
        write_api_file(
            home.folder(),
            &ApiFile {
                api: MAJOR,
                port,
                token: Token::from_bytes([7; 32]),
                proof: ProofKey::from_bytes([8; 32]),
            },
        )
        .expect("api.json is written");
        // A server on the port of a stale api.json, which answers the first request with a page
        // of runs and no proof. It ends after that one connection.
        std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(30)));
            let mut head = Vec::new();
            let mut byte = [0; 1];
            while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n == 1) {
                head.push(byte[0]);
            }
            let body = r#"{"items":[],"next":null}"#;
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        });
        let (code, output, errors) = dispatched(&["tree"], Some(home.folder()));
        assert_eq!(
            code,
            ExitCode::from(Code::NoDaemon.number()),
            "a server that is not the daemon of the home is no daemon"
        );
        assert!(
            output.is_empty(),
            "nothing of the answer is printed: {output}"
        );
        assert_eq!(
            errors,
            format!(
                "hive tree: The server at 127.0.0.1:{port} is not the daemon of this home: its answer does not carry the proof of api.json.\n"
            )
        );
    }

    #[test]
    fn tree_says_that_an_api_json_that_others_may_change_is_not_the_users_own() {
        use std::net::{Ipv4Addr, TcpListener};

        use hive_api::contract::MAJOR;
        use hive_api::contract::door::{API_FILE, ApiFile, Token};
        use hive_api::contract::proof::ProofKey;
        use hive_testkit::runner::home::Home;

        use crate::daemon::home::testing::let_others_write;
        use crate::daemon::home::write_api_file;

        let home = Home::new("tree").expect("a home of the test");
        let gone = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("the test binds a port");
        let port = gone.local_addr().expect("a bound port").port();
        drop(gone);
        write_api_file(
            home.folder(),
            &ApiFile {
                api: MAJOR,
                port,
                token: Token::from_bytes([7; 32]),
                proof: ProofKey::from_bytes([8; 32]),
            },
        )
        .expect("api.json is written");
        // As an api.json that another user put into a home that they may write.
        let_others_write(&home.folder().join(API_FILE));
        let (code, output, errors) = dispatched(&["tree"], Some(home.folder()));
        assert_eq!(code, ExitCode::from(Code::Failed.number()));
        assert!(output.is_empty(), "nothing is printed");
        assert_eq!(
            errors,
            format!(
                "hive tree: The api.json of {} is not this user's own: others may change it.\n",
                home.folder().display()
            ),
            "the command names the home and says why its api.json names no daemon of the user's own (the module doc of daemon/home.rs, The readers)"
        );
    }
}
