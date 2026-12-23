//! The caps that the answer of the command names, and the sessions that a budget holds or may hold.

use hive_core::event::{
    EventFields, EventId, EventKey, Kind as _, KindName, ReportKey, Source, agent, run, session,
};
use hive_core::id::{ExternalId, PersonId, RANDOM_BYTES, WorkspaceId};
use hive_core::spine::{Hosting, Trigger};

use super::super::files::Stands;
use super::super::world::{
    World, account_id, agent_id, at, declares, node, project_id, run_id, session_id,
};
use super::*;

/// Where the rules are stated.
const RULES: &str = "the module doc of crates/hive/src/daemon/placing/setting.rs";

fn dollars(dollars: u64) -> Money {
    Money::from_micros(dollars * 1_000_000).expect("an amount of a test")
}

fn of_run(n: u8) -> BudgetOf {
    BudgetOf::Run { run: run_id(n) }
}

fn of_project(n: u8) -> BudgetOf {
    BudgetOf::Project {
        project: project_id(n),
    }
}

/// What the daemon of `world` holds beside a budget of `place`: each cap in one word, with the end of the
/// path of its file, and what could not be asked in the same way.
fn beside(world: &World, place: BudgetOf) -> (Vec<String>, Vec<String>) {
    let (tree, told) = (world.tree(), world.told());
    let snapshot = world.registry().current();
    let runs = Runs {
        tree: &tree,
        told: &told,
    };
    let held = held(&snapshot);
    let (binds, unweighed) = holds_beside(place, runs, &held, &snapshot, &World::accounts());
    let end = |file: &str| {
        let file = file.replace('\\', "/");
        let mut parts: Vec<&str> = file.rsplit('/').take(3).collect();
        parts.reverse();
        parts.join("/")
    };
    let binds = binds.iter().map(|one| {
        let place = match one.place {
            CapPlace::Run { run } => {
                let named = (0..40).find(|n| [run_id(*n), run_of(*n)].contains(&run));
                format!("run {}", named.expect("a run of the test"))
            }
            CapPlace::Project { project } => {
                let named = (0..40).find(|n| project_id(*n) == project);
                format!("project {}", named.expect("a project of the test"))
            }
            ref other => panic!("{other:?} holds no work of the test"),
        };
        let is_per_run = matches!(one.place, CapPlace::Run { .. });
        let per = if is_per_run { CapPer::Run } else { CapPer::Day };
        assert_eq!((one.per, one.unit), (per, CapUnit::Money), "{place}");
        let stands = match &one.stands {
            CapStands::Command {} => "by command".to_owned(),
            CapStands::ProjectFile { file } => end(file),
            other => panic!("{other:?} is no place of a cap of the test"),
        };
        format!("{place}: {} {stands}", one.cap.micros() / 1_000_000)
    });
    let unweighed = unweighed.iter().map(|one| match one {
        Unasked::ProjectFile { file } => format!("never read: {}", end(file)),
        Unasked::ProjectAbove { file } => format!("nobody knows above: {}", end(file)),
        Unasked::RunAbove {} => "a run above".to_owned(),
        other => panic!("{other:?} is not said here"),
    });
    (binds.collect(), unweighed.collect())
}

/// Which projects hold a piece of work, by the files of `snapshot` alone.
fn held(snapshot: &Arc<Snapshot>) -> Lines {
    let trees = [hive_registry::kinds::project::tree(snapshot).projects];
    let stands = Stands {
        snapshot: Arc::clone(snapshot),
        own: None,
        mains: Vec::new(),
        alone: true,
    };
    let mut held = Lines::default();
    held.learn(trees.iter().map(Vec::as_slice), &stands);
    held
}

/// A home with a cap of each kind: the files of both projects set one of a day and one of each run, and
/// commands set one of each run, of each project and of the account.
fn capped(name: &str) -> World {
    let mut world = World::new(name);
    let limits = |day: u8, run: u8| {
        format!("[limits]\nbudget_per_day_usd = {day}\nbudget_per_run_usd = {run}\n")
    };
    world.limits(&limits(50, 5));
    let of_web = declares(2, &limits(40, 4));
    world.writes("projects/shop/web/project.toml", &of_web);
    let listed = AccountRef::Listed {
        account: account_id(1),
    };
    let project = |n| BudgetPlace::Project {
        project: project_id(n),
    };
    world.set = vec![
        (BudgetPlace::Run {}, Some(run_id(11)), 11_000_000),
        (BudgetPlace::Run {}, Some(run_id(12)), 12_000_000),
        (BudgetPlace::Run {}, Some(run_id(13)), 13_000_000),
        (project(1), None, 1_000_000),
        (project(2), None, 2_000_000),
        (BudgetPlace::Account { account: listed }, None, 9_000_000),
    ];
    world
}

