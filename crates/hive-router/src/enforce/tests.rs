use std::collections::{BTreeMap, BTreeSet};

use hive_adapter::{AdapterLevel, Declaration, IdScope};
use hive_core::account::{AccountFields, AccountKind};
use hive_core::cost::{Count, Money};
use hive_core::event::placement::Level;
use hive_core::id::{
    AccountFingerprint, AgentId, NodeId, RANDOM_BYTES, RunId, SessionId, WorkspaceId,
};
use hive_core::name::HarnessName;
use hive_core::placement::DialSetting;
use hive_core::strategy::config;
use hive_core::time::Timestamp;
use hive_registry::kinds::project::AccountSelector;
use hive_registry::problem::Code;
use hive_store::projections::cost::day::Day;
use proptest::prelude::*;
use proptest::test_runner::TestCaseError;

use super::accounts::Step;
use super::*;
use crate::budget::{HELD_FOR, Held, Hold, OfAccount, Spent, held};
use crate::contract::{Dial, Headroom, NodeState, Policy, Retry, Route, Share, Warm};
use crate::rules::order::{Level as File, RuleDef};
use crate::rules::{Rules, draw};

/// 2026-12-21T23:30:00Z, which is the next day in Vienna.
const NOW: i64 = 1_797_895_800_000;

fn at() -> Timestamp {
    after(0)
}

/// The time so many milliseconds after the decision.
fn after(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(NOW + millis).unwrap_or_else(|error| panic!("a time: {error}"))
}

fn project(seed: u8) -> ProjectId {
    ProjectId::new(at(), [seed; RANDOM_BYTES])
}

fn account_id(seed: u8) -> AccountId {
    AccountId::new(at(), [seed; RANDOM_BYTES])
}

fn run() -> RunId {
    RunId::new(at(), [5; RANDOM_BYTES])
}

fn node() -> NodeId {
    NodeId::new(at(), [3; RANDOM_BYTES])
}

fn workspace() -> WorkspaceId {
    WorkspaceId::new(at(), [4; RANDOM_BYTES])
}

/// The session before a rotation.
fn session() -> SessionId {
    SessionId::new(at(), [7; RANDOM_BYTES])
}

fn harness() -> HarnessName {
    "claude-code"
        .parse()
        .unwrap_or_else(|error| panic!("a harness: {error:?}"))
}

fn micros(amount: u64) -> Money {
    Money::from_micros(amount).unwrap_or_else(|error| panic!("{amount}: {error:?}"))
}

fn fingerprint(text: &str) -> AccountFingerprint {
    AccountFingerprint::try_from(text.to_owned())
        .unwrap_or_else(|error| panic!("{text}: {error:?}"))
}

/// An account of the person's list, by its name and its tag.
fn account(id: AccountId, name: &str, tag: &str, print: Option<AccountFingerprint>) -> Account {
    Account::new(AccountFields {
        id,
        name: name
            .parse()
            .unwrap_or_else(|error| panic!("{name}: {error:?}")),
        provider: "anthropic"
            .parse()
            .unwrap_or_else(|error| panic!("a provider: {error:?}")),
        kind: AccountKind::Api,
        fingerprint: print,
        tags: vec![
            tag.parse()
                .unwrap_or_else(|error| panic!("{tag}: {error:?}")),
        ],
    })
    .unwrap_or_else(|error| panic!("an account: {error:?}"))
}

fn tagged(tag: &str) -> Vec<AccountSelector> {
    vec![AccountSelector::Tag(
        tag.parse()
            .unwrap_or_else(|error| panic!("{tag}: {error:?}")),
    )]
}

fn named(name: &str) -> Vec<AccountSelector> {
    vec![AccountSelector::Name(
        name.parse()
            .unwrap_or_else(|error| panic!("{name}: {error:?}")),
    )]
}

fn step(seed: u8, sealed: bool, accounts: Option<Vec<AccountSelector>>) -> Step {
    Step {
        project: project(seed),
        sealed,
        accounts,
    }
}

/// What each place has spent, in micro-dollars, on the day `day` or, where it is `None`, on every
/// day, and what is held of it, and nothing where no line says it.
#[derive(Clone, Debug, Default)]
struct Book {
    spent: Vec<(Place, u64)>,
    day: Option<Day>,
    held: Vec<(Place, Hold)>,
}

impl Book {
    fn of(&self, place: Place, day: Option<Day>) -> Spent {
        let counts = self.day.is_none() || self.day == day;
        let lines = self.spent.iter().filter(|(one, _)| counts && *one == place);
        Spent {
            money: micros(lines.map(|(_, spent)| spent).sum()),
            unpriced: Count::ZERO,
        }
    }
}

impl Spending for Book {
    fn run(&self, run: RunId) -> Spent {
        self.of(Place::Run(run), None)
    }

    fn project(&self, project: ProjectId, day: Day) -> Spent {
        self.of(Place::Project(project), Some(day))
    }

    fn account(&self, account: AccountId, day: Day) -> Spent {
        self.of(Place::Account(account), Some(day))
    }

    fn held(&self, place: Place, at: Timestamp) -> Option<Held> {
        let of = self.held.iter().filter(|(one, _)| *one == place);
        held(of.map(|(_, hold)| *hold), at)
    }
}

/// The place of an account's budget, and of the project's.
fn of_account(seed: u8) -> Place {
    Place::Account(account_id(seed))
}

fn of_project() -> Place {
    Place::Project(project(1))
}

/// The problem of a project's file that does not read.
fn problem() -> Problem {
    let file = "work/shop/.hive/project.toml";
    Problem::error(file, 4, 12, Code::WrongValue, "expected `tag:<tag>`")
}

/// A place for one request: two accounts in the order `client` (1), then `own` (2), on one node.
struct Desk {
    policy: Policy,
    pins: Vec<Pin>,
    line: Vec<Step>,
    /// The problems of a file that does not read, above those of the line.
    unread: Vec<Problem>,
    /// The person's list.
    accounts: Vec<Account>,
    /// The person's order.
    order: Vec<(u8, Headroom)>,
    /// An account of the order that has no profile on the node.
    elsewhere: Option<u8>,
    budgets: Vec<Budget>,
    book: Book,
    zone: Zone,
    warm: Option<Warm>,
    retry: Option<Retry>,
    /// The budget of the router's state, which is not read.
    of_the_state: Option<u64>,
    /// The price of a model that no dial of the policy names.
    other_price: u64,
}

fn some_left() -> Headroom {
    Headroom::Left(Share::new(50).unwrap_or_else(|| panic!("a share")))
}

impl Desk {
    /// A desk whose one route, `reviewers` of the installation, gives `deep`, at 25; `standard`
    /// costs 15 and `fast` 5.
    fn new() -> Self {
        let dial = |tier: Tier, model: &str, cost: u64| {
            Dial::new(
                harness(),
                tier,
                DialSetting::try_from(model.to_owned())
                    .unwrap_or_else(|error| panic!("{model}: {error:?}")),
                None,
                cost,
            )
        };
        let mut policy = Policy::new(
            Tier::Standard,
            vec![
                dial(Tier::Deep, "deep-1", 25),
                dial(Tier::Standard, "standard-1", 15),
                dial(Tier::Fast, "fast-1", 5),
            ],
        );
        policy.harness = Some(harness());
        policy.routes = vec![Route::new(rule(), None, Tier::Deep)];
        Self {
            policy,
            pins: Vec::new(),
            line: vec![step(1, false, None)],
            unread: Vec::new(),
            accounts: vec![
                account(account_id(1), "client", "client", None),
                account(account_id(2), "own", "own", None),
            ],
            order: vec![(1, some_left()), (2, some_left())],
            elsewhere: None,
            budgets: Vec::new(),
            book: Book::default(),
            zone: Zone::utc(),
            warm: None,
            retry: None,
            of_the_state: None,
            other_price: UNPRICED,
        }
    }

    /// A budget of a place, with what is left of its cap of 100.
    fn left(mut self, place: Place, left: u64) -> Self {
        self.budgets.push(Budget {
            place,
            cap: micros(100),
        });
        self.book.spent.push((place, 100 - left));
        self
    }

    /// What is held of a place since two seconds.
    fn holds(self, place: Place, price: u64) -> Self {
        self.holds_since(place, price, 2_000)
    }

    /// What is held of a place since so many milliseconds.
    fn holds_since(mut self, place: Place, price: u64, since: i64) -> Self {
        let hold = Hold {
            price: micros(price),
            since: after(-since),
        };
        self.book.held.push((place, hold));
        self
    }

    fn pinned(mut self) -> Self {
        self.pins = vec![pin()];
        self
    }

    fn line(mut self, line: Vec<Step>) -> Self {
        self.line = line;
        self
    }

    /// The file of a project above those of the line does not read.
    fn unread(mut self) -> Self {
        self.unread = vec![problem()];
        self
    }

    /// The order of the accounts, each with some headroom.
    fn order(mut self, order: &[u8]) -> Self {
        self.order = order.iter().map(|seed| (*seed, some_left())).collect();
        self
    }

    fn used_up(mut self, seed: u8, until: Timestamp) -> Self {
        for one in self.order.iter_mut().filter(|one| one.0 == seed) {
            one.1 = Headroom::UsedUp { until };
        }
        self
    }

    fn costs(mut self, tier: Tier, cost: u64) -> Self {
        for dial in self
            .policy
            .dials
            .iter_mut()
            .filter(|dial| dial.tier == tier)
        {
            dial.cost = cost;
        }
        self
    }

    fn place(&self, for_: For) -> Result<Placed, Refused> {
        let harnesses = [Declaration::new(
            harness(),
            BTreeSet::from([AdapterLevel::Exec]),
            IdScope::Node,
        )];
        let mut one = NodeState::new(node());
        one.harnesses.push(harness());
        one.workspaces.push(workspace());
        let nodes = [one];
        let accounts: Vec<AccountState> = self
            .order
            .iter()
            .map(|(seed, headroom)| {
                let mut state = AccountState::new(account_id(*seed), *headroom);
                if self.elsewhere != Some(*seed) {
                    state.profiles.push((node(), harness()));
                }
                state
            })
            .collect();
        let mut state = State::new(at(), &harnesses, &accounts, &nodes);
        state.warm = self.warm.as_ref();
        state.budget = self.of_the_state;
        let mut request = Request::new(for_, project(1));
        request.workspaces.push(workspace());
        request.retry.clone_from(&self.retry);
        let work = Work {
            runs: &[run()],
            runs_whole: true,
            projects: &[project(1)],
            // An account that no decision names, which is weighed for nothing.
            accounts: &[account_id(8)],
            at: at(),
        };
        place(
            &Rules::new(self.policy.clone()),
            &request,
            &state,
            &work,
            &Limits {
                pins: &self.pins,
                line: if self.unread.is_empty() {
                    Line::Read(&self.line)
                } else {
                    Line::Unread {
                        steps: &self.line,
                        problems: &self.unread,
                    }
                },
                accounts: &self.accounts,
                budgets: &self.budgets,
                zone: &self.zone,
                spending: &self.book,
                price: &|model| {
                    let mut dials = self.policy.dials.iter();
                    let dial = dials.find(|dial| dial.model == *model);
                    dial.map_or(self.other_price, |dial| dial.cost)
                },
            },
        )
    }

    /// What a launch gets, in words ([`read`]).
    fn launch(&self) -> String {
        read(&self.place(For::Launch))
    }

    /// What a worker gets whose parent's session runs on an account.
    fn worker(&self, parent: Option<AccountRef>) -> String {
        read(&self.place(For::Worker {
            parent: AgentId::new(at(), [6; RANDOM_BYTES]),
            placement: found(parent),
        }))
    }

