use std::collections::BTreeSet;
use std::num::NonZeroU64;
use std::path::PathBuf;

use hive_adapter::{AdapterLevel, Declaration, IdScope};
use hive_core::account::{Account, AccountFields, AccountKind};
use hive_core::cost::Count;
use hive_core::event::budget::{BoundPlace, BudgetCure, BudgetPlace};
use hive_core::event::placement::Unweighed;
use hive_core::id::{AccountId, NodeId, ProjectId, RANDOM_BYTES, RunId, WorkspaceId};
use hive_core::name::{HarnessName, RuleName};
use hive_core::placement::PlacementFields;
use hive_registry::file::{Memory, Root};
use hive_registry::kinds::every;
use hive_registry::kinds::project::AccountSelector;
use hive_registry::problem::{Code, hidden};
use hive_registry::registry::{Origin, load};
use hive_router::budget::{Budget, Held, Spending, Spent, Unpriced};
use hive_router::contract::{AccountState, Dial, For, Headroom, NodeState, Policy, Route, Share};
use hive_router::enforce::Pin;
use hive_router::enforce::files::{OfFile, limited, steps};
use hive_router::tiers::UNPRICED;
use hive_store::projections::cost::day::{Day, Zone};

use super::*;
use crate::daemon::placing::lost::Told;

const NOW: i64 = 1_797_895_800_000;
const FILE: &str = "acme/.hive/project.toml";

fn at() -> Timestamp {
    Timestamp::from_unix_millis(NOW).unwrap_or_else(|error| panic!("a time: {error}"))
}

fn project() -> ProjectId {
    ProjectId::new(at(), [1; RANDOM_BYTES])
}

fn person() -> PersonId {
    PersonId::new(at(), [7; RANDOM_BYTES])
}

fn run() -> RunId {
    RunId::new(at(), [5; RANDOM_BYTES])
}

/// The first and the second account of the person's order.
fn accounts() -> [AccountId; 2] {
    [8, 9].map(|seed| AccountId::new(at(), [seed; RANDOM_BYTES]))
}

/// A name of a kind.
fn of<T: std::str::FromStr<Err: std::fmt::Debug>>(name: &str) -> T {
    name.parse()
        .unwrap_or_else(|error| panic!("{name}: {error:?}"))
}

fn setting(text: &str) -> DialSetting {
    DialSetting::try_from(text.to_owned()).unwrap_or_else(|error| panic!("{text}: {error:?}"))
}

fn dollars(amount: u64) -> Money {
    Money::from_micros(amount * 1_000_000).expect("an amount of a test")
}

/// What each place has spent, and what each holds, in dollars.
struct Of {
    spent: u64,
    held: u64,
    /// The account whose day has spent it alone, or `None` where every place has.
    alone: Option<AccountId>,
    /// What the day of each other account has spent then.
    others: u64,
    /// How many requests of the project's day and of the run have no cost, what they are estimated at in dollars,
    /// and the model by whose price, where there are some.
    open: Option<(u64, u64, Option<&'static str>)>,
}

impl Of {
    fn spent(&self) -> Spent {
        of_dollars(self.spent)
    }

    /// The same with the requests that have no cost.
    fn with_the_open(&self) -> Spent {
        let (unpriced, estimate, _) = self.open.unwrap_or_default();
        Spent {
            unpriced: Count::new(unpriced).unwrap_or_else(|error| panic!("{error:?}")),
            estimate: dollars(estimate),
            ..self.spent()
        }
    }
}

fn of_dollars(amount: u64) -> Spent {
    Spent {
        money: dollars(amount),
        ..Spent::NONE
    }
}

impl Spending for Of {
    fn run(&self, _: RunId) -> Spent {
        self.with_the_open()
    }

    fn project(&self, _: ProjectId, _: Day) -> Spent {
        self.with_the_open()
    }

    fn account(&self, account: AccountId, _: Day) -> Spent {
        let is_of = self.alone.is_none_or(|alone| alone == account);
        of_dollars(if is_of { self.spent } else { self.others })
    }

    fn held(&self, _: Place, since: Timestamp) -> Option<Held> {
        let money = dollars(self.held);
        (self.held > 0).then_some(Held { money, since })
    }

    fn unpriced(&self, _: Place, _: Option<Day>) -> Vec<Unpriced> {
        let open = self.open.map(|(_, _, by)| Unpriced {
            model: Some(setting("claude-next-1")),
            by: by.map(setting),
        });
        open.into_iter().collect()
    }
}

/// A launch in a project whose one route puts it on `deep` at 9 dollars; `standard` costs 3 and `fast` 1.
struct Desk {
    level: Level,
    pinned: bool,
    /// The tier that the person names.
    named: Option<Tier>,
    opens: bool,
    /// The budgets, each of 100 dollars.
    budgets: Vec<Place>,
    of: Of,
    /// The price of the model of `deep`, in micro-dollars, or [`UNPRICED`].
    deep: u64,
    /// How many accounts of the person have a profile, and whether the first of them is used up.
    listed: usize,
    used_up: bool,
    /// Which account the person's own profile holds, by its place in the order.
    own: Option<usize>,
    /// The tag that the list of the project lets through. The second account has the tag `work`.
    allowed: Option<&'static str>,
    problems: Vec<Problem>,
    waits: Option<Why>,
    /// Whether a node has the folder of the session.
    folder: bool,
    /// Whether each run above the one of the launch is known.
    is_whole: bool,
    /// The projects of the runs above of which no file was read.
    uncapped: Vec<Uncapped>,
}

impl Desk {
    fn new(level: Level) -> Self {
        Self {
            level,
            pinned: false,
            named: None,
            opens: true,
            budgets: Vec::new(),
            of: Of {
                spent: 0,
                held: 0,
                alone: None,
                others: 0,
                open: None,
            },
            deep: 9_000_000,
            listed: 0,
            used_up: false,
            own: None,
            allowed: None,
            problems: Vec::new(),
            waits: None,
            folder: true,
            is_whole: true,
            uncapped: Vec::new(),
        }
    }

    /// The desk with a budget of 100 dollars for the project's day, of which so much is spent and held.
    fn budget(level: Level, spent: u64, held: u64) -> Self {
        Self {
            budgets: vec![Place::Project(project())],
            of: Of {
                spent,
                held,
                alone: None,
                others: 0,
                open: None,
            },
            ..Self::new(level)
        }
    }

