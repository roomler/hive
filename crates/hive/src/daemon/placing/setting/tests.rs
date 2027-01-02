//! The caps that the answer of the command names, and the sessions that a budget holds or may hold.

use std::path::Path;

use hive_core::clock::SeededEntropy;
use hive_core::event::{
    EventFields, EventId, EventKey, Kind as _, KindName, ReportKey, Source, agent, run, session,
};
use hive_core::id::{AgentId, ExternalId, PersonId, RANDOM_BYTES, WorkspaceId};
use hive_core::name::RunName;
use hive_core::spine::{Hosting, Trigger};
use hive_orch::inbox::record::Inbox;
use hive_registry::file::Disk;
use hive_store::blobs::clean::Clean;
use hive_store::contract::{
    Blobs, Claim, MemoryReader, MemoryStore, Reader, Store as _, StoreId, Writer, rebuild,
};
use hive_store::projections::cost::day::Zone;
use serde_json::json;

use super::super::door::testing::by_the_files;
use super::super::files::{self, Not, Worktrees};
use super::super::world::{
    World, account_id, agent_id, at, declares, node, project_id, run_id, session_id,
};
use super::*;
use crate::daemon::served::{OverStore, Writing};
use crate::daemon::through::Appends;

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
    beside_away(world, place, &[])
}

/// [`beside`], where the checkouts of `away` did not answer since the daemon started.
fn beside_away(
    world: &World,
    place: BudgetOf,
    away: &[(ProjectId, String)],
) -> (Vec<String>, Vec<String>) {
    let (binds, unweighed) = found_beside(world, place, away);
    let end = |file: &str| {
        let file = file.replace('\\', "/");
        let mut parts: Vec<&str> = file.rsplit('/').take(3).collect();
        parts.reverse();
        parts.join("/")
    };
    let name_of = |file: &str| {
        let name = Path::new(file).file_name().expect("the name of a file");
        name.to_str().expect("a text").to_owned()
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
            CapPlace::Account { account } => {
                assert!(account == account_id(1), "the account of the test");
                "account 1".to_owned()
            }
            ref other => panic!("{other:?} holds no work of the test"),
        };
        let is_per_run = matches!(one.place, CapPlace::Run { .. });
        let per = if is_per_run { CapPer::Run } else { CapPer::Day };
        assert_eq!((one.per, one.unit), (per, CapUnit::Money), "{place}");
        let stands = match &one.stands {
            CapStands::Command {} => "by command".to_owned(),
            CapStands::ProjectFile { file } => end(file),
            CapStands::AccountsFile { file } => name_of(file),
            other => panic!("{other:?} is no place of a cap of the test"),
        };
        format!("{place}: {} {stands}", one.cap.micros() / 1_000_000)
    });
    let unweighed = unweighed.iter().map(|one| match one {
        Unasked::ProjectFile { file } => format!("never read: {}", end(file)),
        Unasked::AccountsFile { file } => format!("never read: {}", name_of(file)),
        Unasked::ProjectAbove { file } => format!("nobody knows above: {}", end(file)),
        Unasked::RunAbove {} => "a run above".to_owned(),
        Unasked::ProjectUnknown { project } => {
            let named = (0..40).find(|n| project_id(*n) == *project);
            format!(
                "nobody gives project {}",
                named.expect("a project of the test")
            )
        }
        other => panic!("{other:?} is not said here"),
    });
    (binds.collect(), unweighed.collect())
}

/// What [`beside_away`] says, as the answer has it.
fn found_beside(
    world: &World,
    place: BudgetOf,
    away: &[(ProjectId, String)],
) -> (Vec<StillBinds>, Vec<Unasked>) {
    let (tree, told) = (world.tree(), world.told());
    let snapshot = world.registry().current();
    let runs = Runs {
        tree: &tree,
        told: &told,
    };
    let held = held(world);
    let stands = Stands {
        door: world.door(&snapshot),
        snapshot,
        own: None,
        roots: Vec::new(),
        mains: Vec::new(),
        alone: false,
        is_nowhere: false,
    };
    let of = (Some(&stands), away);
    holds_beside(place, runs, &held, of, &World::accounts())
}