    /// What a rotation gets whose session ran at a tier on an account, with its cache warm.
    fn warm(&mut self, tier: Tier, before: Option<AccountRef>) -> String {
        self.warm = Some(Warm::new(session(), after(60_000)));
        self.rotation(tier, before)
    }

    /// The same with its cache cold.
    fn cold(&mut self, tier: Tier, before: Option<AccountRef>) -> String {
        self.warm = None;
        self.rotation(tier, before)
    }

    fn rotation(&self, tier: Tier, before: Option<AccountRef>) -> String {
        read(&self.place(For::Rotation {
            of: session(),
            placement: ran(tier, before),
        }))
    }
}

fn rule() -> RuleName {
    "reviewers"
        .parse()
        .unwrap_or_else(|error| panic!("a rule: {error:?}"))
}

fn pin() -> Pin {
    Pin {
        rule: rule(),
        project: None,
    }
}

/// An account of the desk as a placement names it.
fn seeded(seed: u8) -> Option<AccountRef> {
    Some(listed(account_id(seed)))
}

/// The placement of a session that the person started by hand.
fn found(account: Option<AccountRef>) -> Placement {
    Placement::new(PlacementFields::Observed {
        harness: harness(),
        node: node(),
        workspace: workspace(),
        model: None,
        effort: None,
        account,
    })
    .unwrap_or_else(|error| panic!("a placement: {error:?}"))
}

/// The placement of a session that Hive placed at a tier.
fn ran(tier: Tier, account: Option<AccountRef>) -> Placement {
    let launched = Desk::new().place(For::Launch);
    let mut chosen = launched
        .unwrap_or_else(|why| panic!("placed: {why:?}"))
        .decision
        .chosen()
        .clone();
    chosen.tier = tier;
    chosen.account = account;
    chosen.reason.account = Some(AccountSource::Kept {});
    chosen
        .placement()
        .unwrap_or_else(|error| panic!("a placement: {error:?}"))
}

/// An answer in words, all of it, so that a test that reads one reads what was left out as well:
/// the account and the tier, or what refused the work, then what lowered the tier, what the router
/// said, each account left out with why, and whether the lists could not be asked. A budget is named
/// by its place, with `+pin` where it names the pin, `+price` where a price is the cure, and `+wait`
/// where time is.
fn read(got: &Result<Placed, Refused>) -> String {
    let named = |account: Option<&AccountRef>| match account {
        None => "nobody knows".to_owned(),
        Some(account) => ["client", "own", "third", "gone"]
            .into_iter()
            .zip([1, 2, 3, 9])
            .find(|(_, seed)| Some(account) == seeded(*seed).as_ref())
            .map_or_else(|| "a fingerprint".to_owned(), |(name, _)| name.to_owned()),
    };
    let budget = |bound: &Bound| {
        let place = match bound.standing.budget.place {
            Place::Run(_) => "the run".to_owned(),
            Place::Project(_) => "the project".to_owned(),
            Place::Account(id) => named(Some(&listed(id))),
        };
        let pin = bound.pin.as_ref().map_or("", |_| "+pin");
        let cure = match bound.cure {
            Cure::Cap => "",
            Cure::Price => "+price",
            Cure::Wait => "+wait",
        };
        format!("{place}{pin}{cure}")
    };
    let used_up = |until: Option<Timestamp>| {
        let hours = until.map(|until| (until.unix_millis() - NOW) / 3_600_000);
        format!("used up for {hours:?} hours")
    };
    let without = |left_out: &[LeftOut]| -> String {
        let each = left_out.iter().map(|one| {
            let account = named(one.account.as_ref());
            match &one.why {
                Why::NotAllowed => format!("; not {account}: not allowed"),
                Why::UsedUp { resets } => format!("; not {account}: {}", used_up(*resets)),
                Why::Budget(bound) => format!("; not {account}: the budget of {}", budget(bound)),
            }
        });
        each.collect()
    };
    let router = |why: &NoPlacement| match why {
        NoPlacement::UsedUp { until } => used_up(*until),
        why => format!("{why:?}"),
    };
    match got {
        Ok(placed) => {
            let chosen = placed.decision.chosen();
            let lowered = placed.lowered.iter();
            let lowered: String = lowered
                .map(|by| format!("; lowered by {}", budget(by)))
                .collect();
            let lists = match placed.lists {
                OfLists::Asked => "",
                OfLists::Unknown => "; the lists could not be asked",
                OfLists::Unread => "; a file does not read",
            };
            format!(
                "{} at {:?}{lowered}{}{lists}",
                named(chosen.account.as_ref()),
                chosen.tier,
                without(&placed.left_out)
            )
        }
        Err(Refused::Budget {
            bound,
            tier,
            router: said,
            left_out,
        }) => {
            let said = said
                .as_ref()
                .map_or(String::new(), |why| format!("; {}", router(why)));
            format!(
                "refused {tier:?} by the budget of {}{said}{}",
                budget(bound),
                without(left_out)
            )
        }
        Err(Refused::Unread { problems }) => {
            let files = problems.iter().map(|one| one.file.as_str());
            format!("refused: {:?} does not read", files.collect::<Vec<_>>())
        }
        Err(Refused::Held {
            bound,
            tier,
            left_out,
            ..
        }) => format!(
            "asked again {tier:?} for the budget of {}{}",
            budget(bound),
            without(left_out)
        ),
        Err(Refused::NoAccount { parent: None }) => "refused: no account".to_owned(),
        Err(Refused::NoAccount { parent }) => {
            format!("refused: the parent's is {}", named(parent.as_ref()))
        }
        Err(Refused::ByHand) => "refused: by hand".to_owned(),
        Err(Refused::NotPlaced { why, left_out }) => {
            format!("refused: {}{}", router(why), without(left_out))
        }
    }
}

fn placed(got: Result<Placed, Refused>) -> Placed {
    got.unwrap_or_else(|why| panic!("placed: {why:?}"))
}

const HOUR: i64 = 3_600_000;

#[test]
fn a_launch_with_no_limit_is_the_routers_own_decision() {
    assert_eq!(Desk::new().launch(), "client at Deep");
    let got = placed(Desk::new().place(For::Launch));
    assert_eq!(got.holding.standing, vec![]);
    let record = got
        .decision
        .record(Level::Enforce)
        .unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(record.level, Level::Enforce);
    // The budget of the router's state is none of the limits.
    let mut given = Desk::new();
    given.of_the_state = Some(0);
    assert_eq!(given.launch(), "client at Deep");
}

#[test]
fn a_budget_lowers_a_plain_route_and_refuses_a_pin() {
    let desk = |left: u64| Desk::new().left(of_project(), left);
    // `deep` costs 25, `standard` 15 and `fast` 5.
    for (left, plain, pinned) in [
        (25, "client at Deep", "client at Deep"),
        (
            20,
            "client at Standard; lowered by the project",
            "refused Deep by the budget of the project+pin",
        ),
        (
            5,
            "client at Fast; lowered by the project",
            "refused Deep by the budget of the project+pin",
        ),
        // No lower tier fits, so a rule that is no pin would not help.
        (
            4,
            "refused Deep by the budget of the project",
            "refused Deep by the budget of the project",
        ),
    ] {
        assert_eq!(desk(left).launch(), plain, "{left} left");
        assert_eq!(desk(left).pinned().launch(), pinned, "{left} left, a pin");
    }
    // A pin of the same name that another project declares is another pin.
    let mut other = desk(20).pinned();
    other.pins[0].project = Some(project(1));
    assert_eq!(other.launch(), "client at Standard; lowered by the project");
    let Err(Refused::Budget { bound, .. }) = desk(20).pinned().place(For::Launch) else {
        panic!("a pin is not lowered");
    };
    assert_eq!(bound.pin, Some(pin()));
    assert_eq!(bound.standing.left(), 20);
}

#[test]
fn a_reached_budget_refuses_work_that_costs_nothing() {
    let mut desk = Desk::new().left(of_project(), 0);
    for tier in [Tier::Deep, Tier::Standard, Tier::Fast] {
        desk = desk.costs(tier, 0);
    }
    let refused = "refused Deep by the budget of the project";
    assert_eq!(desk.launch(), refused);
    assert_eq!(desk.worker(None), refused);
    assert_eq!(desk.warm(Tier::Deep, seeded(2)), refused);
    // A pin is not what stands in the way, since no lower tier would fit either.
    let mut desk = desk.pinned();
    assert_eq!(desk.launch(), refused);
    desk.pins.clear();
    // Of two that are reached the first is named, in the order in which they hold the work: the
    // runs, then the projects.
    let both = desk.left(Place::Run(run()), 0);
    assert_eq!(both.launch(), "refused Deep by the budget of the run");
}

#[test]
fn a_retry_on_the_ladder_of_a_pin_is_refused_by_the_budget_alone() {
    let mut desk = Desk::new().left(of_project(), 20).pinned();
    desk.policy.routes[0].tier = Tier::Fast;
    desk.policy.routes[0].ladder = vec![Tier::Deep];
    desk.retry = Some(Retry {
        failed: Tier::Fast,
        rule: rule(),
        project: None,
    });
    assert_eq!(desk.launch(), "refused Deep by the budget of the project");
}

#[test]
fn a_tier_with_no_price_is_told_from_one_that_a_cap_would_let_through() {
    let desk = |left: u64| {
        Desk::new()
            .left(of_project(), left)
            .costs(Tier::Deep, UNPRICED)
    };
    // The whole cap is left, and no cap lets a tier through that has no price.
    assert_eq!(
        desk(100).launch(),
        "client at Standard; lowered by the project+price"
    );
    assert_eq!(
        desk(100).pinned().launch(),
        "refused Deep by the budget of the project+pin+price"
    );
    // A higher cap lets `fast` through, and none lets the pin.
    assert_eq!(
        desk(4).launch(),
        "refused Deep by the budget of the project"
    );
    assert_eq!(
        desk(4).pinned().launch(),
        "refused Deep by the budget of the project+price"
    );
    let none = desk(100)
        .costs(Tier::Standard, UNPRICED)
        .costs(Tier::Fast, UNPRICED);
    assert_eq!(
        none.launch(),
        "refused Deep by the budget of the project+price"
    );
    // Of a budget that is reached a higher cap is enough as well only where a tier with a price is
    // left to the work.
    assert_eq!(
        desk(0).launch(),
        "refused Deep by the budget of the project"
    );
    assert_eq!(
        desk(0).pinned().launch(),
        "refused Deep by the budget of the project+price"
    );
    // With no budget nobody asks for a price.
    let free = Desk::new().costs(Tier::Deep, UNPRICED);
    assert_eq!(free.launch(), "client at Deep");
}

#[test]
fn the_budget_of_the_account_that_the_router_chose_is_weighed() {
    let desk = Desk::new().left(of_account(1), 20);
    assert_eq!(desk.launch(), "client at Standard; lowered by client");
    let got = placed(desk.place(For::Launch));
    assert_eq!(got.holding.account, OfAccount::Held);
    // A worker whose parent's account is not known is placed, and the holding says that no
    // account's budget was weighed.
    assert_eq!(desk.worker(None), "nobody knows at Deep");
    let got = placed(desk.place(For::Worker {
        parent: AgentId::new(at(), [6; RANDOM_BYTES]),
        placement: found(None),
    }));
    assert_eq!(got.holding.account, OfAccount::Unknown);
}

