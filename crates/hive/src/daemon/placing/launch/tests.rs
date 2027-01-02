use std::num::NonZeroUsize;

use hive_core::account::AccountFields;
use hive_core::clock::NoEntropy;
use hive_core::cost::Money;
use hive_core::event::budget::{BoundPlace, BudgetPlace};
use hive_core::event::{
    EventFields, EventId, Source, model_request, session, tool, turn, workspace,
};
use hive_core::id::{ExternalId, RANDOM_BYTES, TurnId};
use hive_core::name::RunName;
use hive_core::place::System;
use hive_core::spine::TurnEndCause;
use hive_orch::inbox::record::Inbox;
use hive_registry::file::{Disk, Files};
use hive_registry::kinds::accounts::Using;
use hive_registry::kinds::project::{self, ProjectPath};
use hive_router::budget::{Budget, Spending};
use hive_router::enforce::account_of;
use hive_router::rules::stood::Stood;
use hive_router::rules::ways::Why;
use hive_store::contract::{
    self, Difference, Page, Position, ReadError, Reader, Scope, StoreError, StoreId, Stored,
};
use hive_store::projections::limits::{self, Limits as Readings};
use hive_store::projections::tree::Tree;

use super::super::budgets::Told;
use super::super::desk::{Back, Desk, Went};
use super::super::door::testing::WAY_OUT;
use super::super::uncounted;
use super::super::world::{
    World, account_id, agent_id, at, declares, node, project_id, run_id, session_id, spawn,
};
use super::*;
use crate::accounts::known::Look;
use crate::accounts::launch::OfFile;
use crate::accounts::skips::Skips;
use crate::daemon::stamp::StampClock;
use crate::enforce::launch::ByBudget;

/// Where the rules are stated.
const RULES: &str = "the module doc of crates/hive/src/daemon/placing/launch.rs";

/// Randomness that counts, so that each id is another.
#[derive(Default)]
struct Counts(std::sync::atomic::AtomicU8);

impl Entropy for Counts {
    fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
        let n = self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok([n; RANDOM_BYTES])
    }
}

/// The launch `n` into the project 2, which opens a run of its own.
fn launch(n: u8) -> ToPlace {
    ToPlace {
        project: project_id(2),
        role: None,
        tier: None,
        node: node(),
        run: run_id(100 + n),
        opens: true,
        cap: None,
        knows: None,
        agent: agent_id(100 + n),
        session: session_id(100 + n),
    }
}

/// The launch `n` into the run 12, which stands below the run 11.
fn joining(n: u8) -> ToPlace {
    ToPlace {
        run: run_id(12),
        opens: false,
        ..launch(n)
    }
}

/// The facts of a launch in the world at `enforce`, which both sums say alike.
fn known(world: &World, asked: &ToPlace, minutes: i64) -> Facts {
    let (facts, by_the_sums) = known_at(world, asked, (minutes, Level::Enforce));
    let spent = |facts: &Facts| {
        let holds = Holds::default();
        let weighed = Weighed {
            spends: &facts.of.spends,
            holds: &holds,
        };
        let day = facts.zone.day(facts.at);
        let of = |one: &Budget| match one.place {
            Place::Run(run) => weighed.run(run),
            Place::Project(project) => weighed.project(project, day),
            Place::Account(account) => weighed.account(account, day),
        };
        let budgets = facts.of.budgets.iter();
        budgets.map(|one| (*one, of(one))).collect::<Vec<_>>()
    };
    let facts = facts.expect("the facts of a test");
    if let Some(by_the_sums) = by_the_sums {
        let by_the_sums = by_the_sums.expect("the facts of a test");
        assert_eq!(spent(&by_the_sums), spent(&facts), "both sums say the same");
    }
    facts
}

/// The facts of a launch at `level`, by each of the two sums.
fn known_at(
    world: &World,
    asked: &ToPlace,
    (minutes, level): (i64, Level),
) -> (Result<Facts, NoFacts>, Option<Result<Facts, NoFacts>>) {
    let at = (at(minutes), level);
    world.asks(|around| facts(asked, &world.place(), at, around))
}

/// The order of a person who lists no account.
fn none_listed() -> OfOrder {
    let (using, limits, skips) = (Using::default(), Readings::default(), Skips::default());
    let listed = limits::Known {
        accounts: &[],
        profiles: &[],
    };
    let look = Look::new(at(0), &using, listed, &limits, &skips);
    let known = crate::accounts::known::Known::at(&look, &Inbox::new());
    let harness = hive_claude::adapter::harness();
    let order = OfOrder::new(known, OfFile::default(), node(), harness);
    order.unwrap_or_else(|_| panic!("the file loads"))
}

/// What becomes of the launch on the desk, where nothing that is held is done, and what takes it back.
fn placed(
    desk: &Desk,
    world: &World,
    (asked, level): (&ToPlace, Level),
    minutes: i64,
) -> Result<(Launch, Option<Back>), NoLaunch> {
    let facts = known(world, asked, minutes);
    desk.launch((&facts, level), &mut none_listed(), |_, _| false, |_| false)
}

/// What becomes of the launch, with nothing else held.
fn outcome_of(world: &World, asked: &ToPlace, level: Level) -> Result<Launch, NoLaunch> {
    placed(&Desk::default(), world, (asked, level), 10).map(|(launch, _)| launch)
}

fn tier(launch: &Launch) -> Tier {
    let decided = launch.decided.as_ref().expect("a decision of a test");
    decided.placement.tier
}

/// A world whose budget of the project 1 leaves what the tier `standard` costs, and a little more, but not
/// twice that and not `fast` beside it.
fn at_the_last(name: &str) -> World {
    let mut world = World::new(name);
    let shop = BudgetPlace::Project {
        project: project_id(1),
    };
    let left = world.price("sonnet") + world.price("haiku") / 2;
    world.set = vec![(shop, None, 100_000_000 + left)];
    world.spent = vec![(12, at(6), 100_000_000)];
    world
}

#[test]
fn a_launch_is_placed_by_the_routes_of_its_project_and_its_role() {
    let world = World::new("launch-routes");
    let rule = "[[rule]]\nname = \"plans\"\nmatch = { role = \"architect\" }\ntier = \"deep\"\n";
    world.writes("projects/shop/router.toml", rule);
    let of_role = |role: &str| ToPlace {
        role: Some(role.parse().expect("a name of a role")),
        ..launch(1)
    };
    let named = ToPlace {
        tier: Some((Tier::Fast, PersonId::new(at(0), [7; RANDOM_BYTES]))),
        ..of_role("architect")
    };
    for (asked, gives, model) in [
        (launch(1), Tier::Standard, "sonnet"),
        (named, Tier::Fast, "haiku"),
        (of_role("writer"), Tier::Standard, "sonnet"),
        (of_role("architect"), Tier::Deep, "opus"),
    ] {
        let launch = outcome_of(&world, &asked, Level::Enforce).expect("it is placed");
        assert_eq!(tier(&launch), gives, "{asked:?}: {RULES}");
        let placement = &launch.placement;
        assert_eq!(placement.node(), node());
        assert_eq!(placement.workspace(), world.place().workspace, "{RULES}");
        assert_eq!(account_of(placement), None, "{RULES}");
        let price = Money::from_micros(world.price(model)).expect("a price of a test");
        assert_eq!(launch.hold, Some(price), "{RULES}");
    }
}

/// The `path` below the home as the words name it, with the separator of the system.
fn shown(path: &str) -> String {
    path.replace('/', std::path::MAIN_SEPARATOR_STR)
}