/// Which projects hold a piece of work, by the files of `world` alone.
fn held(world: &World) -> Lines {
    let not = Not {
        home: world.home.folder(),
        person: None,
    };
    let registry = Mutex::new(world.registry());
    let nowhere = (None, &Worktrees::default());
    let stands = files::stands(&registry, &Disk, not, nowhere, &mut || {}, &by_the_files);
    let trees = [hive_registry::kinds::project::tree(&stands.snapshot).projects];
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
    let of_listed = BudgetOf::Account {
        account: account_id(1),
    };
    for (place, binds) in [
        (of_run(12), &of_the_run[..]),
        (of_project(2), &of_web[..]),
        (of_project(1), &of_shop[1..]),
        (of_listed, &[][..]),
    ] {
        let found = beside(&world, place);
        assert_eq!(found, (binds.to_vec(), Vec::new()), "{place:?}: {RULES}");
    }
}

/// Beside the budget of an account stands the one of its day in the accounts file, and where that file never loaded
/// nobody knows whether it sets one.
#[test]
fn the_budget_of_the_accounts_file_is_named_beside_that_of_a_command() {
    let world = capped("setting-accounts");
    let purse = BudgetOf::Account {
        account: account_id(1),
    };
    for (cap, binds) in [
        (
            Some(60_000_000),
            vec!["account 1: 60 accounts.toml".to_owned()],
        ),
        (None, Vec::new()),
    ] {
        world.lists(cap);
        assert_eq!(beside(&world, purse), (binds, Vec::new()), "{RULES}");
    }
    world.lists(Some(60_000_000));
    let (binds, _) = beside(&world, of_project(1));
    assert!(
        !binds.iter().any(|one| one.contains("account")),
        "{binds:?}"
    );

    world.writes("accounts.toml", "[[account]]\nid = \n");
    let (binds, unweighed) = beside(&world, purse);
    assert_eq!(binds, Vec::<String>::new(), "{RULES}");
    assert_eq!(unweighed, ["never read: accounts.toml"], "{RULES}");
    let (_, unweighed) = found_beside(&world, purse, &[]);
    assert!(!is_all_read(&unweighed), "{RULES}");
}