#[test]
fn a_rotation_is_weighed_by_the_account_that_it_lands_on_and_by_no_other() {
    // The session before ran on `own`, the second of the order. What is left of the budget of
    // `own`, and of the budget of `client` where it has one.
    for (own, client, warm, cold) in [
        (25, None, "own at Deep", "client at Deep"),
        (
            20,
            None,
            "client at Deep; not own: the budget of own",
            "client at Deep",
        ),
        (
            4,
            None,
            "client at Deep; not own: the budget of own",
            "client at Deep",
        ),
        (
            0,
            None,
            "client at Deep; not own: the budget of own",
            "client at Deep",
        ),
        (
            20,
            Some(10),
            "client at Fast; lowered by client; not own: the budget of own",
            "client at Fast; lowered by client",
        ),
        // Where the first takes the work no more, the account before takes it in its place in the
        // order, and it is the first alone that was left out.
        (
            20,
            Some(0),
            "own at Standard; lowered by own; not client: the budget of client",
            "own at Standard; lowered by own; not client: the budget of client",
        ),
        (
            4,
            Some(0),
            "refused Deep by the budget of own; not own: the budget of own; not client: the budget of client",
            "refused Deep by the budget of client; not client: the budget of client; not own: the budget of own",
        ),
    ] {
        let mut desk = Desk::new().left(of_account(2), own);
        if let Some(client) = client {
            desk = desk.left(of_account(1), client);
        }
        let case = format!("{own} left of own, {client:?} of client");
        assert_eq!(desk.warm(Tier::Deep, seeded(2)), warm, "{case}, warm");
        assert_eq!(desk.cold(Tier::Deep, seeded(2)), cold, "{case}, cold");
    }
    // A pin that `own` has too little left for goes to `client` as well, and is never lowered.
    assert_eq!(
        Desk::new()
            .left(of_account(2), 20)
            .pinned()
            .warm(Tier::Deep, seeded(2)),
        "client at Deep; not own: the budget of own+pin"
    );
}

#[test]
fn a_rotation_keeps_its_cache_at_the_tier_that_the_budgets_leave() {
    // The budget of the project leaves `standard`, which is what the session before ran at: the
    // cache keeps it on `own`, whose budget is weighed then.
    let desk = || Desk::new().left(of_project(), 20);
    assert_eq!(
        desk().warm(Tier::Standard, seeded(2)),
        "own at Standard; lowered by the project"
    );
    assert_eq!(
        desk()
            .left(of_account(2), 10)
            .warm(Tier::Standard, seeded(2)),
        "client at Standard; lowered by the project; not own: the budget of own"
    );
    // Where it ran at `deep`, the budget of the project loses the cache, on every account alike, so
    // no account was left out for it.
    assert_eq!(
        desk().warm(Tier::Deep, seeded(2)),
        "client at Standard; lowered by the project"
    );
    // The budget of `client` alone leaves no cache on `own`: `client` stands first and takes it.
    assert_eq!(
        Desk::new()
            .left(of_account(1), 20)
            .warm(Tier::Standard, seeded(2)),
        "client at Standard; lowered by client"
    );
    // The session before ran at `standard` and the rules now give `deep`, so no cache is kept and
    // `own` is not named. That its budget would leave `standard` is not asked.
    assert_eq!(
        Desk::new()
            .left(of_account(2), 20)
            .warm(Tier::Standard, seeded(2)),
        "client at Deep"
    );
}

#[test]
fn an_account_that_the_persons_list_no_longer_holds_is_held_to_its_budget() {
    let desk = |left: u64| Desk::new().left(of_account(9), left);
    assert_eq!(desk(100).warm(Tier::Deep, seeded(9)), "gone at Deep");
    assert_eq!(
        desk(0).warm(Tier::Deep, seeded(9)),
        "client at Deep; not gone: the budget of gone"
    );
    assert_eq!(
        desk(0).worker(seeded(9)),
        "refused Deep by the budget of gone"
    );
}

#[test]
fn an_account_known_by_its_fingerprint_is_the_one_of_the_persons_list() {
    let print = fingerprint("3f9a0c12b7e4d561");
    let known = || {
        Some(AccountRef::Fingerprint {
            fingerprint: fingerprint("3f9a0c12b7e4d561"),
        })
    };
    let desk = || {
        let mut desk = Desk::new();
        desk.accounts[1] = account(account_id(2), "own", "own", Some(print.clone()));
        desk
    };
    // Its budget is weighed.
    assert_eq!(
        desk().left(of_account(2), 0).worker(known()),
        "refused Deep by the budget of own"
    );
    assert_eq!(
        desk().left(of_account(2), 0).warm(Tier::Deep, known()),
        "client at Deep; not a fingerprint: the budget of own"
    );
    // The list lets it through by its tag, and holds it back by another's.
    let only = |tag: &str| desk().line(vec![step(1, false, Some(tagged(tag)))]);
    assert_eq!(only("own").worker(known()), "a fingerprint at Deep");
    assert_eq!(
        only("own").warm(Tier::Deep, known()),
        "a fingerprint at Deep"
    );
    assert_eq!(
        only("client").worker(known()),
        "refused: the parent's is a fingerprint"
    );
    assert_eq!(
        only("client").warm(Tier::Deep, known()),
        "client at Deep; not a fingerprint: not allowed"
    );
    // One that no list holds is no account of the list.
    let mut stranger = only("own");
    stranger.accounts[1] = account(account_id(2), "own", "own", None);
    assert_eq!(
        stranger.worker(known()),
        "refused: the parent's is a fingerprint"
    );
}

#[test]
fn an_account_whose_budget_takes_the_work_no_more_is_left_out_and_told() {
    let first = |left: u64| Desk::new().left(of_account(1), left);
    // Reached, and less left than any tier costs.
    for left in [0, 4] {
        assert_eq!(
            first(left).launch(),
            "own at Deep; not client: the budget of client",
            "{left} left"
        );
    }
    let got = placed(first(0).place(For::Launch));
    assert_eq!(got.holding.standing, vec![], "it holds the work no more");
    let [
        LeftOut {
            why: Why::Budget(bound),
            ..
        },
    ] = &got.left_out[..]
    else {
        panic!("one account was left out: {:?}", got.left_out);
    };
    assert!(bound.standing.reached());
    // A pin that the first account has too little left for goes to the next as well.
    assert_eq!(
        first(20).pinned().launch(),
        "own at Deep; not client: the budget of client+pin"
    );
    // Where none is left, the budget of the first that was left out refuses the work.
    assert_eq!(
        first(0).left(of_account(2), 0).launch(),
        "refused Deep by the budget of client; not client: the budget of client; not own: the budget of own"
    );
    // The allow list leaves the first alone, so none is left either.
    let only = first(0).line(vec![step(1, false, Some(tagged("client")))]);
    assert_eq!(
        only.launch(),
        "refused Deep by the budget of client; not client: the budget of client; not own: not allowed"
    );
}

#[test]
fn the_budget_of_a_run_or_a_project_refuses_on_every_account_and_is_named() {
    for (place, name) in [
        (Place::Run(run()), "the run"),
        (of_project(), "the project"),
    ] {
        for left in [0, 4] {
            // The account that the router would name first is beyond its own budget too.
            let desk = Desk::new().left(of_account(1), 0).left(place, left);
            assert_eq!(
                desk.launch(),
                format!("refused Deep by the budget of {name}"),
                "{left} left"
            );
            // What else the work would meet is said beside it.
            let line = vec![step(1, false, Some(tagged("client")))];
            assert_eq!(
                desk.line(line).launch(),
                format!("refused Deep by the budget of {name}; not own: not allowed"),
                "{left} left"
            );
        }
    }
}

#[test]
fn a_refusal_names_a_budget_that_binds() {
    // The run leaves `standard`, so the session before loses its cache, and no account of the order
    // takes the work: each has spent its own budget.
    let spent = |run_left: u64| {
        Desk::new()
            .left(Place::Run(run()), run_left)
            .left(of_account(1), 0)
            .left(of_account(2), 0)
    };
    // On `own` the work would be refused with more left of the run as well.
    assert_eq!(
        spent(20).warm(Tier::Deep, seeded(2)),
        "refused Deep by the budget of client; not client: the budget of client; not own: the budget of own"
    );
    // On an account that is in no order the cache would have kept it, but for the run.
    assert_eq!(
        spent(20).warm(Tier::Deep, seeded(9)),
        "refused Deep by the budget of the run; not client: the budget of client; not own: the budget of own"
    );
    // The run refuses the pin, so no account is weighed: that `own` leaves less yet is not told.
    let mut pinned = Desk::new()
        .left(Place::Run(run()), 20)
        .left(of_account(2), 16)
        .pinned();
    assert_eq!(
        pinned.warm(Tier::Standard, seeded(2)),
        "refused Deep by the budget of the run+pin"
    );
    // And not for the run alone where the project leaves no more.
    assert_eq!(
        spent(20).left(of_project(), 20).warm(Tier::Deep, seeded(9)),
        "refused Deep by the budget of client; not client: the budget of client; not own: the budget of own"
    );
}

#[test]
fn when_an_account_resets_is_told_beside_the_budget() {
    // The first is used up for two hours and the budget of the second is reached: waiting is
    // enough, and so is a higher cap.
    let desk = || Desk::new().used_up(1, after(2 * HOUR));
    assert_eq!(
        desk().left(of_account(2), 0).launch(),
        "refused Deep by the budget of own; used up for Some(2) hours; not own: the budget of own; not client: used up for Some(2) hours"
    );
    assert_eq!(
        desk()
            .used_up(2, after(HOUR))
            .left(of_project(), 0)
            .launch(),
        "refused Deep by the budget of the project; used up for Some(1) hours; not client: used up for Some(2) hours; not own: used up for Some(1) hours"
    );
    // The budget of the account of the session before loses the cache, and the only account of the
    // order is used up: within that budget the session would have gone on.
    assert_eq!(
        desk()
            .order(&[1])
            .used_up(1, after(2 * HOUR))
            .left(of_account(2), 20)
            .warm(Tier::Deep, seeded(2)),
        "refused Deep by the budget of own; used up for Some(2) hours; not own: the budget of own; not client: used up for Some(2) hours"
    );
    assert_eq!(
        desk()
            .order(&[1])
            .used_up(1, after(2 * HOUR))
            .left(of_project(), 20)
            .warm(Tier::Deep, seeded(2)),
        "refused Deep by the budget of the project; used up for Some(2) hours; not client: used up for Some(2) hours"
    );
    // Where the budget is reached no account is asked, so none is said to be used up.
    assert_eq!(
        desk()
            .order(&[1])
            .used_up(1, after(2 * HOUR))
            .left(of_project(), 0)
            .warm(Tier::Deep, seeded(2)),
        "refused Deep by the budget of the project"
    );
    // The reset of an account that the project may not use is no reason to wait.
    let desk = Desk::new()
        .used_up(1, after(HOUR))
        .used_up(2, after(3 * HOUR))
        .line(vec![step(1, false, Some(tagged("own")))]);
    assert_eq!(
        desk.launch(),
        "refused: used up for Some(3) hours; not client: not allowed; not own: used up for Some(3) hours"
    );
}