#[test]
fn the_cap_for_each_run_holds_a_launch_before_its_run_is_there_and_the_log_names_no_such_run() {
    let world = World::new("launch-cap");
    world.limits("[limits]\nbudget_per_run_usd = 0.01\n");
    let no = outcome_of(&world, &launch(1), Level::Enforce).expect_err("the cap is too low");
    assert!(
        no.words.contains("the budget of the run leaves too little"),
        "{}",
        no.words
    );
    assert!(
        no.words.contains(&shown("projects/shop/project.toml")),
        "{}",
        no.words
    );
    assert_eq!(no.record, None, "{RULES}");
    // What another run of the project spent is no money of this one.
    let mut world = World::new("launch-cap-of-its-own");
    world.limits("[limits]\nbudget_per_run_usd = 100\n");
    world.spent = vec![(12, at(6), 200_000_000)];
    assert!(
        outcome_of(&world, &launch(1), Level::Enforce).is_ok(),
        "{RULES}"
    );
    let no = outcome_of(&world, &joining(1), Level::Enforce).expect_err("its run is over it");
    let of = no.record.map(|one| one.bound.place);
    assert_eq!(of, Some(BoundPlace::Run { run: run_id(12) }), "{RULES}");
}

/// The log does not hold the budget yet, so the launch brings it.
#[test]
fn the_cap_that_a_launch_gives_its_run_holds_it_and_is_what_its_words_name() {
    let world = World::new("launch-gives");
    let capped = |cap: u64, asked: ToPlace| ToPlace {
        cap: Some(Money::from_micros(cap).expect("a cap")),
        ..asked
    };
    let of = |cap, level| outcome_of(&world, &capped(cap, launch(1)), level);
    let given = "the budget that this launch gives its run";
    let standard = world.price("sonnet");

    let launch_of = of(standard, Level::Enforce).expect("the cap is what its tier costs");
    assert_eq!(tier(&launch_of), Tier::Standard, "{RULES}");
    let whole = Money::from_micros(standard).expect("a cap");
    assert_eq!(launch_of.left, Left::Within(whole), "{RULES}");
    let lower = of(standard - 1, Level::Enforce).expect("a tier below costs less");
    assert_eq!(tier(&lower), Tier::Fast, "{RULES}");

    let no = of(1, Level::Enforce).expect_err("no tier costs so little");
    let says = format!("{given} leaves too little for it");
    assert!(no.words.contains(&says), "{}: {RULES}", no.words);
    assert!(
        no.words.contains("You can change the budget"),
        "{}",
        no.words
    );
    assert_eq!(no.record, None, "the log holds no such budget: {RULES}");
    let least = of(1, Level::Advise).expect("at advise it is not reached");
    let one = Money::from_micros(1).expect("a cap");
    assert_eq!(least.left, Left::Within(one), "{RULES}");
    let no = of(0, Level::Advise).expect_err("a cap of nothing is reached");
    assert!(no.words.contains(given), "{}: {RULES}", no.words);
    let no = of(standard, Level::Shadow).expect_err("nothing would keep it to its cap");
    assert!(no.words.contains(given), "{}: {RULES}", no.words);

    // The lower one binds, and a file that gives each run the same cap is what is to be changed as well.
    world.limits("[limits]\nbudget_per_run_usd = 0.01\n");
    for cap in [100_000_000, 10_000] {
        let no = of(cap, Level::Enforce).expect_err("the cap of the file is too low");
        let of_file = no.words.contains("the budget of the run leaves too little");
        assert!(of_file, "{cap}: {}: {RULES}", no.words);
        let file = shown("projects/shop/project.toml");
        assert!(no.words.contains(&file), "{cap}: {}: {RULES}", no.words);
    }
    let no = of(1, Level::Enforce).expect_err("its own is lower");
    assert!(no.words.contains(given), "{}: {RULES}", no.words);
    // Of a run that is there it is weighed with what that run spent, and no refusal names it to the log.
    let mut world = World::new("launch-gives-joined");
    world.spent = vec![(12, at(6), 5_000_000)];
    let joined = capped(5_000_000, joining(1));
    let no = outcome_of(&world, &joined, Level::Enforce).expect_err("the run spent it");
    assert!(no.words.contains(given), "{}: {RULES}", no.words);
    assert_eq!(no.record, None, "{RULES}");
}

#[test]
fn a_launch_into_a_run_is_held_by_the_budgets_of_the_runs_above_it() {
    let mut world = World::new("launch-joins");
    world.set = vec![(BudgetPlace::Run {}, Some(run_id(11)), 5_000_000)];
    world.spent = vec![(12, at(6), 5_000_000)];
    let no = outcome_of(&world, &joining(1), Level::Advise).expect_err("the budget is reached");
    let of = no.record.map(|one| one.bound.place);
    assert_eq!(of, Some(BoundPlace::Run { run: run_id(11) }), "{RULES}");
    assert!(
        outcome_of(&world, &launch(1), Level::Enforce).is_ok(),
        "{RULES}"
    );
    // Nobody knows what holds a run that the log does not hold.
    let lost = ToPlace {
        run: run_id(77),
        ..joining(1)
    };
    let why = |asked| known_at(&world, asked, (10, Level::Enforce)).0.err();
    assert_eq!(why(&lost), Some(NoFacts::Unknown), "{RULES}");
    // Nor does a launch into another project join it.
    let other = ToPlace {
        project: project_id(3),
        ..joining(1)
    };
    assert_eq!(why(&other), Some(NoFacts::Unknown), "{RULES}");
}

#[test]
fn a_run_above_a_launch_that_the_log_does_not_hold_is_said_with_it() {
    let mut world = World::new("launch-run-lost");
    // The budget of a run that stands somewhere, which may be one above the work.
    world.set = vec![(BudgetPlace::Run {}, Some(run_id(14)), 1)];
    let at = |world: &World, level| outcome_of(world, &joining(1), level);
    let says = |world: &World| {
        let launch = at(world, Level::Advise).expect("it is placed");
        let said = launch.unasked.unwrap_or_default();
        said.contains("A run above this one is not known")
    };
    assert!(!says(&world), "{RULES}");
    assert!(at(&world, Level::Enforce).is_ok(), "{RULES}");
    world.lost = vec![11];
    assert!(says(&world), "{RULES}");
    let no = at(&world, Level::Enforce).expect_err("nobody knows what holds it");
    let says = "a run above this one is not known";
    assert!(no.words.contains(says), "{}: {RULES}", no.words);
}