/// The item of a reached budget of an account stays while the accounts file still sets the cap that it names.
#[test]
fn what_was_reached_on_an_account_stays_while_its_file_sets_the_same_cap() {
    let listed = AccountRef::Listed {
        account: account_id(1),
    };
    for (in_the_file, goes) in [
        (Some(15_000_000), false),
        (Some(20_000_000), true),
        (None, true),
    ] {
        let world = World::new("setting-account-reached");
        world.lists(in_the_file);
        let place = BudgetOf::Account {
            account: account_id(1),
        };
        let (binds, unweighed) = found_beside(&world, place, &[]);
        let (tree, told) = (world.tree(), world.told());
        let runs = Runs {
            tree: &tree,
            told: &told,
        };
        let changed = Changed {
            place,
            cap: Some(dollars(99)),
            accounts: World::accounts(),
            of_files: binds.into_iter().filter_map(of_a_file).collect(),
            is_asked: is_all_read(&unweighed),
        };
        let mut reached = reached_of(14).into_fields();
        reached.run = None;
        let Data::BudgetReached(budget) = &mut reached.data else {
            panic!("the event of a reached budget");
        };
        budget.budget = BudgetPlace::Account {
            account: listed.clone(),
        };
        budget.day = Some(hive_core::event::budget::BudgetDay {
            from: at(0),
            until: at(60),
        });
        let reached = Event::new(reached).expect("an event of an account");
        let is_over = changed.takes_away(&reached, runs);
        assert_eq!(is_over, goes, "{in_the_file:?}: {RULES}");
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
    // No file gives the project of the run.
    let expected = [
        "nobody gives project 2",
        "never read: shop/web/project.toml",
        "a run above",
    ];
    assert_eq!(unweighed, expected, "{RULES}");

    // The project of the run above is one that no file gives, and the file of the one below it names it.
    let world = capped("setting-given");
    let of_shop = world.home.folder().join("projects/shop/project.toml");
    std::fs::remove_file(of_shop).expect("a file of a test goes");
    let (_, unweighed) = beside(&world, of_run(12));
    let above = "nobody knows above: shop/web/project.toml";
    assert_eq!(unweighed, [above, "nobody gives project 1"], "{RULES}");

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

/// A checkout that did not answer since the daemon started may set a cap on the project that it declared last. It is
/// said by its file for that project, for one below it and for a run of either, and what is known is named beside it.
#[test]
fn the_file_of_a_checkout_that_is_away_is_said_for_what_it_may_hold() {
    let world = capped("setting-away");
    let away = [(project_id(1), "far/.hive/project.toml".to_owned())];
    let of_listed = BudgetOf::Account {
        account: account_id(1),
    };
    for (place, is_said) in [
        (of_project(1), true),
        (of_project(2), true),
        (of_run(12), true),
        (of_project(3), false),
        (of_listed, false),
    ] {
        let (binds, unweighed) = beside_away(&world, place, &away);
        let (as_before, others) = beside(&world, place);
        assert_eq!(binds, as_before, "{place:?}: {RULES}");
        let said = "never read: far/.hive/project.toml".to_owned();
        let said = is_said.then_some(said).into_iter().chain(others);
        assert_eq!(unweighed, said.collect::<Vec<_>>(), "{place:?}: {RULES}");
    }

    // The run above is of that project, and the run itself of another one that does not stand below it.
    let mut world = capped("setting-away-above");
    world.project = 3;
    let said = "never read: far/.hive/project.toml".to_owned();
    for (place, is_said) in [(of_run(12), true), (of_project(3), false)] {
        let (_, unweighed) = beside_away(&world, place, &away);
        assert_eq!(unweighed.contains(&said), is_said, "{place:?}: {RULES}");
    }
}

/// A checkout whose file never loaded may set a cap as well, on the project that it declared last and on what lies
/// below it, though another file gives that project.
#[test]
fn the_file_of_a_checkout_that_never_loaded_is_said_for_what_it_may_hold() {
    let mut world = capped("setting-lost-clone");
    world.writes("clone/.hive/project.toml", "id = \n");
    world.other = vec!["clone"];
    let said = "never read: clone/.hive/project.toml".to_owned();
    for place in [of_project(1), of_project(2), of_run(12)] {
        // Nobody knows of which project it is, or it is of one that holds none of the work.
        world.declared = Vec::new();
        let as_before = beside(&world, place);
        assert!(
            !as_before.1.contains(&said),
            "{place:?}: {as_before:?}: {RULES}"
        );
        world.declared = vec![("clone", 3)];
        assert_eq!(beside(&world, place), as_before, "{place:?}: {RULES}");
        world.declared = vec![("clone", 1)];
        let (binds, unweighed) = beside(&world, place);
        assert_eq!(binds, as_before.0, "{place:?}: {RULES}");
        assert!(
            unweighed.contains(&said),
            "{place:?}: {unweighed:?}: {RULES}"
        );
    }
}

/// A run above of another project is held by what holds that one, also by the file of a checkout that never loaded.
#[test]
fn a_file_that_never_loaded_is_said_for_a_run_above_of_another_project() {
    let mut world = capped("setting-lost-above");
    world.project = 3;
    world.writes(
        "projects/till/project.toml",
        &declares(3, "name = \"till\"\n"),
    );
    world.writes("clone/.hive/project.toml", "id = \n");
    world.other = vec!["clone"];
    world.declared = vec![("clone", 3)];
    let said = "never read: clone/.hive/project.toml".to_owned();
    // Run 13 of project 2 stands below run 12, and run 11 above both.
    for (run, is_said) in [(13, true), (12, true), (11, false)] {
        let (_, unweighed) = beside(&world, of_run(run));
        assert_eq!(
            unweighed.contains(&said),
            is_said,
            "{run}: {unweighed:?}: {RULES}"
        );
    }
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
        let held = held(world);
        let is_asked = |_| true;
        let held = learned.then_some((&held, &is_asked as _));
        may_hold(place, session_id(session), runs, held, &World::accounts())
    };
    let of_listed = |n| BudgetOf::Account {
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
        (of_listed(1), true),
        (of_listed(2), true),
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
    // Neither a tree nor a file gives the project of the run, or its place was not asked yet.
    let (tree, told) = (world.tree(), world.told());
    let runs = Runs {
        tree: &tree,
        told: &told,
    };
    let known = held(&world);
    for (held, is_asked, is_held) in [
        (&known, true, false),
        (&known, false, true),
        (&Lines::default(), true, true),
    ] {
        let held: (&Lines, &dyn Fn(RunId) -> bool) = (held, &|_| is_asked);
        let holds = may_hold(of_project(3), session_id(31), runs, Some(held), &[]);
        assert_eq!(holds, is_held, "asked {is_asked}: {RULES}");
    }
    let mut placed = World::new("setting-may-hold-placed");
    placed.account = Some(AccountRef::Listed {
        account: account_id(1),
    });
    assert!(holds(&placed, of_listed(1), 31, true), "{RULES}");
    assert!(!holds(&placed, of_listed(2), 31, true), "{RULES}");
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
        let holds = |session| may_hold(place, joined(session), runs, Some((&held, &|_| true)), &[]);
        assert!(holds(14) && holds(15), "{place:?}: {RULES}");
    }
}

/// An event that says of the run `n` that its budget of 15 dollars was reached.
fn reached_of(n: u8) -> Event {
    let budget = hive_core::event::budget::Reached {
        budget: BudgetPlace::Run {},
        day: None,
        cap: dollars(15),
        unit: BudgetUnit::Money,
        spent: dollars(16),
        unpriced: hive_core::cost::Count::new(0).expect("a count"),
    };
    Event::new(EventFields {
        id: EventId::new(at(30), [77; RANDOM_BYTES]),
        at: at(30),
        node: node(),
        source: Source::Hive,
        run: Some(run_of(n)),
        agent: None,
        session: None,
        turn: None,
        actor: None,
        data: Data::BudgetReached(budget),
    })
    .expect("an event of a test")
}

/// Two runs that count as one have a budget each, of the same cap. The person changes one of them: the other one
/// still holds the work to that cap, so what was said of it stays.
#[test]
fn what_was_reached_stays_while_the_same_cap_holds_the_run_by_its_other_name() {
    for (set, by_the_other, goes) in [
        (14, 15_000_000, false),
        (15, 15_000_000, false),
        (14, 16_000_000, true),
        (15, 16_000_000, true),
    ] {
        let mut world = World::new("setting-other-name");
        let other = if set == 14 { 15 } else { 14 };
        world.set = vec![
            (BudgetPlace::Run {}, Some(run_of(set)), 15_000_000),
            (BudgetPlace::Run {}, Some(run_of(other)), by_the_other),
        ];
        world.more = [opened(14, None), opened(15, Some(14))].concat();
        let (tree, told) = (world.tree(), world.told());
        let runs = Runs {
            tree: &tree,
            told: &told,
        };
        let changed = Changed {
            place: BudgetOf::Run { run: run_of(set) },
            cap: Some(dollars(99)),
            accounts: Vec::new(),
            of_files: Vec::new(),
            is_asked: true,
        };
        for named in [14, 15] {
            let is_over = changed.takes_away(&reached_of(named), runs);
            assert_eq!(is_over, goes, "{set}, {by_the_other}, {named}: {RULES}");
        }
    }
}

/// Of the cap that the command before and a file gave alike one item was raised, which goes. That of a cap which the
/// file alone gives stays.
#[test]
fn what_was_reached_goes_where_the_command_before_gave_the_cap_of_the_file_too() {
    for (before, goes) in [(15_000_000, true), (16_000_000, false)] {
        let mut world = World::new("setting-as-the-file");
        world.set = vec![(BudgetPlace::Run {}, Some(run_of(14)), before)];
        world.more = opened(14, None);
        let (tree, told) = (world.tree(), world.told());
        let runs = Runs {
            tree: &tree,
            told: &told,
        };
        let changed = Changed {
            place: BudgetOf::Run { run: run_of(14) },
            cap: Some(dollars(99)),
            accounts: Vec::new(),
            of_files: vec![(CapPlace::Run { run: run_of(14) }, dollars(15))],
            is_asked: true,
        };
        let is_over = changed.takes_away(&reached_of(14), runs);
        assert_eq!(is_over, goes, "{before}: {RULES}");
    }
}

/// While a place was not asked, its file may set any cap. So the item of a cap that no command gave stays, and goes
/// once every file is known and none gives it.
#[test]
fn what_was_reached_stays_where_a_file_that_was_not_asked_may_give_the_cap() {
    for (before, is_asked, goes) in [
        (15_000_000, false, true),
        (16_000_000, false, false),
        (16_000_000, true, true),
    ] {
        let mut world = World::new("setting-not-asked");
        world.set = vec![(BudgetPlace::Run {}, Some(run_of(14)), before)];
        world.more = opened(14, None);
        let (tree, told) = (world.tree(), world.told());
        let runs = Runs {
            tree: &tree,
            told: &told,
        };
        let changed = Changed {
            place: BudgetOf::Run { run: run_of(14) },
            cap: Some(dollars(99)),
            accounts: Vec::new(),
            of_files: Vec::new(),
            is_asked,
        };
        let is_over = changed.takes_away(&reached_of(14), runs);
        assert_eq!(is_over, goes, "{before}, {is_asked}: {RULES}");
    }
}

/// A file that never read may set the cap that was reached, whether its checkout did not answer or it does not load.
/// So the item stays, and goes once the file is mended and sets no such cap.
#[test]
fn what_was_reached_stays_where_a_file_that_never_read_may_give_the_cap() {
    let mut world = capped("setting-reached-lost");
    world.set = vec![(BudgetPlace::Run {}, Some(run_of(14)), 16_000_000)];
    world.more = opened(14, None);
    world.other = vec!["clone"];
    world.declared = vec![("clone", 1)];
    for (text, goes) in [
        ("id = \n".to_owned(), false),
        (declares(1, "name = \"shop\"\n"), true),
    ] {
        world.writes("clone/.hive/project.toml", &text);
        let place = BudgetOf::Run { run: run_of(14) };
        let (_, unweighed) = found_beside(&world, place, &[]);
        let (tree, told) = (world.tree(), world.told());
        let runs = Runs {
            tree: &tree,
            told: &told,
        };
        let changed = Changed {
            place,
            cap: Some(dollars(99)),
            accounts: Vec::new(),
            of_files: Vec::new(),
            is_asked: is_all_read(&unweighed),
        };
        let is_over = changed.takes_away(&reached_of(14), runs);
        assert_eq!(is_over, goes, "{text}: {unweighed:?}: {RULES}");
    }
    // A run whose folder was not asked, and a daemon that places nothing, leave a file open as well.
    for one in [Unasked::RunFolder { run: run_of(14) }, Unasked::Other] {
        assert!(!is_all_read(&[one]), "{RULES}");
    }
    assert!(is_all_read(&[Unasked::RunAbove {}]), "{RULES}");
}

/// A store that keeps how many events each batch held.
struct Batches {
    store: MemoryStore,
    held: Vec<usize>,
}

impl Writer for Batches {
    fn store(&self) -> StoreId {
        Writer::store(&self.store)
    }

    fn append(&mut self, batch: Vec<String>) -> Result<Vec<Appended>, StoreError> {
        self.held.push(batch.len());
        self.store.append(batch)
    }

    fn claim(&mut self, _: ProjectId, _: &RunName, _: RunId) -> Result<Claim, StoreError> {
        unreachable!("a budget claims no name")
    }
}

/// A job over a log, with the projections that read it.
struct Job<'a> {
    over: OverStore<'a, MemoryReader>,
    inbox: Inbox,
    tree: Tree,
    told: Told,
}