    fn outcome(&self) -> Result<Launch, NoLaunch> {
        let harness: HarnessName = of("claude-code");
        let price = |model: &DialSetting| match model.as_str() {
            "claude-opus-5-5" => self.deep,
            "claude-sonnet-5-5" => 3_000_000,
            _ => 1_000_000,
        };
        let dial = |(tier, model): (Tier, &str)| {
            let model = setting(model);
            let cost = price(&model);
            Dial::new(harness.clone(), tier, model, Some(setting("high")), cost)
        };
        let dials = [
            (Tier::Deep, "claude-opus-5-5"),
            (Tier::Standard, "claude-sonnet-5-5"),
            (Tier::Fast, "claude-haiku-5-5"),
        ];
        let mut policy = Policy::new(Tier::Standard, dials.map(dial).to_vec());
        policy.harness = Some(harness.clone());
        let rule: RuleName = of("reviewers");
        policy.routes = vec![Route::new(rule.clone(), None, Tier::Deep)];
        let rules = Rules::new(policy);
        let workspace = WorkspaceId::new(at(), [4; RANDOM_BYTES]);
        let mut node = NodeState::new(NodeId::new(at(), [3; RANDOM_BYTES]));
        node.harnesses = vec![harness.clone()];
        node.workspaces = Vec::from_iter(self.folder.then_some(workspace));
        let order = |(n, id): (usize, AccountId)| {
            let left = if self.used_up && n == 0 { 0 } else { 50 };
            let share = Share::new(left).unwrap_or_else(|| panic!("a share"));
            let mut one = AccountState::new(id, Headroom::Left(share));
            one.profiles = vec![(node.node, harness.clone())];
            one
        };
        let order: Vec<_> = (accounts().into_iter().enumerate().take(self.listed))
            .map(order)
            .collect();
        let listed = [(accounts()[0], "home"), (accounts()[1], "work")].map(|(id, name)| {
            Account::new(AccountFields {
                id,
                name: of(name),
                provider: of("anthropic"),
                kind: AccountKind::Api,
                fingerprint: None,
                tags: vec![of(name)],
            })
            .unwrap_or_else(|error| panic!("an account: {error:?}"))
        });
        let mut request = Request::new(For::Launch, project());
        request.run = Some(run());
        request.workspaces = vec![workspace];
        let cap = |place| Budget {
            place,
            cap: dollars(100),
        };
        let budgets: Vec<Budget> = self.budgets.iter().copied().map(cap).collect();
        let of_day = self.budgets.contains(&Place::Project(project()));
        let files = [Limited {
            project: project(),
            files: vec![OfFile {
                file: FILE.to_owned(),
                sealed: false,
                accounts: self.allowed.map(|tag| vec![AccountSelector::Tag(of(tag))]),
                per_run: None,
                per_day: of_day.then(|| dollars(100)),
            }],
            lists: true,
        }];
        let steps = steps(&files);
        let line = if self.problems.is_empty() {
            Line::Read(&steps)
        } else {
            Line::Unread {
                steps: &steps,
                problems: &self.problems,
            }
        };
        let pins = Vec::from_iter(self.pinned.then_some(Pin {
            rule,
            project: None,
        }));
        outcome(&Known {
            level: self.level,
            request: &request,
            opens: self.opens,
            gives: None,
            named: self.named.map(|tier| (tier, person())),
            router: self.waits.as_ref().map_or(Ok(&rules), Err),
            state: &State::new(
                at(),
                &[Declaration::new(
                    harness.clone(),
                    BTreeSet::from([AdapterLevel::Exec]),
                    IdScope::Node,
                )],
                &order,
                &[node],
            ),
            work: &Work {
                runs: &[run()],
                runs_whole: self.is_whole,
                projects: &[project()],
                accounts: &[],
                at: at(),
            },
            limits: &Limits {
                pins: &pins,
                line,
                accounts: &listed,
                budgets: &budgets,
                zone: &Zone::named("UTC").unwrap_or_else(|error| panic!("{error:?}")),
                spending: &self.of,
                price: &price,
            },
            files: &files,
            uncapped: &self.uncapped,
            own: &|account| {
                let own = self.own.map(|n| accounts()[n]);
                own.is_some_and(|own| *account == AccountRef::Listed { account: own })
            },
            price_by: &|_| None,
        })
    }

    fn launched(&self) -> Launch {
        self.outcome().unwrap_or_else(|no| panic!("{}", no.words))
    }