/// The run 12 of the project 3, of which no file was read, stands above the run 13, which the launch joins. The
/// words of the refusal say where that one works, as the log shows it. Where nobody can know that folder, since a
/// value of the vault stands in its path, the launch goes and says so.
#[test]
fn a_run_above_a_launch_of_whose_project_no_file_was_read_refuses_it_at_enforce_alone() {
    let below = ToPlace {
        run: run_id(13),
        ..joining(1)
    };
    let workspace = WorkspaceId::new(at(0), [7; RANDOM_BYTES]);
    let of = |folder: Option<(&str, NodeId)>, unnamed: Option<&[WorkspaceId]>| {
        let mut world = World::new("launch-uncapped");
        world.project = 3;
        world.all = unnamed.is_none();
        world.unnamed = unnamed.unwrap_or_default().iter().copied().collect();
        world.more = Vec::from_iter(folder.map(|(folder, node)| {
            let recorded = workspace::Recorded {
                workspace,
                system: System::Linux,
                folder: Path::new(folder.to_owned()).expect("a folder of a test"),
                resolved: None,
                source: None,
                checkout: None,
                repository: None,
            };
            let fields = EventFields {
                id: EventId::new(at(0), [77; RANDOM_BYTES]),
                at: at(0),
                node,
                source: Source::Hive,
                run: None,
                agent: None,
                session: None,
                turn: None,
                actor: None,
                data: recorded.into(),
            };
            let event = Event::new(fields).expect("an event of a test holds together");
            serde_json::to_string(&event).expect("an event writes")
        }));
        world
    };
    let other = NodeId::new(at(0), [6; RANDOM_BYTES]);
    let value = "/srv/[vault:acme/one]/till";
    for (folder, unnamed, says) in [
        (
            Some(("/srv/till", node())),
            None,
            "Hive looked in the folder /srv/till, where it works",
        ),
        // A value came to this daemon, so its folder was asked, though that of another run is one that nobody knows.
        (
            Some((value, node())),
            None,
            "Hive looked in the folder /srv/[vault:acme/one]/till, where it works",
        ),
        (
            Some((value, node())),
            Some(&[WorkspaceId::new(at(0), [8; RANDOM_BYTES])][..]),
            "Hive looked in the folder /srv/[vault:acme/one]/till, where it works",
        ),
        (
            Some(("/srv/till", other)),
            None,
            "It works on another machine",
        ),
        (None, None, "Hive does not know in which folder it works"),
    ] {
        let world = of(folder, unnamed);
        let at_level = |level| {
            let (facts, _) = known_at(&world, &below, (10, level));
            let facts = facts.expect("the facts of a test");
            facts.outcome(level, &NoneListed, &Holds::default())
        };
        let no = at_level(Level::Enforce).expect_err("nobody knows its cap");
        assert!(no.words.contains(says), "{says}: {}: {RULES}", no.words);
        for level in [Level::Shadow, Level::Advise] {
            let said = at_level(level).expect("it goes").unasked;
            let said = said.unwrap_or_default();
            let is_said = said.contains("where a run above this one works, so the launch");
            assert!(is_said, "{level:?}: {said}: {RULES}");
            let knows = said.contains("No budget holds this session");
            assert!(!knows, "{level:?}: {said}: {RULES}");
        }
    }
    let world = of(Some((value, node())), Some(&[workspace]));
    let said = outcome_of(&world, &below, Level::Enforce).expect("no wait mends that");
    let said = said.unasked.unwrap_or_default();
    for says in [
        "A run above this one works in a folder whose path holds a value of the vault",
        "where a run above this one works, so the launch",
    ] {
        assert!(said.contains(says), "{says}: {said}: {RULES}");
    }
    let knows = said.contains("No budget holds this session");
    assert!(!knows, "{said}: {RULES}");
    // The run that the launch joins is held by the files of its own project, which were read.
    let world = of(None, None);
    assert!(
        outcome_of(&world, &launch(1), Level::Enforce).is_ok(),
        "{RULES}"
    );
}

#[test]
fn a_model_that_has_no_price_is_said_with_the_one_at_whose_price_it_is_weighed() {
    let world = World::new("launch-price-by");
    // The dial of the installation, which stands above that of every project.
    let model = "[default]\ntier = \"standard\"\nharness = \"claude-code\"\n\n[tiers.claude-code]\nstandard = { model = \"claude-sonnet-99\", effort = \"medium\" }\n";
    world.writes("router.toml", model);
    world.limits("[limits]\nbudget_per_run_usd = 0.01\n");
    let no = outcome_of(&world, &launch(1), Level::Enforce).expect_err("the cap is too low");
    let says = "The model claude-sonnet-99 has no price, so it is weighed at the price of claude-";
    assert!(no.words.contains(says), "{}: {RULES}", no.words);
}

#[test]
fn two_launches_into_one_run_cannot_both_take_the_last_of_its_budget_or_of_one_above() {
    for run in [12, 11] {
        let mut world = World::new("launch-one-run");
        let left = world.price("sonnet") + world.price("haiku") / 2;
        world.set = vec![(BudgetPlace::Run {}, Some(run_id(run)), left)];
        let desk = Desk::default();
        let enforce = |asked: &ToPlace| placed(&desk, &world, (asked, Level::Enforce), 10);
        assert!(enforce(&joining(1)).is_ok(), "{run}: {RULES}");
        let no = enforce(&joining(2)).expect_err("its money is held for the first");
        assert!(no.words.contains("has not spent yet"), "{}", no.words);
        assert!(enforce(&launch(3)).is_ok(), "in a run of its own: {RULES}");
    }
}

#[test]
fn two_launches_at_once_cannot_both_take_the_last_of_a_budget() {
    let world = at_the_last("launch-twice");
    let desk = Desk::default();
    let enforce = |n: u8, minutes| placed(&desk, &world, (&launch(n), Level::Enforce), minutes);
    let (first, back) = enforce(1, 10).expect("the first launch is placed");
    assert_eq!(tier(&first), Tier::Standard, "{RULES}");
    let no = enforce(2, 10).expect_err("its money is held for the first");
    assert!(
        no.words
            .contains("for work that has started and has not spent yet"),
        "{}",
        no.words
    );
    assert_eq!(Kind::of(&no), Kind::Held, "{RULES}");
    assert_eq!((no.record, no.since), (None, Some(at(10))), "{RULES}");
    assert_eq!(desk.stands(), (0, 1), "a refusal holds nothing: {RULES}");
    // The first one was not written, so the second takes the money.
    desk.take_back(back.into_iter().collect());
    assert_eq!(desk.stands(), (0, 0), "{RULES}");
    assert!(enforce(2, 10).is_ok(), "{RULES}");
    // Nothing is held for longer than its time.
    assert!(enforce(3, 19).is_err(), "{RULES}");
    assert!(enforce(3, 20).is_ok(), "{RULES}");
}

#[test]
fn a_launch_and_a_worker_cannot_both_take_the_last_of_a_budget() {
    let world = at_the_last("launch-worker");
    let worker = |desk: &Desk| {
        let facts = world.facts(at(10)).expect("the facts of a test");
        let call = spawn(at(10), None, None);
        desk.open(facts, (call.clone(), None), |_, _| false, |_| false);
        let becomes = crate::enforce::Spawns::becomes(desk, &call).expect("the desk answers");
        desk.close(Went::On);
        !matches!(becomes, crate::enforce::Becomes::Refused(_))
    };
    let launches = |desk: &Desk| placed(desk, &world, (&launch(1), Level::Enforce), 10).is_ok();
    let desk = Desk::default();
    assert!(launches(&desk) && !worker(&desk), "{RULES}");
    let desk = Desk::default();
    assert!(worker(&desk) && !launches(&desk), "{RULES}");
}

#[test]
fn what_is_held_for_a_launch_ends_with_its_first_request_and_with_its_end() {
    let world = at_the_last("launch-ends");
    let (session, agent) = (session_id(101), agent_id(101));
    let next = |done: &dyn Fn(SessionId, AgentId) -> bool, over: &dyn Fn(SessionId) -> bool| {
        let desk = Desk::default();
        placed(&desk, &world, (&launch(1), Level::Enforce), 10).expect("it is placed");
        let facts = known(&world, &launch(2), 11);
        desk.launch((&facts, Level::Enforce), &mut none_listed(), done, over)
            .is_ok()
    };
    assert!(!next(&|_, _| false, &|_| false), "{RULES}");
    assert!(
        next(&|of, by| (of, by) == (session, agent), &|_| false),
        "{RULES}"
    );
    assert!(next(&|_, _| false, &|of| of == session), "{RULES}");
    // Another agent of the session, or another session, is not the one of the launch.
    assert!(
        !next(&|of, by| of == session && by != agent, &|of| of != session),
        "{RULES}"
    );
}

/// The person's order of `accounts`, where the accounts file of the world lists them.
fn listed_in(world: &World, accounts: &[Account]) -> OfOrder {
    let (using, limits, skips) = (Using::default(), Readings::default(), Skips::default());
    let listed = limits::Known {
        accounts,
        profiles: &[],
    };
    let look = Look::new(at(0), &using, listed, &limits, &skips);
    let known = crate::accounts::known::Known::at(&look, &Inbox::new());
    let harness = hive_claude::adapter::harness();
    let person = Some(std::path::Path::new("/home/someone"));
    let file = OfFile::read(&world.registry().current(), &harness, person, &|_| None);
    OfOrder::new(known, file, node(), harness).expect("the file loads")
}

