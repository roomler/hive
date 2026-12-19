//! The reads of the daemon's own views (`server::read::Projected`), which build the views of a
//! page and of one item alone, against every view that the server built for each answer before it
//! read pages (`server::read::Every`): each golden log of the bench and the seed log of the mock,
//! at each checkpoint, every route that reads the views, each list with its filters and walked in
//! pages of 1, 7 and 100, every run, agent and session that the log names by its id, and an id
//! that names nothing, answer the same bytes.
//!
//! Then the answer rows of the fold (`server::rows`): the groups that ended, every other one of
//! them, are written as rows by hand through the store's surface of the rows
//! (`hive_store::log::fold`), as the fold writes them, and forgotten by the projections, and every
//! route answers the same bytes from memory and the rows as from memory alone, so the pages that
//! cross from memory into the rows hold one order and one cursor, also where a group folds or
//! comes back between two pages. With the rows of every group written while memory holds them
//! all, as after a bring-back, memory wins: every route answers as from memory alone. Read under
//! a mark that holds no row, a folded run, agent or session is made again from the log and
//! answered the same.

use core::cell::Cell;
use core::num::NonZeroUsize;
use std::collections::BTreeSet;
use std::sync::Arc;

use hive_api::server::Answered;
use hive_api::server::read::{Every, Projected, Rows, Unmade, Views, Whole, World};
use hive_api::server::rows::{Named, SESSIONS, SessionRow, of_group};
use hive_core::cost::PriceTable;
use hive_core::id::{AccountFingerprint, RunId};
use hive_core::placement::AccountRef;
use hive_core::time::Timestamp;
use hive_store::contract::{MemoryStore, Store as _, StoreError};
use hive_store::log::fold::{
    self, Folded, FoldedAt, FoldedRead, FoldedWrite as _, Group, Key, Mark, MemoryFolds, Narrow,
    Row,
};
use hive_store::log::follow::Followers;
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::day::Zone;
use hive_store::projections::limits::Limits;
use hive_store::projections::tasks::Tasks;
use hive_store::projections::time::Time;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::Activity;
use hive_store::projections::tree::decisions::Decisions;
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
    walked_across(served, over, over, target)
}

/// The pages of a target as [`walked`] gives them, each even page over `first` and each odd page
/// over `then`: a group folds, or comes back, between every two pages.
fn walked_across(
    served: &mut Served,
    first: &dyn Views,
    then: &dyn Views,
    target: &str,
) -> Vec<(u16, String)> {
    let mut pages = Vec::new();
    let mut asked = target.to_owned();
    loop {
        let over = if pages.len() % 2 == 0 { first } else { then };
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

/// The projections that the daemon follows, each that folds added as parted, over the first lines
/// of a log.
fn followed(case: &Case, store: &MemoryStore) -> Followers {
    let mut followers = Followers::new();
    let added = (|| {
        followers.add_parted(Tree::default())?;
        followers.add_parted(Activity::default())?;
        followers.add_parted(Decisions::default())?;
        followers.add_parted(Cost::new(case.prices.clone(), case.zone.clone()))?;
        followers.add_parted(Time::default())?;
        followers.add_parted(Limits::default())?;
        followers.add(Tasks::default())
    })();
    added.expect("each projection is added once");
    followers
        .catch_up(&store.reader())
        .expect("the store in memory reads");
    followers
}

/// The views over followed projections, with the answer rows where they are given.
fn over<'a>(
    followers: &'a Followers,
    world: &'a World,
    at: Timestamp,
    rows: Option<Rows<'a>>,
) -> Projected<'a> {
    Projected {
        tree: followers.get().expect("the tree"),
        activity: followers.get().expect("the activity"),
        decisions: followers.get().expect("the decisions"),
        cost: followers.get().expect("cost"),
        time: followers.get().expect("time"),
        limits: followers.get().expect("limits"),
        tasks: followers.get().expect("tasks"),
        projects: world
            .projects
            .first()
            .map_or(&[], |(_, projects)| projects.as_slice()),
        world,
        made: &Unmade,
        here: None,
        at,
        rows,
    }
}

