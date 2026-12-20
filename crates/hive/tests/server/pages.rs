//! The reads of the daemon's own views (`server::read::Projected`), which build the views of a
//! page and of one item alone, against every view that the server built for each answer before it
//! read pages (`server::read::Every`): each golden log of the bench and the seed log of the mock,
//! at each checkpoint, every route that reads the views, each list with its filters and walked in
//! pages of 1, 7 and 100, every run, agent and session that the log names by its id, and an id
//! that names nothing, answer the same bytes.

use std::collections::BTreeSet;
use std::sync::Arc;

use hive_api::server::Answered;
use hive_api::server::read::{Every, Views, Whole, World};
use hive_core::cost::PriceTable;
use hive_core::time::Timestamp;
use hive_store::projections::cost::day::Zone;
use hive_testkit::golden::standing::seed_world;
use hive_testkit::mock_api::golden::GoldenLog;
use hive_testkit::runner::bench;
use serde_json::Value;

use super::golden::Logged;
use super::projected::{Rebuilt, folders, name_of, store_of, world_of, world_of_seed};
use super::{Served, store_id};

/// A log cut at a checkpoint, in the world that it plays in.
struct Case {
    name: String,
    log: Arc<GoldenLog>,
    after: u32,
    at: Timestamp,
    world: World,
    prices: PriceTable,
    zone: Zone,
}

/// Every checkpoint of every golden log of the bench, in the world of the bench, and of the seed
/// log, in its own world.
fn cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for folder in folders() {
        let log = Arc::new(GoldenLog::read(&folder).unwrap_or_else(|why| panic!("{why}")));
        let zone = Zone::named(&log.views.installation.zone).expect("the zone of a golden log");
        for checkpoint in &log.views.checkpoints {
            cases.push(Case {
                name: format!("{} after {} events", name_of(&folder), checkpoint.after),
                log: Arc::clone(&log),
                after: checkpoint.after,
                at: checkpoint.at,
                world: world_of(&log, checkpoint),
                prices: bench::prices(Timestamp::MIN),
                zone: zone.clone(),
            });
        }
    }
    let seed = Arc::new(
        GoldenLog::read(&hive_testkit::mock_api::seed::folder())
            .unwrap_or_else(|why| panic!("{why}")),
    );
    let stated = seed_world();
    for checkpoint in &seed.views.checkpoints {
        cases.push(Case {
            name: format!("the seed after {} events", checkpoint.after),
            log: Arc::clone(&seed),
            after: checkpoint.after,
            at: checkpoint.at,
            world: world_of_seed(&stated),
            prices: stated.prices.clone(),
            zone: Zone::named(&stated.zone).expect("the zone of the seed"),
        });
    }
    let mut copied = GoldenLog::clone(&seed);
    let mut kept: BTreeSet<String> = stated.projects.iter().map(|p| p.id.to_string()).collect();
    kept.extend(stated.accounts.iter().map(|account| account.id.to_string()));
    kept.extend(stated.nodes.iter().map(|(node, _)| node.to_string()));
    kept.insert(seed.views.installation.person.to_string());
    copied.texts = (0..COPIES)
        .flat_map(|copy| seed.texts.iter().map(move |text| (copy, text)))
        .map(|(copy, text)| copied_ids(text, copy, &kept))
        .collect();
    let last = copied
        .views
        .checkpoints
        .last_mut()
        .expect("a checkpoint of the seed");
    last.after = u32::try_from(copied.texts.len()).expect("a count of lines");
    let (after, at) = (last.after, last.at);
    cases.push(Case {
        name: format!("the seed {COPIES} times over"),
        log: Arc::new(copied),
        after,
        at,
        world: world_of_seed(&stated),
        prices: stated.prices.clone(),
        zone: Zone::named(&stated.zone).expect("the zone of the seed"),
    });
    let (log, world) = super::absorbed::log();
    let log = Arc::new(log);
    for checkpoint in &log.views.checkpoints {
        cases.push(Case {
            name: format!("absorbed after {} events", checkpoint.after),
            log: Arc::clone(&log),
            after: checkpoint.after,
            at: checkpoint.at,
            world: world.clone(),
            prices: stated.prices.clone(),
            zone: Zone::named("UTC").expect("a zone"),
        });
    }
    cases
}

/// The paged lists that are asked with every cursor gathered over the cuts of a log.
const CURSORED: [&str; 9] = [
    "/v1/runs?limit=1",
    "/v1/runs?ended=false&limit=1",
    "/v1/runs?ended=true&limit=2",
    "/v1/agents?limit=1",
    "/v1/agents?name=root&limit=1",
    "/v1/sessions?limit=1",
    "/v1/sessions?state=ended&limit=1",
    "/v1/placements?limit=1",
    "/v1/tasks?limit=1",
];