/// The person's order of the accounts of the world, in which the launch goes to the API account 1.
fn the_api(world: &World) -> OfOrder {
    listed_in(world, &World::accounts())
}

/// A launch on the API account 1, so many minutes after the start of the world.
fn on_the_api(
    desk: &Desk,
    world: &World,
    (n, level): (u8, Level),
    minutes: i64,
) -> Result<Launch, NoLaunch> {
    let facts = known(world, &launch(n), minutes);
    let placed = desk.launch(
        (&facts, level),
        &mut the_api(world),
        |_, _| false,
        |_| false,
    );
    placed.map(|(launch, _)| {
        let payer = facts.payer(&launch.placement).map(|one| one.id);
        assert_eq!(payer, Some(account_id(1)), "{RULES}");
        launch
    })
}

/// A world with the API account 1, this budget of its day, and what work on it has spent.
fn on_a_budget(name: &str, cap: u64, spent: Vec<(u8, Timestamp, u64)>) -> World {
    let mut world = World::new(name);
    world.account = Some(AccountRef::Listed {
        account: account_id(1),
    });
    world.lists(Some(cap));
    world.spent = spent;
    world
}

fn micros(micros: u64) -> Left {
    Left::Within(Money::from_micros(micros).expect("an amount of a test"))
}

/// The budget of the accounts file is what the session gets as its cap, and refuses the launch where it is reached.
#[test]
fn the_budget_of_the_accounts_file_holds_a_launch_on_its_account() {
    let cap = 60_000_000;
    for level in [Level::Advise, Level::Enforce] {
        let launched = |world: &World| on_the_api(&Desk::default(), world, (1, level), 10);
        let world = on_a_budget("launch-accounts-file", cap, vec![(11, at(6), 7)]);
        let launch = launched(&world).expect("it is placed");
        assert_eq!(launch.left, micros(cap - 7), "{level:?}: {RULES}");

        let world = on_a_budget("launch-accounts-reached", cap, vec![(11, at(6), cap)]);
        let no = launched(&world).expect_err("its budget is reached");
        let pays = "The account api pays by an API key, so each request costs money. Of its budget of $60.00 a day $0.00 is left today.";
        assert!(no.words.contains(pays), "{}: {RULES}", no.words);
        let record = no.record.expect("the refusal of a budget is recorded");
        assert!(
            matches!(record.bound.place, BoundPlace::Account { .. }),
            "{level:?}"
        );
    }
    // A command may have set a lower one, and the words are those of the one that refuses.
    let mut world = on_a_budget("launch-accounts-lower", cap, vec![(11, at(6), 7_000_000)]);
    let on_it = BudgetPlace::Account {
        account: AccountRef::Listed {
            account: account_id(1),
        },
    };
    world.set = vec![(on_it, None, 7_000_000)];
    let no = on_the_api(&Desk::default(), &world, (1, Level::Enforce), 10);
    let no = no.expect_err("the budget of the command is reached").words;
    let left = "Of its budget of $7.00 a day $0.00 is left today.";
    assert!(no.contains(left), "{no}: {RULES}");

    // Where the budget of a project refuses, who pays is no part of the reason.
    let world = on_a_budget("launch-accounts-project", cap, vec![(11, at(6), 5_000_000)]);
    world.limits("[limits]\nbudget_per_day_usd = 5\n");
    let no = on_the_api(&Desk::default(), &world, (1, Level::Enforce), 10);
    let no = no.expect_err("the budget of the project is reached");
    let of = no
        .record
        .expect("the refusal of a budget is recorded")
        .bound
        .place;
    assert!(matches!(of, BoundPlace::Project { .. }), "{RULES}");
    assert!(
        !no.words.contains("pays by an API key"),
        "{}: {RULES}",
        no.words
    );

    let world = on_a_budget("launch-accounts-shadow", cap, Vec::new());
    let shadow = world.asks(|around| {
        let facts = facts(&launch(1), &world.place(), (at(10), Level::Shadow), around);
        let facts = facts.expect("the facts of a test");
        facts.outcome(Level::Shadow, &the_api(&world), &Holds::default())
    });
    let no = shadow.0.expect_err("nothing would keep the session to it");
    assert!(
        no.words.contains("the budget of the account's day holds"),
        "{}",
        no.words
    );
}

/// Where a request stands in the day of the account whose cost nobody knows or can estimate, nobody knows what is
/// left, and the launch says so and what helps. It is that day's alone.
#[test]
fn what_was_spent_on_an_account_and_nobody_knows_leaves_nobody_knowing_what_is_left() {
    let mut world = on_a_budget("launch-accounts-unknown", 60_000_000, Vec::new());
    world.unpriced = vec![(12, 2, at(6))];
    let left = |minutes| {
        let launch = on_the_api(&Desk::default(), &world, (1, Level::Enforce), minutes);
        launch.expect("it is placed").left
    };
    let Left::Unknown(words) = left(10) else {
        panic!("somebody knows: {RULES}");
    };
    assert!(
        words.contains("the budget of the account's day whose cost nobody knows"),
        "{words}"
    );
    let pays = "The account api pays by an API key, so each request costs money. Of its budget of $60.00 a day nobody knows how much is left today.";
    assert!(words.starts_with(pays), "{words}: {RULES}");
    assert_eq!(left(MIDNIGHT), micros(60_000_000), "{RULES}");
}

/// The first minute of the next day, in the minutes of the world, which begins at nine.
const MIDNIGHT: i64 = 15 * 60;

/// A day's budget is whole again at midnight, and the amount that a session was launched with stays what it was. A
/// clock that is set back over midnight finds the day before as it was left, so that day is not spent twice.
#[test]
fn the_budget_of_an_account_goes_by_the_day_of_the_daemon_and_a_clock_set_back_gives_no_day_twice()
{
    let cap = 60_000_000;
    let world = on_a_budget("launch-midnight", cap, vec![(11, at(6), cap - 9_000_000)]);
    let desk = Desk::default();
    let left = |n, minutes| {
        let launch = on_the_api(&desk, &world, (n, Level::Advise), minutes);
        launch.map(|launch| launch.left)
    };
    let before = left(1, MIDNIGHT - 1).expect("there is money left");
    assert_eq!(before, micros(9_000_000), "{RULES}");
    // The first session is not asked again, so it may spend its amount beside the whole cap of the next day.
    let later = MIDNIGHT + 30;
    assert_eq!(left(2, later).expect("a new day"), micros(cap), "{RULES}");

    let world = on_a_budget("launch-set-back", cap, vec![(11, at(6), cap)]);
    let left = |minutes| {
        let launch = on_the_api(&Desk::default(), &world, (1, Level::Advise), minutes);
        launch.map(|launch| launch.left).ok()
    };
    for (minutes, wanted) in [
        (MIDNIGHT - 1, None),
        (MIDNIGHT, Some(micros(cap))),
        // The clock is set back by two minutes.
        (MIDNIGHT - 2, None),
    ] {
        assert_eq!(left(minutes), wanted, "{minutes}: {RULES}");
    }
}