/// Whether a group that ended is whole: a run that the tree shows as itself, with every agent of
/// each of its runs and every session of those agents, whose agents are no parent of an agent of
/// another group nor a child of one. A part, which folds while what it is cut from stands, leaves
/// the figures of what stands to the fold that reads them, and is held to them where it folds.
fn whole(tree: &Tree, group: &Group) -> bool {
    let of = |agent: &hive_core::id::AgentId| group.agents.contains(agent);
    let shown = tree.run(group.run).is_some_and(|run| run.id == group.run);
    let closed = group
        .runs
        .iter()
        .flat_map(|run| tree.agents(*run))
        .all(|node| {
            of(&node.agent.id)
                && tree
                    .sessions(node.agent.id)
                    .iter()
                    .all(|session| group.sessions.contains(&session.id))
        });
    let apart = tree
        .runs()
        .iter()
        .flat_map(|run| tree.agents(run.id))
        .all(|node| {
            node.agent
                .parent
                .is_none_or(|parent| of(&parent) == of(&node.agent.id))
        });
    shown && closed && apart
}

/// The mark of the rows of a test.
fn mark(build: &str) -> Mark {
    Mark::of(build, "prices", "UTC", &[("tree", 1)], &[0; 32])
}

/// Every route answers a group that folded into rows written by hand as it answered it from
/// memory, and a page that crosses from memory into the rows holds one order and one cursor.
#[test]
fn a_group_folded_into_rows_is_answered_as_from_memory() {
    let before: Timestamp = "2100-01-01T00:00:00.000Z".parse().expect("a time");
    let (written, other) = (mark("build-1"), mark("build-2"));
    let mut folded_groups = 0;
    for case in cases() {
        let store = store_of(&case.log.texts[..case.after as usize]);
        let unfolded = followed(&case, &store);
        let mut followers = followed(&case, &store);
        let tree: &Tree = followers.get().expect("the tree");
        let groups: Vec<Group> = followers
            .ended(before)
            .into_iter()
            .filter(|group| whole(tree, group))
            .step_by(2)
            .collect();
        if groups.is_empty() {
            continue;
        }
        let at = *followers.at().expect("the projections took the log");
        let mut folds = MemoryFolds::default();
        let written_rows: Vec<Folded> = groups
            .iter()
            .map(|group| Folded {
                group: group.clone(),
                mark: written,
                at,
                rows: of_group(&over(&followers, &case.world, case.at, None), group)
                    .expect("the rows of a group are made"),
            })
            .collect();
        folds.fold(&written_rows).expect("the rows are written");
        for group in &groups {
            followers.forget_group(group);
        }
        folded_groups += groups.len();
        let reader = store.reader();
        let memory = over(&unfolded, &case.world, case.at, None);
        // What the folded groups name, seeded from the rows, is what the job that folds adds.
        let named = Named::seed(&folds, &written).expect("the rows read");
        let mut added = Named::default();
        for folded in &written_rows {
            added
                .add(&folded.rows)
                .expect("the rows name what they hold");
        }
        assert_eq!(added, named, "the named of {}", case.name);
        let unnamed = Named::default();
        let rows = |mark, named| Rows {
            folds: &folds,
            mark,
            log: &reader,
            named,
        };
        let joined = over(
            &followers,
            &case.world,
            case.at,
            Some(rows(written, &named)),
        );
        let from_log = over(
            &followers,
            &case.world,
            case.at,
            Some(rows(other, &unnamed)),
        );
        let logged = Logged::new(Arc::clone(&case.log), store_id(), case.after);
        let mut served = Served::new(logged);
        for target in targets(&Every(memory), &case.log, case.after) {
            let answered = walked(&mut served, &memory, &target);
            assert_eq!(
                walked(&mut served, &joined, &target),
                answered,
                "GET {target} of {} from memory and the rows",
                case.name
            );
            if answered.len() > 1 {
                for (first, then) in [(&memory, &joined), (&joined, &memory)] {
                    assert_eq!(
                        walked_across(&mut served, first, then, &target),
                        answered,
                        "a fold between two pages: GET {target} of {}",
                        case.name
                    );
                }
            }
            let one = ["/v1/runs/", "/v1/agents/", "/v1/sessions/"]
                .iter()
                .any(|path| target.starts_with(path));
            if one {
                assert_eq!(
                    walked(&mut served, &from_log, &target),
                    answered,
                    "GET {target} of {} from the log",
                    case.name
                );
            }
        }
    }
    assert!(folded_groups > 5, "groups fold: {folded_groups}");
}