#[test]
fn an_account_that_is_used_up_is_passed_over_and_told_with_its_reset() {
    let desk = || Desk::new().used_up(1, after(HOUR));
    assert_eq!(
        desk().launch(),
        "own at Deep; not client: used up for Some(1) hours"
    );
    // One with nothing left and no reset that anyone knows.
    let mut unknown = Desk::new();
    unknown.order[0].1 = Headroom::Left(Share::new(0).unwrap_or_else(|| panic!("a share")));
    assert_eq!(
        unknown.launch(),
        "own at Deep; not client: used up for None hours"
    );
    // One that reset before now has headroom.
    assert_eq!(Desk::new().used_up(1, after(-1)).launch(), "client at Deep");
    let reset = Desk::new().used_up(1, after(-1)).left(of_project(), 0);
    assert_eq!(reset.launch(), "refused Deep by the budget of the project");
    // The project may not use it, reset or not.
    let line = || vec![step(1, false, Some(tagged("own")))];
    assert_eq!(
        desk().line(line()).launch(),
        "own at Deep; not client: not allowed"
    );
    // One that has no profile on the node is none that could take the work after its reset.
    let mut elsewhere = desk();
    elsewhere.elsewhere = Some(1);
    assert_eq!(elsewhere.launch(), "own at Deep");
    // A rotation that leaves its account since that is used up says so, wherever it stands in the
    // order, and once.
    for order in [[1, 2], [2, 1]] {
        let mut used_up = Desk::new().order(&order).used_up(2, after(HOUR));
        assert_eq!(
            used_up.warm(Tier::Deep, seeded(2)),
            "client at Deep; not own: used up for Some(1) hours",
            "{order:?}"
        );
    }
    // With the cache cold it is one of the order as any other.
    let mut cold = Desk::new().used_up(2, after(HOUR));
    assert_eq!(cold.cold(Tier::Deep, seeded(2)), "client at Deep");
    // Where a budget would have lost the cache as well, nothing kept the session there.
    let mut lowered = Desk::new().used_up(2, after(HOUR)).left(of_project(), 20);
    assert_eq!(
        lowered.warm(Tier::Deep, seeded(2)),
        "client at Standard; lowered by the project"
    );
}

#[test]
fn what_is_held_lowers_a_tier_and_a_refusal_by_it_alone_says_so() {
    let desk = |unspent: u64, held: u64| {
        Desk::new()
            .left(of_project(), unspent)
            .holds(of_project(), held)
    };
    for (unspent, held, plain, pinned) in [
        (100, 75, "client at Deep", "client at Deep"),
        (
            60,
            40,
            "client at Standard; lowered by the project+wait",
            "asked again Deep for the budget of the project+pin+wait",
        ),
        (
            60,
            60,
            "asked again Deep for the budget of the project+wait",
            "asked again Deep for the budget of the project+wait",
        ),
        // What is spent lowers the tier too, and what is held lowers it further, or not.
        (
            20,
            10,
            "client at Fast; lowered by the project; lowered by the project+wait",
            "refused Deep by the budget of the project+pin",
        ),
        (
            24,
            5,
            "client at Standard; lowered by the project",
            "refused Deep by the budget of the project+pin",
        ),
        // A pin that would not fit with nothing held either is named, however much is held.
        (
            24,
            20,
            "asked again Deep for the budget of the project+wait",
            "refused Deep by the budget of the project+pin",
        ),
        // Where what is spent refuses the work, nothing that is held changes the answer.
        (
            4,
            60,
            "refused Deep by the budget of the project",
            "refused Deep by the budget of the project",
        ),
        (
            0,
            60,
            "refused Deep by the budget of the project",
            "refused Deep by the budget of the project",
        ),
    ] {
        let case = format!("{unspent} unspent, {held} held");
        assert_eq!(desk(unspent, held).launch(), plain, "{case}");
        assert_eq!(desk(unspent, held).pinned().launch(), pinned, "{case}, pin");
    }
    assert_eq!(
        desk(60, 60).worker(seeded(2)),
        "asked again Deep for the budget of the project+wait"
    );
}

#[test]
fn what_is_held_lowers_the_tier_of_a_worker() {
    let desk = Desk::new().left(of_account(2), 30).holds(of_account(2), 15);
    assert_eq!(
        desk.worker(seeded(2)),
        "own at Standard; lowered by own+wait"
    );
}

#[test]
fn a_refusal_beside_what_is_held_names_the_budget_that_would_refuse_with_nothing_held() {
    let run = Place::Run(run());
    // The run leaves the least, and all of that is held; the project has too little unspent.
    let desk = |project: u64| {
        Desk::new()
            .left(run, 100)
            .holds(run, 97)
            .left(of_project(), project)
    };
    assert_eq!(
        desk(20).pinned().launch(),
        "refused Deep by the budget of the project+pin"
    );
    assert_eq!(
        desk(4).launch(),
        "refused Deep by the budget of the project"
    );
    // With enough unspent in each, the one that leaves the least is what the work waits for, and
    // not the one of which the least is unspent, with a pin and without.
    assert_eq!(
        desk(50).holds(of_project(), 46).launch(),
        "asked again Deep for the budget of the run+wait"
    );
    assert_eq!(
        Desk::new()
            .left(run, 100)
            .holds(run, 80)
            .left(of_project(), 50)
            .holds(of_project(), 24)
            .pinned()
            .launch(),
        "asked again Deep for the budget of the run+pin+wait"
    );
    // The spend of the project lowers the tier, and what is held of the run leaves less and lowers
    // it no further.
    assert_eq!(
        Desk::new()
            .left(run, 100)
            .holds(run, 84)
            .left(of_project(), 20)
            .launch(),
        "client at Standard; lowered by the project"
    );
}

#[test]
fn a_placement_says_which_budgets_were_weighed_for_it() {
    let desk = || Desk::new().left(of_account(2), 100);
    let weighed = |got: Result<Placed, Refused>| {
        let holding = placed(got).holding;
        (holding.account, holding.standing.len())
    };
    let mut warm = desk();
    warm.warm = Some(Warm::new(session(), after(60_000)));
    let kept = For::Rotation {
        of: session(),
        placement: ran(Tier::Deep, seeded(2)),
    };
    assert_eq!(weighed(warm.place(kept)), (OfAccount::Held, 1));
    let worker = For::Worker {
        parent: AgentId::new(at(), [6; RANDOM_BYTES]),
        placement: found(seeded(2)),
    };
    assert_eq!(weighed(desk().place(worker)), (OfAccount::Held, 1));
}

#[test]
fn of_two_budgets_of_one_account_the_one_with_the_least_unspent_is_named_where_all_is_held() {
    // Of the first 8 are unspent, and of the second fewer. What is held leaves nothing of either.
    for (second, pinned) in [(96, false), (98, true)] {
        let mut desk = Desk::new().left(of_account(1), 8).holds(of_account(1), 60);
        desk.budgets.push(Budget {
            place: of_account(1),
            cap: micros(second),
        });
        if pinned {
            desk = desk.pinned();
        }
        let placed = desk.place(For::Launch);
        let left_out = placed.as_ref().map(|placed| placed.left_out.as_slice());
        let Ok([only]) = left_out else {
            panic!("one account left out: {placed:?}");
        };
        let bound = only.bound();
        assert_eq!(
            bound.map(|bound| (bound.standing.budget.cap, bound.pin.is_some(), bound.cure)),
            Some((micros(second), pinned, Cure::Cap)),
            "{second}"
        );
    }
}

#[test]
fn a_reached_budget_refuses_beside_one_that_is_held_whole() {
    let run = Place::Run(run());
    let mut desk = Desk::new()
        .left(run, 100)
        .holds(run, 100)
        .left(of_project(), 0);
    assert_eq!(desk.launch(), "refused Deep by the budget of the project");
    // A tier that costs nothing fits what is held whole, and no reached budget.
    desk = desk.costs(Tier::Deep, 0);
    assert_eq!(desk.launch(), "refused Deep by the budget of the project");
    desk.budgets.pop();
    assert_eq!(desk.launch(), "client at Deep");
}

#[test]
fn a_launch_goes_on_from_an_account_whose_budget_is_held() {
    let desk = |first: u64, second: u64| {
        Desk::new()
            .left(of_account(1), 100)
            .holds(of_account(1), first)
            .left(of_account(2), 100)
            .holds(of_account(2), second)
    };
    assert_eq!(
        desk(100, 0).launch(),
        "own at Deep; not client: the budget of client+wait"
    );
    // The work waits for the first of those that hold their money.
    assert_eq!(
        desk(100, 96).launch(),
        "asked again Deep for the budget of client+wait; not client: the budget of client+wait; not own: the budget of own+wait"
    );
    // One that is reached is not what it waits for.
    let mut reached = desk(0, 100);
    reached.book.spent.push((of_account(1), 100));
    assert_eq!(
        reached.launch(),
        "asked again Deep for the budget of own+wait; not client: the budget of client; not own: the budget of own+wait"
    );
}

#[test]
fn an_answer_says_what_is_held_of_each_budget_that_it_names() {
    let held = |standing: &Standing| standing.held.map(|held| held.money);
    let desk = |unspent: u64, held: u64| {
        Desk::new()
            .left(of_project(), unspent)
            .holds(of_project(), held)
    };
    let got = placed(desk(100, 30).place(For::Launch));
    assert_eq!(held(&got.holding.standing[0]), Some(micros(30)));
    // The spend alone refuses it, and what is held is told all the same.
    let of_refusal = |desk: Desk| match desk.place(For::Launch) {
        Err(Refused::Budget {
            bound, left_out, ..
        }) => {
            let of_accounts: Vec<Option<Money>> = left_out
                .iter()
                .filter_map(LeftOut::bound)
                .map(|bound| held(&bound.standing))
                .collect();
            (held(&bound.standing), of_accounts)
        }
        got => panic!("a refusal for a budget: {got:?}"),
    };
    assert_eq!(
        of_refusal(desk(24, 20).pinned()),
        (Some(micros(20)), vec![])
    );
    assert_eq!(of_refusal(desk(0, 20)), (Some(micros(20)), vec![]));
    assert_eq!(of_refusal(desk(4, 0)), (None, vec![]), "nothing is held");
    let spent = Desk::new()
        .left(of_account(1), 4)
        .holds(of_account(1), 3)
        .left(of_account(2), 0)
        .holds(of_account(2), 7);
    assert_eq!(
        of_refusal(spent),
        (Some(micros(3)), vec![Some(micros(3)), Some(micros(7))])
    );
}

#[test]
fn each_budget_of_one_place_is_less_by_what_is_held() {
    let mut desk = Desk::new().left(of_project(), 100).holds(of_project(), 25);
    desk.budgets.push(Budget {
        place: of_project(),
        cap: micros(30),
    });
    assert_eq!(
        desk.pinned().launch(),
        "asked again Deep for the budget of the project+pin+wait"
    );
}

#[test]
fn the_budget_that_work_waits_for_is_one_whose_hold_binds() {
    // What the run holds loses the cache, and the only account is refused for what it holds
    // itself: with nothing held of the run the work would wait all the same.
    let mut desk = Desk::new()
        .order(&[2])
        .left(Place::Run(run()), 100)
        .holds(Place::Run(run()), 80)
        .left(of_account(2), 20)
        .holds(of_account(2), 20);
    assert_eq!(
        desk.warm(Tier::Deep, seeded(2)),
        "asked again Deep for the budget of own+wait; not own: the budget of own+wait"
    );
    // The spend refuses the first account, which holds something as well, and a hold the second.
    let spent = Desk::new()
        .left(of_account(1), 4)
        .holds(of_account(1), 2)
        .left(of_account(2), 100)
        .holds(of_account(2), 100);
    assert_eq!(
        spent.launch(),
        "asked again Deep for the budget of own+wait; not client: the budget of client; not own: the budget of own+wait"
    );
    // The account before stands in no order, and what it spent lost the cache, by one budget or by
    // two. Its hold gone the work goes nowhere, and the other account's hold gone it is placed.
    let before = || {
        Desk::new()
            .order(&[1])
            .left(of_account(2), 20)
            .holds(of_account(2), 20)
            .left(of_account(1), 100)
            .holds(of_account(1), 100)
    };
    let waits = "asked again Deep for the budget of client+wait; not own: the budget of own+wait; not client: the budget of client+wait";
    assert_eq!(before().warm(Tier::Deep, seeded(2)), waits);
    let mut two = before();
    two.budgets.push(Budget {
        place: of_account(2),
        cap: micros(101),
    });
    assert_eq!(two.warm(Tier::Deep, seeded(2)), waits);
    // With a third account that is held as well no hold makes the work wait by itself. The first of
    // the order is the one that it waits for.
    let mut third = before()
        .order(&[1, 3])
        .left(of_account(3), 100)
        .holds(of_account(3), 100);
    assert_eq!(
        third.warm(Tier::Deep, seeded(2)),
        "asked again Deep for the budget of client+wait; not own: the budget of own+wait; not client: the budget of client+wait; not third: the budget of third+wait"
    );
    // Where the account before is one of the order and two budgets of it lost the cache, it waits its
    // turn there.
    let mut turn = before().order(&[1, 2]);
    turn.budgets.push(Budget {
        place: of_account(2),
        cap: micros(101),
    });
    assert_eq!(turn.warm(Tier::Deep, seeded(2)), waits);
    // Two budgets hold the cache of a session at a tier that the project's spend lowers the work to.
    // The project holds too little to lose it.
    let mut further = Desk::new()
        .order(&[1])
        .left(of_project(), 20)
        .holds(of_project(), 2)
        .left(of_account(2), 100)
        .holds(of_account(2), 90);
    assert_eq!(
        further.warm(Tier::Standard, seeded(2)),
        "asked again Deep for the budget of own+wait"
    );
    // Where the project holds the other account back too, each of the two makes the work wait by
    // itself, and the one of the account before does not.
    let mut three = before().left(of_project(), 100).holds(of_project(), 100);
    assert_eq!(
        three.warm(Tier::Deep, seeded(2)),
        "asked again Deep for the budget of the project+wait"
    );
}

