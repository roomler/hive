//! `hive cache`: the sessions that have not ended, the soonest to go cold first, with what a cold
//! start would cost.
//!
//! ```text
//!  #  agent        run        state    cache     lifetime  cold start  ctx
//!  1  coordinator  ep-7       idle     warm 5m   1h00m     $1.80        1%
//!  2  editor-1     ep-7       waiting  warm 15m  5m        $0.40        3%
//!  3  cutter       trailer-2  running  no cache  -         -            -
//! ```
//!
//! The card is the session's cache as the API gives it, the clock that a request of the session
//! moved last (B10's D19): warm with the time left to `cold_at`, or cold, or `no cache` where no
//! request wrote one. A cold start whose price is not known shows its unpriced requests, never
//! nothing. The order of the text is by `cold_at`, the soonest first and the sessions with no cache
//! last, then in the order of the API. A countdown runs from the `at` of the answer, as the command
//! line reads no clock for a figure. A state is in the words of `hive sessions` and `hive inbox`,
//! and the cards read the most sessions that one page holds, and say on their last line where more
//! run than they show. The agents and the runs are named by `agents.list` for each run of the
//! sessions and by the runs that have not ended; one that they do not hold shows its id. With
//! `--json` it prints the page of `GET /v1/sessions` as the daemon gave it, in the order of the
//! API.

use std::collections::BTreeSet;

use hive_api::contract::query::Paging;
use hive_api::contract::views::{AgentPage, AgentView, RunPage, RunView, SessionPage, SessionView};
use hive_core::time::Timestamp;

use super::code::Code;
use super::look::Fault;
use super::out::figure;
use super::out::text::{Align, Column, Table, WIDTH, printable};
use super::out::{Mark, Style};
use super::words::{Call, Command, Kind, Run};

/// The command.
pub const COMMAND: Command = Command {
    name: "cache",
    phase: 1,
    block: "B15",
    kind: Kind::Look,
    about: "Sessions about to go cold, and what a cold start would cost.",
    words: &[],
    clashes: &[],
    subcommands: &[],
    run: Run::Parsed(run),
};

/// The routes that it asks: the sessions of every state but `ended` and `lost`, and the agents
/// and runs that name them.
pub const ASKS: &[&str] = &["sessions.list", "agents.list", "runs.list"];

/// The states of a session that has not ended, as the query names them.
pub const NOT_ENDED: &str = "starting,running,idle,waiting,compacting";

/// The words of no session.
pub const NO_SESSION: &str = "No session runs.";

/// What the cards say on their last line where more sessions run than the one page that it read
/// holds.
pub const MORE: &str = "More sessions run than are shown here.";

/// The words of a session whose requests wrote no cache.
pub const NO_CACHE: &str = "no cache";

/// The columns.
const COLUMNS: [Column; 8] = [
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
        head: "run",
        align: Align::Left,
        shrinks: true,
    },
    Column {
        head: "state",
        align: Align::Left,
        shrinks: false,
    },
    Column {
        head: "cache",
        align: Align::Left,
        shrinks: false,
    },
    Column {
        head: "lifetime",
        align: Align::Left,
        shrinks: false,
    },
    Column {
        head: "cold start",
        align: Align::Left,
        shrinks: false,
    },
    Column {
        head: "ctx",
        align: Align::Right,
        shrinks: false,
    },
];

/// The column of the state, marked where the session waits for the person.
const STATE: usize = 3;

/// What names the agents and the runs of the sessions.
#[derive(Clone, Debug, Default)]
pub struct Names {
    /// The agents of the runs of the sessions.
    pub agents: Vec<AgentView>,
    /// The runs that have not ended.
    pub runs: Vec<RunView>,
}

/// The sessions in the order of the text: the soonest to go cold first, those with no cache last,
/// each group in the order of the API.
pub fn ordered(sessions: &[SessionView]) -> Vec<&SessionView> {
    let mut ordered: Vec<&SessionView> = sessions.iter().collect();
    ordered.sort_by_key(|session| {
        session
            .cache
            .as_ref()
            .map_or((true, None), |cache| (false, Some(cache.cold_at)))
    });
    ordered
}

/// The cache of a session at `at`: warm with its time left, cold, or none.
fn cache_cell(session: &SessionView, at: Timestamp) -> String {
    match &session.cache {
        None => NO_CACHE.to_owned(),
        Some(cache) if cache.warm => figure::countdown(at, cache.cold_at)
            .map_or_else(|| "cold".to_owned(), |left| format!("warm {left}")),
        Some(_) => "cold".to_owned(),
    }
}

/// The text of the cache cards, within 80 columns, the ids of agents and runs shown as they are.
pub fn render(page: &SessionPage) -> String {
    render_in(page, &Names::default(), Style::PLAIN)
}