/// The group of a run as memory holds it: the run, its agents and their sessions, whether it ended
/// or not.
fn group_of(tree: &Tree, run: hive_core::id::RunId) -> Group {
    let mut group = Group::of(run);
    for node in tree.agents(run) {
        group.agents.insert(node.agent.id);
        group.sessions.extend(
            tree.sessions(node.agent.id)
                .iter()
                .map(|session| session.id),
        );
    }
    group
}

/// With the rows of every group of a log written, its runs, agents, sessions, placements and
/// lines of cost among them, while memory holds them all, as after a group came back and before
/// its rows went, every route answers as from memory alone: a row of what memory holds is never
/// read.
#[test]
fn memory_wins_over_the_rows_of_every_group() {
    let mark = mark("build-1");
    let mut placements = 0;
    for case in cases() {
        let store = store_of(&case.log.texts[..case.after as usize]);
        let followers = followed(&case, &store);
        let memory = over(&followers, &case.world, case.at, None);
        let tree: &Tree = followers.get().expect("the tree");
        let Some(at) = followers.at().copied() else {
            continue;
        };
        let written: Vec<Folded> = tree
            .runs()
            .iter()
            .map(|run| {
                let group = group_of(tree, run.id);
                let rows = of_group(&memory, &group).expect("the rows of a group are made");
                Folded {
                    group,
                    mark,
                    at,
                    rows,
                }
            })
            .collect();
        placements += written
            .iter()
            .flat_map(|folded| &folded.rows)
            .filter(|row| row.family == hive_api::server::rows::PLACEMENTS)
            .count();
        let mut folds = MemoryFolds::default();
        folds.fold(&written).expect("the rows are written");
        let named = Named::seed(&folds, &mark).expect("the rows read");
        let reader = store.reader();
        let counted = Counted {
            folds: &folds,
            pages: Cell::new(0),
        };
        let rows = Rows {
            folds: &counted,
            mark,
            log: &reader,
            named: &named,
        };
        let both = over(&followers, &case.world, case.at, Some(rows));
        let logged = Logged::new(Arc::clone(&case.log), store_id(), case.after);
        let mut served = Served::new(logged);
        for target in targets(&Every(memory), &case.log, case.after) {
            assert_eq!(
                walked(&mut served, &both, &target),
                walked(&mut served, &memory, &target),
                "memory wins: GET {target} of {}",
                case.name
            );
        }
        // A filter that no folded group can meet reads no page of rows: every run here is whole
        // in memory, and a folded run and its sessions have ended and need nobody.
        let mut unread = vec![
            "/v1/runs?ended=false&limit=100".to_owned(),
            "/v1/sessions?state=running,idle,waiting&limit=100".to_owned(),
            "/v1/sessions?needs_you=true&limit=100".to_owned(),
        ];
        for run in tree.runs() {
            unread.push(format!("/v1/sessions?run={}&limit=100", run.id));
            unread.push(format!("/v1/agents?run={}&limit=100", run.id));
            unread.push(format!("/v1/placements?run={}&limit=100", run.id));
        }
        for target in &unread {
            counted.pages.set(0);
            walked(&mut served, &both, target);
            assert_eq!(
                counted.pages.get(),
                0,
                "GET {target} of {} reads no rows",
                case.name
            );
        }
        counted.pages.set(0);
        walked(&mut served, &both, "/v1/runs?limit=100");
        assert!(
            counted.pages.get() > 0,
            "the runs of {} read rows",
            case.name
        );
    }
    assert!(placements > 0, "placements are written as rows");
}