/// Of launches at one moment each sees what is held for those before it, which is the price of their models and not
/// the amount that they were given. So three of them may spend nearly three times the cap together, and the page of
/// cost says so. Where the cap is no more than that price, the second one waits.
#[test]
fn launches_at_one_moment_see_what_is_held_for_each_other_and_each_gets_the_rest() {
    let cap = 60_000_000;
    let world = on_a_budget("launch-at-once", cap, Vec::new());
    let held = world.price("sonnet");
    assert!(held > 0 && held * 2 < cap, "{held}");
    let desk = Desk::default();
    for (n, before) in (1..).zip(0..3) {
        let launch = on_the_api(&desk, &world, (n, Level::Enforce), 10).expect("it is placed");
        assert_eq!(launch.hold.map(Money::micros), Some(held), "{RULES}");
        assert_eq!(launch.left, micros(cap - before * held), "{RULES}");
    }

    let world = on_a_budget("launch-the-last", held, Vec::new());
    let desk = Desk::default();
    let enforce = |n| on_the_api(&desk, &world, (n, Level::Enforce), 10);
    assert_eq!(enforce(1).expect("the first").left, micros(held), "{RULES}");
    let no = enforce(2).expect_err("all of it is held for the first");
    assert_eq!(Kind::of(&no), Kind::Held, "{}", no.words);
    assert!(
        no.words.contains("pays by an API key") && no.words.contains("$0.00 is left today"),
        "{}: {RULES}",
        no.words
    );
}

/// An account that pays by a key takes no launch at any level without a budget of a day of its own. One of the run or
/// of the project holds beside it and does not take its place. A budget that a command set there does as well as one
/// of the accounts file, and an account with a login needs none. What another account has of it, which pays by a key as
/// well and stands before this one, counts for that one alone.
#[test]
fn a_launch_on_an_account_that_pays_by_a_key_needs_a_budget_of_that_account() {
    let of_the_project = BudgetPlace::Project {
        project: project_id(1),
    };
    let of_the_account = BudgetPlace::Account {
        account: AccountRef::Listed {
            account: account_id(1),
        },
    };
    let world = |name: &str| {
        let mut world = on_a_budget(name, 1, Vec::new());
        world.lists(None);
        world.set = Vec::new();
        world
    };
    for level in [Level::Advise, Level::Enforce] {
        let launched = |world: &World| on_the_api(&Desk::default(), world, (1, level), 10);
        let mut bare = world("launch-key-bare");
        for set in [None, Some((of_the_project.clone(), None, 60_000_000))] {
            bare.set = set.into_iter().collect();
            let no = launched(&bare).expect_err("nothing holds the account");
            for says in [
                "the account api pays by an API key, so each request of this session costs money",
                "no budget of a day stands on that account",
                "Write budget_per_day_usd =",
                "above its [[account.profile]]",
            ] {
                assert!(no.words.contains(says), "{level:?}: {}: {RULES}", no.words);
            }
            assert!(no.record.is_none(), "{level:?}: no budget refused it");
        }
        bare.set.clear();
        let bare = known(&bare, &launch(1), 10);
        let mut set = world("launch-key-set");
        set.set = vec![(of_the_account.clone(), None, 7_000_000)];
        let launch = launched(&set).expect("a command set a budget there");
        assert_eq!(launch.left, micros(7_000_000), "{level:?}: {RULES}");

        // The order is asked with the accounts that their budget leaves out, whoever refuses the launch.
        let by_budget = vec![ByBudget {
            account: account_id(2),
            until: None,
            reached: true,
        }];
        let launch = Launch {
            by_budget: by_budget.clone(),
            ..launch
        };
        let no = bare.pays(launch, &Holds::default());
        let no = no.expect_err("nothing holds the account");
        assert_eq!(no.by_budget, by_budget, "{RULES}");
    }
    let shadow = world("launch-key-shadow");
    let order = the_api(&shadow);
    let shadow = shadow.asks(|around| {
        let facts = facts(&launch(1), &shadow.place(), (at(10), Level::Shadow), around);
        let facts = facts.expect("the facts of a test");
        facts.outcome(Level::Shadow, &order, &Holds::default())
    });
    let no = shadow.0.expect_err("nothing holds the account");
    assert!(
        no.words.contains("Write budget_per_day_usd ="),
        "{}",
        no.words
    );

    let world = world("launch-key-login");
    let mut login = known(&world, &launch(1), 10);
    let by_login = |one: Account| {
        if one.id != account_id(1) {
            return one;
        }
        let kind = AccountKind::Subscription;
        let fields = AccountFields {
            kind,
            ..one.into_fields()
        };
        Account::new(fields).expect("an account of a test")
    };
    let accounts = std::mem::take(&mut login.accounts).into_iter();
    login.accounts = accounts.map(by_login).collect();
    let mut order = listed_in(&world, &login.accounts);
    let order = (&login, Level::Advise, &mut order);
    let launch = Desk::default().launch((order.0, order.1), order.2, |_, _| false, |_| false);
    let (launch, _) = launch.expect("a login needs no budget");
    assert_eq!(launch.left, Left::Unheld);
    assert_eq!(login.payer(&launch.placement), None, "{RULES}");
}

/// A log that gives no event of any session.
struct Unread(StoreId);

impl Reader for Unread {
    fn store(&self) -> StoreId {
        self.0
    }
    fn read(&self, _: &Scope, _: Option<&Position>, _: NonZeroUsize) -> Result<Page, ReadError> {
        Err(ReadError::Store(StoreError::new("the test fails the read")))
    }
    fn get(&self, _: uuid::Uuid) -> Result<Option<Stored>, StoreError> {
        Err(StoreError::new("the test fails the read"))
    }
    fn counts(&self) -> Result<contract::Counts, StoreError> {
        Err(StoreError::new("the test fails the read"))
    }
    fn difference(&self, _: uuid::Uuid) -> Result<Option<Difference>, StoreError> {
        Err(StoreError::new("the test fails the read"))
    }
    fn run_named(&self, _: ProjectId, _: &RunName) -> Result<Option<RunId>, StoreError> {
        Err(StoreError::new("the test fails the read"))
    }
}