#[test]
fn what_is_held_moves_no_rotation_off_its_warm_cache() {
    for (place, name) in [
        (of_account(2), "own"),
        (of_project(), "the project"),
        (Place::Run(run()), "the run"),
    ] {
        // It leaves a lower tier, and none.
        for held in [80, 100] {
            let desk = || Desk::new().left(place, 100).holds(place, held);
            let waits = format!("asked again Deep for the budget of {name}+wait");
            assert_eq!(desk().warm(Tier::Deep, seeded(2)), waits, "{held} held");
            // Where the only other account is used up for hours, seconds are enough all the same,
            // and so they are where the account before stands in no order.
            let mut other = desk().order(&[1]).used_up(1, after(2 * HOUR));
            assert_eq!(other.warm(Tier::Deep, seeded(2)), waits, "{held} held");
        }
        // What is held leaves the tier.
        let mut fits = Desk::new().left(place, 100).holds(place, 75);
        assert_eq!(fits.warm(Tier::Deep, seeded(2)), "own at Deep");
    }
    // With its cache cold it takes its account as a launch does.
    let desk = || {
        Desk::new()
            .left(of_account(2), 100)
            .holds(of_account(2), 80)
    };
    assert_eq!(desk().cold(Tier::Deep, seeded(2)), "client at Deep");
    // What is spent loses the cache, whatever is held.
    assert_eq!(
        Desk::new()
            .left(of_account(2), 20)
            .holds(of_account(2), 10)
            .warm(Tier::Deep, seeded(2)),
        "client at Deep; not own: the budget of own"
    );
    // A pin that waits is told as one.
    assert_eq!(
        desk().pinned().warm(Tier::Deep, seeded(2)),
        "asked again Deep for the budget of own+pin+wait"
    );
}

#[test]
fn a_refusal_for_what_is_held_says_since_when() {
    let desk = Desk::new()
        .left(of_project(), 50)
        .holds_since(of_project(), 25, 3_000)
        .holds_since(of_project(), 25, 90_000)
        .holds_since(of_account(1), 25, 200_000);
    let Err(Refused::Held { since, bound, .. }) = desk.place(For::Launch) else {
        panic!("it is asked again: {}", desk.launch());
    };
    assert_eq!(since, after(-90_000), "the oldest of the budget it names");
    assert_eq!(bound.standing.held.map(|held| held.money), Some(micros(50)));
    let mut rotation = desk;
    rotation.warm = Some(Warm::new(session(), after(HOUR)));
    let got = rotation.place(For::Rotation {
        of: session(),
        placement: ran(Tier::Deep, seeded(2)),
    });
    assert!(
        matches!(got, Err(Refused::Held { since, .. }) if since == after(-90_000)),
        "{got:?}"
    );
}

#[test]
fn of_ten_starts_in_turn_one_starts_at_its_tier_with_money_for_one() {
    // The caller takes the hold of what is placed before the next is asked for.
    let start = |desk: &mut Desk| {
        let got = desk.place(For::Launch);
        if let Ok(placed) = &got {
            let price = placed.hold.unwrap_or_else(|| panic!("a price"));
            let since = after(-1_000);
            desk.book.held.push((of_project(), Hold { price, since }));
        }
        read(&got)
    };
    let mut pinned = Desk::new().left(of_project(), 30).pinned();
    let got: Vec<String> = (0..10).map(|_| start(&mut pinned)).collect();
    assert_eq!(got[0], "client at Deep");
    let waits = "asked again Deep for the budget of the project+pin+wait";
    assert_eq!(got[1..], vec![waits; 9]);
    // The first request of the first is counted, or the first ended: the next one starts.
    pinned.book.held.clear();
    assert_eq!(start(&mut pinned), "client at Deep");
    // A plain rule is lowered to what is left, and then waits as well.
    let mut plain = Desk::new().left(of_project(), 30);
    let got: Vec<String> = (0..10).map(|_| start(&mut plain)).collect();
    assert_eq!(got[0], "client at Deep");
    assert_eq!(got[1], "client at Fast; lowered by the project+wait");
    let waits = "asked again Deep for the budget of the project+wait";
    assert_eq!(got[2..], vec![waits; 8]);
}

#[test]
fn the_time_of_a_wait_is_that_of_the_budget_that_it_names() {
    let got = Desk::new()
        .left(of_account(1), 25)
        .holds_since(of_account(1), 25, 2_000)
        .left(of_account(2), 25)
        .holds_since(of_account(2), 25, 9_000)
        .place(For::Launch);
    let Err(Refused::Held { bound, since, .. }) = got else {
        panic!("{got:?}")
    };
    assert_eq!(
        (bound.standing.budget.place, since),
        (of_account(1), after(-2_000))
    );
}

#[test]
fn a_hold_that_nobody_ended_stops_no_work_for_longer_than_its_bound() {
    let bound = i64::try_from(HELD_FOR).unwrap_or(i64::MAX);
    let desk = |since: i64| {
        Desk::new()
            .left(of_project(), 25)
            .holds_since(of_project(), 25, since)
    };
    assert_eq!(
        desk(bound - 1).launch(),
        "asked again Deep for the budget of the project+wait"
    );
    assert_eq!(desk(bound).launch(), "client at Deep");
}

#[test]
fn a_placement_says_what_is_held_for_it() {
    let hold = |desk: &Desk| placed(desk.place(For::Launch)).hold;
    assert_eq!(hold(&Desk::new()), Some(micros(25)));
    let lowered = Desk::new().left(of_project(), 20);
    assert_eq!(hold(&lowered), Some(micros(15)), "the lowered tier's");
    // No amount is known for a model with no price.
    assert_eq!(hold(&Desk::new().costs(Tier::Deep, UNPRICED)), None);
    // A rotation with a warm cache keeps the model of the session before, which no dial names any
    // more: it is that one's price.
    let mut kept = Desk::new();
    kept.policy.dials[0].model = DialSetting::try_from("deep-2".to_owned())
        .unwrap_or_else(|error| panic!("a model: {error:?}"));
    kept.warm = Some(Warm::new(session(), after(HOUR)));
    for (price, holds) in [(40, Some(micros(40))), (UNPRICED, None)] {
        kept.other_price = price;
        let got = placed(kept.place(For::Rotation {
            of: session(),
            placement: ran(Tier::Deep, seeded(2)),
        }));
        assert_eq!(got.decision.chosen().model.as_str(), "deep-1");
        assert_eq!(got.hold, holds);
    }
}

#[test]
fn a_worker_stays_on_the_account_of_its_parent_and_is_refused_with_it() {
    let desk = Desk::new().left(of_account(1), 0);
    assert_eq!(
        desk.worker(seeded(1)),
        "refused Deep by the budget of client"
    );
    assert_eq!(desk.worker(seeded(2)), "own at Deep");
    // The order is the launches' alone, so a worker needs no account of it that the project may use.
    let sealed = || Desk::new().line(vec![step(1, true, Some(tagged("own")))]);
    assert_eq!(sealed().order(&[1]).worker(seeded(2)), "own at Deep");
}

#[test]
fn an_allow_list_and_a_seal_choose_among_the_accounts() {
    let desk = |line: Vec<Step>| Desk::new().line(line);
    // The list of the project, or of one above it, leaves the second of the order.
    for line in [
        vec![step(1, false, Some(tagged("own")))],
        vec![step(1, false, None), step(2, false, Some(tagged("own")))],
    ] {
        assert_eq!(desk(line).launch(), "own at Deep; not client: not allowed");
    }
    // A child only tightens what stands above, and a seal stops what stands above it.
    let tight = |sealed: bool| {
        desk(vec![
            step(1, sealed, Some(tagged("client"))),
            step(2, false, Some(tagged("own"))),
        ])
    };
    assert_eq!(tight(false).launch(), "refused: no account");
    assert_eq!(tight(true).launch(), "client at Deep");
    // A sealed project with no list may use no account, though the person has listed some, and so
    // may a project whose list is empty.
    assert_eq!(
        desk(vec![step(1, true, None)]).launch(),
        "refused: no account"
    );
    assert_eq!(
        desk(vec![step(1, false, Some(Vec::new()))]).launch(),
        "refused: no account"
    );
}

#[test]
fn a_file_that_does_not_read_is_never_taken_for_one_that_lets_every_account_through() {
    let refused = "refused: [\"work/shop/.hive/project.toml\"] does not read";
    let desk = || Desk::new().unread();
    assert_eq!(desk().launch(), refused);
    // A rotation starts a session as well, on the account of the session before or on another.
    assert_eq!(desk().warm(Tier::Deep, seeded(2)), refused);
    assert_eq!(desk().cold(Tier::Deep, seeded(2)), refused);
    // It is what the person has to mend, whatever else stands in the way.
    assert_eq!(desk().left(of_project(), 0).launch(), refused);
    assert_eq!(desk().order(&[]).launch(), refused);
    // A worker spends on the account of its parent's session, which runs on it already.
    assert_eq!(
        desk().worker(seeded(2)),
        "own at Deep; a file does not read"
    );
    assert_eq!(
        desk().worker(None),
        "nobody knows at Deep; a file does not read"
    );
    assert_eq!(
        desk().left(of_account(2), 0).worker(seeded(2)),
        "refused Deep by the budget of own"
    );
}

#[test]
fn a_list_that_reads_holds_whatever_does_not_read_above_it() {
    let refused = "refused: [\"work/shop/.hive/project.toml\"] does not read";
    for sealed in [false, true] {
        let desk = || {
            let allowed = Some(tagged("client"));
            Desk::new()
                .line(vec![step(1, sealed, allowed), step(2, false, None)])
                .unread()
        };
        assert_eq!(
            desk().worker(seeded(1)),
            "client at Deep; a file does not read"
        );
        assert_eq!(desk().worker(seeded(2)), "refused: the parent's is own");
        assert_eq!(desk().worker(seeded(9)), "refused: the parent's is gone");
        assert_eq!(
            desk().worker(None),
            "nobody knows at Deep; a file does not read"
        );
        // The budgets above a seal hold the work too, so a launch is refused across it.
        assert_eq!(desk().launch(), refused, "{sealed}");
        assert_eq!(desk().warm(Tier::Deep, seeded(1)), refused, "{sealed}");
    }
    // A sealed project with no list may use no account.
    let sealed = Desk::new().line(vec![step(1, true, None)]).unread();
    assert_eq!(sealed.worker(seeded(1)), "refused: the parent's is client");
}

