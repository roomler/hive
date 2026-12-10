//! `hive tree [<run>]`: the tree of one run, as text.
//!
//! The command asks `GET /v1/runs/<run>/tree`, or with no run named the newest run of
//! `GET /v1/runs`, and prints what [`render`] makes of the answer. The text ends each line with a
//! line feed on every system and holds no reading of a clock: the walking skeleton prints what the
//! tree alone says. The columns of the durations, the requests, the cost, the tier, the account
//! and the node arrive with the projections that fill them (blocks B09, B10) and with the command
//! line (block B15), each as one more column of [`render`].
//!
//! ```text
//! session-coordina · unfiled · 3 agents · needs you: 0
//!   coordinator  claude-code  g1  starting
//!   |- explore   in-session       done
//!   `- reviewer  in-session       running
//! ```
//!
//! A row draws an agent under the agent that started it. Each agent stands in the order of the
//! tree, so a row names no time. No two agents of a run share a name: the second sub-agent of one
//! type is `<type>-2`.

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::views::{
    AgentView, One, Page, RunTree, RunView, SessionState, SessionView,
};
use hive_core::id::{AgentId, RunId};
use hive_core::placement::PlacementFields;
use hive_core::spine::{AgentOutcome, Hosting};

use super::client::{Client, NotTheDaemon};
use crate::daemon::home::NotOwn;

/// The most that the command waits for each step of a request.
pub const WAIT: Duration = Duration::from_secs(10);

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

/// The text of a tree: one line for the run, and one row for each agent in the order of the tree,
/// a child under its parent with the branches that lead to it.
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

/// Runs the command: prints the tree of the run, or of the newest run where none is named. It ends
/// with the code 1 and a sentence on standard error where the run is no id, where there is no
/// daemon or no run, where `api.json` of the home is not the user's own ([`NotOwn`]), where the
/// server at the port of `api.json` is not the daemon of the home ([`NotTheDaemon`]), and where
/// the daemon refuses.
pub fn run(
    home: &Path,
    run: Option<&str>,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    let found = (|| -> Result<RunTree, String> {
        let named: Option<RunId> = run
            .map(|text| {
                text.parse()
                    .map_err(|_| format!("{text:?} is no id of a run."))
            })
            .transpose()?;
        let client = Client::find(home).map_err(|error| match NotOwn::of(&error) {
            Some(why) => format!(
                "The api.json of {} is not this user's own: {why}.",
                home.display()
            ),
            None => "No daemon runs in this home.".to_owned(),
        })?;
        let get = |target: &str| {
            let answered = client.ask("GET", target, b"", WAIT).map_err(|error| {
                match NotTheDaemon::of(&error) {
                    Some(NotTheDaemon { port }) => format!(
                        "The server at 127.0.0.1:{port} is not the daemon of this home: its answer does not carry the proof of api.json."
                    ),
                    None => format!("The daemon did not answer: {error}."),
                }
            })?;
            if answered.status == 200 {
                return Ok(answered.body);
            }
            Err(match serde_json::from_slice::<Problem>(&answered.body) {
                Ok(problem) if problem.error == ErrorCode::NotFound => {
                    "No run has this id.".to_owned()
                }
                Ok(problem) => format!(
                    "The daemon refused with {}: {}",
                    problem.error, problem.message
                ),
                Err(_) => format!("The daemon answered {}.", answered.status),
            })
        };
        let run = match named {
            Some(run) => run,
            None => {
                let runs: Page<RunView> = serde_json::from_slice(&get("/v1/runs")?)
                    .map_err(|_| "The list of runs does not read.".to_owned())?;
                let newest = runs.items.first().ok_or("The log holds no run yet.")?;
                newest.run.id
            }
        };
        serde_json::from_slice::<One<RunTree>>(&get(&format!("/v1/runs/{run}/tree"))?)
            .map(|one| one.item)
            .map_err(|_| "The tree of the run does not read.".to_owned())
    })();
    match found {
        Ok(tree) => {
            let _ = output.write_all(render(&tree).as_bytes());
            ExitCode::SUCCESS
        }
        Err(why) => {
            let _ = writeln!(errors, "hive tree: {why}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::process::ExitCode;

    use hive_api::contract::views::{
        AgentTime, AgentView, CostSum, RunTree, RunView, SessionState, SessionView,
    };
    use hive_core::actor::Actor;
    use hive_core::cost::{Count, TokenCounts};
    use hive_core::id::{AgentId, NodeId, PersonId, ProjectId, RunId, SessionId, WorkspaceId};
    use hive_core::placement::{Placement, PlacementFields};
    use hive_core::spine::{
        Agent, AgentEnd, AgentFields, AgentOutcome, EndCause, Generation, Hosting, Run, RunFields,
        Session, SessionEnd, SessionFields, Shape, Trigger,
    };
    use hive_core::time::{Duration, Timestamp};

    use super::{render, run};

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
    fn tree_without_a_daemon_says_so_and_ends_with_1() {
        // A home that does not exist holds no api.json, and so no daemon.
        let home: PathBuf = std::env::temp_dir()
            .join(format!("hive-tree-test-{}", std::process::id()))
            .join("no-home");
        assert!(!home.exists(), "the home of the test is new");
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = run(&home, None, &mut output, &mut errors);
        assert_eq!(code, ExitCode::FAILURE);
        assert_eq!(ExitCode::FAILURE, ExitCode::from(1));
        assert!(output.is_empty(), "nothing is printed");
        assert_eq!(
            String::from_utf8_lossy(&errors),
            "hive tree: No daemon runs in this home.\n"
        );
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = run(&home, Some("run-7"), &mut output, &mut errors);
        assert_eq!(code, ExitCode::FAILURE);
        assert_eq!(
            String::from_utf8_lossy(&errors),
            "hive tree: \"run-7\" is no id of a run.\n",
            "a run is named by its id"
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
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = run(home.folder(), None, &mut output, &mut errors);
        assert_eq!(code, ExitCode::FAILURE);
        assert!(
            output.is_empty(),
            "nothing of the answer is printed: {}",
            String::from_utf8_lossy(&output)
        );
        assert_eq!(
            String::from_utf8_lossy(&errors),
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
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = run(home.folder(), None, &mut output, &mut errors);
        assert_eq!(code, ExitCode::FAILURE);
        assert!(output.is_empty(), "nothing is printed");
        assert_eq!(
            String::from_utf8_lossy(&errors),
            format!(
                "hive tree: The api.json of {} is not this user's own: others may change it.\n",
                home.folder().display()
            ),
            "the command names the home and says why its api.json names no daemon of the user's own (the module doc of daemon/home.rs, The readers)"
        );
    }
}