/// An account whose budget nobody counts against takes no launch: a session that Hive launched there called a tool, or a
/// turn of it ended in order, that day and a minute ago or longer, and no request of it is counted. A turn that was
/// stopped and one whose request failed leave nothing to count, and close the account for nobody. Each event of the
/// session counts, however many it has, and where the log does not give them the session closes the account. The refusal
/// names the file of the conversation by the id that the harness gave the session, and no file where nobody knows that id.
#[test]
fn a_launch_on_an_account_where_hive_counts_nothing_of_a_session_is_refused() {
    let in_session = |n: u16, minutes: i64, data: Data| {
        let mut random = [0xb7; RANDOM_BYTES];
        random[..2].copy_from_slice(&n.to_be_bytes());
        let fields = EventFields {
            id: EventId::new(at(0), random),
            at: at(minutes),
            node: node(),
            source: Source::Hook,
            run: Some(run_id(12)),
            agent: Some(agent_id(21)),
            session: Some(session_id(31)),
            turn: Some(TurnId::new(at(0), [0x71; RANDOM_BYTES])),
            actor: None,
            data,
        };
        let launched = matches!(fields.data, Data::SessionLaunched(_));
        let fields = EventFields {
            source: if launched { Source::Hive } else { Source::Hook },
            turn: fields.turn.filter(|_| !launched),
            ..fields
        };
        let event = Event::new(fields).expect("an event of a test keeps its rules");
        serde_json::to_string(&event).expect("its text")
    };
    let launched = || {
        let first = session::Launched {
            rotation: None,
            carry: None,
            continues: None,
        };
        in_session(0xb0, 5, Data::SessionLaunched(first))
    };
    let name = |name: &str| ExternalId::from_reported(name).expect("a name of a test");
    let called = || {
        let called = tool::Called {
            harness_id: None,
            tool: name("Read"),
            class: None,
        };
        in_session(0xb1, 7, Data::ToolCalled(called))
    };
    let ended = |cause: TurnEndCause| {
        let goes_on = None;
        in_session(0xb2, 7, Data::TurnEnded(turn::Ended { cause, goes_on }))
    };
    let finished = || ended(TurnEndCause::Finished {});
    let failed_as = |n: u16| {
        let failed = model_request::Failed {
            harness_id: None,
            error: name("authentication_failed"),
        };
        in_session(n, 7, Data::ModelRequestFailed(failed))
    };
    let failed = || failed_as(0xb3);
    let many = [launched()]
        .into_iter()
        .chain((0x200..0x200 + 300).map(failed_as));
    let day = 24 * 60;
    for (case, more, minutes, is_refused) in [
        ("a tool", vec![launched(), called()], 8, true),
        ("a turn", vec![launched(), finished()], 8, true),
        ("at once", vec![launched(), called()], 7, false),
        ("the day after", vec![launched(), called()], day, false),
        ("the person's own", vec![called()], 8, false),
        (
            "stopped",
            vec![launched(), ended(TurnEndCause::Interrupted {})],
            8,
            false,
        ),
        (
            "a wrong key",
            vec![launched(), finished(), failed()],
            8,
            false,
        ),
        (
            "a failure after a tool",
            vec![launched(), called(), failed(), finished()],
            8,
            true,
        ),
        (
            "behind many others",
            many.chain([called()]).collect(),
            8,
            true,
        ),
    ] {
        for level in [Level::Advise, Level::Enforce] {
            let world = |spent, account| {
                let mut world = on_a_budget("launch-uncounted", 60_000_000, spent);
                world.more.clone_from(&more);
                world.account = Some(AccountRef::Listed {
                    account: account_id(account),
                });
                on_the_api(&Desk::default(), &world, (1, level), minutes)
            };
            let case = format!("{case}, {level:?}");
            match world(Vec::new(), 1) {
                Ok(_) => assert!(!is_refused, "{case}"),
                Err(no) => {
                    assert!(is_refused, "{case}: {}", no.words);
                    let session = session_id(31).to_string();
                    for says in [
                        "the account api pays by an API key",
                        "cannot count",
                        &format!("answered in the session {session} on that account today"),
                        "below the folder projects of the profile of that account. If it did",
                        "by itself on the next day",
                    ] {
                        assert!(no.words.contains(says), "{case}: {}", no.words);
                    }
                    assert!(!no.words.contains(".jsonl"), "{case}: {}", no.words);
                }
            }
            let counted = world(vec![(12, at(6), 1)], 1);
            assert!(counted.is_ok(), "a request is counted: {case}");
            let elsewhere = world(Vec::new(), 2);
            assert!(elsewhere.is_ok(), "on another account: {case}");
        }
    }

    for (harness_id, file) in [
        (
            "0f5a6c1e-2b7d-4e93-8a40-5d1c9e7b3f26",
            Some("0f5a6c1e-2b7d-4e93-8a40-5d1c9e7b3f26.jsonl"),
        ),
        ("../plums", None),
    ] {
        let mut world = on_a_budget("launch-uncounted-file", 60_000_000, Vec::new());
        world.harness_id = Some(harness_id);
        let session = world.session().to_string();
        let of_it = |text: String| text.replace(&session_id(31).to_string(), &session);
        world.more = vec![of_it(launched()), of_it(called())];
        let no = on_the_api(&Desk::default(), &world, (1, Level::Enforce), 8);
        let no = no.expect_err("nothing of it is counted").words;
        assert!(no.contains(&session), "{no}: {RULES}");
        let named = file.map(|file| {
            format!("below the folder projects of the profile of that account, in a file {file}. ")
        });
        match named {
            Some(named) => assert!(no.contains(&named), "{no}: {RULES}"),
            None => assert!(!no.contains("in a file"), "{no}: {RULES}"),
        }
        assert!(!no.contains(&format!("{session}.jsonl")), "{no}: {RULES}");
    }

    let mut world = on_a_budget("launch-uncounted-log", 60_000_000, Vec::new());
    world.more = vec![launched()];
    let look = uncounted::Look {
        tree: &world.tree(),
        log: &Unread(StoreId::from_uuid(uuid::Uuid::from_u128(1))),
        zone: &Zone::utc(),
        counted: &|_, _| false,
    };
    let shown = uncounted::Shown {
        session: session_id(31),
        file: None,
    };
    assert_eq!(look.on(account_id(1), at(8)), Some(shown), "{RULES}");
}

/// In shadow the routes alone choose where no budget holds the launch, and one that a budget holds is refused,
/// whoever set the budget and wherever it stands above the work, since nothing would keep the session to it.
#[test]
fn in_shadow_a_launch_goes_without_a_budget_alone_and_says_so() {
    let world = World::new("launch-shadow");
    let desk = Desk::default();
    let shadow = |world: &World, asked: &ToPlace| placed(&desk, world, (asked, Level::Shadow), 10);
    let (free, back) = shadow(&world, &launch(1)).expect("no budget holds it");
    assert_eq!((free.decided, free.hold, back), (None, None, None));
    assert_eq!(free.left, Left::Unheld, "{RULES}");
    let said = free.unasked.unwrap_or_default();
    assert!(said.contains("No budget holds this session"), "{said}");

    let project = |n| BudgetPlace::Project {
        project: project_id(n),
    };
    let set = |place, run: Option<u8>| {
        let mut world = World::new("launch-shadow-set");
        world.set = vec![(place, run.map(run_id), 100_000_000)];
        world
    };
    let of_file = World::new("launch-shadow-file");
    of_file.limits("[limits]\nbudget_per_day_usd = 100\n");
    let of_each_run = World::new("launch-shadow-each-run");
    of_each_run.limits("[limits]\nbudget_per_run_usd = 100\n");
    for (what, world, asked) in [
        ("the cap of a file above", &of_file, launch(1)),
        ("the cap of each run", &of_each_run, launch(1)),
        ("its project", &set(project(2), None), launch(1)),
        ("the project above", &set(project(1), None), launch(1)),
        (
            "the run above",
            &set(BudgetPlace::Run {}, Some(11)),
            joining(1),
        ),
    ] {
        let no = shadow(world, &asked).expect_err(what);
        let is_said = no
            .words
            .contains("this session, and nothing would keep it to it");
        assert!(is_said, "{what}: {}", no.words);
        // How the two lines stand in the words is the refusal's own (`crate::enforce::launch`).
        for line in ["[router]", "level = \"advise\""] {
            assert!(no.words.contains(line), "{what}: {line}: {}", no.words);
        }
        assert_eq!((no.record, no.since), (None, None), "{what}: {RULES}");
    }
    // A budget of a run that is none of its own holds nothing of it.
    let of_another = set(BudgetPlace::Run {}, Some(11));
    assert!(shadow(&of_another, &launch(1)).is_ok(), "{RULES}");
    assert_eq!(desk.stands(), (0, 0), "{RULES}");
}

/// No budget is asked in shadow, so a launch there does not hang on what was spent.
#[test]
fn in_shadow_nothing_that_was_spent_is_read() {
    let mut world = at_the_last("launch-shadow-spend");
    world.no_spend = true;
    let refusal = |level| {
        let (facts, _) = known_at(&world, &launch(1), (10, level));
        let facts = facts.map_err(|why| unjudged(&why))?;
        facts.outcome(level, &NoneListed, &Holds::default())
    };
    let words = |level| refusal(level).expect_err("a budget holds it").words;
    let shadow = words(Level::Shadow);
    assert!(shadow.contains("works in shadow"), "{shadow}: {RULES}");
    let enforce = words(Level::Enforce);
    assert!(enforce.contains("does not read"), "{enforce}: {RULES}");
}