#[test]
fn a_selector_is_a_tag_or_a_name() {
    let desk = |allowed: Vec<AccountSelector>| {
        let mut desk = Desk::new().line(vec![step(1, false, Some(allowed))]);
        desk.accounts = vec![
            account(account_id(1), "client", "shared", None),
            account(account_id(2), "own", "client", None),
        ];
        desk.launch()
    };
    assert_eq!(desk(named("client")), "client at Deep");
    assert_eq!(desk(named("own")), "own at Deep; not client: not allowed");
    assert_eq!(
        desk(tagged("client")),
        "own at Deep; not client: not allowed"
    );
    assert_eq!(desk(tagged("shared")), "client at Deep");
    assert_eq!(desk(named("shared")), "refused: no account");
}

#[test]
fn an_account_that_nobody_knows_is_held_to_the_lists_where_one_restricts() {
    let lines = [
        ("a list", vec![step(1, false, Some(tagged("own")))]),
        (
            "a list above",
            vec![step(1, false, None), step(2, false, Some(tagged("own")))],
        ),
        (
            "a seal and a list",
            vec![step(1, true, Some(tagged("own")))],
        ),
        ("a seal alone", vec![step(1, true, None)]),
    ];
    for (case, line) in lines {
        // With no account listed, or none read, a session would run on whatever login the harness
        // has.
        let none = || Desk::new().order(&[]).line(line.clone());
        assert_eq!(none().launch(), "refused: no account", "{case}");
        assert_eq!(
            none().cold(Tier::Deep, None),
            "refused: no account",
            "{case}"
        );
        assert_eq!(
            none().warm(Tier::Deep, None),
            "refused: no account",
            "{case}"
        );
        // A worker's session may not have reported its account yet.
        assert_eq!(
            none().worker(None),
            "nobody knows at Deep; the lists could not be asked",
            "{case}"
        );
    }
    // A rotation leaves the account that nobody knows for one that the list lets through.
    let mut desk = Desk::new().line(vec![step(1, false, Some(tagged("client")))]);
    assert_eq!(
        desk.warm(Tier::Deep, None),
        "client at Deep; not nobody knows: not allowed"
    );
    // Where nothing restricts the accounts, nobody asks.
    let free = || Desk::new().order(&[]);
    assert_eq!(free().launch(), "nobody knows at Deep");
    assert_eq!(free().worker(None), "nobody knows at Deep");
    assert_eq!(free().warm(Tier::Deep, None), "nobody knows at Deep");
}

#[test]
fn a_rotation_does_not_keep_an_account_that_its_project_may_no_longer_use() {
    let desk = |allowed: &str| Desk::new().line(vec![step(1, false, Some(tagged(allowed)))]);
    // The cache keeps it on `own` where the list allows it, though `client` stands before it.
    assert_eq!(desk("own").warm(Tier::Deep, seeded(2)), "own at Deep");
    assert_eq!(
        desk("client").warm(Tier::Deep, seeded(2)),
        "client at Deep; not own: not allowed"
    );
    // It is told once where it stands before the other in the order.
    assert_eq!(
        desk("client").order(&[2, 1]).warm(Tier::Deep, seeded(2)),
        "client at Deep; not own: not allowed"
    );
    // It is kept as well where it stands in no order, and none of the order is allowed.
    assert_eq!(
        desk("own").order(&[1]).warm(Tier::Deep, seeded(2)),
        "own at Deep"
    );
    assert_eq!(
        desk("own")
            .order(&[1])
            .left(of_account(2), 0)
            .warm(Tier::Deep, seeded(2)),
        "refused Deep by the budget of own; not own: the budget of own; not client: not allowed"
    );
}

#[test]
fn a_rotation_with_no_order_is_weighed_by_the_account_that_it_had() {
    let desk = |left: u64| Desk::new().order(&[]).left(of_account(2), left);
    for (left, warm, cold) in [
        (25, "own at Deep", "nobody knows at Deep"),
        (
            20,
            "nobody knows at Standard; lowered by own",
            "nobody knows at Standard; lowered by own",
        ),
        (
            0,
            "refused Deep by the budget of own; not own: the budget of own",
            "refused Deep by the budget of own; not own: the budget of own",
        ),
    ] {
        assert_eq!(
            desk(left).warm(Tier::Deep, seeded(2)),
            warm,
            "{left} left, warm"
        );
        assert_eq!(
            desk(left).cold(Tier::Deep, seeded(2)),
            cold,
            "{left} left, cold"
        );
    }
}

#[test]
fn a_worker_on_an_account_that_its_project_may_not_use_is_refused() {
    let desk = Desk::new().line(vec![step(1, true, Some(tagged("client")))]);
    assert_eq!(desk.worker(seeded(1)), "client at Deep");
    assert_eq!(desk.worker(seeded(2)), "refused: the parent's is own");
    assert_eq!(desk.worker(seeded(9)), "refused: the parent's is gone");
}

#[test]
fn the_days_of_the_budgets_are_those_of_the_persons_zone() {
    // 23:30 in UTC is already the next day in Vienna, an hour ahead in winter.
    let vienna = || Zone::named("Europe/Vienna").unwrap_or_else(|error| panic!("{error}"));
    let desk = |spent: &Zone| {
        let mut desk = Desk::new().left(of_project(), 0);
        desk.zone = vienna();
        desk.book.day = Some(spent.day(at()));
        desk
    };
    assert_eq!(
        desk(&vienna()).launch(),
        "refused Deep by the budget of the project"
    );
    assert_eq!(desk(&Zone::utc()).launch(), "client at Deep");
}

#[test]
fn a_session_started_by_hand_is_not_placed() {
    let found = || For::Observed {
        placement: found(None),
    };
    assert_eq!(Desk::new().place(found()), Err(Refused::ByHand));
    // And so where a file does not read, which stops nothing that Hive did not start.
    assert_eq!(Desk::new().unread().place(found()), Err(Refused::ByHand));
}

/// The names of the few accounts, which are their tags as well.
const NAMES: [&str; 2] = ["client", "own"];

/// The limits that a world is held to: which of its rules are pins, the line, how the accounts
/// are tagged, whether the person's list holds the account of the session before, which dials have
/// no price, the cap and the spend of each budget, what is held of its place, and whether a file
/// above the line does not read.
#[derive(Clone, Debug)]
struct Drawn {
    pins: Vec<bool>,
    line: Vec<(bool, Option<usize>)>,
    tags: Vec<bool>,
    before: bool,
    unpriced: Vec<bool>,
    budgets: Vec<Option<(u64, u64)>>,
    unread: bool,
    held: Vec<Option<u64>>,
}

/// Any limits. Where they are `near`, fewer of them refuse everything, and a budget leaves nothing,
/// less than any tier costs, or about as much as one of them.
fn drawn(near: bool) -> impl Strategy<Value = Drawn> {
    let often = |wide, near_by| if near { near_by } else { wide };
    let step = (
        proptest::bool::weighted(often(0.2, 0.05)),
        proptest::option::weighted(often(0.4, 0.2), 0..NAMES.len()),
    );
    let budget = if near {
        proptest::sample::select(vec![0_u64, 4, 10, 20, 20, 30, 100])
            .prop_map(|left| (100, 100 - left))
            .boxed()
    } else {
        (0_u64..=200, 0_u64..=120).boxed()
    };
    (
        proptest::collection::vec(proptest::bool::weighted(often(0.5, 0.3)), 6),
        proptest::collection::vec(step, 1..=3),
        proptest::collection::vec(any::<bool>(), 8),
        proptest::bool::weighted(0.7),
        proptest::collection::vec(proptest::bool::weighted(often(0.1, 0.2)), 15),
        // The run's, up to three projects', then the accounts'.
        proptest::collection::vec(proptest::option::weighted(often(0.5, 0.4), budget), 8),
        proptest::bool::weighted(0.05),
        proptest::collection::vec(proptest::option::weighted(0.4, 1_u64..=100), 8),
    )
        .prop_map(
            |(pins, line, tags, before, unpriced, budgets, unread, held)| Drawn {
                pins,
                line,
                tags,
                before,
                unpriced,
                budgets,
                unread,
                held,
            },
        )
}

/// The files of a world's routes, of which the drawn ones are pins, each rule once in its file.
fn files(routes: &[Route], pinned: &[bool]) -> Levels {
    let mut levels = Levels::default();
    for (route, pin) in routes.iter().zip(pinned) {
        let of = |file: &File| file.project == route.project;
        if route.project.is_some() && !levels.projects.iter().any(of) {
            levels.projects.push(File {
                project: route.project,
                ..File::default()
            });
        }
        let file = core::iter::once(&mut levels.installation)
            .chain(&mut levels.projects)
            .find(|file| of(file));
        if let Some(file) = file
            && !file.rules.iter().any(|rule| rule.name == route.name)
        {
            file.rules.push(RuleDef {
                name: route.name.clone(),
                pin: *pin,
                when: route.when.clone(),
                tier: route.tier,
                harness: route.harness.clone(),
                ladder: route.ladder.clone(),
            });
        }
    }
    levels
}

/// A world with its limits, asked one account at a time: what `place` has to answer, said another
/// way.
#[derive(Clone)]
struct Asked<'a> {
    world: &'a draw::World,
    levels: &'a Levels,
    line: &'a [(bool, Option<usize>)],
    /// Whether a file above the line does not read.
    unread: bool,
    /// The person's list: which of [`NAMES`] an account is.
    names: BTreeMap<AccountId, usize>,
    prints: BTreeMap<String, AccountId>,
    budgets: Vec<Budget>,
    book: Book,
    run: RunId,
    projects: Vec<ProjectId>,
    /// Whether what is held counts.
    holds: bool,
}