impl Writing for Job<'_> {
    fn view(&self, read: &mut dyn FnMut(&dyn Reader)) {
        self.over.view(read);
    }

    fn writer(&mut self) -> Appends<'_> {
        self.over.writer()
    }
}

impl Deciding for Job<'_> {
    fn inbox(&mut self, read: &mut dyn FnMut(&Inbox)) -> Result<(), StoreError> {
        read(&self.inbox);
        Ok(())
    }

    fn runs(&mut self, read: &mut dyn FnMut(Runs<'_>)) -> Result<(), StoreError> {
        let (tree, told) = (&self.tree, &self.told);
        read(Runs { tree, told });
        Ok(())
    }

    fn blobs(&mut self) -> &mut dyn Blobs {
        unreachable!("a budget has no body")
    }
}

/// The budget and the withdrawal of the item of its cap of before are one batch, so a daemon that is killed leaves
/// both or none.
#[test]
fn a_budget_is_set_in_one_batch_with_what_goes_by_it() {
    let reached = reached_of(14);
    let raised = json!({
        "id": EventId::new(at(31), [78; RANDOM_BYTES]),
        "at": at(31),
        "node": node(),
        "source": "hive",
        "run": run_of(14),
        "agent": null,
        "session": null,
        "turn": null,
        "actor": null,
        "kind": "needs_you.raised",
        "version": 1,
        "data": {
            "id": NeedsYouId::new(at(31), [79; RANDOM_BYTES]),
            "kind": { "kind": "budget", "reached": reached.id },
            "question": format!("sha256:{}", "0".repeat(64)),
            "options": [],
            "recommended": null,
            "deadline": null,
        },
    });
    let mut texts = opened(14, None);
    texts.push(serde_json::to_string(&reached).expect("an event is JSON"));
    texts.push(raised.to_string());
    let mut store = MemoryStore::new(StoreId::from_uuid(Uuid::from_u128(7)));
    for one in store.append(texts).expect("the store in memory writes") {
        assert!(matches!(one, Appended::New(_)), "{one:?}");
    }
    let reader = store.reader();
    let (mut inbox, mut tree, mut told) = (Inbox::new(), Tree::default(), Told::default());
    rebuild(&mut inbox, &reader).expect("the store in memory reads");
    rebuild(&mut tree, &reader).expect("the store in memory reads");
    rebuild(&mut told, &reader).expect("the store in memory reads");
    let mut batches = Batches {
        store,
        held: Vec::new(),
    };
    let mut job = Job {
        over: OverStore::new(&mut batches, reader),
        inbox,
        tree,
        told,
    };
    let changed = Changed {
        place: BudgetOf::Run { run: run_of(14) },
        cap: Some(dollars(99)),
        accounts: Vec::new(),
        of_files: Vec::new(),
        is_asked: true,
    };
    let person = Actor::Person {
        person: PersonId::new(at(1), [1; RANDOM_BYTES]),
    };
    let around = Around {
        node: node(),
        clock: &At(at(40)),
        entropy: &SeededEntropy::new(3),
        sanitizer: &Clean,
    };
    let done = recorded(&mut job, &changed, person, &around).expect("the job writes");
    assert!(matches!(done, Decided::Recorded { .. }), "{RULES}");
    assert_eq!(batches.held, [2], "{RULES}");
}