    fn refused(&self) -> NoLaunch {
        let Err(no) = self.outcome() else {
            panic!("the session is launched");
        };
        no
    }
}

/// The tier and the account of a placement.
fn chosen(launch: &Launch) -> (Tier, Option<AccountRef>) {
    let PlacementFields::Chosen { tier, account, .. } = &*launch.placement else {
        panic!("the router chose nothing: {:?}", launch.placement);
    };
    (*tier, account.clone())
}

const LEVELS: [Level; 3] = [Level::Shadow, Level::Advise, Level::Enforce];

#[test]
fn a_launch_gets_the_tier_of_its_route_and_is_recorded_at_the_level_that_the_person_set() {
    for level in LEVELS {
        let launch = Desk::new(level).launched();
        assert_eq!(chosen(&launch), (Tier::Deep, None), "{level:?}");
        // The pass over the sessions decides one in shadow, as it does each that Hive sees.
        let recorded = launch.decided.map(|one| (one.level, one.placement.tier));
        let is_written = level != Level::Shadow;
        assert_eq!(recorded, is_written.then_some((level, Tier::Deep)));
        assert_eq!(launch.hold, is_written.then(|| dollars(9)), "{level:?}");
        assert_eq!(launch.reached, []);
    }
}

#[test]
fn a_reached_budget_refuses_a_launch_and_says_which_what_was_spent_and_what_helps() {
    for level in [Level::Advise, Level::Enforce] {
        let no = Desk::budget(level, 120, 0).refused();
        assert_eq!(
            no.words,
            "Hive launches nothing here: the budget of the project's day leaves too little for it, $120.00 of $100.00 spent. You can change the budget, or the work waits for the next day. The budget stands in acme/.hive/project.toml."
        );
        let refusal = no.record.unwrap_or_else(|| panic!("no record"));
        assert_eq!(
            (refusal.work, refusal.tier),
            (BudgetWork::Launch, Tier::Deep)
        );
        let place = refusal.reached.map(|one| one.budget);
        assert_eq!(place, Some(BudgetPlace::Project { project: project() }));
        assert_eq!(no.since, None);
    }
}

/// What requests of unknown cost are estimated at counts as spent, at either level.
#[test]
fn a_budget_that_is_reached_with_its_estimate_refuses_a_launch() {
    for level in [Level::Advise, Level::Enforce] {
        let desk = Desk {
            of: Of {
                open: Some((2, 50, Some("claude-opus-5-5"))),
                ..Desk::budget(level, 60, 0).of
            },
            ..Desk::budget(level, 60, 0)
        };
        let no = desk.refused();
        let says = "an estimated $50.00";
        assert!(no.words.contains(says), "{level:?}: {}", no.words);
        let is_reached = no.record.is_some_and(|record| record.reached.is_some());
        assert!(is_reached, "{level:?}");
    }
}

/// In shadow nothing would hold the session to its budget, so none starts that has one, whatever is left of it.
#[test]
fn in_shadow_a_launch_that_a_budget_holds_is_refused_with_what_to_write() {
    let no = Desk::budget(Level::Shadow, 0, 0).refused();
    assert_eq!(
        no.words,
        "Hive launches nothing here: the budget of the project's day holds this session, and nothing would keep it to it. The router of this home works in shadow, where no budget is asked, neither before a launch nor before a worker. You can write a line [router] and right below it a line level = \"advise\" into the file rules.toml in the home of Hive, or change the level that it names there, and launch this again. At that level a budget lowers the tier of a launch where a lower one fits, one that is reached refuses the start, and the session gets what is left as its cap. Or you take away what holds it. That stands in acme/.hive/project.toml."
    );
    assert_eq!((no.record, no.since), (None, None));
    let of_run = Desk {
        budgets: vec![Place::Run(run()), Place::Project(project())],
        ..Desk::budget(Level::Shadow, 120, 0)
    };
    let no = of_run.refused();
    let both = "the budget of the run and the budget of the project's day hold this session, and nothing would keep it to them.";
    assert!(no.words.contains(both), "{}", no.words);
    assert_eq!(no.record, None, "no budget refused it");
}

#[test]
fn what_a_session_may_spend_is_what_the_tightest_of_its_budgets_leaves() {
    let left = |desk: &Desk| desk.launched().left;
    for level in LEVELS {
        assert_eq!(left(&Desk::new(level)), Left::Unheld, "{level:?}");
    }
    for level in [Level::Advise, Level::Enforce] {
        // What others hold is taken off, and what the launch itself holds is not.
        let of_day = left(&Desk::budget(level, 60, 10));
        assert_eq!(of_day, Left::Within(dollars(30)), "{level:?}");
        let two = Desk {
            listed: 1,
            own: Some(0),
            budgets: vec![Place::Project(project()), Place::Account(accounts()[0])],
            of: Of {
                spent: 20,
                held: 0,
                alone: Some(accounts()[1]),
                others: 70,
                open: None,
            },
            ..Desk::new(level)
        };
        assert_eq!(left(&two), Left::Within(dollars(30)), "{level:?}");
        // What nobody knows is no amount.
        let open = |unpriced, estimate, by| Desk {
            of: Of {
                open: Some((unpriced, estimate, by)),
                ..Desk::budget(level, 60, 0).of
            },
            ..Desk::budget(level, 60, 0)
        };
        let by = Some("claude-opus-5-5");
        assert_eq!(left(&open(2, 5, by)), Left::Within(dollars(35)));
        // Whoever reads that has to know which budget it is and what to do.
        let of_run = |desk: Desk| Desk {
            budgets: vec![Place::Run(run())],
            opens: false,
            ..desk
        };
        for (desk, words) in [
            (
                open(2, 0, by),
                "Requests stand in the budget of the project's day whose cost nobody knows or can estimate. You can take that budget away, or launch this again the next day. The budget stands in acme/.hive/project.toml.",
            ),
            (
                open(2, 5, None),
                "Requests stand in the budget of the project's day whose cost nobody knows or can estimate. You can give claude-next-1 a price, or take that budget away, or launch this again the next day. The budget stands in acme/.hive/project.toml.",
            ),
            (
                of_run(open(2, 0, by)),
                "Requests stand in the budget of the run whose cost nobody knows or can estimate. You can take that budget away, or launch this into a run of its own.",
            ),
        ] {
            assert_eq!(left(&desk), Left::Unknown(words.to_owned()), "{level:?}");
        }
    }
    // At `advise` a model starts that has no price.
    let unpriced = Desk {
        deep: UNPRICED,
        pinned: true,
        ..Desk::budget(Level::Advise, 0, 0)
    };
    let words = "The model claude-opus-5-5 of this session has no price, so nobody knows what it spends of its budget. You can give that model a price, or name another tier for this launch.";
    assert_eq!(left(&unpriced), Left::Unknown(words.to_owned()));
}

/// A session that could spend nothing does not start, so nobody is handed a cap of nothing.
#[test]
fn a_launch_waits_at_either_level_where_the_rest_of_its_budget_is_held_for_other_work() {
    let costs_nothing = Desk {
        deep: 0,
        ..Desk::budget(Level::Enforce, 60, 40)
    };
    let of_no_price = Desk {
        deep: UNPRICED,
        pinned: true,
        ..Desk::budget(Level::Advise, 60, 45)
    };
    for desk in [
        Desk::budget(Level::Advise, 60, 40),
        of_no_price,
        costs_nothing,
    ] {
        let no = desk.refused();
        assert_eq!(
            no.words,
            "Hive launches nothing here yet: the budget of the project's day has nothing left for this session, $60.00 of $100.00 spent, and the rest is held for other work. The oldest of what is held was taken less than a minute ago, and none of it counts for longer than 10 minutes. That money is free again as that work spends it or ends, so you can launch this again in a while, or change the budget."
        );
        assert_eq!((no.record, no.since), (None, Some(at())));
    }
    // One dollar is left: too little for any tier that the pin lets through, and more than nothing.
    let of_a_dollar = Desk {
        pinned: true,
        ..Desk::budget(Level::Advise, 60, 39)
    };
    assert_eq!(of_a_dollar.launched().left, Left::Within(dollars(1)));
}

#[test]
fn a_budget_lowers_the_tier_of_a_launch_and_refuses_it_where_none_fits_at_enforce_alone() {
    let lowered = |level| Desk::budget(level, 95, 0).launched();
    for level in [Level::Advise, Level::Enforce] {
        let launch = lowered(level);
        assert_eq!(chosen(&launch).0, Tier::Standard);
        assert_eq!(launch.hold, Some(dollars(3)));
        let limits = launch.decided.and_then(|one| one.limits);
        let bounds = limits.map(|one| one.lowered.len());
        assert_eq!(bounds, Some(1), "{level:?}");
    }

    // The pin holds the tier, so the budget refuses what is left too little for.
    let pinned = |level| Desk {
        pinned: true,
        ..Desk::budget(level, 95, 0)
    };
    let no = pinned(Level::Enforce).refused();
    assert!(
        no.words.contains("The pin reviewers holds the tier deep: you can change the pin or change the budget, or the work waits for the next day."),
        "{}",
        no.words
    );
    let cure = no.record.map(|one| (one.bound.cure, one.reached.is_some()));
    assert_eq!(cure, Some((BudgetCure::Cap, true)));
    let launch = pinned(Level::Advise).launched();
    assert_eq!(chosen(&launch).0, Tier::Deep);
    assert_eq!(launch.hold, Some(dollars(9)));
}

#[test]
fn a_tier_that_the_person_names_stands_above_the_routes_and_a_budget_lowers_it_as_theirs() {
    let named = |tier: Tier, desk: Desk| Desk {
        named: Some(tier),
        // Its route would hold the launch on another tier.
        pinned: true,
        ..desk
    };
    let source = |launch: &Launch| {
        let reason = launch.placement.reason();
        reason.map(|reason| reason.tier.clone())
    };
    for level in LEVELS {
        for tier in [Tier::Deep, Tier::Standard, Tier::Fast] {
            let launch = named(tier, Desk::new(level)).launched();
            assert_eq!(chosen(&launch).0, tier, "{level:?}");
            let person = person();
            assert_eq!(
                source(&launch),
                Some(TierSource::Person { person }),
                "{level:?}"
            );
        }
    }
    // Five dollars are left: enough for `standard` and not for `deep`.
    for level in [Level::Advise, Level::Enforce] {
        let launch = named(Tier::Deep, Desk::budget(level, 95, 0)).launched();
        assert_eq!(chosen(&launch).0, Tier::Standard, "{level:?}");
        let person = person();
        assert_eq!(
            source(&launch),
            Some(TierSource::Person { person }),
            "{level:?}"
        );
        let reason = launch.placement.reason().expect("a reason");
        assert_eq!(reason.downgraded_from, Some(Tier::Deep), "{level:?}");
    }
    let no = named(Tier::Fast, Desk::budget(Level::Advise, 100, 0)).refused();
    assert!(
        no.words.contains("$100.00 of $100.00 spent"),
        "{}",
        no.words
    );
    assert_eq!(no.record.map(|one| one.tier), Some(Tier::Fast));
}

#[test]
fn money_that_is_held_for_other_work_makes_a_launch_wait_at_enforce_and_nothing_is_recorded() {
    let no = Desk::budget(Level::Enforce, 50, 50).refused();
    assert_eq!(
        no.words,
        "Hive launches nothing here yet: the budget of the project's day holds $50.00 for work that has started and has not spent yet, and leaves too little for it, $50.00 of $100.00 spent. The oldest of what is held was taken less than a minute ago, and none of it counts for longer than 10 minutes. That money is free again as that work spends it or ends, so you can launch this again in a while, or change the budget."
    );
    assert_eq!((no.record, no.since), (None, Some(at())));
    // Eight dollars are left at `advise`: the pin holds the tier, which costs nine.
    let pinned = Desk {
        pinned: true,
        ..Desk::budget(Level::Advise, 50, 42)
    };
    assert_eq!(chosen(&pinned.launched()).0, Tier::Deep);
}

#[test]
fn a_model_with_no_price_is_let_through_no_budget_and_the_price_is_what_helps() {
    let desk = |level| Desk {
        deep: UNPRICED,
        pinned: true,
        ..Desk::budget(level, 0, 0)
    };
    let no = desk(Level::Enforce).refused();
    assert!(
        no.words
            .contains("you can change the pin or give that model a price."),
        "{}",
        no.words
    );
    let record = no.record.map(|one| (one.bound.cure, one.reached));
    assert_eq!(record, Some((BudgetCure::Price, None)));
    // Nobody knows then what is to be held.
    assert_eq!(desk(Level::Advise).launched().hold, None);
}

#[test]
fn the_budget_of_a_run_that_the_launch_would_have_opened_is_said_and_not_recorded() {
    let desk = |opens| Desk {
        opens,
        budgets: vec![Place::Run(run())],
        ..Desk::budget(Level::Enforce, 100, 0)
    };
    let no = desk(true).refused();
    assert!(
        no.words
            .contains("the budget of the run leaves too little for it"),
        "{}",
        no.words
    );
    assert_eq!(no.record, None);
    let place = desk(false)
        .refused()
        .record
        .map(|one| (one.bound.place, one.run));
    assert_eq!(place, Some((BoundPlace::Run { run: run() }, Some(run()))));
    // That of another place is recorded whether the launch opens its run or not.
    assert!(
        Desk::budget(Level::Enforce, 100, 0)
            .refused()
            .record
            .is_some()
    );
}

#[test]
fn a_launch_that_nobody_can_judge_is_refused_at_every_level_with_the_file_to_mend() {
    for level in LEVELS {
        let waits = Desk {
            waits: Some(Why::NeverLoaded {
                file: "acme/.hive/router.toml".to_owned(),
            }),
            ..Desk::budget(level, 120, 0)
        };
        let no = waits.refused();
        assert_eq!(
            no.words,
            "Hive launches nothing here yet: the router file acme/.hive/router.toml never loaded, so nobody knows which rule holds this work. Once that is mended you can launch it again."
        );
        assert_eq!(no.record, None);

        let of = |code, why| Problem::error(FILE, 1, 1, code, why);
        let unread = Desk {
            problems: vec![
                of(Code::Unreadable, "the file could not be read"),
                of(Code::DuplicateId, "its id is the one of another project"),
            ],
            ..Desk::budget(level, 120, 0)
        };
        assert_eq!(
            unread.refused(),
            no_words(
                "Hive launches nothing here yet: nobody knows which accounts and which budgets hold this work. The project file acme/.hive/project.toml is left out of the tree of the projects: its id is the one of another project. The project file acme/.hive/project.toml does not load: the file could not be read. Once that is mended you can launch it again."
            )
        );
    }
}

/// The checkout of the project files that the registry reads in these tests.
fn checkout() -> Root {
    Root::Repository(PathBuf::from("shop"))
}

/// The problems for which a launch in the checkout is refused where its project file is `text`, as the
/// daemon finds them.
fn problems_of(text: &str) -> Vec<Problem> {
    let memory = Memory::new();
    let file = PathBuf::from("shop").join(".hive").join("project.toml");
    memory.write(&file, text.as_bytes());
    let roots = [Root::Home(PathBuf::from("home")), checkout()];
    let snapshot = load(&every(), &roots, &memory);
    let own = Origin::Root(checkout());
    match limited(&snapshot, project(), Some(&own)) {
        Err(unread) => unread.problems,
        Ok(_) => panic!("the file loads: {text}"),
    }
}

/// The words of the refusal for these problems, at each level the same.
fn words_of(problems: &[Problem], waits: Option<&Why>) -> String {
    let words = LEVELS.map(|level| {
        let desk = Desk {
            problems: problems.to_vec(),
            waits: waits.cloned(),
            ..Desk::budget(level, 120, 0)
        };
        desk.refused().words
    });
    assert!(words.iter().all(|one| *one == words[0]), "{words:?}");
    words[0].clone()
}

const ID: &str = "id = \"019a3c00-0000-7000-8000-000000000001\"\nname = \"shop\"\n";

/// A person whose project file has a mistake reads which one and where, and not only that it is there.
#[test]
fn a_launch_that_a_file_which_does_not_load_stops_says_what_is_wrong_with_it() {
    let file = PathBuf::from("shop").join(".hive").join("project.toml");
    let file = file.display();
    let check = "`hive check`, run in the folder of the checkout that such a file lies in, shows every problem of it, with its line. Once that is mended you can launch it again.";
    let one = problems_of(&format!("{ID}[limits]\nbudget_per_day_usd = \"many\"\n"));
    let wrong = "expected an amount of US dollars, as 40, 0.3 or \"0.30\" (line 4)";
    let says = format!("The project file {file} does not load: {wrong}. {check}");
    let nobody = "Hive launches nothing here yet: nobody knows which accounts and which budgets hold this work.";
    assert_eq!(words_of(&one, None), format!("{nobody} {says}"));
    // So where the checkout declares its project in no other file, which is said first.
    let why = Why::Unknown {
        file: file.to_string(),
    };
    assert_eq!(
        words_of(&one, Some(&why)),
        format!(
            "Hive launches nothing here yet: {why}, so nobody knows which rule holds this work. {says}"
        )
    );
    // The first of several, with how many there are beside it.
    for (handles, more) in [
        (r#""x", "y""#, ", and it has 1 more problem."),
        (r#""x", "y", "z""#, ", and it has 2 more problems."),
    ] {
        let words = words_of(
            &problems_of(&format!("{ID}[limits]\nhandles = [{handles}]\n")),
            None,
        );
        assert!(
            words.contains(&format!(" (line 4){more} {check}")),
            "{words}"
        );
        assert_eq!(words.matches("does not load: ").count(), 1, "{words}");
    }
    let many = vec!["\"x\""; 150].join(", ");
    let words = words_of(
        &problems_of(&format!("{ID}[limits]\nhandles = [{many}]\n")),
        None,
    );
    assert!(words.contains("more than 99 more problems."), "{words}");
    // A tag that is written twice keeps the file from loading as well, whatever stands beside it.
    let twice = problems_of("id = \"x\"\nname = \"shop\"\ntags = [\"a\", \"a\", \"a\", \"a\"]\n");
    let words = words_of(&twice, None);
    assert!(
        words.contains(&format!(", and it has 3 more problems. {check}")),
        "{words}"
    );
    assert!(!words.contains("left out of the tree"), "{words}");
    let many = vec!["\"a\""; 152].join(", ");
    let words = words_of(&problems_of(&format!("{ID}tags = [{many}]\n")), None);
    let says =
        "each tag of `tags` is written once (line 3), and it has more than 99 more problems.";
    assert!(words.contains(says), "{words}");
}

/// The problems for which a launch of the project of [`ID`] in the checkout `own` is refused where each of `clones`
/// holds a project file of this text, as the daemon finds them.
fn of_clones(clones: &[(&str, &str)], own: &str) -> Vec<Problem> {
    let memory = Memory::new();
    let root = |name: &str| Root::Repository(PathBuf::from(name));
    let mut roots = vec![Root::Home(PathBuf::from("home"))];
    for (clone, text) in clones {
        let file = PathBuf::from(clone).join(".hive").join("project.toml");
        memory.write(&file, text.as_bytes());
        roots.push(root(clone));
    }
    let snapshot = load(&every(), &roots, &memory);
    let project = "019a3c00-0000-7000-8000-000000000001"
        .parse()
        .expect("an id");
    let unread = limited(&snapshot, project, Some(&Origin::Root(root(own))));
    unread.expect_err("nobody knows the limits").problems
}

/// `hive check` reads the home and one checkout. So a refusal does not send the person there for what two clones
/// disagree about, nor for a checkout that is not loaded yet, nor for a file that nobody may open.
#[test]
fn a_refusal_names_hive_check_only_where_it_shows_what_is_wrong() {
    let ends = "Once that is mended you can launch it again.";
    let own = format!("#\n{ID}");
    let renamed = own.replace("\"shop\"", "\"store\"");
    let clones = [("shop", own.as_str()), ("other", renamed.as_str())];
    let two = of_clones(&clones, "shop");
    let away = words_of(&of_clones(&clones, "away"), None);
    // Two projects at one path have the code of a tag that is written twice, and each of their files loads.
    let another = own.replace("000000000001", "000000000002");
    let one_path = of_clones(&[("shop", &own), ("other", &another)], "shop");
    assert!(
        one_path.iter().any(|one| one.code == Code::DuplicateName),
        "{one_path:?}"
    );
    // Each at the line that disagrees. A launch that waits says the same behind its reason.
    let mut disagree = Vec::new();
    for (problems, line) in [(two, 2), (one_path, 3)] {
        for waits in [None, Some(&Why::Disagree)] {
            let words = words_of(&problems, waits);
            let left_out = words.matches("is left out of the tree of the projects: ");
            assert_eq!(left_out.count(), problems.len(), "{words}");
            assert!(!words.contains("does not load"), "{words}");
            let says = format!(" (line {line}). {ends}");
            assert!(words.contains(&says), "{words}");
            disagree.push(words);
        }
    }
    assert!(
        away.contains(" is not loaded, so nobody knows what its project file says. "),
        "{away}"
    );
    let shut = "the file could not be read: permission denied";
    let shut = words_of(&[Problem::error(FILE, 1, 1, Code::Unreadable, shut)], None);
    for words in disagree.into_iter().chain([away, shut]) {
        assert!(!words.contains("hive check"), "{words}");
        assert!(words.ends_with(ends), "{words}");
    }
    // Where the checkout has a mistake as well, that command shows this one alone, and the words promise no more.
    let wrong = format!("{ID}[limits]\nbudget_per_day_usd = \"many\"\n");
    let beside = [("shop", wrong.as_str()), ("one", &own), ("two", &renamed)];
    let beside = of_clones(&beside, "shop");
    let check = " `hive check`, run in the folder of the checkout that such a file lies in, shows every problem of it, with its line.";
    for waits in [None, Some(&Why::Disagree)] {
        let words = words_of(&beside, waits);
        assert_eq!(words.matches("left out of the tree").count(), 1, "{words}");
        assert_eq!(words.matches("does not load: ").count(), 1, "{words}");
        assert!(
            words.ends_with(&format!(" (line 4).{check} {ends}")),
            "{words}"
        );
    }
}

/// A launch that waits since its checkout declares no project says what is wrong with the file, also where a tag that
/// is written twice is all of it.
#[test]
fn a_launch_that_waits_says_the_line_of_a_tag_that_is_written_twice() {
    let twice = problems_of(&format!("{ID}tags = [\"a\", \"a\"]\n"));
    let file = twice[0].file.clone();
    let why = Why::Unknown { file: file.clone() };
    assert_eq!(
        words_of(&twice, Some(&why)),
        format!(
            "Hive launches nothing here yet: {why}, so nobody knows which rule holds this work. The project file {file} is left out of the tree of the projects: each tag of `tags` is written once (line 3). Once that is mended you can launch it again."
        )
    );
}

/// Each place of a project file from which a message is made holds a text that nobody may read in a refusal.
#[test]
fn a_refusal_repeats_no_text_of_the_file_that_does_not_load() {
    const WRITTEN: &str = "sk-live-0123456789ABCDEFGHIJ";
    let texts = [
        "id = \"@\"\nname = \"shop\"\n",
        "name = \"@\"\n",
        "#\nparent = \"@\"\n",
        "#\nsealed = \"@\"\n",
        "#\ntags = [\"@\"]\n",
        "#\ntags = \"@\"\n",
        "#\n\"@\" = 1\n",
        "#\n[\"@\"]\n",
        "#\nsealed = @\n",
        "#\nsealed = \"@\n",
        "#\n\"@\" = 1\n\"@\" = 2\n",
        "#\n[tracker]\nkind = \"@\"\n",
        "#\n[tracker]\nkind = \"github\"\nrepo = \"@\"\n",
        "#\n[tracker]\nkind = \"github\"\nrepo = \"a/b\"\nsite = \"@\"\n",
        "#\n[tracker]\nkind = \"github\"\nrepo = \"a/b\"\n\"@\" = 1\n",
        "#\n[[workspace]]\nnode = \"@\"\npath = \"/x\"\n",
        "#\n[[workspace]]\npath = [\"@\"]\n",
        "#\n[defaults]\nswarm = \"@\"\n",
        "#\n[defaults]\nharness = \"@\"\n",
        "#\n[defaults]\ntiers = { reviewer = \"@\" }\n",
        "#\n[defaults]\ntiers = { \"@\" = \"deep\" }\n",
        "#\n[defaults]\nskills = [\"@\"]\n",
        "#\n[defaults]\nconnectors = [\"@\"]\n",
        "#\n[limits]\nbudget_per_run_usd = \"@\"\n",
        "#\n[limits]\nbudget_per_day_usd = \"@\"\n",
        "#\n[limits]\naccounts = [\"@\"]\n",
        "#\n[limits]\naccounts = [\"tag:@\"]\n",
        "#\n[limits]\nlandscapes = [\"@\"]\n",
        "#\n[limits]\nhandles = [\"@\"]\n",
        "#\n[limits]\nhandles = [\"vault:@\"]\n",
    ];
    for text in texts {
        let text = text.replace("#\n", ID).replace('@', WRITTEN);
        let words = words_of(&problems_of(&text), None);
        assert!(words.contains("project.toml does not load: "), "{words}");
        assert!(words.contains(" (line "), "{words}");
        for part in [WRITTEN, "sk-live", "0123456789", "ABCDEFGHIJ"] {
            assert!(!words.contains(part), "a refusal repeats its file: {words}");
        }
    }
}

/// The name of a folder may hold what moves the cursor of a terminal or turns a line around.
#[test]
fn a_refusal_shows_the_hidden_characters_of_a_file_name_and_says_what_a_folder_is() {
    let of = |file: &str, code, why: &str| Problem::error(file, 7, 2, code, why);
    let file = "a\u{1b}[2J\u{202e}\n/.hive/project.toml";
    let shown = "a\\u{1b}[2J\\u{202e}\\n/.hive/project.toml";
    for (code, of_it) in [
        (Code::WrongValue, format!("{shown} does not load: ")),
        (
            Code::DuplicateId,
            format!("{shown} is left out of the tree of the projects: "),
        ),
    ] {
        let words = words_of(&[of(file, code, "see b\u{7}")], None);
        assert!(words.contains(&of_it), "{words}");
        assert!(words.contains("see b\\u{7}"), "{words}");
        assert!(!words.chars().any(hidden), "{words:?}");
    }
    // A folder is no file that does not load, and neither it nor a file that was never opened has a line.
    let why = "the folder could not be listed, and its files are not read";
    let whole = Problem::warning("home/projects", 1, 1, Code::Unreadable, why);
    let words = words_of(&[whole], None);
    let says = format!(" The project files in home/projects are not known: {why}. Once that");
    assert!(words.contains(&says), "{words}");
    let (name, why) = (
        "home/projects/a\\b\u{7}",
        "no project is kept in a folder of this name",
    );
    let words = words_of(&[Problem::error(name, 1, 1, Code::UnknownFile, why)], None);
    let says = format!(
        " The project files in home/projects/a\\b\\u{{7}} are not known: {why}. `hive check`"
    );
    assert!(words.contains(&says), "{words}");
    // A warning of the same file keeps it from nothing, so the error is said.
    let warned = Problem::warning(FILE, 2, 1, Code::Elsewhere, "a warning");
    let words = words_of(&[warned, of(FILE, Code::WrongValue, "an error")], None);
    let says = format!("{FILE} does not load: an error (line 7), and it has 1 more problem.");
    assert!(words.contains(&says), "{words}");
}

/// A refusal of which the log says nothing.
fn no_words(words: &str) -> NoLaunch {
    NoLaunch::saying(words.to_owned())
}

#[test]
fn a_launch_that_the_router_places_nowhere_is_refused_at_every_level() {
    for level in LEVELS {
        let desk = Desk {
            folder: false,
            ..Desk::new(level)
        };
        assert_eq!(
            desk.refused(),
            no_words(
                "Hive launches nothing here: the router places this session nowhere, since no node has the workspace, the harness and the profile."
            )
        );
    }
}

#[test]
fn a_list_of_the_project_refuses_a_launch_while_no_account_is_known_or_none_is_allowed() {
    for level in LEVELS {
        let desk = |listed, allowed| Desk {
            listed,
            allowed: Some(allowed),
            own: Some(1),
            ..Desk::new(level)
        };
        let told = " You can change the accounts of the project. The accounts of the project stand in acme/.hive/project.toml.";
        assert_eq!(
            desk(0, "work").refused(),
            no_words(&format!(
                "Hive launches nothing here: the project may use some accounts alone, and Hive knows no account with a profile yet.{told}"
            ))
        );
        assert_eq!(
            desk(2, "other").refused(),
            no_words(&format!(
                "Hive launches nothing here: the project may use none of your accounts that have a profile.{told}"
            ))
        );
        let account = AccountRef::Listed {
            account: accounts()[1],
        };
        assert_eq!(chosen(&desk(2, "work").launched()).1, Some(account));
    }
}

#[test]
fn a_placement_on_an_account_without_a_profile_here_is_refused() {
    for level in LEVELS {
        let desk = |own| Desk {
            listed: 2,
            own,
            ..Desk::new(level)
        };
        let no = "Hive launches nothing here: the router places this session on the account home, and that one has no profile of the harness on this node. You can give it one in the accounts file, or change the accounts of the project, or their order.";
        // No account has a profile here, or the second one alone has.
        for own in [None, Some(1)] {
            assert_eq!(desk(own).refused(), no_words(no), "{level:?} {own:?}");
        }
        let account = AccountRef::Listed {
            account: accounts()[0],
        };
        assert_eq!(chosen(&desk(Some(0)).launched()).1, Some(account));
    }
}

#[test]
fn an_account_that_its_budget_leaves_out_is_said_and_its_reached_budget_goes_to_the_log() {
    let desk = |own, both: bool| Desk {
        listed: 2,
        own: Some(own),
        budgets: accounts().map(Place::Account).to_vec(),
        of: Of {
            spent: 100,
            held: 0,
            alone: (!both).then_some(accounts()[0]),
            others: 0,
            open: None,
        },
        ..Desk::new(Level::Enforce)
    };
    let launch = desk(1, false).launched();
    let [first, second] = accounts().map(|account| AccountRef::Listed { account });
    assert_eq!(chosen(&launch).1, Some(second));
    let reached: Vec<_> = (launch.reached.iter())
        .map(|one| one.budget.clone())
        .collect();
    assert_eq!(reached, [BudgetPlace::Account { account: first }]);
    // The caller reads which accounts their own budget left out, and until when.
    let by_budget = |all: &[AccountId]| -> Vec<ByBudget> {
        all.iter().map(|one| left_out(*one, true, true)).collect()
    };
    assert_eq!(launch.by_budget, by_budget(&accounts()[..1]));

    let no = desk(1, true).refused();
    assert_eq!(no.by_budget, by_budget(&accounts()));
    assert!(
        no.words.ends_with(" Left out: the account home, whose budget leaves too little for this work; the account work, whose budget leaves too little for this work."),
        "{}",
        no.words
    );
    assert_eq!(no.record.map(|one| one.left_out.len()), Some(2));
}

#[test]
fn at_advise_a_reached_budget_passes_its_account_over_where_the_next_has_too_little() {
    let desk = |level, alone, others| Desk {
        listed: 2,
        own: Some(1),
        pinned: true,
        budgets: accounts().map(Place::Account).to_vec(),
        of: Of {
            spent: 100,
            // The second account would have enough left for the tier of the pin, were nothing held.
            held: 5,
            alone,
            others,
            open: None,
        },
        ..Desk::new(level)
    };
    let [first, second] = accounts().map(|account| AccountRef::Listed { account });
    let launch = desk(Level::Advise, Some(accounts()[0]), 90).launched();
    assert_eq!(chosen(&launch), (Tier::Deep, Some(second)));
    let reached = launch.reached.iter().map(|one| one.budget.clone());
    let reached: Vec<_> = reached.collect();
    let account = first.clone();
    assert_eq!(reached, [BudgetPlace::Account { account }]);
    // At enforce it waits, and where both are reached it is refused at either level.
    assert!(
        desk(Level::Enforce, Some(accounts()[0]), 90)
            .refused()
            .since
            .is_some()
    );
    // The day of the project leaves too little and is not reached, and the only account's is: it refuses.
    let mut only = desk(Level::Advise, Some(accounts()[1]), 120);
    only.budgets = vec![Place::Project(project()), Place::Account(accounts()[0])];
    (only.listed, only.own, only.of.spent) = (1, Some(0), 99);
    let place = only.refused().record.map(|one| one.bound.place);
    let account = BoundPlace::Account { account: first };
    assert_eq!(place, Some(account));
    // The budget that refuses counts too, and so does one whose money is held for other work.
    let named =
        |no: NoLaunch| -> Vec<AccountId> { no.by_budget.iter().map(|one| one.account).collect() };
    assert_eq!(named(only.refused()), accounts()[..1]);
    assert_eq!(
        named(desk(Level::Enforce, Some(accounts()[0]), 90).refused()),
        accounts()
    );
    for level in [Level::Advise, Level::Enforce] {
        let no = desk(level, None, 0).refused();
        assert!(
            no.record.is_some_and(|one| one.reached.is_some()),
            "{level:?}"
        );
    }
}

#[test]
fn an_account_that_is_used_up_is_said_with_the_refusal() {
    let desk = Desk {
        listed: 1,
        used_up: true,
        own: Some(0),
        ..Desk::new(Level::Enforce)
    };
    assert!(
        desk.refused()
            .words
            .ends_with(" Left out: the account home, which takes no work now."),
        "{}",
        desk.refused().words
    );
}

/// An account that its own budget leaves out, until the end of its day where `for_the_day` says so.
fn left_out(account: AccountId, for_the_day: bool, reached: bool) -> ByBudget {
    let end = Zone::utc().span(Zone::utc().day(at())).1;
    ByBudget {
        account,
        until: for_the_day.then_some(end),
        reached,
    }
}

/// A launch and its refusal name each account of the list that its own budget leaves out, wherever the walk along the list
/// ended, and until when that is so where the next day helps.
#[test]
fn each_account_that_its_own_budget_leaves_out_is_named_whether_the_launch_came_to_it_or_not() {
    let [first, second] = accounts();
    let of = |spent, held, alone, others| Of {
        spent,
        held,
        alone,
        others,
        open: None,
    };
    let desk = |level, of: Of| Desk {
        listed: 2,
        own: Some(0),
        pinned: true,
        budgets: accounts().map(Place::Account).to_vec(),
        of,
        ..Desk::new(level)
    };
    let named = |desk: &Desk| match desk.outcome() {
        Ok(launch) => launch.by_budget,
        Err(no) => no.by_budget,
    };
    for level in [Level::Advise, Level::Enforce] {
        // The second one stands behind the account of the placement.
        let behind = desk(level, of(100, 0, Some(second), 0));
        let account = AccountRef::Listed { account: first };
        assert_eq!(chosen(&behind.launched()).1, Some(account), "{level:?}");
        assert_eq!(named(&behind), [left_out(second, true, true)]);
        // The first one takes no work by the rules of the person either.
        let skipped = Desk {
            used_up: true,
            own: Some(1),
            ..desk(level, of(100, 0, Some(first), 0))
        };
        assert_eq!(named(&skipped), [left_out(first, true, true)], "{level:?}");
        // Too little is left, and the budget is not reached.
        let short = desk(level, of(95, 0, Some(first), 0));
        assert_eq!(named(&short), [left_out(first, true, false)], "{level:?}");
        // The next day does not help where the money is held for other work, or where the model has no price.
        let held = desk(level, of(0, 95, None, 0));
        let both = [first, second].map(|one| left_out(one, false, false));
        assert_eq!(named(&held), both, "{level:?}");
        let unpriced = Desk {
            deep: UNPRICED,
            ..desk(level, of(0, 0, None, 0))
        };
        assert_eq!(named(&unpriced), both, "{level:?}");
        // One that the project may not use takes no work whatever its budget says, and a budget of the project is not
        // one of an account.
        let other = Desk {
            allowed: Some("work"),
            own: Some(1),
            ..desk(level, of(100, 0, None, 0))
        };
        assert_eq!(named(&other), [left_out(second, true, true)], "{level:?}");
        let mut of_project = desk(level, of(100, 0, None, 0));
        of_project.budgets = vec![Place::Project(project())];
        assert_eq!(named(&of_project), [], "{level:?}");
    }
    assert_eq!(named(&desk(Level::Shadow, of(100, 0, None, 0))), []);

    // What refuses the launch after the router placed it names them too: money that is all held, and a run above that
    // nobody knows.
    let all_held = Desk {
        own: Some(1),
        ..desk(Level::Advise, of(100, 100, Some(first), 10))
    };
    let no = all_held.refused();
    assert!(no.since.is_some(), "{}", no.words);
    let both = [left_out(first, true, true), left_out(second, false, false)];
    assert_eq!(no.by_budget, both);
    let mut unknown = desk(Level::Enforce, of(100, 0, Some(first), 0));
    let another = RunId::new(at(), [9; RANDOM_BYTES]);
    (unknown.own, unknown.is_whole) = (Some(1), false);
    unknown.budgets.push(Place::Run(another));
    let no = unknown.refused();
    assert!(no.words.contains("a run above this one"), "{}", no.words);
    assert_eq!(no.by_budget, [left_out(first, true, true)]);
}

#[test]
fn a_budget_of_an_account_that_nobody_could_weigh_is_said_by_the_decision() {
    // The tier goes through, and once by the second ask, since the budget of the project leaves too little for it.
    for pinned in [false, true] {
        let desk = Desk {
            budgets: vec![Place::Project(project()), Place::Account(accounts()[0])],
            pinned,
            ..Desk::budget(Level::Advise, 95, 0)
        };
        let launch = desk.launched();
        let limits = launch.decided.and_then(|one| one.limits);
        let unweighed = limits.map(|one| one.unweighed);
        assert_eq!(unweighed, Some(vec![Unweighed::Account]), "{pinned}");
        let said = launch.unasked.unwrap_or_default();
        assert!(said.contains("held to no budget of an account"), "{said}");
    }
}

/// The desk at `level` with a budget that nobody could weigh, beside that of the project where `beside` says so:
/// one of an account that nobody knows, or one that a run above may have which is not known.
fn unweighed(level: Level, of_account: bool, beside: bool) -> Desk {
    let another = Place::Run(RunId::new(at(), [9; RANDOM_BYTES]));
    let one = if of_account {
        Place::Account(accounts()[0])
    } else {
        another
    };
    let of_project = beside.then_some(Place::Project(project()));
    Desk {
        budgets: Vec::from_iter([Some(one), of_project].into_iter().flatten()),
        is_whole: of_account,
        ..Desk::budget(level, 60, 0)
    }
}

#[test]
fn at_advise_a_budget_that_nobody_could_weigh_is_said_and_the_others_give_what_is_left() {
    for (of_account, says) in [(true, "on which account"), (false, "A run above this one")] {
        for (beside, left) in [(true, Left::Within(dollars(40))), (false, Left::Unheld)] {
            let launch = unweighed(Level::Advise, of_account, beside).launched();
            assert_eq!(launch.left, left, "{says}");
            let said = launch.unasked.unwrap_or_default();
            assert!(said.contains(says), "{says}: {said}");
        }
    }
}

#[test]
fn at_enforce_a_budget_that_nobody_could_weigh_refuses_a_launch_with_what_helps() {
    for (of_account, says, helps) in [
        (true, "on which account", "You can take that budget away."),
        (false, "a run above this one", "into a run of its own."),
    ] {
        for beside in [true, false] {
            let no = unweighed(Level::Enforce, of_account, beside).refused();
            for says in [says, helps, "the level advise into the file rules.toml"] {
                assert!(no.words.contains(says), "{says}: {}", no.words);
            }
            assert_eq!((no.record, no.since), (None, None), "{says}");
        }
    }
}

/// A run above the launch may have a cap that only a file says which Hive could not read.
#[test]
fn a_run_above_of_whose_project_no_file_was_read_refuses_a_launch_at_enforce_with_its_folder() {
    let other = ProjectId::new(at(), [2; RANDOM_BYTES]);
    let of = |looked: &[&str], elsewhere| Uncapped {
        looked: looked.iter().map(|one| (*one).to_owned()).collect(),
        elsewhere,
        ..Uncapped::of(other)
    };
    let desk = |level, one: &Uncapped| Desk {
        uncapped: vec![one.clone()],
        ..Desk::new(level)
    };
    let own = "You can launch this into a run of its own.";
    for (one, says) in [
        (
            of(&["/work/till"], false),
            "Hive looked in the folder /work/till, where it works, and above. Once a file .hive/project.toml there declares the project you can launch this again.",
        ),
        (
            of(&["/a", "/b", "/c", "/d", "/e"], false),
            "Hive looked in the folders /a and /b and /c and 2 more, where it works",
        ),
        (
            of(&[], true),
            "It works on another machine, whose files Hive does not read here.",
        ),
        (
            of(&[], false),
            "Hive does not know in which folder it works.",
        ),
    ] {
        let no = desk(Level::Enforce, &one).refused();
        let why = format!("a run above this one is of the project {other}, of which Hive");
        for says in [
            why.as_str(),
            says,
            own,
            "the level advise into the file rules.toml",
        ] {
            assert!(no.words.contains(says), "{says}: {}", no.words);
        }
        let is_nowhere = no.words.contains("Hive does not know");
        assert_eq!(is_nowhere, one == Uncapped::of(other), "{}", no.words);
        assert_eq!((no.record, no.since), (None, None), "{says}");
        // At any other level it goes, and whoever adds the words of it says that nobody knows of a budget.
        for level in [Level::Shadow, Level::Advise] {
            let launch = desk(level, &one).launched();
            assert_eq!(
                (launch.unasked, launch.left),
                (None, Left::Unheld),
                "{says}"
            );
        }
    }
    // Where nobody knows the folder for a value in its path the launch goes, and says no more than is known.
    let hidden = Uncapped {
        hidden: true,
        ..of(&["/work/till"], true)
    };
    assert_eq!(desk(Level::Enforce, &hidden).launched().unasked, None);
    // A budget that is reached refuses it first, and the log has that.
    let reached = Desk {
        uncapped: vec![Uncapped::of(other)],
        ..Desk::budget(Level::Enforce, 120, 0)
    };
    assert!(reached.refused().record.is_some());
}

/// Whoever launches reads what the session is not held to, and at `enforce` nothing where a budget holds it. There
/// one that nobody could weigh refuses the launch.
#[test]
fn what_nobody_could_weigh_is_said_with_the_launch_and_with_no_other() {
    let of = |level, budgets: Vec<Place>, is_whole| Desk {
        budgets,
        is_whole,
        ..Desk::new(level)
    };
    let another = Place::Run(RunId::new(at(), [9; RANDOM_BYTES]));
    let account = Place::Account(accounts()[0]);
    let (none, advises) = ("No budget holds this session", "The router only advises");
    for (budgets, is_whole, says) in [
        (Vec::new(), true, &[none][..]),
        (vec![another], true, &[none][..]),
        (vec![account], true, &["on which account"][..]),
        (vec![another], false, &["A run above this one"][..]),
        (
            vec![account, another],
            false,
            &["on which account", "A run above this one"][..],
        ),
        (vec![Place::Project(project())], true, &[][..]),
        (
            vec![Place::Project(project()), account],
            true,
            &["on which account"][..],
        ),
    ] {
        let is_held = budgets.contains(&Place::Project(project()));
        for level in LEVELS {
            let desk = of(level, budgets.clone(), is_whole);
            if level == Level::Shadow && is_held {
                assert_eq!(desk.refused().record, None, "{budgets:?}");
                continue;
            }
            if level == Level::Enforce && !matches!(says, [] | ["No budget holds this session"]) {
                assert_eq!(desk.refused().record, None, "{budgets:?}");
                continue;
            }
            let said = desk.launched().unasked.unwrap_or_default();
            let case = format!("{level:?} {budgets:?} {is_whole}: {said}");
            assert!(says.iter().all(|one| said.contains(one)), "{case}");
            let is_advised = level == Level::Advise && is_held;
            assert_eq!(said.contains(advises), is_advised, "{case}");
            assert_eq!(said.contains(none), says.contains(&none), "{case}");
            assert_eq!(said.is_empty(), says.is_empty() && !is_advised, "{case}");
        }
    }
}

/// The person may have many old clones of a project. The words name the first of them, that of the launch before any other,
/// and say how many more there are.
#[test]
fn a_refusal_names_the_first_files_and_how_many_more_there_are() {
    let file = |n: usize| format!("clone-{n:02}/.hive/project.toml");
    for (many, more) in [
        (5, None),
        (6, Some("1 more project file is not named here.")),
        (100, Some("95 more project files are not named here.")),
    ] {
        for (code, says) in [
            (Code::WrongValue, "does not load: "),
            (
                Code::DuplicateId,
                "is left out of the tree of the projects: ",
            ),
        ] {
            // The one of the launch comes first, and its name last.
            let problems: Vec<Problem> = (0..many)
                .map(|n| Problem::error(&file(99 - n), 3, 1, code, "expected a name"))
                .collect();
            for waits in [None, Some(&Why::Disagree)] {
                let words = words_of(&problems, waits);
                assert_eq!(words.matches(says).count(), 5, "{words}");
                assert!(words.contains(&file(99)), "{words}");
                assert_eq!(words.contains("not named here"), more.is_some(), "{words}");
                assert!(words.contains(more.unwrap_or_default()), "{words}");
                assert!(words.len() < 1500, "{}: {words}", words.len());
            }
        }
    }
}

/// The name of a folder may hold what a terminal follows. The words write it so that nothing does.
#[test]
fn a_file_that_a_budget_stands_in_is_named_so_that_no_character_of_it_is_hidden() {
    let file = "a\u{202e}\u{7}/project.toml";
    let said = super::super::worker::stands("That stands in", &[file, "b/project.toml"]);
    let says = " That stands in a\\u{202e}\\u{7}/project.toml and b/project.toml.";
    assert_eq!(said, says);
}

#[test]
fn a_launch_without_a_yes_to_the_events_that_are_lost_is_refused_with_their_number_and_what_to_do()
{
    for (events, says) in [
        (
            1,
            "What one event of Hive's log said is lost, and it may have been a stop or a limit of yours (`hive db check` names it). `hive db accept`, at a terminal of yours, shows what is lost and what ends this.",
        ),
        (
            12,
            "What 12 events of Hive's log said is lost, and a stop or a limit of yours may be among them (`hive db check` names them). `hive db accept`, at a terminal of yours, shows what is lost and what ends this.",
        ),
    ] {
        let events = NonZeroU64::new(events).unwrap_or_else(|| panic!("a number"));
        let events = Told::new(events, 0).into();
        assert_eq!(lost(events), says);
        let no = not_known(events);
        assert!(no.words.starts_with(says), "{}", no.words);
        assert!(
            no.words
                .contains(" Until then Hive launches nothing without your yes, for each launch anew. `hive steer launch` asks you for it at a terminal")
        );
        assert!(no.record.is_none() && no.since.is_none());
    }
}

/// What the surfaces say of a budget is what becomes of a launch under it, for each place and at each level. The budget of an
/// account is that of a listed one, on which the order of the person puts the launch, and it holds the launch as the one of a
/// project does. The rows of an account do not say so yet.
#[test]
fn what_is_said_of_a_budget_is_what_becomes_of_a_launch() {
    use hive_tui::actions::budget::{Launches, Place as Said, Router, row};
    for (place, said) in [
        (Place::Run(run()), Said::Run),
        (Place::Project(project()), Said::Project),
        (Place::Account(accounts()[0]), Said::Account),
    ] {
        for (level, router) in [
            (Level::Shadow, Router::Shadow),
            (Level::Advise, Router::Advise),
            (Level::Enforce, Router::Enforce),
        ] {
            let starts = |spent| {
                let of_account = said == Said::Account;
                let desk = Desk {
                    budgets: vec![place],
                    listed: usize::from(of_account),
                    own: of_account.then_some(0),
                    ..Desk::budget(level, spent, 0)
                };
                desk.outcome().is_ok()
            };
            let does = match (starts(0), starts(100)) {
                (true, false) => Launches::UntilUsedUp,
                (false, false) => Launches::None,
                (_, true) => panic!("{said:?} at {level:?}: it starts once it is used up"),
            };
            let says = match said {
                Said::Account => Said::Project,
                _ => said,
            };
            let says = row(says, router).launches;
            assert_eq!(says, Some(does), "{said:?} at {level:?}");
        }
    }
}

/// Where nobody knows what is left of a budget, its launch has no cap for the harness, and whoever makes it starts none.
#[test]
fn where_nobody_knows_what_is_left_the_surfaces_say_that_nothing_starts() {
    use hive_tui::actions::budget::{Place as Said, Router, row};
    for (level, router) in [
        (Level::Advise, Router::Advise),
        (Level::Enforce, Router::Enforce),
    ] {
        let desk = Desk {
            of: Of {
                open: Some((1, 0, None)),
                ..Desk::budget(level, 10, 0).of
            },
            ..Desk::budget(level, 10, 0)
        };
        let left = desk.launched().left;
        assert!(matches!(left, Left::Unknown(_)), "{level:?}: {left:?}");
        let says = row(Said::Project, router).says;
        assert!(
            says.contains("none where nobody knows what is left"),
            "{says}"
        );
    }
}

/// A session under way holds money that the spend does not say. The router gives a launch none of it, so the surfaces, which know
/// the spend alone, call no amount left.
#[test]
fn where_a_session_under_way_holds_the_rest_of_a_cap_the_surfaces_call_no_amount_left() {
    use hive_api::contract::views::CostSum;
    use hive_tui::actions::budget::{NOT_COUNTING_HELD, Over, of_spent};
    let spent = CostSum {
        money: dollars(60),
        unpriced: Count::ZERO,
    };
    let says = of_spent(dollars(100), Some(&spent), Over::Day);
    let said = format!("Today it has spent $60.00, {NOT_COUNTING_HELD}.");
    assert_eq!(says, said);
    for level in [Level::Advise, Level::Enforce] {
        let starts = |held| Desk::budget(level, 60, held).outcome().is_ok();
        assert_eq!((starts(0), starts(40)), (true, false), "{level:?}: {says}");
    }
}