impl Asked<'_> {
    /// The id of an account that a placement names, where it is known.
    fn id(&self, named: Option<&AccountRef>) -> Option<AccountId> {
        match named? {
            AccountRef::Listed { account } => Some(*account),
            AccountRef::Fingerprint { fingerprint } => {
                self.prints.get(fingerprint.as_str()).copied()
            }
        }
    }

    /// Whether the project may use an account: each step from the work's own up to the nearest seal
    /// has the account's tag in its list, or no list and no seal.
    fn may(&self, id: Option<AccountId>) -> bool {
        let tag = id.and_then(|id| self.names.get(&id)).copied();
        let seal = self.line.iter().position(|(sealed, _)| *sealed);
        let within = seal.map_or(self.line.len(), |at| at + 1);
        self.line[..within]
            .iter()
            .all(|(sealed, allowed)| match allowed {
                Some(allowed) => tag == Some(*allowed),
                None => !sealed,
            })
    }

    /// The least that is left of the budgets that hold the work on an account, `None` inside where
    /// none does, or `None` where one of them is spent.
    fn left(&self, account: Option<AccountId>) -> Option<Option<u64>> {
        let holds = |place: Place| match place {
            Place::Run(run) => run == self.run,
            Place::Project(project) => self.projects.contains(&project),
            Place::Account(one) => Some(one) == account,
        };
        let mut least: Option<u64> = None;
        for one in self.budgets.iter().filter(|one| holds(one.place)) {
            let spent = self.book.of(one.place, None).money.micros();
            let unspent = one
                .cap
                .micros()
                .checked_sub(spent)
                .filter(|left| *left > 0)?;
            let held = self
                .book
                .held
                .iter()
                .filter(|(place, _)| *place == one.place);
            let held: u64 = held.map(|(_, hold)| hold.price.micros()).sum();
            let left = unspent.saturating_sub(if self.holds { held } else { 0 });
            least = Some(least.map_or(left, |least| least.min(left)));
        }
        Some(least)
    }

    /// The router's decision on some accounts within what is left on `account`, unless a budget is
    /// spent or lowers a pin.
    fn takes(
        &self,
        accounts: &[AccountState],
        warm: bool,
        account: Option<AccountId>,
    ) -> Option<Decision> {
        self.routes(accounts, warm, self.left(account)?)
    }

    /// The router's decision on some accounts within a budget, unless that lowers a pin.
    fn routes(
        &self,
        accounts: &[AccountState],
        warm: bool,
        budget: Option<u64>,
    ) -> Option<Decision> {
        let mut state = self.world.state();
        state.accounts = accounts;
        state.warm = state.warm.filter(|_| warm);
        state.budget = budget;
        let decision = Rules::new(self.world.policy.clone())
            .route(&self.world.request, &state)
            .ok()?;
        let reason = &decision.chosen().reason;
        let pinned = match &reason.tier {
            TierSource::Rule { rule, project } => self
                .levels
                .projects
                .iter()
                .chain([&self.levels.installation])
                .filter(|file| file.project == *project)
                .flat_map(|file| &file.rules)
                .any(|one| one.pin && one.name == *rule),
            _ => false,
        };
        (reason.downgraded_from.is_none() || !pinned).then_some(decision)
    }

    /// The accounts of the order that the project may use.
    fn order(&self) -> Vec<AccountState> {
        let accounts = self.world.accounts.iter();
        accounts
            .filter(|one| self.may(Some(one.account)))
            .cloned()
            .collect()
    }

    /// The account that a rotation would have kept by its cache, within the budgets of the runs and
    /// the projects, were it not used up.
    fn lost_to_its_window(&self) -> Option<AccountId> {
        let For::Rotation { placement, .. } = &self.world.request.for_ else {
            return None;
        };
        let id = self.id(account_of(placement))?;
        let keeps = |order: &[AccountState]| {
            let decision = self.takes(order, true, None);
            decision.is_some_and(|one| one.chosen().reason.account == Some(AccountSource::Kept {}))
        };
        let mut order = self.order();
        let kept = keeps(&order);
        let one = order.iter_mut().find(|one| one.account == id)?;
        one.headroom = some_left();
        (!kept && keeps(&order)).then_some(id)
    }

    /// The same where nothing is held.
    fn with_nothing_held(&self) -> Self {
        Self {
            holds: false,
            ..self.clone()
        }
    }

    /// The placement that the work has to get, or `None` where it has to be refused: the account of
    /// the session before where the cache keeps it, none where it would with nothing held, and else
    /// the first of the order that takes it.
    fn expected(&self) -> Option<Decision> {
        let order = self.order();
        let before = match &self.world.request.for_ {
            For::Observed { .. } => return None,
            For::Worker { placement, .. } => {
                let parent = account_of(placement);
                let id = self.id(parent);
                let refused = parent.is_some() && !self.may(id);
                return (!refused)
                    .then(|| self.takes(&self.world.accounts, false, id))
                    .flatten();
            }
            For::Rotation { placement, .. } => account_of(placement),
            For::Launch => None,
        };
        if self.unread {
            return None;
        }
        let id = self.id(before);
        let kept = |asked: &Self| {
            let on = |account: Option<AccountId>| {
                let decision = asked.takes(&order, true, account)?;
                let kept = decision.chosen().reason.account == Some(AccountSource::Kept {});
                kept.then_some(decision)
            };
            on(None).and_then(|_| on(id)).filter(|_| asked.may(id))
        };
        if let Some(decision) = kept(self) {
            return Some(decision);
        }
        if kept(&self.with_nothing_held()).is_some() {
            return None;
        }
        if self.world.accounts.is_empty() && self.may(None) {
            return self.takes(&[], false, id);
        }
        order
            .iter()
            .find_map(|one| self.takes(core::slice::from_ref(one), false, Some(one.account)))
    }
}

/// Holds the answer for a world to what [`Asked::expected`] says, and what is said beside it to the
/// case, and gives the answer in words.
fn checked(mut world: draw::World, drawn: &Drawn) -> Result<String, TestCaseError> {
    let levels = files(&world.policy.routes, &drawn.pins);
    world.policy.routes = levels.routes();
    for (dial, unpriced) in world.policy.dials.iter_mut().zip(&drawn.unpriced) {
        if *unpriced {
            dial.cost = UNPRICED;
        }
    }
    let before = match &world.request.for_ {
        For::Worker { placement, .. } | For::Rotation { placement, .. } => {
            account_of(placement).cloned()
        }
        _ => None,
    };
    // The person's list: the order, and most often the account of the session before.
    let mut listed_as: Vec<(AccountId, Option<AccountFingerprint>)> = world
        .accounts
        .iter()
        .map(|one| (one.account, None))
        .collect();
    match &before {
        Some(AccountRef::Listed { account })
            if drawn.before && !listed_as.iter().any(|(id, _)| id == account) =>
        {
            listed_as.push((*account, None));
        }
        Some(AccountRef::Fingerprint { fingerprint }) if drawn.before => {
            match listed_as.first_mut() {
                Some(first) if drawn.tags[7] => first.1 = Some(fingerprint.clone()),
                _ => listed_as.push((account_id(8), Some(fingerprint.clone()))),
            }
        }
        _ => {}
    }
    let tags = drawn.tags.iter().map(|tag| usize::from(*tag));
    let accounts: Vec<Account> = listed_as
        .iter()
        .zip(tags.clone())
        .map(|((id, print), tag)| account(*id, NAMES[tag], NAMES[tag], print.clone()))
        .collect();
    let line: Vec<Step> = (1..)
        .zip(&drawn.line)
        .map(|(seed, (sealed, tag))| step(seed, *sealed, tag.map(|tag| tagged(NAMES[tag]))))
        .collect();
    let projects: Vec<ProjectId> = line.iter().map(|step| step.project).collect();
    let run = RunId::new(world.now, [5; RANDOM_BYTES]);
    let mut ids: Vec<AccountId> = listed_as.iter().map(|(id, _)| *id).collect();
    if let Some(AccountRef::Listed { account }) = &before
        && !ids.contains(account)
    {
        ids.push(*account);
    }
    let places = core::iter::once(Place::Run(run))
        .chain(projects.iter().copied().map(Place::Project))
        .chain(ids.iter().copied().map(Place::Account));
    let (mut budgets, mut book) = (Vec::new(), Book::default());
    for ((place, budget), price) in places.zip(&drawn.budgets).zip(&drawn.held) {
        if let Some(price) = price {
            let hold = Hold {
                price: micros(*price),
                since: world.now,
            };
            book.held.push((place, hold));
        }
        if let Some((cap, spent)) = budget {
            budgets.push(Budget {
                place,
                cap: micros(*cap),
            });
            book.spent.push((place, *spent));
        }
    }
    let asked = Asked {
        world: &world,
        levels: &levels,
        line: &drawn.line,
        unread: drawn.unread,
        names: listed_as.iter().map(|(id, _)| *id).zip(tags).collect(),
        prints: listed_as
            .iter()
            .filter_map(|(id, print)| Some((print.as_ref()?.as_str().to_owned(), *id)))
            .collect(),
        budgets: budgets.clone(),
        book: book.clone(),
        run,
        projects: projects.clone(),
        holds: true,
    };
    let price = |model: &DialSetting| {
        let mut dials = world.policy.dials.iter();
        let dial = dials.find(|dial| dial.model == *model);
        dial.map_or(UNPRICED, |dial| dial.cost)
    };
    let pins = pins(&levels);
    let problems = [problem()];
    let (zone, router) = (Zone::utc(), Rules::new(world.policy.clone()));
    let answer_of = |budgets: &[Budget], holds: &dyn Fn(Place) -> bool| {
        let mut book = book.clone();
        book.held.retain(|(place, _)| holds(*place));
        let work = Work {
            runs: &[run],
            runs_whole: true,
            projects: &projects,
            accounts: &[],
            at: world.now,
        };
        let limits = Limits {
            pins: &pins,
            line: if drawn.unread {
                Line::Unread {
                    steps: &line,
                    problems: &problems,
                }
            } else {
                Line::Read(&line)
            },
            accounts: &accounts,
            budgets,
            zone: &zone,
            spending: &book,
            price: &price,
        };
        place(&router, &world.request, &world.state(), &work, &limits)
    };
    let answer = |budgets: &[Budget], holds: bool| answer_of(budgets, &|_| holds);
    // Whether the work is placed without the budget, or stands before it with no other beside it.
    let binds = |bound: &Bound, holds: bool| {
        let named = bound.standing.budget;
        let mut others = budgets.clone();
        others.retain(|one| *one != named);
        let left_out = |placed: &Placed| {
            let mut bounds = placed.left_out.iter().filter_map(LeftOut::bound);
            bounds.any(|bound| bound.standing.budget == named)
        };
        answer(&others, holds).is_ok()
            || answer(&[named], holds).map_or(true, |placed| left_out(&placed))
    };
    let got = answer(&budgets, true);
    let decided = got.as_ref().ok().map(|placed| placed.decision.clone());
    prop_assert_eq!(&decided, &asked.expected(), "{:?}", got);
    let worker = matches!(world.request.for_, For::Worker { .. });
    match &got {
        Ok(placed) => {
            let chosen = placed.decision.chosen();
            let id = asked.id(chosen.account.as_ref());
            let lists = if asked.unread {
                OfLists::Unread
            } else if chosen.account.is_none() && !asked.may(None) {
                OfLists::Unknown
            } else {
                OfLists::Asked
            };
            prop_assert_eq!(placed.lists, lists);
            prop_assert!(worker || placed.lists == OfLists::Asked);
            prop_assert_eq!(placed.hold, Money::from_micros(price(&chosen.model)).ok());
            // The budgets that lowered the tier: the one that does so by what is spent leaves less
            // unspent than the tier costs, and one that does so by what is held leaves less than
            // the tier costs that the spend leaves.
            let from = chosen.reason.downgraded_from;
            prop_assert_eq!(placed.lowered.is_empty(), from.is_none());
            let cost = |tier: Tier| {
                let dial = world.policy.dial(&chosen.harness, tier);
                dial.map_or(UNPRICED, |dial| dial.cost)
            };
            let weighed = if chosen.account.is_none() {
                before.as_ref().and_then(|before| asked.id(Some(before)))
            } else {
                id
            };
            let mut state = world.state();
            state.budget = asked.with_nothing_held().left(weighed).flatten();
            state.accounts = &[];
            state.warm = None;
            let spent = router.route(&world.request, &state).ok();
            let by_spend = spent.as_ref().map(|decision| decision.chosen());
            let by_spend = by_spend.map(|chosen| (chosen.tier, chosen.reason.downgraded_from));
            let mut expected = Vec::new();
            if let (Some((_, Some(from))), Some(from_now)) = (by_spend, from) {
                prop_assert_eq!(from, from_now);
                expected.push(if cost(from) == UNPRICED {
                    Cure::Price
                } else {
                    Cure::Cap
                });
            }
            if by_spend.is_some_and(|(tier, _)| tier != chosen.tier) {
                expected.push(Cure::Wait);
            }
            let cures: Vec<Cure> = placed.lowered.iter().map(|bound| bound.cure).collect();
            prop_assert_eq!(cures, expected, "{:?}", placed);
            for bound in &placed.lowered {
                prop_assert_eq!(&bound.pin, &None);
                let (tier, left) = match (bound.cure, by_spend) {
                    (Cure::Wait, Some((tier, _))) => (tier, bound.standing.left()),
                    _ => (from.unwrap_or(chosen.tier), bound.standing.unspent()),
                };
                prop_assert!(cost(tier) > left, "{:?} leaves the tier", bound);
            }
            // Each account of the order that would have taken the work before this one, were
            // there no list, no budget and no end of its window, was left out.
            if chosen.reason.account == Some(AccountSource::Priority {}) {
                let lost = asked.lost_to_its_window();
                let free = Asked {
                    budgets: Vec::new(),
                    ..asked.clone()
                };
                for one in world
                    .accounts
                    .iter()
                    .take_while(|one| Some(one.account) != id)
                {
                    let ids: Vec<_> = placed
                        .left_out
                        .iter()
                        .map(|left| free.id(left.account.as_ref()))
                        .collect();
                    let mut fresh = one.clone();
                    fresh.headroom = some_left();
                    prop_assert!(
                        ids.contains(&Some(one.account))
                            || free
                                .takes(core::slice::from_ref(&fresh), false, None)
                                .is_none(),
                        "{:?} was left out in silence",
                        one.account
                    );
                }
                let of_window = |left: &&LeftOut| matches!(left.why, Why::UsedUp { .. });
                prop_assert!(
                    lost.is_none()
                        || placed
                            .left_out
                            .iter()
                            .filter(of_window)
                            .any(|left| free.id(left.account.as_ref()) == lost),
                    "{:?} was left in silence: {:?}",
                    lost,
                    placed.left_out
                );
                for left in &placed.left_out {
                    let of = free.id(left.account.as_ref());
                    prop_assert!(of.is_none() || of != id, "it was taken");
                    match &left.why {
                        Why::NotAllowed => prop_assert!(!free.may(of)),
                        Why::UsedUp { resets } => {
                            let one = world.accounts.iter().find(|one| Some(one.account) == of);
                            let headroom = one.map(|one| one.headroom);
                            prop_assert!(free.may(of));
                            prop_assert!(headroom.is_some_and(|one| !one.left_at(world.now)));
                            let known = match headroom {
                                Some(Headroom::UsedUp { until }) => Some(until),
                                _ => None,
                            };
                            prop_assert_eq!(*resets, known);
                        }
                        Why::Budget(bound) => prop_assert_eq!(
                            Some(bound.standing.budget.place),
                            of.map(Place::Account)
                        ),
                    }
                }
            }
        }
        // It would be placed were nothing held, and the budget that it names holds something that
        // binds: without that hold the work is placed, or with that hold alone it is not.
        Err(Refused::Held { bound, since, .. }) => {
            prop_assert!(asked.with_nothing_held().expected().is_some(), "{:?}", got);
            prop_assert_eq!(bound.cure, Cure::Wait);
            prop_assert!(!bound.standing.reached());
            let held = bound.standing.held;
            prop_assert_eq!(held.map(|held| held.since), Some(*since));
            prop_assert!(held.is_some_and(|held| held.money > Money::ZERO));
            let place = bound.standing.budget.place;
            let without = answer_of(&budgets, &|one| one != place);
            let alone = answer_of(&budgets, &|one| one == place);
            let binds = without.is_ok() || alone.is_err();
            prop_assert!(binds, "{:?} does not bind", got);
        }
        // The budget that is named binds. With each that refuses it out of the way in turn the work is
        // placed, unless the router said what else stands in the way. What is held changes nothing
        // of it.
        Err(Refused::Budget {
            bound, left_out, ..
        }) => {
            // What is held of each budget that it names is said.
            let bounds = left_out.iter().filter_map(LeftOut::bound);
            for one in core::iter::once(&**bound).chain(bounds) {
                let place = one.standing.budget.place;
                prop_assert_eq!(one.standing.held, book.held(place, world.now));
            }
            prop_assert_eq!(read(&got), read(&answer(&budgets, false)));
            prop_assert!(binds(bound, false), "{:?} does not bind", got);
            // A higher cap is the cure where the highest lets the work through: at its whole tier
            // where the budget lowered it, which lost the cache, and else at any.
            let highest = asked.routes(&[], false, Some(UNPRICED - 1));
            let whole = |one: &Decision| one.chosen().reason.downgraded_from.is_none();
            let left = bound.standing.unspent();
            let lowered = left > 0 && asked.routes(&[], false, Some(left)).is_some();
            let cap_helps = highest.is_some_and(|one| !lowered || whole(&one));
            prop_assert_eq!(bound.cure == Cure::Cap, cap_helps);
            let (mut now, mut said) = (answer(&budgets, false), false);
            while let Err(Refused::Budget { bound, router, .. }) = &now {
                let refused = bound.standing.budget;
                let before = budgets.len();
                said |= router.is_some();
                budgets.retain(|one| *one != refused);
                prop_assert!(
                    budgets.len() < before,
                    "{:?} is no budget of these",
                    refused
                );
                now = answer(&budgets, false);
            }
            prop_assert!(said || now.is_ok(), "{:?} and then {:?}", got, now);
        }
        Err(Refused::Unread { problems }) => {
            prop_assert!(asked.unread && !worker);
            prop_assert_eq!(problems, &vec![problem()]);
        }
        // With no budget it is refused all the same.
        Err(refused) => {
            let free = answer(&[], true);
            prop_assert!(free.is_err(), "{:?} is no budget's: {:?}", refused, free);
        }
    }
    Ok(read(&got))
}