/// The same command came before only where the log is about to name its place, so it is asked to come again.
#[test]
fn a_place_that_nothing_names_is_answered_by_what_came_of_the_id_before() {
    use served::Found;

    let decided = Decided::Refused(conflict());
    for (found, status) in [
        (Found::New, 404),
        (Found::Conflict, 409),
        (Found::Again(decided, Map::new()), 503),
    ] {
        let case = format!("{found:?}: {RULES}");
        assert_eq!(not_there(found).status, status, "{case}");
    }
}

/// No agent, no rule and no credential without an actor sets a budget, whatever let its request in.
#[test]
fn a_budget_is_set_by_a_person_alone() {
    let person = Actor::Person {
        person: PersonId::new(at(1), [1; RANDOM_BYTES]),
    };
    assert_eq!(the_person(Some(&person)), Ok(person), "{RULES}");
    let agent = Actor::Agent {
        agent: AgentId::new(at(1), [2; RANDOM_BYTES]),
    };
    let rule = Actor::Rule {
        rule: "a-rule".parse().expect("a name"),
        project: None,
    };
    for actor in [Some(&agent), Some(&rule), None] {
        let refused = the_person(actor).expect_err("nobody else sets one");
        assert_eq!(
            refused.error,
            ErrorCode::CommandRefused,
            "{actor:?}: {RULES}"
        );
    }
}