/// An account that only a folded session names, by a fingerprint that nothing else of the log or
/// the world names, is listed by `/v1/accounts` with the rows beside memory, from what the folded
/// groups name (`Named`), and not over memory alone.
#[test]
fn an_account_that_only_a_folded_session_names_is_listed() {
    const INVENTED: &str = "0f1e2d3c4b5a6978";
    let case = cases()
        .into_iter()
        .rev()
        .find(|case| case.name.starts_with("the seed after"))
        .expect("the seed at its last checkpoint");
    let store = store_of(&case.log.texts[..case.after as usize]);
    let followers = followed(&case, &store);
    let memory = over(&followers, &case.world, case.at, None);
    let tree: &Tree = followers.get().expect("the tree");
    let mut row = tree
        .runs()
        .iter()
        .find_map(|run| {
            let rows = of_group(&memory, &group_of(tree, run.id)).ok()?;
            rows.into_iter().find(|row| row.family == SESSIONS)
        })
        .expect("a session row");
    let mut held: SessionRow =
        serde_json::from_str(row.data.as_deref().unwrap_or_default()).expect("a session row");
    held.named.push(AccountRef::Fingerprint {
        fingerprint: AccountFingerprint::try_from(INVENTED.to_owned()).expect("a fingerprint"),
    });
    row.data = Some(serde_json::to_string(&held).expect("a session row is written"));
    let mut named = Named::default();
    named.add(&[row]).expect("the row reads");
    let folds = MemoryFolds::default();
    let reader = store.reader();
    let rows = Rows {
        folds: &folds,
        mark: mark("build-1"),
        log: &reader,
        named: &named,
    };
    let both = over(&followers, &case.world, case.at, Some(rows));
    let logged = Logged::new(Arc::clone(&case.log), store_id(), case.after);
    let mut served = Served::new(logged);
    let with_rows = walked(&mut served, &both, "/v1/accounts");
    let alone = walked(&mut served, &memory, "/v1/accounts");
    assert!(
        alone
            .iter()
            .all(|(status, body)| *status == 200 && !body.contains(INVENTED)),
        "memory alone names no such account: {alone:?}"
    );
    assert!(
        with_rows
            .iter()
            .any(|(status, body)| *status == 200 && body.contains(INVENTED)),
        "the account that a folded session names is listed: {with_rows:?}"
    );
}

/// Folded rows that count the pages read of them.
struct Counted<'f> {
    folds: &'f MemoryFolds,
    pages: Cell<usize>,
}

impl FoldedRead for Counted<'_> {
    fn page(
        &self,
        mark: &Mark,
        family: &str,
        order: fold::Order,
        after: Option<fold::Place>,
        narrow: &Narrow,
        limit: NonZeroUsize,
    ) -> Result<Vec<Row>, StoreError> {
        self.pages.set(self.pages.get() + 1);
        self.folds.page(mark, family, order, after, narrow, limit)
    }

    fn row(&self, mark: &Mark, family: &str, key: &str) -> Result<Option<Row>, StoreError> {
        self.folds.row(mark, family, key)
    }

    fn found(&self, key: &Key) -> Result<Vec<FoldedAt>, StoreError> {
        self.folds.found(key)
    }

    fn group(&self, run: RunId) -> Result<Option<Group>, StoreError> {
        self.folds.group(run)
    }

    fn group_under(&self, mark: &Mark, run: RunId) -> Result<Option<Group>, StoreError> {
        self.folds.group_under(mark, run)
    }

    fn folded(&self) -> Result<Vec<FoldedAt>, StoreError> {
        self.folds.folded()
    }
}