/// The caps of the place itself come first, then those above it, the nearest first. Neither the budget that
/// the command sets nor one that holds a part of the work alone is among them.
#[test]
fn the_answer_names_every_other_cap_that_holds_all_the_work_of_the_place() {
    let world = capped("setting-binds");
    let (web, shop) = ("shop/web/project.toml", "projects/shop/project.toml");
    let of_shop = [
        "project 1: 1 by command".to_owned(),
        format!("project 1: 50 {shop}"),
    ];
    let of_web = [
        format!("project 2: 40 {web}"),
        of_shop[0].clone(),
        of_shop[1].clone(),
    ];
    let of_the_run = [
        format!("run 12: 4 {web}"),
        format!("run 12: 5 {shop}"),
        "run 11: 11 by command".to_owned(),
        format!("run 11: 5 {shop}"),
        "project 2: 2 by command".to_owned(),
        of_web[0].clone(),
        of_web[1].clone(),
        of_web[2].clone(),
    ];
    let of_account = BudgetOf::Account {
        account: account_id(1),
    };
    for (place, binds) in [
        (of_run(12), &of_the_run[..]),
        (of_project(2), &of_web[..]),
        (of_project(1), &of_shop[1..]),
        (of_account, &[][..]),
    ] {
        let found = beside(&world, place);
        assert_eq!(found, (binds.to_vec(), Vec::new()), "{place:?}: {RULES}");
    }
}

/// A file that never read is said as that, and one that reads and whose parent no file declares is not. A
/// run above the place whose start nobody knows is said as well. What is known beside them is named all the
/// same: the budget of that run by its command, though not the one that its project gives each run.
#[test]
fn what_could_not_be_asked_is_said_by_its_file() {
    let mut world = capped("setting-unasked");
    world.writes("projects/shop/web/project.toml", "id = 7\n");
    world.lost = vec![11];
    let (binds, unweighed) = beside(&world, of_run(12));
    let expected = ["run 11: 11 by command", "project 2: 2 by command"];
    assert_eq!(binds, expected, "{RULES}");
    let expected = ["never read: shop/web/project.toml", "a run above"];
    assert_eq!(unweighed, expected, "{RULES}");

    let mut world = capped("setting-above");
    let kept = world.home.folder().join("projects/shop/web");
    std::fs::remove_dir_all(kept).expect("a folder of a test goes");
    let below_none = declares(2, "name = \"web\"\nparent = \"nowhere\"\n");
    world.writes("main/.hive/project.toml", &below_none);
    world.checkouts = vec!["main"];
    let (_, unweighed) = beside(&world, of_project(2));
    let expected = ["nobody knows above: main/.hive/project.toml"];
    assert_eq!(unweighed, expected, "{RULES}");
}

/// A session whose run, whose account or whose project nobody can place may be held by any budget.
#[test]
fn a_budget_may_hold_what_nobody_can_place() {
    let holds = |world: &World, place: BudgetOf, session: u8, learned: bool| {
        let (tree, told) = (world.tree(), world.told());
        let runs = Runs {
            tree: &tree,
            told: &told,
        };
        let held = held(&world.registry().current());
        let held = learned.then_some(&held);
        may_hold(place, session_id(session), runs, held, &World::accounts())
    };
    let of_account = |n| BudgetOf::Account {
        account: account_id(n),
    };
    let world = World::new("setting-may-hold");
    for (place, is_held) in [
        (of_run(11), true),
        (of_run(12), true),
        (of_run(13), false),
        (of_project(1), true),
        (of_project(2), true),
        (of_project(3), false),
        (of_account(1), true),
        (of_account(2), true),
    ] {
        assert_eq!(
            holds(&world, place, 31, true),
            is_held,
            "{place:?}: {RULES}"
        );
        assert!(
            holds(&world, place, 32, true),
            "a session of no run: {RULES}"
        );
    }
    assert!(holds(&world, of_project(3), 31, false), "{RULES}");
    let mut placed = World::new("setting-may-hold-placed");
    placed.account = Some(AccountRef::Listed {
        account: account_id(1),
    });
    assert!(holds(&placed, of_account(1), 31, true), "{RULES}");
    assert!(!holds(&placed, of_account(2), 31, true), "{RULES}");
    let mut lost = World::new("setting-may-hold-lost");
    lost.lost = vec![11];
    assert!(holds(&lost, of_run(13), 31, true), "{RULES}");
}

/// The id that the harness gives the session of the run `n`.
fn named(n: u8) -> ExternalId {
    ExternalId::from_reported(&format!("s{n}")).expect("an id of a harness")
}