/// The event names the run of then, and the budget counts for the run that took it in. So its item goes with
/// another cap of that budget, and the same cap is not written as reached a second time.
#[test]
fn what_was_reached_before_a_run_was_taken_into_another_one_is_said_of_that_one() {
    for named in [14, 15] {
        let mut world = World::new("setting-reached-before");
        world.set = vec![(BudgetPlace::Run {}, Some(run_of(15)), 15_000_000)];
        world.more = [opened(14, None), opened(15, Some(14))].concat();
        let reached = reached_of(named);
        world
            .more
            .push(serde_json::to_string(&reached).expect("an event is JSON"));
        let (tree, told) = (world.tree(), world.told());
        let runs = Runs {
            tree: &tree,
            told: &told,
        };
        for (cap, goes) in [
            (Some(dollars(99)), true),
            (None, true),
            (Some(dollars(15)), false),
        ] {
            let changed = Changed {
                place: BudgetOf::Run { run: run_of(15) },
                cap,
                accounts: Vec::new(),
                of_files: Vec::new(),
                is_asked: true,
            };
            let is_over = changed.takes_away(&reached, runs);
            assert_eq!(is_over, goes, "the run {named}, {cap:?}: {RULES}");
        }
        let accounts = World::accounts();
        let budgets = runs.budgets(&accounts, |_| true);
        let of_15 = budgets.iter().find(|budget| budget.cap == dollars(15));
        let stands = runs.reached(of_15.expect("the budget"), None, (&Zone::utc(), &accounts));
        assert_eq!(stands, Some(reached.id), "the run {named}: {RULES}");
    }
}