/// The text of the cache cards, the agents and runs that `names` names shown by their names.
pub fn render_in(page: &SessionPage, names: &Names, style: Style) -> String {
    if page.items.is_empty() {
        return format!(" {NO_SESSION}\n");
    }
    let mut table = Table::new(&COLUMNS);
    for (at, session) in ordered(&page.items).into_iter().enumerate() {
        let agent = names
            .agents
            .iter()
            .find(|view| view.agent.id == session.session.agent)
            .map_or_else(
                || session.session.agent.to_string(),
                |view| view.agent.name.as_str().to_owned(),
            );
        let run = names
            .runs
            .iter()
            .find(|view| view.run.id == session.run)
            .map_or_else(
                || session.run.to_string(),
                |view| view.run.name.as_str().to_owned(),
            );
        let dash = || "-".to_owned();
        table.row(vec![
            (at + 1).to_string(),
            printable(&agent).into_owned(),
            printable(&run).into_owned(),
            super::sessions::state(session).to_owned(),
            cache_cell(session, page.at),
            session
                .cache
                .as_ref()
                .map_or_else(dash, |cache| figure::span(cache.lifetime)),
            session
                .cache
                .as_ref()
                .map_or_else(dash, |cache| figure::money(&cache.cold_start)),
            session
                .context
                .as_ref()
                .and_then(|context| context.share)
                .map_or_else(dash, figure::percent),
        ]);
        if session.needs_you() {
            table.mark(STATE, Mark::Waiting);
        }
    }
    let mut text = table.render_in(WIDTH, style);
    if page.next.is_some() {
        text.push_str(MORE);
        text.push('\n');
    }
    text
}

fn run(call: &mut Call<'_, '_>) -> Code {
    let Some(look) = call.look else {
        return Code::Failed;
    };
    let most = Paging::MOST.to_string();
    let page = match look.get::<SessionPage>(
        "sessions.list",
        "/v1/sessions",
        &[("state", NOT_ENDED.to_owned()), ("limit", most.clone())],
    ) {
        Ok(page) => page,
        Err(fault) => return call.fault(&fault),
    };
    let named = (|| -> Result<Names, Fault> {
        let mut names = Names::default();
        if page.typed.items.is_empty() {
            return Ok(names);
        }
        names.runs = look
            .get::<RunPage>(
                "runs.list",
                "/v1/runs",
                &[("ended", "false".to_owned()), ("limit", most.clone())],
            )?
            .typed
            .items;
        let runs: BTreeSet<_> = page.typed.items.iter().map(|session| session.run).collect();
        for run in runs {
            let agents = look.get::<AgentPage>(
                "agents.list",
                "/v1/agents",
                &[("run", run.to_string()), ("limit", most.clone())],
            )?;
            names.agents.extend(agents.typed.items);
        }
        Ok(names)
    })();
    match named {
        Ok(names) => call.show(&page.raw, |style| render_in(&page.typed, &names, style)),
        Err(fault) => call.fault(&fault),
    }
}

#[cfg(test)]
mod tests {
    use hive_core::id::RunId;
    use serde_json::json;

    use crate::cli::code::Code;
    use crate::cli::look::fake::{self, Fake, id, ran, session};

    #[test]
    fn cache_orders_the_soonest_cold_first() {
        let sessions = json!([
            session(1, (7, 21), "running", None, None),
            session(2, (7, 22), "idle", Some(40), Some(6)),
            session(3, (7, 23), "waiting", Some(5), Some(3)),
            session(4, (8, 24), "running", Some(-10), None),
        ]);
        let agents = json!([
            fake::agent_view(21, 7, "cutter"),
            fake::agent_view(22, 7, "coordinator"),
            fake::agent_view(23, 7, "editor-1"),
        ]);
        let daemon = Fake::new()
            .with("/v1/sessions", fake::page(sessions))
            .with(
                "/v1/runs?ended=false",
                fake::page(json!([fake::run_view(
                    7,
                    "ep-7",
                    "media",
                    60,
                    (0, 0),
                    3,
                    1,
                    None
                )])),
            )
            .with(
                &format!("/v1/agents?run={}", id::<RunId>(7)),
                fake::page(agents),
            );
        let (code, output, errors) = ran(&daemon, &["cache"]);
        assert_eq!((code, errors.as_str()), (Code::Done, ""));
        // The one that went cold first, then the soonest to go cold, and no cache last; an agent
        // and a run that no list names show their ids, cut.
        assert_eq!(
            output,
            " #  agent           run             state    cache     lifetime  cold start  ctx\n\
             \x201  019af463-8f9b~  019af463-8f9b~  running  cold      1h00m     $1.80         -\n\
             \x202  editor-1        ep-7            waiting  warm 5m   1h00m     $1.80        3%\n\
             \x203  coordinator     ep-7            idle     warm 40m  1h00m     $1.80        6%\n\
             \x204  cutter          ep-7            running  no cache  -         -             -\n"
        );
        assert!(
            daemon
                .asked()
                .contains(&format!("/v1/agents?run={}&limit=1000", id::<RunId>(8))),
            "the agents of each run of the sessions"
        );
        assert_eq!(
            daemon.asked()[1],
            "/v1/sessions?state=starting,running,idle,waiting,compacting&limit=1000"
        );
    }

    #[test]
    fn cache_names_a_state_as_sessions_does_and_says_where_more_run() {
        let mut waits = session(1, (7, 21), "idle", Some(40), None);
        waits["idle_for"] = json!("person");
        let mut page = fake::page(json!([waits]));
        let daemon = |page: serde_json::Value| {
            Fake::new()
                .with("/v1/sessions", page)
                .with("/v1/runs", fake::page(json!([])))
                .with("/v1/agents", fake::page(json!([])))
        };
        let (code, text, errors) = ran(&daemon(page.clone()), &["cache"]);
        assert_eq!((code, errors.as_str()), (Code::Done, ""));
        assert!(text.contains("idle for you"), "{text}");
        assert!(
            !text.contains(super::MORE),
            "one page holds them all: {text}"
        );
        page["next"] = json!("p.1893484800000.next");
        let (code, text, errors) = ran(&daemon(page), &["cache"]);
        assert_eq!((code, errors.as_str()), (Code::Done, ""));
        assert!(
            text.ends_with(&format!("{}\n", super::MORE)),
            "the last line says that more run: {text}"
        );
    }
}