/// The files name other projects above this one than it had, so its pins may be gone.
#[test]
fn a_launch_into_a_project_that_moved_waits_for_the_person() {
    let mut world = World::new("launch-stood");
    let mut of = |above: &[u8], level| {
        let stood = Stood {
            path: ProjectPath::new("shop/web").expect("a path"),
            above: above.iter().copied().map(project_id).collect(),
        };
        world.stood = [(project_id(2), stood)].into();
        let (facts, _) = known_at(&world, &launch(1), (10, level));
        let facts = facts.expect("the facts of a test");
        facts.outcome(level, &NoneListed, &Holds::default())
    };
    for level in [Level::Shadow, Level::Advise, Level::Enforce] {
        assert!(of(&[1], level).is_ok(), "{RULES}");
        let no = of(&[1, 9], level).expect_err("it moved");
        let says = "the project shop/web has other projects above it than it had";
        assert!(no.words.contains(says), "{}: {RULES}", no.words);
        assert_eq!(no.record, None, "{RULES}");
    }
}

/// Nobody can judge a launch into a checkout that is away, or while the file of the checkouts cannot be read. It is
/// refused at every level, and its words name the file and what helps.
#[test]
fn a_launch_that_waits_for_what_the_home_keeps_is_refused_with_the_way_out() {
    let mut world = World::new("launch-way-out");
    let file = "/far/file".to_owned();
    for why in [Why::Unknown { file: file.clone() }, Why::Forgotten { file }] {
        world.waits = Some(why.clone());
        for level in [Level::Shadow, Level::Advise, Level::Enforce] {
            let no = outcome_of(&world, &launch(1), level).expect_err("nobody can judge it");
            assert!(no.words.contains(&why.to_string()), "{}: {RULES}", no.words);
            assert!(no.words.ends_with(WAY_OUT), "{}: {RULES}", no.words);
            assert_eq!(no.record, None, "{RULES}");
        }
    }
}

/// What the session may spend is less by what is held for others, and by nothing that is held for itself.
#[test]
fn what_a_launch_may_spend_goes_with_it() {
    let world = at_the_last("launch-left");
    let left = world.price("sonnet") + world.price("haiku") / 2;
    let of = |launch: &Launch| launch.left.clone();
    let money = |micros| Left::Within(Money::from_micros(micros).expect("a price of a test"));
    let desk = Desk::default();
    let advise = |n: u8| placed(&desk, &world, (&launch(n), Level::Advise), 10);
    let (first, _) = advise(1).expect("it is placed");
    assert_eq!(of(&first), money(left), "{RULES}");
    // At `advise` the second goes on as well, and the price of the first is taken off.
    let (second, _) = advise(2).expect("it is placed");
    assert_eq!(of(&second), money(world.price("haiku") / 2), "{RULES}");
}

#[test]
fn a_launch_whose_files_do_not_read_or_name_another_project_is_refused_at_every_level() {
    let levels = [Level::Shadow, Level::Advise, Level::Enforce];
    let refused = |world: &World, says: &str| {
        for level in levels {
            let no = outcome_of(world, &launch(1), level).expect_err("nobody can judge it");
            assert!(no.words.contains(says), "{level:?}: {}: {RULES}", no.words);
            assert_eq!(no.record, None, "{RULES}");
        }
    };
    let world = World::new("launch-router-file");
    world.writes("projects/shop/router.toml", "this is no file of routes");
    let file = shown("projects/shop/router.toml");
    refused(&world, &format!("{file} never loaded"));

    let world = World::new("launch-project-file");
    world.writes("projects/shop/project.toml", "this is no file of a project");
    refused(&world, "nobody knows which");

    // The checkout is of another project now, and no other file declares the one that is asked for.
    let mut world = World::new("launch-moved");
    world.in_a_worktree(3, "name = \"other\"\n");
    world.checkouts = vec!["tree"];
    refused(
        &world,
        "Hive reads no declaration of the project of this work",
    );
}

/// A clone of the project whose file never loaded, as after a start of the daemon, may set a budget, list accounts or
/// seal the project. Hive launches nothing in the other checkouts until the file is mended, and names it.
#[test]
fn a_checkout_that_never_loaded_holds_the_launches_of_the_project_that_it_declared_last() {
    let mut world = World::new("launch-lost-clone");
    world.in_a_worktree(2, "name = \"web\"\nparent = \"shop\"\n");
    world.other = vec!["clone"];
    let web = "name = \"web\"\nparent = \"shop\"\n[limits]\nbudget_per_run_usd = 0.000001\n";
    let file = shown("clone/.hive/project.toml");

    // Its budget holds a launch in the other checkout while it loads.
    world.writes("clone/.hive/project.toml", &declares(2, web));
    world.declared = vec![("clone", 2)];
    let no = outcome_of(&world, &launch(1), Level::Enforce).expect_err("no room is left");
    assert!(no.words.contains("budget"), "{}: {RULES}", no.words);

    world.writes(
        "clone/.hive/project.toml",
        &format!("{}handles = []\nx = 1\n", declares(2, web)),
    );
    // By the project itself, by the one above it, and by neither.
    for (project, waits) in [(2, true), (1, true), (3, false)] {
        world.declared = vec![("clone", project)];
        for level in [Level::Shadow, Level::Advise, Level::Enforce] {
            let of = outcome_of(&world, &launch(1), level);
            let is_named = of.as_ref().err().map(|no| no.words.contains(&file));
            let says = waits.then_some(true);
            assert_eq!(
                is_named, says,
                "project {project} at {level:?}: {of:?}: {RULES}"
            );
        }
    }
    // Of two such clones each is named.
    world.other = vec!["clone", "older"];
    world.writes("older/.hive/project.toml", "id = \n");
    world.declared = vec![("clone", 2), ("older", 1)];
    let no = outcome_of(&world, &launch(1), Level::Enforce).expect_err("nobody can judge it");
    for file in [&file, &shown("older/.hive/project.toml")] {
        assert!(no.words.contains(file), "{}: {RULES}", no.words);
    }
    world.other = vec!["clone"];

    // Nobody knows of which project it is.
    world.declared = Vec::new();
    let of = outcome_of(&world, &launch(1), Level::Enforce);
    assert!(of.is_ok(), "{of:?}: {RULES}");

    // One without a project file, as where its folder is gone, says nothing.
    world.declared = vec![("clone", 2)];
    let clone = world.home.folder().join("clone");
    std::fs::remove_file(clone.join(".hive/project.toml")).expect("a file of a test goes");
    let of = outcome_of(&world, &launch(1), Level::Enforce);
    assert!(of.is_ok(), "{of:?}: {RULES}");
    std::fs::remove_dir_all(clone).expect("a folder of a test goes");
    let of = outcome_of(&world, &launch(1), Level::Enforce);
    assert!(of.is_ok(), "{of:?}: {RULES}");
}

/// The project stands where the file of the main checkout says, so its routes are known. Its limits are not, since those
/// of the file that gives way hold as well (docs/concepts/project.md). So Hive launches in neither checkout until the
/// two agree, and the words name the file of the worktree.
#[test]
fn hive_launches_nothing_while_a_worktree_names_another_parent_than_its_main_checkout() {
    let levels = [Level::Shadow, Level::Advise, Level::Enforce];
    for order in [["tree", "main"], ["main", "tree"]] {
        let mut world = World::new("launch-worktree");
        world.in_a_worktree(2, "name = \"web\"\n");
        world.checkouts = order.to_vec();
        world.writes("main/.git/HEAD", "ref: refs/heads/main\n");
        // Git names the main checkout by its canonical path.
        let main = Disk.canonical(&world.home.folder().join("main"));
        let admin = main.expect("a checkout").join(".git/worktrees/tree");
        world.writes("tree/.git", &format!("gitdir: {}\n", admin.display()));
        let projects = project::tree(&world.registry().current()).projects;
        let web = projects.iter().find(|one| one.id == project_id(2));
        let parent = web.map(|web| web.parent);
        assert_eq!(
            parent,
            Some(Some(project_id(1))),
            "by the main checkout: {RULES}"
        );

        let file = shown("tree/.hive/project.toml");
        for level in levels {
            let no = outcome_of(&world, &launch(1), level).expect_err("the limits are not known");
            assert!(no.words.contains(&file), "{level:?}: {}: {RULES}", no.words);
        }

        world.writes(
            "tree/.hive/project.toml",
            &declares(2, "name = \"web\"\nparent = \"shop\"\n"),
        );
        for level in levels {
            let launch = outcome_of(&world, &launch(1), level);
            assert!(launch.is_ok(), "{level:?}: {launch:?}: {RULES}");
        }
    }
}