/// A world near its limits: one harness and one node that take every request, up to three accounts,
/// tiers at 25, 15 and 5, and a session before that ran on one of them, on one that no list holds,
/// or on one that nobody knows.
fn near() -> impl Strategy<Value = draw::World> {
    let tiers = [Tier::Deep, Tier::Standard, Tier::Fast];
    let tier = || proptest::sample::select(tiers.to_vec());
    let headroom = prop_oneof![
        4 => Just(some_left()),
        1 => (1_i64..=3).prop_map(|hours| Headroom::UsedUp { until: after(hours * HOUR) }),
    ];
    let before = prop_oneof![
        6 => proptest::sample::select(vec![1_u8, 2, 3, 9]).prop_map(seeded),
        1 => Just(Some(AccountRef::Fingerprint { fingerprint: fingerprint("3f9a0c12b7e4d561") })),
        1 => Just(None),
    ];
    (
        prop_oneof![3 => Just(0_u8), 1 => Just(1), 5 => Just(2)],
        (tier(), tier(), proptest::bool::weighted(0.6)),
        proptest::bool::weighted(0.1),
        prop_oneof![
            1 => Just(Vec::new()),
            9 => proptest::sample::subsequence(vec![1_u8, 2, 3], 1..=3).prop_shuffle(),
        ],
        proptest::collection::vec(headroom, 3),
        before,
        proptest::bool::weighted(0.8),
    )
        .prop_map(
            |(for_, (tier, other, same), retry, order, headroom, before, warm)| {
                let mut desk = Desk::new();
                desk.policy.routes[0].tier = tier;
                desk.policy.routes[0].ladder = vec![other];
                let mut request = Request::new(
                    match for_ {
                        0 => For::Launch,
                        1 => For::Worker {
                            parent: AgentId::new(at(), [6; RANDOM_BYTES]),
                            placement: found(before),
                        },
                        _ => For::Rotation {
                            of: session(),
                            placement: ran(if same { tier } else { other }, before),
                        },
                    },
                    project(1),
                );
                request.workspaces.push(workspace());
                request.retry = retry.then(|| Retry {
                    failed: tier,
                    rule: rule(),
                    project: None,
                });
                let mut node = NodeState::new(node());
                node.harnesses.push(harness());
                node.workspaces.push(workspace());
                draw::World {
                    policy: desk.policy,
                    request,
                    harnesses: vec![Declaration::new(
                        harness(),
                        BTreeSet::from([AdapterLevel::Exec]),
                        IdScope::Node,
                    )],
                    accounts: order
                        .into_iter()
                        .zip(headroom)
                        .map(|(seed, headroom)| {
                            let mut state = AccountState::new(account_id(seed), headroom);
                            state.profiles.push((node.node, harness()));
                            state
                        })
                        .collect(),
                    nodes: vec![node],
                    warm: warm.then(|| Warm::new(session(), after(HOUR))),
                    now: at(),
                    budget: None,
                }
            },
        )
}

proptest! {
    #![proptest_config(config())]

    /// A placement is the one that the first account that takes the work gives, so it breaks no pin,
    /// no allow list, no seal and no budget, and nothing is refused that an account would take. What
    /// is said beside it is true of the case.
    #[test]
    fn the_work_goes_to_the_first_account_that_takes_it_and_is_refused_where_none_does(
        world in draw::world(),
        drawn in drawn(false),
    ) {
        checked(world, &drawn)?;
    }

    /// The same where the limits decide most of the answers.
    #[test]
    fn the_work_goes_to_the_first_account_that_takes_it_where_the_limits_are_near(
        world in near(),
        drawn in drawn(true),
    ) {
        checked(world, &drawn)?;
    }
}

/// The worlds near their limits reach every kind of answer, so that the property above holds over
/// none that it misses.
#[test]
fn the_worlds_near_their_limits_reach_every_kind_of_answer() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;

    let mut runner = TestRunner::new(config());
    let worlds = (near(), drawn(true));
    let mut answers: Vec<(bool, String)> = Vec::new();
    for _ in 0..config().cases {
        let (world, drawn) = worlds
            .new_tree(&mut runner)
            .unwrap_or_else(|error| panic!("a world: {error}"))
            .current();
        let rotation = matches!(world.request.for_, For::Rotation { .. });
        let read = checked(world, &drawn).unwrap_or_else(|error| panic!("{error}"));
        answers.push((rotation, read));
    }
    let count = |of: &dyn Fn(bool, &str) -> bool| {
        let each = answers.iter();
        each.filter(|(rotation, read)| of(*rotation, read)).count()
    };
    let has = |text: &'static str| count(&move |_, read| read.contains(text));
    let placed =
        |text: &'static str| count(&move |_, read| read.contains(" at ") && read.contains(text));
    for (what, reached) in [
        ("a tier lowered", placed("lowered by")),
        ("a tier with no price lowered", placed("+price")),
        ("a pin refused", has("+pin")),
        ("a tier lowered by what is held", placed("+wait")),
        ("work that is asked for again", has("asked again")),
        (
            "an account left out for its budget",
            placed(": the budget of"),
        ),
        ("an account that is not allowed", placed(": not allowed")),
        ("an account that is used up", placed(": used up")),
        (
            "a rotation that left its account",
            count(&|rotation, read| rotation && read.contains(" at ") && read.contains("; not ")),
        ),
        (
            "a budget beside a reset",
            count(&|_, read| read.contains("by the budget") && read.contains("used up")),
        ),
        ("no account", has("no account")),
        ("a parent that is not allowed", has("the parent's")),
    ] {
        assert!(reached >= 3, "{what}: {reached} of {}", answers.len());
    }
}

#[test]
fn a_pin_is_one_of_the_installation_or_of_a_project_in_reach_and_no_plain_rule_is() {
    let file = |project: Option<ProjectId>, rules: &[(&str, bool)]| File {
        project,
        rules: rules
            .iter()
            .map(|(name, pin)| RuleDef {
                name: name
                    .parse()
                    .unwrap_or_else(|error| panic!("{name}: {error:?}")),
                pin: *pin,
                when: crate::contract::When::default(),
                tier: Tier::Deep,
                harness: None,
                ladder: Vec::new(),
            })
            .collect(),
        ..File::default()
    };
    let levels = Levels {
        installation: file(None, &[("home", true), ("loose", false)]),
        projects: vec![
            file(Some(project(1)), &[("near", true), ("home", false)]),
            file(Some(project(2)), &[("far", true)]),
        ],
        // The file that Hive ships pins nothing.
        shipped: file(None, &[("shipped", true)]),
    };
    let got: Vec<(String, Option<ProjectId>)> = pins(&levels)
        .into_iter()
        .map(|pin| (pin.rule.to_string(), pin.project))
        .collect();
    assert_eq!(
        got,
        [
            ("home".to_owned(), None),
            ("near".to_owned(), Some(project(1))),
            ("far".to_owned(), Some(project(2))),
        ]
    );
}