/// That session.
fn joined(n: u8) -> SessionId {
    let harness = "claude-code".parse().expect("a harness");
    SessionId::derived(&harness, None, &named(n))
}

/// The run that Hive opened around that session.
fn run_of(n: u8) -> RunId {
    RunId::derived(joined(n))
}

/// The texts of a run `n` of the project 2 that a person started, with its agent and its session, which
/// continues the one of the run `after`.
fn opened(n: u8, after: Option<u8>) -> Vec<String> {
    let person = PersonId::new(at(0), [9; RANDOM_BYTES]);
    let fields = |more: u8, data: Data| EventFields {
        id: EventId::new(at(20), [n + more; RANDOM_BYTES]),
        at: at(20 + i64::from(n)),
        node: node(),
        source: Source::Hive,
        run: Some(run_of(n)),
        agent: None,
        session: None,
        turn: None,
        actor: None,
        data,
    };
    let of_run = run::Started {
        project: project_id(2),
        name: format!("run-{n}").parse().expect("a name of a run"),
        trigger: Trigger::Person,
        parent: None,
        step: None,
        r#loop: None,
        shape: None,
        ticket: None,
        owner: person,
    };
    let of_agent = agent::Started {
        parent: None,
        step: None,
        template: None,
        name: format!("agent-{n}").parse().expect("a name of an agent"),
        role: None,
        hosting: Hosting::OwnSession,
        brief: None,
        worker: None,
    };
    let of_session = session::Started {
        harness: "claude-code".parse().expect("a harness"),
        workspace: WorkspaceId::new(at(0), [7; RANDOM_BYTES]),
        harness_id: Some(named(n)),
    };
    let start = EventId::derived(&EventKey {
        session: joined(n),
        kind: KindName::of::<session::Started>(),
        harness_id: named(n),
    });
    let derived = after.map(|after| session::Derivation {
        how: session::DerivedHow::Resumed,
        session: named(after),
    });
    let report = session::Reported {
        about: start,
        on: session::ReportOn::Started {
            model: None,
            effort: None,
            account: None,
            derived_from: Some(derived.into_iter().collect()),
        },
    };
    let reported = EventId::reported(&ReportKey {
        about: start,
        kind: KindName::try_from(session::Reported::NAME.to_owned()).expect("a kind"),
        source: Source::Hook,
    });
    let of_the_session = |id: EventId, data: Data| EventFields {
        id,
        source: Source::Hook,
        agent: Some(agent_id(n)),
        session: Some(joined(n)),
        ..fields(0, data)
    };
    let events = [
        EventFields {
            actor: Some(Actor::Person { person }),
            ..fields(100, of_run.into())
        },
        EventFields {
            agent: Some(agent_id(n)),
            ..fields(150, of_agent.into())
        },
        of_the_session(start, of_session.into()),
        of_the_session(reported, report.into()),
    ];
    let texts = events.into_iter().map(|fields| {
        let event = Event::new(fields).expect("an event of a test keeps its rules");
        serde_json::to_string(&event).expect("an event is written as JSON")
    });
    texts.collect()
}

/// A session says of itself which one it continues, and its run is taken into the run of that one. The
/// budget of the run that was taken in holds the other one from then on, and the person changes it by the
/// run that it was set for.
#[test]
fn a_run_that_was_taken_into_another_one_keeps_its_budget() {
    let mut world = World::new("setting-joined");
    world.set = vec![
        (BudgetPlace::Run {}, Some(run_of(14)), 14_000_000),
        (BudgetPlace::Run {}, Some(run_of(15)), 15_000_000),
    ];
    world.more = [opened(14, None), opened(15, Some(14))].concat();
    let (tree, told) = (world.tree(), world.told());
    let runs = Runs {
        tree: &tree,
        told: &told,
    };
    assert_eq!(
        runs.counts_as(run_of(15)),
        run_of(14),
        "the run is taken in"
    );
    let of_14 = |place: &Place| *place == Place::Run(run_of(14));
    let budgets = runs.budgets(&World::accounts(), of_14);
    let expected = [14, 15].map(|cap| Budget {
        place: Place::Run(run_of(14)),
        cap: dollars(cap),
    });
    assert_eq!(budgets, expected, "both hold the work: {RULES}");
    for (set, other) in [(14, "run 15: 15 by command"), (15, "run 14: 14 by command")] {
        let (binds, _) = beside(&world, BudgetOf::Run { run: run_of(set) });
        assert_eq!(binds, [other], "a command to the run {set}: {RULES}");
        let place = BudgetOf::Run { run: run_of(set) };
        let held = Lines::default();
        let holds = |session| may_hold(place, joined(session), runs, Some(&held), &[]);
        assert!(holds(14) && holds(15), "{place:?}: {RULES}");
    }
}