#[test]
fn what_became_of_a_launch_is_written_in_its_envelope_and_a_reached_budget_once() {
    let mut world = at_the_last("launch-events");
    let written = |world: &World, asked: &ToPlace, told: &Told| {
        let became = outcome_of(world, asked, Level::Enforce);
        let made: (&dyn Clock, &dyn Entropy) = (&StampClock(at(10)), &Counts::default());
        let tree = Tree::default();
        let runs = Runs { tree: &tree, told };
        let around = (runs, &Zone::utc(), &World::accounts()[..]);
        let written = events(asked, at(10), became.as_ref(), around, made);
        written.expect("the events of a test hold together")
    };
    let of_launch = written(&world, &launch(1), &Told::default());
    let [decided] = &of_launch[..] else {
        panic!("one decision: {of_launch:?}: {RULES}");
    };
    let stood = (decided.run, decided.agent, decided.session);
    let own = (
        Some(run_id(101)),
        Some(agent_id(101)),
        Some(session_id(101)),
    );
    assert_eq!(stood, own, "{RULES}");
    assert_eq!((decided.at, &decided.actor), (at(10), &None), "{RULES}");
    let Data::PlacementDecided(data) = &decided.data else {
        panic!("a decision: {decided:?}: {RULES}");
    };
    assert_eq!(data.level, Level::Enforce, "{RULES}");

    world.spent = vec![(12, at(6), 200_000_000)];
    for (asked, run) in [(launch(1), None), (joining(1), Some(run_id(12)))] {
        let refused = written(&world, &asked, &Told::default());
        let [reached, refusal] = &refused[..] else {
            panic!("a reached budget and a refusal: {refused:?}: {RULES}");
        };
        let Data::BudgetRefused(data) = &refusal.data else {
            panic!("a refusal: {refusal:?}: {RULES}");
        };
        assert!(matches!(reached.data, Data::BudgetReached(_)), "{RULES}");
        assert_eq!(data.reached, Some(reached.id), "{RULES}");
        let stood = (refusal.run, refusal.agent, refusal.session);
        assert_eq!(stood, (run, None, None), "nothing else was made: {RULES}");
    }
}

/// An account may be passed over since its budget is reached. The log says so before the decision, and once.
#[test]
fn a_reached_budget_that_a_launch_was_placed_beside_is_written_before_its_decision() {
    let mut world = at_the_last("launch-beside");
    let mut launch_of = outcome_of(&world, &launch(1), Level::Enforce).expect("it is placed");
    world.spent = vec![(12, at(6), 200_000_000)];
    let no = outcome_of(&world, &launch(1), Level::Enforce).expect_err("the budget is reached");
    let record = no.record.expect("a refusal of a budget");
    launch_of.reached = vec![record.reached.clone().expect("the budget is reached")];
    let made: (&dyn Clock, &dyn Entropy) = (&StampClock(at(10)), &Counts::default());
    let (tree, told) = (Tree::default(), Told::default());
    let runs = Runs {
        tree: &tree,
        told: &told,
    };
    let around = (runs, &Zone::utc(), &World::accounts()[..]);
    let written = events(&launch(1), at(10), Ok(&launch_of), around, made);
    let written = written.expect("the events of a test hold together");
    let [reached, decided] = &written[..] else {
        panic!("a reached budget and a decision: {written:?}: {RULES}");
    };
    assert!(matches!(reached.data, Data::BudgetReached(_)), "{RULES}");
    assert_eq!((reached.run, reached.session), (None, None), "{RULES}");
    assert!(matches!(decided.data, Data::PlacementDecided(_)), "{RULES}");
}

#[test]
fn a_launch_runs_in_the_one_folder_of_its_project_or_in_the_one_that_is_named() {
    let one = |name: &str| {
        let folder = Path::new(name.to_owned()).expect("a folder of a test");
        Folder {
            node: node(),
            key: name.to_owned(),
            workspace: WorkspaceId::derived(node(), name),
            folder,
            resolved: true,
            checkout: None,
            repository: None,
        }
    };
    let (shop, other) = (one("/work/shop"), one("/work/other"));
    let both = || vec![shop.clone(), other.clone()];
    assert_eq!(folder(vec![shop.clone()], None), Ok(shop.clone()));
    assert_eq!(folder(both(), Some(other.workspace)), Ok(other.clone()));
    let words = |declared, named| {
        let no: Result<_, NoLaunch> = folder(declared, named);
        no.expect_err("there is no such folder").words
    };
    // One that is gone is declared all the same: no other is taken for it, and nothing starts in it.
    let gone = Folder {
        resolved: false,
        ..other.clone()
    };
    for (declared, named, says) in [
        (
            vec![gone.clone()],
            None,
            "the folder that the files of its project declare for it is not there now",
        ),
        (
            vec![shop.clone(), gone.clone()],
            None,
            "more than one folder on this node. You can name the one",
        ),
        (
            vec![shop.clone(), gone],
            Some(other.workspace),
            "is not there now",
        ),
    ] {
        let words = words(declared, named);
        assert!(words.contains(says), "{says}: {words}: {RULES}");
        assert!(!words.contains("/work"), "no folder: {words}: {RULES}");
        assert!(words.ends_with(DECLARED), "where they are: {words}");
    }
    assert!(words(Vec::new(), None).contains("declares it"), "{RULES}");
    assert!(
        words(both(), None).contains("more than one folder"),
        "{RULES}"
    );
    // Another spelling of a folder has another id. It is the folder to which that spelling leads, where it is a
    // declared one, and is refused as an unknown id is where it leads elsewhere.
    let id = WorkspaceId::derived(node(), "/link");
    for (leads, runs_in) in [
        (None, None),
        (Some("/work/other"), Some(&other)),
        (Some("/work/shop"), Some(&shop)),
        (Some("/srv/away"), None),
    ] {
        let named = among(id, &both(), |asked| {
            assert_eq!(asked, id, "{RULES}");
            leads.map(str::to_owned)
        });
        let given = folder(both(), Some(named));
        match runs_in {
            Some(one) => assert_eq!(given.as_ref(), Ok(one), "{leads:?}: {RULES}"),
            None => assert!(
                given.is_err_and(|no| no.words.contains("no project file declares the folder")),
                "{leads:?}: {RULES}"
            ),
        }
    }
    let as_it_is = among(other.workspace, &both(), |_| {
        panic!("no spelling is asked for")
    });
    assert_eq!(as_it_is, other.workspace, "{RULES}");
    let named = words(vec![shop], Some(other.workspace));
    let says = named.contains("no project file declares the folder");
    assert!(says && !named.contains("/work"), "{named}: {RULES}");
    assert!(named.ends_with(DECLARED), "where they are: {named}");
    // What the page that the words send to says, which no test of a crate reads.
    for says in [
        "[[workspace]]",
        ".hive/project.toml",
        "docs/concepts/project.md",
    ] {
        assert!(DECLARED.contains(says), "{says}");
    }
}

/// The folder of a launch that is gone may be behind a link that nobody follows, and then it is not enough that the
/// folder is there.
#[test]
fn a_launch_into_no_folder_names_both_causes_and_what_helps_for_each() {
    let words = unjudged(&NoFacts::Gone).words;
    for says in [
        "its folder is gone, or is behind a link that Hive does not follow",
        "Once the folder is there again, and no such link leads to it,",
    ] {
        assert!(words.contains(says), "{words}: {RULES}");
    }
}