/// The status and the body of one page of a target over `over`.
fn asked(served: &mut Served, over: &dyn Views, target: &str) -> (u16, String) {
    match served.answered_over(Some(over), "GET", target, b"") {
        Answered::Whole(answer) => (
            answer.status,
            String::from_utf8(answer.body).expect("a body of text"),
        ),
        other => panic!("GET {target} is answered whole: {other:?}"),
    }
}

/// How many times the seed log is played over, each time with ids of its own.
const COPIES: u32 = 10;

/// A line of a log with each id that `kept` does not hold made the id of the copy `copy`: the last
/// three digits of its third group, the bits of the version kept, are the number of the copy.
fn copied_ids(text: &str, copy: u32, kept: &BTreeSet<String>) -> String {
    let is_id = |id: &str| {
        id.len() == 36
            && id.char_indices().all(|(at, c)| match at {
                8 | 13 | 18 | 23 => c == '-',
                _ => c.is_ascii_hexdigit(),
            })
    };
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        let id = text
            .get(at..at + 36)
            .filter(|id| is_id(id) && !kept.contains(*id));
        match id {
            Some(id) => {
                out.push_str(&id[..15]);
                out.push_str(&format!("{copy:03x}"));
                out.push_str(&id[18..]);
                at += 36;
            }
            None => {
                let c = text[at..].chars().next().expect("a character");
                out.push(c);
                at += c.len_utf8();
            }
        }
    }
    out
}

/// The ids of a kind that the envelopes of the first `after` lines of a log name, each once.
fn named(log: &GoldenLog, after: u32, field: &str) -> BTreeSet<String> {
    log.texts[..after as usize]
        .iter()
        .filter_map(|text| serde_json::from_str::<Value>(text).ok())
        .filter_map(|event| event[field].as_str().map(str::to_owned))
        .collect()
}

/// The first page of each list with its filters, each walked in pages of 1, 7 and 100 where it is
/// paged, and the route of each run, agent and session that the log names, and of one that names
/// nothing.
fn targets(every: &Every<'_>, log: &GoldenLog, after: u32) -> Vec<String> {
    let nothing = "019af463-8f9b-7fff-8203-04050607ffff";
    let mut runs = named(log, after, "run");
    let mut agents = named(log, after, "agent");
    let mut sessions = named(log, after, "session");
    for set in [&mut runs, &mut agents, &mut sessions] {
        set.insert(nothing.to_owned());
    }
    let projects: Vec<String> = Whole::project_views(every)
        .iter()
        .map(|view| view.project.id.to_string())
        .collect();
    let nodes: BTreeSet<String> = Whole::nodes(every)
        .iter()
        .map(|view| view.node.to_string())
        .collect();
    let run_names: BTreeSet<String> = Whole::runs(every)
        .iter()
        .map(|view| view.run.name.as_str().to_owned())
        .collect();
    let agent_names: BTreeSet<String> = Whole::agents(every)
        .iter()
        .map(|view| view.agent.name.as_str().to_owned())
        .collect();
    let mut lists: Vec<String> = vec![
        "/v1/runs?".into(),
        "/v1/runs?ended=true".into(),
        "/v1/runs?ended=false".into(),
        format!("/v1/runs?ended_since={}", every.0.at),
        "/v1/runs?ended_since=2000-01-01T00:00:00.000Z".into(),
        "/v1/agents?".into(),
        "/v1/sessions?".into(),
        "/v1/sessions?needs_you=true".into(),
        "/v1/sessions?needs_you=false".into(),
        "/v1/sessions?state=ended".into(),
        "/v1/sessions?state=running,idle,waiting".into(),
        "/v1/placements?".into(),
        "/v1/tasks?".into(),
    ];
    lists.extend(run_names.iter().map(|name| format!("/v1/runs?name={name}")));
    lists.extend(
        agent_names
            .iter()
            .map(|name| format!("/v1/agents?name={name}")),
    );
    for run in &runs {
        lists.push(format!("/v1/agents?run={run}"));
        lists.push(format!("/v1/sessions?run={run}"));
        lists.push(format!("/v1/placements?run={run}"));
        lists.push(format!("/v1/tasks?run={run}"));
    }
    lists.extend(
        agents
            .iter()
            .map(|agent| format!("/v1/sessions?agent={agent}")),
    );
    lists.extend(
        agents
            .iter()
            .map(|agent| format!("/v1/tasks?agent={agent}")),
    );
    lists.extend(
        sessions
            .iter()
            .map(|session| format!("/v1/placements?session={session}")),
    );
    lists.extend(nodes.iter().map(|node| format!("/v1/sessions?node={node}")));
    for project in &projects {
        for list in ["runs", "agents", "sessions", "placements", "tasks"] {
            lists.push(format!("/v1/{list}?project={project}"));
        }
    }
    let mut targets: Vec<String> = lists
        .iter()
        .flat_map(|list| {
            let joint = if list.ends_with('?') { "" } else { "&" };
            [1, 7, 100].map(|limit| format!("{list}{joint}limit={limit}"))
        })
        .collect();
    for run in &runs {
        targets.push(format!("/v1/runs/{run}"));
        targets.push(format!("/v1/runs/{run}/tree"));
    }
    for agent in &agents {
        targets.push(format!("/v1/agents/{agent}"));
        targets.push(format!("/v1/agents/{agent}/uses"));
    }
    targets.extend(
        sessions
            .iter()
            .map(|session| format!("/v1/sessions/{session}")),
    );
    targets.extend([
        "/v1/projects".into(),
        "/v1/accounts".into(),
        "/v1/nodes".into(),
    ]);
    for by in [
        "project",
        "run,agent",
        "account,day,model",
        "node,harness,session",
    ] {
        targets.push(format!("/v1/cost?by={by}"));
    }
    let today = Whole::today(every);
    let today = today.as_str();
    targets.push(format!("/v1/cost?by=day&from={today}&to={today}"));
    for project in &projects {
        targets.push(format!("/v1/accounts?project={project}"));
        targets.push(format!("/v1/nodes?project={project}"));
        targets.push(format!("/v1/cost?by=run&project={project}"));
        targets.push(format!("/v1/events?project={project}&limit=1000"));
    }
    targets
}

/// The status and the body of each page of a target, the first and each that its `next` names,
/// as the server answers it over `over`.
fn walked(served: &mut Served, over: &dyn Views, target: &str) -> Vec<(u16, String)> {
    let mut pages = Vec::new();
    let mut asked = target.to_owned();
    loop {
        let answer = match served.answered_over(Some(over), "GET", &asked, b"") {
            Answered::Whole(answer) => answer,
            other => panic!("GET {asked} is answered whole: {other:?}"),
        };
        let body = String::from_utf8(answer.body).expect("a body of text");
        let next = serde_json::from_str::<Value>(&body)
            .ok()
            .and_then(|page| page["next"].as_str().map(str::to_owned));
        pages.push((answer.status, body));
        match next {
            Some(next) if target.contains("limit=") && !target.starts_with("/v1/events") => {
                asked = format!("{target}&next={next}");
            }
            _ => return pages,
        }
    }
}

/// Every route over the reads of the daemon's views answers as over every view of the log.
#[test]
fn every_route_over_pages_answers_as_over_every_view() {
    let cases = cases();
    // The cursors of every page of the lists at every cut of the log with absorptions, so that
    // some name the place of a run or an agent that a later event absorbed.
    let mut cursors: BTreeSet<String> = BTreeSet::new();
    for case in cases
        .iter()
        .filter(|case| case.name.starts_with("absorbed"))
    {
        let rebuilt = Rebuilt::of(
            &store_of(&case.log.texts[..case.after as usize]),
            case.prices.clone(),
            case.zone.clone(),
        );
        let projected = rebuilt.projected(&case.world, None, case.at);
        let logged = Logged::new(Arc::clone(&case.log), store_id(), case.after);
        let mut served = Served::new(logged);
        for list in CURSORED {
            for (_, body) in walked(&mut served, &projected, list) {
                let page: Value = serde_json::from_str(&body).expect("a page");
                cursors.extend(page["next"].as_str().map(str::to_owned));
            }
        }
    }
    assert!(
        cursors.len() > 10,
        "cursors are gathered: {}",
        cursors.len()
    );
    let mut asked = 0;
    for case in cases {
        let rebuilt = Rebuilt::of(
            &store_of(&case.log.texts[..case.after as usize]),
            case.prices.clone(),
            case.zone.clone(),
        );
        let projected = rebuilt.projected(&case.world, None, case.at);
        let every = Every(projected);
        let logged = Logged::new(Arc::clone(&case.log), store_id(), case.after);
        let mut served = Served::new(logged);
        for target in targets(&every, &case.log, case.after) {
            let paged = walked(&mut served, &projected, &target);
            let whole = walked(&mut served, &every, &target);
            assert_eq!(paged, whole, "GET {target} of {}", case.name);
            asked += paged.len();
        }
        if case.name.starts_with("absorbed") {
            for list in CURSORED {
                for cursor in &cursors {
                    let target = format!("{list}&next={cursor}");
                    let paged = self::asked(&mut served, &projected, &target);
                    let whole = self::asked(&mut served, &every, &target);
                    assert_eq!(paged, whole, "GET {target} of {}", case.name);
                    asked += 1;
                }
            }
        }
    }
    assert!(asked > 10_000, "the routes are asked: {asked}");
}
