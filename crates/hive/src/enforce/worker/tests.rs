use std::collections::BTreeSet;

use hive_adapter::{AdapterLevel, IdScope};
use hive_claude::versions::worker::family;
use hive_core::account::{Account, AccountFields, AccountKind};
use hive_core::cost::{Count, Money};
use hive_core::event::EventId;
use hive_core::event::budget::{BoundPlace, BudgetCure, BudgetPin, BudgetPlace};
use hive_core::event::placement::{DecidedLimits, ListsAsked, Unweighed};
use hive_core::id::{AccountId, RunId};
use hive_core::id::{AgentId, NodeId, ProjectId, RANDOM_BYTES, WorkspaceId};
use hive_core::name::{HarnessName, RuleName};
use hive_core::placement::AccountRef;
use hive_core::placement::{Placement, PlacementFields};
use hive_registry::kinds::project::{AccountSelector, ProjectPath};
use hive_registry::problem::{Code, Problem};
use hive_router::budget::{Budget, Held, OfAccount, OfRuns, Spending, Spent, Unpriced};
use hive_router::contract::{Dial, Policy, Retry, Route, Router};
use hive_router::enforce::Pin;
use hive_router::enforce::accounts::Line;
use hive_router::enforce::files::{OfFile, of_days, steps};
use hive_router::rules::stood::Now;
use hive_store::projections::cost::day::Day;
use hive_store::projections::cost::day::Zone;

use super::*;

const NOW: i64 = 1_797_895_800_000;

fn at() -> Timestamp {
    Timestamp::from_unix_millis(NOW).unwrap_or_else(|error| panic!("a time: {error}"))
}

fn project() -> ProjectId {
    ProjectId::new(at(), [1; RANDOM_BYTES])
}

/// The project above it.
fn over() -> ProjectId {
    ProjectId::new(at(), [2; RANDOM_BYTES])
}

/// The run of the worker, and the run that started it.
fn runs() -> [RunId; 2] {
    [5, 6].map(|seed| RunId::new(at(), [seed; RANDOM_BYTES]))
}

fn harness() -> HarnessName {
    "claude-code"
        .parse()
        .unwrap_or_else(|error| panic!("a harness: {error:?}"))
}

fn rule() -> RuleName {
    "reviewers"
        .parse()
        .unwrap_or_else(|error| panic!("a rule: {error:?}"))
}

fn micros(amount: u64) -> Money {
    Money::from_micros(amount).unwrap_or_else(|error| panic!("{amount}: {error:?}"))
}

/// Every place has spent the same, and holds the same, and nobody knows a price of the same models.
struct Same(Spent, Money, &'static [&'static str]);

impl Spending for Same {
    fn run(&self, _: RunId) -> Spent {
        self.0
    }

    fn project(&self, _: ProjectId, _: Day) -> Spent {
        self.0
    }

    fn account(&self, _: AccountId, _: Day) -> Spent {
        self.0
    }

    fn held(&self, _: Place, at: Timestamp) -> Option<Held> {
        (self.1 > Money::ZERO).then_some(Held {
            money: self.1,
            since: at,
        })
    }

    fn unpriced(&self, _: Place, _: Option<Day>) -> Vec<Unpriced> {
        let unpriced = |model: &&str| Unpriced {
            model: Some(setting(model)),
            by: Some(setting("claude-opus-5-5")),
        };
        self.2.iter().map(unpriced).collect()
    }
}

/// A coordinator that is about to spawn a reviewer, which the one route puts on `deep` at 9
/// dollars; `standard` costs 3 and `fast` 1. The default is `standard`.
struct Desk {
    level: Level,
    launched: bool,
    models: [&'static str; 3],
    /// The effort of each tier.
    efforts: [Option<&'static str>; 3],
    /// Whether a harness has a dial of `deep`.
    dial: bool,
    routed: bool,
    /// Whether the route, and so its pin, stands in the file of the project.
    of_project: bool,
    /// The tier that failed before, where the route gave `standard` and its ladder leads to `deep`.
    failed: Option<Tier>,
    /// The model and the effort of the definition of the worker's type, where Hive wrote it.
    defined: Option<(&'static str, Option<&'static str>)>,
    /// The type of the worker.
    of: WorkerType,
    cloud: bool,
    script: bool,
    pinned: bool,
    budget: Option<Budget>,
    /// A second budget, of which as much is spent and held.
    beside: Option<Budget>,
    /// The zone of the person, whose days the budgets count by.
    zone: &'static str,
    spent: Spent,
    held: Money,
    /// Whether the model of `deep` has a price.
    priced: bool,
    /// The tag that the project's list lets through, where it has one.
    allowed: Option<&'static str>,
    /// The tag that the list of the project above lets through, where that one has a list.
    above: Option<&'static str>,
    /// The folder of that project.
    above_in: &'static str,
    /// Whether the session runs on the account `own`, the one of the person's list.
    known: bool,
    /// Whether every run above the worker is known.
    runs_whole: bool,
    /// The project files above that of the worker's project that do not read.
    unread: &'static [&'static str],
    /// Those that the tree of the projects leaves out, each with why.
    left_out: &'static [(&'static str, Code, &'static str)],
    /// The model that the call names.
    asked: Option<&'static str>,
    /// Whether the routes of the project read.
    routes: bool,
    /// Why the launches of the project wait, where they do.
    waits: Option<Why>,
    /// What the short names give in this call.
    gives: &'static [(&'static str, &'static str)],
    /// The models that the price table has no price for, each of a family that it knows.
    new: &'static [&'static str],
}

/// What the short names give in a session of an agent on a model of another family.
const GIVES: &[(&str, &str)] = &[
    ("opus", "claude-opus-5-5"),
    ("sonnet", "claude-sonnet-5-5"),
    ("haiku", "claude-haiku-5-5"),
    ("fable", "claude-fable-5-2"),
];

/// The type of a fork.
fn fork() -> WorkerType {
    WorkerType::Named("fork".to_owned())
}

fn setting(text: &str) -> DialSetting {
    DialSetting::try_from(text.to_owned()).unwrap_or_else(|error| panic!("{text}: {error:?}"))
}

/// The worker runs at this model and this effort.
fn dial(model: &str, effort: Option<&str>) -> Becomes {
    Becomes::Dial {
        model: model.to_owned(),
        effort: effort.map(str::to_owned),
    }
}

fn dollars(amount: u64) -> Option<Money> {
    Some(micros(amount * 1_000_000))
}

/// The price of a model in micro-dollars, as the dials below have it. A short name costs what the
/// dearest of its family does: an older one of `opus` and of `sonnet`. No model of `fable` has a price.
fn price(model: &DialSetting) -> u64 {
    match (family(model), model.as_str()) {
        (Some("haiku"), _) => 1_000_000,
        (_, "opus") => 15_000_000,
        (Some("opus"), _) => 9_000_000,
        (_, "sonnet") => 4_000_000,
        (Some("sonnet"), _) => 3_000_000,
        _ => UNPRICED,
    }
}

/// The one account of the person's list, `own`, with that tag.
fn own() -> Account {
    let name = "own";
    Account::new(AccountFields {
        id: AccountId::new(at(), [8; RANDOM_BYTES]),
        name: name.parse().unwrap_or_else(|error| panic!("{error:?}")),
        provider: "anthropic"
            .parse()
            .unwrap_or_else(|error| panic!("{error:?}")),
        kind: AccountKind::Api,
        fingerprint: None,
        tags: vec![name.parse().unwrap_or_else(|error| panic!("{error:?}"))],
    })
    .unwrap_or_else(|error| panic!("an account: {error:?}"))
}

impl Desk {
    fn new(level: Level) -> Self {
        Self {
            level,
            launched: true,
            models: ["claude-opus-5-5", "claude-sonnet-5-5", "haiku"],
            efforts: [Some("high"), Some("medium"), None],
            dial: true,
            routed: true,
            of_project: false,
            failed: None,
            defined: None,
            of: WorkerType::Plain,
            cloud: false,
            script: false,
            pinned: false,
            budget: None,
            beside: None,
            zone: "UTC",
            spent: Spent::NONE,
            held: Money::ZERO,
            priced: true,
            allowed: None,
            above: None,
            above_in: "group",
            known: false,
            runs_whole: true,
            unread: &[],
            left_out: &[],
            asked: None,
            routes: true,
            waits: None,
            gives: GIVES,
            new: &[],
        }
    }

    /// The desk with a budget of 100 dollars, of which `spent` are spent.
    fn budget(mut self, place: Place, spent: u64) -> Self {
        self.budget = Some(Budget {
            place,
            cap: micros(100_000_000),
        });
        self.spent.money = micros(spent * 1_000_000);
        self
    }

    fn outcome(&self) -> Option<Outcome> {
        let deep = if self.priced { 9_000_000 } else { UNPRICED };
        let tiers = [
            (Tier::Deep, deep),
            (Tier::Standard, 3_000_000),
            (Tier::Fast, 1_000_000),
        ];
        let dials = tiers
            .into_iter()
            .zip(self.models.into_iter().zip(self.efforts))
            .filter(|((tier, _), _)| self.dial || *tier != Tier::Deep)
            .map(|((tier, cost), (model, effort))| {
                Dial::new(harness(), tier, setting(model), effort.map(setting), cost)
            })
            .collect();
        let of = self.of_project.then(project);
        let mut policy = Policy::new(Tier::Standard, dials);
        policy.harness = Some(harness());
        if self.routed {
            let mut route = Route::new(rule(), of, Tier::Deep);
            if self.failed.is_some() {
                (route.tier, route.ladder) = (Tier::Standard, vec![Tier::Deep]);
            }
            policy.routes = vec![route];
        }
        let harnesses = [Declaration::new(
            harness(),
            BTreeSet::from([AdapterLevel::Exec]),
            IdScope::Node,
        )];
        let parent = Placement::new(PlacementFields::Observed {
            harness: harness(),
            node: NodeId::new(at(), [3; RANDOM_BYTES]),
            workspace: WorkspaceId::new(at(), [4; RANDOM_BYTES]),
            model: None,
            effort: None,
            account: self.known.then(|| AccountRef::Listed { account: own().id }),
        })
        .unwrap_or_else(|error| panic!("a placement: {error:?}"));
        let mut request = Request::new(
            For::Worker {
                parent: AgentId::new(at(), [7; RANDOM_BYTES]),
                placement: parent,
            },
            project(),
        );
        request.retry = self.failed.map(|failed| Retry {
            failed,
            rule: rule(),
            project: of,
        });
        let pins: Vec<Pin> = self
            .pinned
            .then(|| Pin {
                rule: rule(),
                project: of,
            })
            .into_iter()
            .collect();
        let budgets: Vec<Budget> = self.budget.into_iter().chain(self.beside).collect();
        let cap = |place: Place| {
            let mut of = budgets.iter().filter(|one| one.place == place);
            of.next().map(|one| one.cap)
        };
        let list = |tag: Option<&'static str>| {
            let tag = tag?.parse();
            let tag = tag.unwrap_or_else(|error| panic!("a tag: {error:?}"));
            Some(vec![AccountSelector::Tag(tag)])
        };
        let asked = self.asked.map(setting);
        let defined = self
            .defined
            .map(|(model, effort)| (setting(model), effort.map(setting)));
        let files = [Limited {
            project: project(),
            files: vec![OfFile {
                file: "acme/.hive/project.toml".to_owned(),
                sealed: false,
                accounts: list(self.allowed),
                per_run: None,
                per_day: cap(Place::Project(project())),
            }],
            lists: true,
        }];
        let above = self.above.map(|tag| Limited {
            project: over(),
            files: vec![OfFile {
                file: format!("{}/.hive/project.toml", self.above_in),
                sealed: false,
                accounts: list(Some(tag)),
                per_run: None,
                per_day: None,
            }],
            lists: true,
        });
        let files: Vec<Limited> = files.into_iter().chain(above).collect();
        // What the file gives is what the enforcement holds the worker to.
        assert!(of_days(&files).iter().all(|one| budgets.contains(one)));
        // An older model of the family is the dearest, as `price` has it.
        let price_by = |model: &DialSetting| {
            let of = family(model).filter(|name| *name != "haiku" && *name != "fable")?;
            let takes = model.as_str() == of || self.new.contains(&model.as_str());
            takes.then(|| setting(&format!("claude-{of}-4-1")))
        };
        let steps = steps(&files);
        let unread = (self.unread.iter())
            .map(|file| Problem::error(file, 3, 1, Code::WrongValue, "expected a name"));
        let left_out =
            (self.left_out.iter()).map(|(file, code, why)| Problem::error(file, 1, 1, *code, *why));
        let problems: Vec<_> = left_out.chain(unread).collect();
        let line = if !problems.is_empty() {
            Line::Unread {
                steps: &steps,
                problems: &problems,
            }
        } else {
            Line::Read(&steps)
        };
        let rules = Rules::new(policy);
        let known = Known {
            level: self.level,
            launched: self.launched,
            at: at(),
            request: &request,
            router: (self.routes && self.waits.is_none()).then_some(&rules),
            gives: &|name| {
                let mut of = self.gives.iter().filter(|(one, _)| *one == name);
                of.next().map(|(_, model)| setting(model))
            },
            harnesses: &harnesses,
            work: &Work {
                runs: &runs(),
                runs_whole: self.runs_whole,
                projects: &[project(), over()],
                accounts: &[],
                at: at(),
            },
            limits: &Limits {
                pins: &pins,
                line,
                accounts: &[own()],
                budgets: &budgets,
                zone: &Zone::named(self.zone)
                    .unwrap_or_else(|error| panic!("{}: {error:?}", self.zone)),
                spending: &Same(self.spent, self.held, self.new),
                price: &|model| match family(model) {
                    Some(name) if self.new.contains(&model.as_str()) => price(&setting(name)),
                    _ => price(model),
                },
            },
            files: &files,
            defined: defined.as_ref().map(|(model, effort)| Defined {
                model,
                effort: effort.as_ref(),
            }),
            of: &self.of,
            cloud: self.cloud,
            script: self.script,
            asked: asked.as_ref(),
            price_by: &price_by,
        };
        match &self.waits {
            None => outcome(&known),
            Some(why) => waits(&known, why),
        }
    }

    fn some(&self) -> Outcome {
        self.outcome()
            .unwrap_or_else(|| panic!("something becomes of the spawn"))
    }
}

/// The recorded decision.
fn decided(outcome: &Outcome) -> &Decided {
    match &outcome.record {
        Some(Record::Decided(decided)) => decided,
        other => panic!("no decision: {other:?}"),
    }
}

/// The recorded refusal.
fn refused(outcome: &Outcome) -> &Refusal {
    match &outcome.record {
        Some(Record::Refused(refusal)) => refusal,
        other => panic!("no refusal: {other:?}"),
    }
}

/// The event of the reached budget of a refusal.
fn reached(refusal: &Refusal) -> &hive_core::event::budget::Reached {
    let reached = refusal.reached.as_ref();
    reached.unwrap_or_else(|| panic!("no reached budget: {refusal:?}"))
}

/// Of a budget that is reached with no refusal beside it: the dollars spent, and the run of the event.
fn alone(outcome: &Outcome) -> Option<(u64, Option<RunId>)> {
    let alone = outcome.reached.as_ref()?;
    Some((alone.reached.spent.micros() / 1_000_000, alone.run))
}

/// The words that the coordinator reads.
fn words(outcome: &Outcome) -> &str {
    match &outcome.becomes {
        Becomes::Advised(text) | Becomes::Refused(text) => text,
        other => panic!("no words: {other:?}"),
    }
}

#[test]
fn at_enforce_a_worker_gets_the_model_of_its_routed_tier_and_the_record_names_the_rule() {
    let got = Desk::new(Level::Enforce).some();
    assert_eq!(got.becomes, dial("opus", Some("high")));
    let decided = decided(&got);
    assert_eq!(decided.placement.effort, Some(setting("high")));
    assert_eq!(decided.level, Level::Enforce);
    assert_eq!(decided.placement.tier, Tier::Deep);
    assert_eq!(
        decided.placement.reason.tier,
        TierSource::Rule {
            rule: rule(),
            project: None
        }
    );
    let mut plain = Desk::new(Level::Enforce);
    plain.routed = false;
    assert_eq!(plain.some().becomes, dial("sonnet", Some("medium")));
}

#[test]
fn a_definition_of_hive_stands_only_with_the_model_and_the_effort_of_the_tier() {
    let mut desk = Desk::new(Level::Enforce);
    desk.defined = Some(("claude-opus-5-5", Some("high")));
    assert_eq!(desk.some().becomes, Becomes::Defined);
    // It was written before the tier got another model or another effort, so the call names both.
    for stale in [
        ("claude-opus-5-5", Some("max")),
        ("claude-opus-5-5", None),
        ("claude-opus-4-8", Some("high")),
    ] {
        desk.defined = Some(stale);
        assert_eq!(desk.some().becomes, dial("opus", Some("high")), "{stale:?}");
    }
    // The budget lowered the tier since.
    desk.defined = Some(("claude-opus-5-5", Some("high")));
    let lowered = desk.budget(Place::Project(project()), 95);
    assert_eq!(lowered.some().becomes, dial("sonnet", Some("medium")));
}

#[test]
fn a_dial_that_a_call_cannot_name_is_advised_and_recorded_so() {
    let places = "The router places this worker at the tier deep, the model";
    let unnamed = "No name that a call can give is sure to start that model here, so the worker starts as it was asked for.";
    let mut desk = Desk::new(Level::Enforce);
    desk.models[0] = "other-large";
    let got = desk.some();
    assert_eq!(
        words(&got),
        format!("{places} other-large, by the rule reviewers. {unnamed}")
    );
    assert_eq!(decided(&got).level, Level::Advise);
    desk.defined = Some(("other-large", Some("high")));
    assert_eq!(
        desk.some().becomes,
        Becomes::Defined,
        "a definition names it"
    );
    let mut desk = Desk::new(Level::Enforce);
    desk.efforts[0] = Some("ultra");
    let got = desk.some();
    assert_eq!(
        got.becomes,
        Becomes::Advised(format!(
            "{places} claude-opus-5-5, by the rule reviewers. The harness has no effort of the name ultra, so the worker starts as it was asked for."
        ))
    );
    assert_eq!(decided(&got).level, Level::Advise);
    // The harness drops it of a definition as well, so nobody enforces the tier by one that Hive wrote.
    desk.defined = Some(("claude-opus-5-5", Some("ultra")));
    assert_eq!(desk.some(), got);
    // A definition may hold a whole number as well, and that is no name of an effort either.
    desk.efforts[0] = Some("32");
    desk.defined = Some(("claude-opus-5-5", Some("32")));
    let number = desk.some();
    assert!(
        words(&number).contains(" no effort of the name 32,"),
        "{number:?}"
    );
    assert_eq!(decided(&number).level, Level::Advise);
    // At advise no tier is set, so nothing says why this one is not.
    desk.level = Level::Advise;
    assert!(words(&desk.some()).ends_with(" by the rule reviewers."));
    desk.level = Level::Enforce;
    for effort in EFFORTS {
        desk.efforts[0] = Some(effort);
        assert_eq!(desk.some().becomes, dial("opus", Some(effort)));
        let mut defined = Desk::new(Level::Enforce);
        defined.efforts[0] = Some(effort);
        defined.defined = Some(("claude-opus-5-5", Some(effort)));
        assert_eq!(defined.some().becomes, Becomes::Defined, "{effort}");
    }
    desk.defined = None;
    desk.efforts[0] = None;
    assert_eq!(desk.some().becomes, dial("opus", None));
}

#[test]
fn a_worker_whose_tier_no_call_can_name_is_weighed_on_the_model_that_it_starts_on() {
    let desk = |asked: Option<&'static str>, spent: u64, held: u64| {
        let mut desk = Desk::new(Level::Enforce).budget(Place::Project(project()), spent);
        desk.models = ["other-large", "other-mid", "other-small"];
        (desk.asked, desk.held) = (asked, micros(held * 1_000_000));
        desk
    };
    // The tier is lowered to what is left, and the worker would start on a model that is not.
    let over = desk(Some("claude-opus-5-5"), 95, 0).some();
    assert_eq!(
        words(&over),
        "Hive starts no worker here: the budget of the project's day leaves too little for it, $95.00 of $100.00 spent. The person changes the budget, or the work waits for the next day. The budget stands in acme/.hive/project.toml."
    );
    assert_eq!((refused(&over).tier, over.hold), (Tier::Deep, None));
    assert_eq!(refused(&over).bound.cure, BudgetCure::Cap);
    let fits = desk(Some("claude-opus-5-5"), 91, 0).some();
    assert!(matches!(fits.becomes, Becomes::Advised(_)), "{fits:?}");
    assert_eq!(fits.hold, dollars(9));
    // Nothing would be held for one of no known price, so any number of them would start.
    let unpriced = desk(Some("other-small"), 0, 0).some();
    assert_eq!(
        words(&unpriced),
        "Hive starts no worker here: the model other-small that it would start on has no price, so the budget of the project's day does not let it through, $0.00 of $100.00 spent. The person gives that model a price, or a worker starts where its call names opus, sonnet or haiku."
    );
    // What the log says of a price is of the model of the tier, and this one is not.
    assert_eq!((unpriced.record, unpriced.hold), (None, None));
    let unknown = desk(None, 0, 0).some();
    assert_eq!(
        words(&unknown),
        "Hive starts no worker here: nobody knows the model that it would start on, so the budget of the project's day does not let it through, $0.00 of $100.00 spent. A worker starts where its call names opus, sonnet or haiku."
    );
    assert_eq!(unknown.record, None);
    let waits = desk(Some("opus"), 60, 35).some();
    assert_eq!(
        words(&waits),
        "Hive starts no worker here yet: the budget of the project's day holds $35.00 for work that has started and has not spent yet, and leaves too little for it, $60.00 of $100.00 spent. The oldest of what is held was taken less than a minute ago, and none of it counts for longer than 10 minutes. That money is free again as that work spends it or ends, so ask again when a worker has finished or that time is over, and not at once, or the person changes the budget."
    );
    assert_eq!((waits.record, waits.since), (None, Some(at())));
    // With no budget nothing is weighed.
    let mut free = desk(Some("other-small"), 0, 0);
    free.budget = None;
    let free = free.some();
    assert!(matches!(free.becomes, Becomes::Advised(_)), "{free:?}");
    assert_eq!(free.hold, None);
}

#[test]
fn a_fork_runs_on_the_model_of_its_session_so_its_tier_is_advised_and_that_model_weighed() {
    let desk = |level: Level, parent: &'static str, spent: u64| {
        let mut desk = Desk::new(level).budget(Place::Project(project()), spent);
        (desk.of, desk.asked) = (fork(), Some(parent));
        desk
    };
    for level in [Level::Advise, Level::Enforce] {
        let got = desk(level, "haiku", 0).some();
        assert_eq!(
            words(&got),
            "The router places this worker at the tier deep, the model claude-opus-5-5, by the rule reviewers. A fork runs on the model of its session, whatever its call names."
        );
        assert_eq!(decided(&got).level, Level::Advise);
        assert_eq!(got.hold, dollars(1), "the price of its session's model");
        // A reached budget refuses it as it refuses every worker.
        let reached = desk(level, "haiku", 100).some();
        assert!(matches!(reached.becomes, Becomes::Refused(_)));
        assert_eq!(refused(&reached).tier, Tier::Deep);
    }
    // The last of the budget is enough for it, and a dollar less is not.
    let last = desk(Level::Enforce, "opus", 91).some();
    assert!(matches!(last.becomes, Becomes::Advised(_)), "{last:?}");
    assert_eq!(last.hold, dollars(9));
    let less = desk(Level::Enforce, "opus", 92).some();
    assert!(matches!(less.becomes, Becomes::Refused(_)), "{less:?}");
    // The tier would be lowered to what is left. The fork is not.
    let over = desk(Level::Enforce, "opus", 95).some();
    assert!(matches!(over.becomes, Becomes::Refused(_)), "{over:?}");
    assert_eq!(refused(&over).bound.cure, BudgetCure::Cap);
    let advised = desk(Level::Advise, "opus", 95).some();
    assert_eq!(
        advised.hold,
        dollars(9),
        "at advise only a reached one does"
    );
    // The pinned tier does not fit, or not yet, and the model of the session does.
    let mut pinned = desk(Level::Enforce, "haiku", 95);
    pinned.pinned = true;
    let goes_on = pinned.some();
    assert!(
        words(&goes_on).starts_with("The router would start no worker here: the budget"),
        "{goes_on:?}"
    );
    assert_eq!((goes_on.record, goes_on.hold), (None, dollars(1)));
    let mut held = desk(Level::Enforce, "haiku", 60);
    (held.pinned, held.held) = (true, micros(35_000_000));
    let goes_on = held.some();
    assert!(
        words(&goes_on).starts_with("The router would start no worker here yet: the budget"),
        "{goes_on:?}"
    );
    assert_eq!((goes_on.hold, goes_on.since), (dollars(1), None));
    // Where nobody knows the model of its session, a worker of the tier is no way out where that does
    // not fit either.
    let [mut spent, mut held] = [95, 60].map(|spent| desk(Level::Enforce, "haiku", spent));
    (spent.pinned, spent.asked) = (true, None);
    (held.pinned, held.asked, held.held) = (true, None, micros(35_000_000));
    for (desk, says) in [
        (
            spent,
            "Hive starts no worker here: nobody knows the model that it would start on, so the budget of the project's day does not let it through, $95.00 of $100.00 spent. A worker of the tier deep does not start here either: the budget of the project's day leaves too little for it, $95.00 of $100.00 spent. The pin reviewers holds the tier deep: the person changes the pin or changes the budget, or the work waits for the next day. The budget stands in acme/.hive/project.toml.",
        ),
        (
            held,
            "Hive starts no worker here: nobody knows the model that it would start on, so the budget of the project's day does not let it through, $60.00 of $100.00 spent, and $35.00 held for other work. A worker of the tier deep does not start here either: the budget of the project's day holds $35.00 for work that has started and has not spent yet, and leaves too little for it, $60.00 of $100.00 spent. The oldest of what is held was taken less than a minute ago, and none of it counts for longer than 10 minutes.",
        ),
    ] {
        let got = desk.some();
        assert_eq!(words(&got), says);
        assert_eq!((got.record, got.hold), (None, None));
    }
    // No definition of Hive's stands for it either.
    let mut defined = desk(Level::Enforce, "haiku", 0);
    defined.defined = Some(("claude-opus-5-5", Some("high")));
    assert!(matches!(defined.some().becomes, Becomes::Advised(_)));
}

#[test]
fn a_worker_whose_type_does_not_read_is_only_advised_on_at_each_level() {
    let desk = |level: Level, spent: u64, held: u64| {
        let mut desk = Desk::new(level).budget(Place::Project(project()), spent);
        (desk.of, desk.asked) = (WorkerType::Unread, Some("haiku"));
        (desk.pinned, desk.held) = (true, micros(held * 1_000_000));
        desk
    };
    for level in [Level::Advise, Level::Enforce] {
        let got = desk(level, 0, 0).some();
        assert_eq!(
            words(&got),
            "The router places this worker at the tier deep, the model claude-opus-5-5, by the rule reviewers. The type that its call names does not read, so nobody can say which worker it starts, and the call stays as it is."
        );
        // The log has the placement, and says that it was only advised.
        assert_eq!(decided(&got).level, Level::Advise);
        assert_eq!(got.hold, dollars(1), "the price of what the call names");
        // The tier does not fit, or not yet, and the model of the call does.
        for (spent, held, says) in [
            (95, 0, "The router would start no worker here: the budget"),
            (
                60,
                35,
                "The router would start no worker here yet: the budget",
            ),
        ] {
            let goes_on = desk(level, spent, held).some();
            assert!(words(&goes_on).starts_with(says), "{goes_on:?}");
            assert!(matches!(goes_on.becomes, Becomes::Advised(_)));
            assert_eq!((goes_on.record, goes_on.hold), (None, dollars(1)));
        }
        // A reached budget refuses it as it refuses every worker.
        let reached = desk(level, 100, 0).some();
        assert!(matches!(reached.becomes, Becomes::Refused(_)));
        assert_eq!(refused(&reached).tier, Tier::Deep);
    }
    // No definition of Hive's stands for it either.
    let mut defined = desk(Level::Enforce, 0, 0);
    defined.defined = Some(("claude-opus-5-5", Some("high")));
    assert!(matches!(defined.some().becomes, Becomes::Advised(_)));
}

#[test]
fn a_worker_that_the_router_has_no_tier_for_starts_as_it_was_asked_for_and_is_said() {
    let desk = |level: Level, asked: &'static str, spent: u64| {
        let mut desk = Desk::new(level).budget(Place::Project(project()), spent);
        (desk.dial, desk.asked) = (false, Some(asked));
        desk
    };
    for level in [Level::Advise, Level::Enforce] {
        let got = desk(level, "opus", 0).some();
        assert_eq!(
            words(&got),
            "The router places this worker nowhere, so it starts as it was asked for: its harness does not have a model of the tier deep."
        );
        assert!(
            matches!(
                got.record,
                Some(Record::NotPlaced(NoPlacement::NoHarness {
                    tier: Tier::Deep,
                    ..
                }))
            ),
            "{got:?}"
        );
        assert_eq!(got.hold, dollars(9));
        for spent in [100, 500] {
            let reached = desk(level, "opus", spent).some();
            assert!(matches!(reached.becomes, Becomes::Refused(_)));
            assert_eq!(refused(&reached).tier, Tier::Deep);
        }
    }
    // The model that it starts on is weighed at enforce: the last of the budget is enough for it.
    let last = desk(Level::Enforce, "opus", 91).some();
    assert!(matches!(last.becomes, Becomes::Advised(_)), "{last:?}");
    assert_eq!(last.hold, dollars(9));
    let over = desk(Level::Enforce, "opus", 92).some();
    assert!(matches!(over.becomes, Becomes::Refused(_)), "{over:?}");
    assert_eq!(refused(&over).tier, Tier::Deep);
    let mut climbed = Desk::new(Level::Enforce);
    climbed.failed = Some(Tier::Deep);
    assert_eq!(
        words(&climbed.some()),
        "The router places this worker nowhere, so it starts as it was asked for: the ladder of the route reviewers of the installation's own is climbed."
    );
    let none = NoPlacement::NoHarness {
        needs: vec![hive_adapter::Capability::ALL[0]],
        tier: Tier::Fast,
    };
    assert_eq!(
        nowhere(&none),
        "its harness does not have what it needs and a model of the tier fast"
    );
}

/// A project file above the one of the worker.
const UNREAD: &str = "group/.hive/project.toml";

/// What a row of a table changes of the desk that it asks.
type Changes<'a> = &'a [&'a dyn Fn(&mut Desk)];

#[test]
fn the_coordinator_reads_what_nobody_could_hold_the_worker_to() {
    let list = |desk: &mut Desk| desk.allowed = Some("client");
    let account = |desk: &mut Desk| {
        desk.budget = Some(Budget {
            place: Place::Account(own().id),
            cap: micros(1),
        });
    };
    let run = |desk: &mut Desk| {
        desk.beside = Some(Budget {
            place: Place::Run(RunId::new(at(), [9; RANDOM_BYTES])),
            cap: micros(1),
        });
        desk.runs_whole = false;
    };
    let file = |desk: &mut Desk| desk.unread = &[UNREAD];
    // One file may have more than one problem.
    let files = |desk: &mut Desk| desk.unread = &[UNREAD, ".hive/project.toml", UNREAD];
    let session = "The account of this session is not known, so the worker was not held to";
    let above = "A run above this one is not known, so the worker was not held to a budget that it may have.";
    let check = "`hive check`, run in the folder of the checkout that such a file lies in, shows every problem of it, with its line.";
    let unread = format!(
        "The project file group/.hive/project.toml does not load: expected a name (line 3). So the worker was held to no account and no budget that it says, to no list of accounts above it, and maybe to no budget above it either. The person corrects the file: {check}"
    );
    let changes: [(Changes<'_>, Option<String>); 8] = [
        (&[], None),
        (
            &[&list],
            Some(format!("{session} the accounts that its project allows.")),
        ),
        (
            &[&account],
            Some(format!("{session} the budgets of the accounts.")),
        ),
        (
            &[&list, &account],
            Some(format!(
                "{session} the accounts that its project allows and to the budgets of the accounts."
            )),
        ),
        (&[&run], Some(above.to_owned())),
        (&[&file], Some(unread.clone())),
        (
            &[&files],
            Some(format!(
                "The project file .hive/project.toml does not load: expected a name (line 3). The project file group/.hive/project.toml does not load: expected a name (line 3). So the worker was held to no account and no budget that they say, to no list of accounts above them, and maybe to no budget above them either. The person corrects each: {check}"
            )),
        ),
        (
            &[&file, &account, &run],
            Some(format!(
                "{unread} {session} the budgets of the accounts. {above}"
            )),
        ),
    ];
    for (changes, says) in changes {
        let desk = |level: Level| {
            let mut desk = Desk::new(level);
            desk.asked = Some("haiku");
            changes.iter().for_each(|change| change(&mut desk));
            desk
        };
        // A call that is rewritten has no room for words, so they stand beside it.
        let applied = desk(Level::Enforce).some();
        assert_eq!(applied.becomes, dial("opus", Some("high")), "{says:?}");
        assert_eq!(applied.unasked, says);
        // An advice holds them itself, at each level, and nobody says them twice.
        let mut fork = desk(Level::Enforce);
        fork.of = self::fork();
        for (advised, ends) in [
            (desk(Level::Advise), "by the rule reviewers."),
            (fork, "whatever its call names."),
        ] {
            let got = advised.some();
            let says = says.as_ref().map(|says| format!(" {says}"));
            let says = says.unwrap_or_default();
            assert!(words(&got).ends_with(&format!("{ends}{says}")), "{got:?}");
            assert_eq!(got.unasked, None);
        }
    }
    // Nothing is wrong in a file that was not read at all, and the words say why it was not.
    let why = "the file could not be read: permission denied";
    let shut = |files: &'static [(&str, Code, &str)]| {
        let mut desk = Desk::new(Level::Enforce);
        (desk.asked, desk.left_out) = (Some("haiku"), files);
        desk.some().unasked.unwrap_or_default()
    };
    assert_eq!(
        shut(&[(
            UNREAD,
            Code::Unreadable,
            "the file could not be read: permission denied"
        )]),
        format!(
            "The project file {UNREAD} does not read, so the worker was held to no account and no budget that it says, to no list of accounts above it, and maybe to no budget above it either. The person corrects the file. {UNREAD}: {why}."
        )
    );
    let two = shut(&[
        (
            UNREAD,
            Code::Unreadable,
            "the file could not be read: permission denied",
        ),
        (".hive/project.toml", Code::Unreadable, "it is a folder"),
    ]);
    let says = format!(
        "The project files .hive/project.toml and {UNREAD} do not read, so the worker was held"
    );
    assert!(two.starts_with(&says), "{two}");
    let says = format!("corrects each. .hive/project.toml: it is a folder. {UNREAD}: {why}.");
    assert!(two.ends_with(&says), "{two}");
    // A folder is said to be one, and what a terminal would not show is shown.
    let alone = shut(&[("home/projects", Code::Unreadable, "it could not be listed")]);
    assert!(
        alone.starts_with("The project files in home/projects do not read, so"),
        "{alone}"
    );
    let both = shut(&[
        ("home/projects", Code::Unreadable, "it could not be listed"),
        (
            "a\u{202e}/project.toml",
            Code::Unreadable,
            "it is\u{7} shut",
        ),
    ]);
    let says = "The project file a\\u{202e}/project.toml and the project files in home/projects do not read, so";
    assert!(both.starts_with(says), "{both}");
    let says = " a\\u{202e}/project.toml: it is\\u{7} shut. home/projects: it could not be listed.";
    assert!(both.ends_with(says), "{both}");
    // A folder keeps its name, also where a word in it is one that the sentence writes otherwise.
    let sea = "Salt and The Sea/.hive/project.toml";
    for (beside, says) in [
        (None, format!("The project file {sea} does not read, so")),
        (
            Some("home/projects"),
            format!(
                "The project file {sea} and the project files in home/projects do not read, so"
            ),
        ),
        (
            Some("b\u{202e}/project.toml"),
            format!("The project files {sea} and b\\u{{202e}}/project.toml do not read, so"),
        ),
    ] {
        let files: Vec<_> = (std::iter::once(sea).chain(beside))
            .map(|file| (file, Code::Unreadable, "it is shut"))
            .collect();
        let said = shut(files.leak());
        assert!(said.starts_with(&says), "{said}");
        assert!(said.contains(&format!(" {sea}: it is shut.")), "{said}");
    }
    // Beside a file in which something is wrong, each is said with its reason, and where the person sees it all.
    let mixed = shut(&[
        ("a/project.toml", Code::Unreadable, "it is shut"),
        ("b/project.toml", Code::WrongValue, "expected a name"),
    ]);
    let says = "The project file a/project.toml does not load: it is shut. The project file b/project.toml does not load: expected a name (line ";
    assert!(mixed.starts_with(says), "{mixed}");
    assert!(
        mixed.ends_with("shows every problem of it, with its line."),
        "{mixed}"
    );
    // A refusal is of what is known, and no worker starts by it.
    let mut reached = Desk::new(Level::Enforce).budget(Place::Project(project()), 100);
    reached.unread = &[UNREAD];
    let reached = reached.some();
    assert!(!words(&reached).contains("does not load"), "{reached:?}");
    assert_eq!(reached.unasked, None);
}

#[test]
fn the_outcome_says_what_could_not_be_weighed_and_what_could_not_be_asked() {
    let desk = |level: Level| {
        let mut desk = Desk::new(level).budget(Place::Account(own().id), 0);
        desk.asked = Some("opus");
        desk
    };
    for level in [Level::Advise, Level::Enforce] {
        let got = desk(level).some();
        assert_eq!(got.holding.account, OfAccount::Unknown);
        assert_eq!(got.holding.standing, []);
        let mut known = desk(level);
        known.known = true;
        let known = known.some();
        assert_eq!(known.holding.account, OfAccount::Held);
        assert_eq!(known.holding.standing.len(), 1);
        // The runs above are not all known, and the budget of another run stands.
        let other = RunId::new(at(), [9; RANDOM_BYTES]);
        let mut above = desk(level).budget(Place::Run(other), 0);
        assert_eq!(above.some().holding.runs, OfRuns::Weighed);
        above.runs_whole = false;
        assert_eq!(above.some().holding.runs, OfRuns::Unknown);
        // A list restricts the accounts, and the session has not reported its own.
        let mut unlisted = desk(level);
        unlisted.allowed = Some("client");
        assert_eq!(unlisted.some().lists, OfLists::Unknown);
        unlisted.dial = false;
        assert_eq!(unlisted.some().lists, OfLists::Unknown, "with no tier too");
    }
}

#[test]
fn the_decision_of_a_worker_says_what_it_was_held_to() {
    let limits = |desk: &Desk| {
        let limits = decided(&desk.some()).limits.clone();
        *limits.unwrap_or_else(|| panic!("a decision with its limits"))
    };
    for level in [Level::Advise, Level::Enforce] {
        let free = DecidedLimits {
            lowered: vec![],
            left_out: vec![],
            lost: None,
            accounts: ListsAsked::Asked,
            unweighed: vec![],
        };
        assert_eq!(limits(&Desk::new(level)), free, "{level:?}");
        // The spend lowers the tier, and what is held for other work lowers it further.
        let mut desk = Desk::new(level).budget(Place::Project(project()), 95);
        desk.held = micros(3_000_000);
        let got = limits(&desk);
        let place = BoundPlace::Project { project: project() };
        let said = got.lowered.iter().map(|one| {
            assert!(one.day.is_some() && one.pin.is_none(), "{one:?}");
            (one.place.clone(), one.spent, one.held, &one.cure)
        });
        let (spent, held) = (micros(95_000_000), micros(3_000_000));
        assert_eq!(
            said.collect::<Vec<_>>(),
            [
                (place.clone(), spent, held, &BudgetCure::Cap),
                (place, spent, held, &BudgetCure::Wait),
            ],
            "{level:?}"
        );
        let lowered = got.lowered;
        assert_eq!(got.left_out, []);
        assert_eq!(
            DecidedLimits {
                lowered,
                ..free.clone()
            },
            limits(&desk)
        );
        // What nobody could weigh, and a list that nobody could ask.
        let mut unknown = Desk::new(level).budget(Place::Account(own().id), 0);
        unknown.beside = Some(Budget {
            place: Place::Run(RunId::new(at(), [9; RANDOM_BYTES])),
            cap: micros(1),
        });
        unknown.runs_whole = false;
        unknown.allowed = Some("client");
        let held = DecidedLimits {
            accounts: ListsAsked::Unknown,
            unweighed: vec![Unweighed::Account, Unweighed::Runs],
            ..free
        };
        assert_eq!(limits(&unknown), held, "{level:?}");
    }
}

#[test]
fn the_reached_budget_of_an_account_is_named_with_its_day() {
    let mut desk = Desk::new(Level::Enforce).budget(Place::Account(own().id), 100);
    desk.known = true;
    let got = desk.some();
    assert_eq!(
        words(&got),
        "Hive starts no worker here: the budget of the account's day leaves too little for it, $100.00 of $100.00 spent. The person changes the budget, or the work waits for the next day."
    );
    let reached = reached(refused(&got));
    let account = AccountRef::Listed { account: own().id };
    assert_eq!(reached.budget, BudgetPlace::Account { account });
    assert!(reached.day.is_some());
}

#[test]
fn a_pin_and_a_ladder_of_a_project_are_named_as_its_own() {
    let mut desk = Desk::new(Level::Enforce).budget(Place::Project(project()), 95);
    (desk.pinned, desk.of_project) = (true, true);
    let pin = refused(&desk.some()).bound.pin.clone();
    assert_eq!(
        pin.map(|pin| (pin.rule, pin.project)),
        Some((rule(), Some(project())))
    );
    let mut desk = Desk::new(Level::Advise);
    (desk.failed, desk.of_project) = (Some(Tier::Standard), true);
    assert_eq!(
        words(&desk.some()),
        "The router places this worker at the tier deep, the model claude-opus-5-5, by the ladder of the rule reviewers."
    );
}

#[test]
fn each_tier_has_its_own_word() {
    let tiers = [
        Tier::Max,
        Tier::Deep,
        Tier::Standard,
        Tier::Fast,
        Tier::Bulk,
    ];
    assert_eq!(
        tiers.map(tier_name),
        ["max", "deep", "standard", "fast", "bulk"]
    );
}

#[test]
fn at_advise_the_coordinator_reads_the_placement_and_its_reason() {
    let got = Desk::new(Level::Advise).some();
    assert_eq!(
        words(&got),
        "The router places this worker at the tier deep, the model claude-opus-5-5, by the rule reviewers."
    );
    assert_eq!(decided(&got).level, Level::Advise);
    let lowered = Desk::new(Level::Advise).budget(Place::Project(project()), 95);
    assert_eq!(
        words(&lowered.some()),
        "The router places this worker at the tier standard, the model claude-sonnet-5-5, by the rule reviewers, which gives deep. That is lowered: the budget of the project's day leaves too little for it."
    );
    // What the spend leaves would do for `standard`, and what is held for other work leaves less.
    let mut held = Desk::new(Level::Advise).budget(Place::Project(project()), 95);
    held.held = micros(3_000_000);
    assert_eq!(
        words(&held.some()),
        "The router places this worker at the tier fast, the model haiku, by the rule reviewers, which gives deep. That is lowered: the budget of the project's day leaves too little for it, and the budget of the project's day holds $3.00 for work that has started and has not spent yet."
    );
    let mut unpriced = Desk::new(Level::Advise).budget(Place::Project(project()), 0);
    unpriced.priced = false;
    assert_eq!(
        words(&unpriced.some()),
        "The router places this worker at the tier standard, the model claude-sonnet-5-5, by the rule reviewers, which gives deep. That is lowered: its model has no price, and the budget of the project's day lets no such model through."
    );
    let mut plain = Desk::new(Level::Advise);
    plain.routed = false;
    assert!(words(&plain.some()).ends_with("by the default of the routes."));
}

#[test]
fn in_shadow_and_in_a_session_started_by_hand_nothing_becomes_of_a_spawn() {
    let spent = |level| Desk::new(level).budget(Place::Project(project()), 100);
    assert_eq!(Desk::new(Level::Shadow).outcome(), None);
    assert_eq!(spent(Level::Shadow).outcome(), None);
    for level in [Level::Advise, Level::Enforce] {
        for mut desk in [Desk::new(level), spent(level)] {
            desk.launched = false;
            assert_eq!(desk.outcome(), None, "{level:?}");
        }
    }
}

#[test]
fn a_reached_budget_refuses_a_worker_at_advise_and_at_enforce() {
    for level in [Level::Advise, Level::Enforce] {
        let got = Desk::new(level)
            .budget(Place::Project(project()), 100)
            .some();
        assert_eq!(
            got.becomes,
            Becomes::Refused(
                "Hive starts no worker here: the budget of the project's day leaves too little for it, $100.00 of $100.00 spent. The person changes the budget, or the work waits for the next day. The budget stands in acme/.hive/project.toml."
                    .to_owned()
            ),
            "{level:?}"
        );
        let refusal = refused(&got);
        assert_eq!(refusal.run, None);
        let reached = reached(refusal);
        assert_eq!(reached.budget, BudgetPlace::Project { project: project() });
        assert_eq!(reached.cap, micros(100_000_000));
        assert_eq!(reached.spent, micros(100_000_000));
        let day = reached
            .day
            .unwrap_or_else(|| panic!("a day of a project's budget"));
        assert!(day.from <= at() && at() < day.until, "{day:?}");
        // The refused work holds the budget as it stood, with the same day.
        let bound = &refusal.bound;
        assert_eq!(bound.place, BoundPlace::Project { project: project() });
        assert_eq!((bound.day, bound.cap), (Some(day), reached.cap));
        assert_eq!((&bound.cure, &bound.pin), (&BudgetCure::Cap, &None));
        assert_eq!(
            got.hold, None,
            "nothing is held for a worker that does not start"
        );
    }
}

#[test]
fn a_refusal_says_what_is_held_for_other_work_beside_what_is_spent() {
    let mut desk = Desk::new(Level::Enforce).budget(Place::Project(project()), 100);
    desk.held = micros(4_000_000);
    let got = desk.some();
    assert_eq!(
        words(&got),
        "Hive starts no worker here: the budget of the project's day leaves too little for it, $100.00 of $100.00 spent, and $4.00 held for other work. The person changes the budget, or the work waits for the next day. The budget stands in acme/.hive/project.toml."
    );
    assert_eq!(refused(&got).bound.held, micros(4_000_000));
}

#[test]
fn a_model_with_no_price_is_refused_for_the_price_and_names_no_reached_budget() {
    let desk = |spent: u64| {
        let mut desk = Desk::new(Level::Enforce).budget(Place::Project(project()), spent);
        (desk.priced, desk.pinned) = (false, true);
        desk.some()
    };
    let got = desk(0);
    assert_eq!(
        words(&got),
        "Hive starts no worker here: the model of the tier deep has no price, so the budget of the project's day does not let it through, $0.00 of $100.00 spent. The pin reviewers holds the tier deep: the person changes the pin or gives that model a price."
    );
    let refusal = refused(&got);
    assert_eq!(
        (&refusal.reached, &refusal.bound.cure),
        (&None, &BudgetCure::Price)
    );
    assert_eq!(refusal.refused(None).reached, None);
    // Where the cap is spent as well a higher one would not do either, and the budget is reached. The price
    // would not do alone, and both are said.
    let spent = desk(100);
    assert!(
        words(&spent).ends_with(" $100.00 of $100.00 spent. The person gives that model a price. The budget is reached as well, so the person also changes the budget, or the work waits for the next day. The budget stands in acme/.hive/project.toml."),
        "{spent:?}"
    );
    assert_eq!(refused(&spent).bound.cure, BudgetCure::Price);
    assert_eq!(reached(refused(&spent)).spent, micros(100_000_000));
}

#[test]
fn a_worker_on_an_account_that_its_project_does_not_allow_is_refused_at_enforce() {
    let desk = |level: Level, allowed: &'static str| {
        let mut desk = Desk::new(level);
        (desk.allowed, desk.known) = (Some(allowed), true);
        desk.some()
    };
    let got = desk(Level::Enforce, "client");
    assert_eq!(
        words(&got),
        "Hive starts no worker here: this session runs on an account that its project does not allow, and a worker runs on the account of its session. The person changes the accounts of the project, or the work goes on in a session on another account. The accounts of the project stand in acme/.hive/project.toml."
    );
    assert!(matches!(got.becomes, Becomes::Refused(_)));
    assert_eq!((got.record, got.hold), (None, None));
    let advised = desk(Level::Advise, "client");
    assert!(
        matches!(&advised.becomes, Becomes::Advised(text) if text.starts_with("The router would start no worker here: this session")),
        "{advised:?}"
    );
    assert_eq!(advised.record, None);
    let allowed = desk(Level::Enforce, "own");
    assert_eq!(allowed.becomes, dial("opus", Some("high")));
    assert_eq!(allowed.lists, OfLists::Asked);
    // Where nobody knows the account the worker starts, and the person is told.
    let mut unknown = Desk::new(Level::Enforce);
    unknown.allowed = Some("client");
    let unknown = unknown.some();
    assert_eq!(unknown.becomes, dial("opus", Some("high")));
    assert_eq!(unknown.lists, OfLists::Unknown);
}

#[test]
fn what_is_held_for_a_worker_is_the_price_of_the_model_that_it_starts_on() {
    let hold = |level: Level, asked: Option<&'static str>, spent: u64| {
        let mut desk = Desk::new(level).budget(Place::Project(project()), spent);
        desk.asked = asked;
        desk.some().hold
    };
    assert_eq!(hold(Level::Enforce, Some("haiku"), 0), dollars(9));
    assert_eq!(
        hold(Level::Enforce, None, 95),
        dollars(3),
        "the lowered tier"
    );
    // At advise the worker starts on the model that the coordinator asked for.
    assert_eq!(hold(Level::Advise, Some("haiku"), 0), dollars(1));
    assert_eq!(hold(Level::Advise, Some("other-large"), 0), None);
    assert_eq!(hold(Level::Advise, None, 0), None);
    // So does one that no tier has the money for, where no budget is reached.
    assert_eq!(hold(Level::Advise, Some("opus"), 99), dollars(9));
}

#[test]
fn the_budget_of_a_run_above_is_reached_in_that_run() {
    let [_, above] = runs();
    let got = Desk::new(Level::Enforce)
        .budget(Place::Run(above), 120)
        .some();
    let refusal = refused(&got);
    assert_eq!(refusal.run, Some(above));
    assert_eq!(reached(refusal).budget, BudgetPlace::Run {});
    assert_eq!(reached(refusal).day, None);
    assert_eq!(refusal.bound.place, BoundPlace::Run { run: above });
    assert_eq!(refusal.bound.day, None);
    assert_eq!(
        words(&got),
        "Hive starts no worker here: the budget of the run leaves too little for it, $120.00 of $100.00 spent. The person changes the budget."
    );
}

#[test]
fn a_pin_that_the_budget_does_not_lower_refuses_at_enforce_and_is_said_at_advise() {
    let desk = |level| {
        let mut desk = Desk::new(level).budget(Place::Project(project()), 95);
        desk.pinned = true;
        desk.some()
    };
    let enforced = desk(Level::Enforce);
    assert_eq!(
        words(&enforced),
        "Hive starts no worker here: the budget of the project's day leaves too little for it, $95.00 of $100.00 spent. The pin reviewers holds the tier deep: the person changes the pin or changes the budget, or the work waits for the next day. The budget stands in acme/.hive/project.toml."
    );
    let reached = EventId::new(at(), [9; RANDOM_BYTES]);
    let work = refused(&enforced).refused(Some(reached));
    assert_eq!(
        (work.reached, work.work),
        (Some(reached), BudgetWork::Worker)
    );
    assert_eq!((work.tier, &work.left_out[..]), (Tier::Deep, &[][..]));
    assert_eq!(
        work.bound.pin,
        Some(BudgetPin {
            rule: rule(),
            project: None
        })
    );
    let advised = desk(Level::Advise);
    assert!(
        matches!(&advised.becomes, Becomes::Advised(text) if text.starts_with("The router would start no worker here: the budget")),
        "{advised:?}"
    );
    assert_eq!(advised.record, None);
}

#[test]
fn an_amount_of_less_than_a_cent_is_said_as_that() {
    let amounts = [0, 1, 9_999, 10_000, 19_999].map(|amount| said(micros(amount)));
    assert_eq!(
        amounts,
        [
            "$0.00",
            "less than $0.01",
            "less than $0.01",
            "$0.01",
            "$0.01"
        ]
    );
}

/// The work that money is held for may never start, so no worker ends that hold: the words say when its time is over.
#[test]
fn the_words_say_since_when_money_is_held_and_how_long_it_counts_at_the_most() {
    let held = |seconds: i64| {
        let since = at().unix_millis() - seconds * 1_000;
        Some(Held {
            money: micros(1),
            since: Timestamp::from_unix_millis(since).expect("a time"),
        })
    };
    let ago = [
        // The clock was set back since the hold was taken.
        (-60, "less than a minute"),
        (59, "less than a minute"),
        (60, "1 minute"),
        (119, "1 minute"),
        (599, "9 minutes"),
    ];
    for (seconds, ago) in ago {
        assert_eq!(
            since_when(held(seconds), at()),
            format!(
                " The oldest of what is held was taken {ago} ago, and none of it counts for longer than 10 minutes."
            ),
            "{seconds}"
        );
    }
    assert_eq!(since_when(None, at()), "");
}

#[test]
fn money_held_for_other_work_refuses_a_worker_for_now_and_records_nothing() {
    let desk = |level: Level| {
        let mut desk = Desk::new(level).budget(Place::Project(project()), 60);
        desk.held = micros(40_000_000);
        desk.some()
    };
    let refused = desk(Level::Enforce);
    assert_eq!(
        refused.becomes,
        Becomes::Refused(
            "Hive starts no worker here yet: the budget of the project's day holds $40.00 for work that has started and has not spent yet, and leaves too little for it, $60.00 of $100.00 spent. The oldest of what is held was taken less than a minute ago, and none of it counts for longer than 10 minutes. That money is free again as that work spends it or ends, so ask again when a worker has finished or that time is over, and not at once, or the person changes the budget."
                .to_owned()
        )
    );
    let advised = desk(Level::Advise);
    assert!(
        matches!(&advised.becomes, Becomes::Advised(text) if text.starts_with("The router would start no worker here yet: the budget")),
        "{advised:?}"
    );
    assert_eq!((refused.record, advised.record), (None, None));
    assert_eq!((refused.since, advised.since), (Some(at()), None));
    // Money that is only held reaches no budget, also where it leaves nothing and the tier, which a pin
    // holds, costs more than what is not spent.
    let mut nothing = Desk::new(Level::Advise).budget(Place::Project(project()), 95);
    nothing.held = micros(5_000_000);
    nothing.pinned = true;
    let nothing = nothing.some();
    assert!(
        matches!(&nothing.becomes, Becomes::Advised(text) if text.starts_with("The router would start no worker here: ")),
        "{nothing:?}"
    );
}

#[test]
fn requests_of_unknown_cost_make_the_spend_a_least() {
    let mut desk = Desk::new(Level::Enforce).budget(Place::Project(project()), 100);
    desk.spent.unpriced = Count::new(4).unwrap_or_else(|error| panic!("a count: {error:?}"));
    let got = desk.some();
    assert!(
        words(&got)
            .contains("at least, with 4 requests of unknown cost, $100.00 of $100.00 spent."),
        "{got:?}"
    );
    assert_eq!(reached(refused(&got)).unpriced, desk.spent.unpriced);
    assert_eq!(refused(&got).bound.unpriced, desk.spent.unpriced);
}

/// The budget of the project's day with $40.00 spent, and 12 requests of a new model of unknown cost that
/// are taken to have cost so many dollars.
fn estimated(level: Level, estimate: u64) -> Desk {
    let mut desk = Desk::new(level).budget(Place::Project(project()), 40);
    desk.spent.unpriced = Count::new(12).unwrap_or_else(|error| panic!("a count: {error:?}"));
    desk.spent.estimate = micros(estimate * 1_000_000);
    desk.new = &["claude-opus-6"];
    desk
}

#[test]
fn a_model_with_no_price_reaches_a_cap_by_an_estimate_that_is_named_as_one() {
    for level in [Level::Advise, Level::Enforce] {
        let got = estimated(level, 60).some();
        assert_eq!(
            words(&got),
            "Hive starts no worker here: the budget of the project's day leaves too little for it, $40.00 of $100.00 spent, and an estimated $60.00 by the tokens that are known of 12 requests of unknown cost (claude-opus-6 at the price of claude-opus-5-5). The person changes the budget, or gives claude-opus-6 a price in the place of the estimate, or the work waits for the next day. The budget stands in acme/.hive/project.toml."
        );
        assert!(matches!(got.becomes, Becomes::Refused(_)), "{got:?}");
        // The log holds the money that is known and the count, and never the sum of the two.
        let refusal = refused(&got);
        assert_eq!(refusal.bound.cure, BudgetCure::Cap);
        let reached = reached(refusal);
        assert_eq!(
            (reached.spent, reached.unpriced.get()),
            (micros(40_000_000), 12)
        );
        assert_eq!(refusal.bound.spent, micros(40_000_000));
        // Each way out that it names starts a worker: a higher cap, a price by which the requests cost
        // less, and the next day.
        let mut raised = estimated(level, 60);
        raised.budget = raised.budget.map(|budget| Budget {
            cap: micros(200_000_000),
            ..budget
        });
        let mut next = estimated(level, 0);
        next.spent = Spent::NONE;
        for (way, desk) in [
            ("the cap", raised),
            ("a price", estimated(level, 30)),
            ("a day", next),
        ] {
            let got = desk.some();
            assert!(
                !matches!(got.becomes, Becomes::Refused(_)),
                "{way}: {got:?}"
            );
        }
    }
    // Where the money that is known has spent the cap alone, no price lets the work through. Where one
    // request is estimated and its model has a price by now, none is asked for.
    let mut spent = estimated(Level::Enforce, 60);
    spent.spent.money = micros(100_000_000);
    assert!(
        words(&spent.some())
            .contains("(claude-opus-6 at the price of claude-opus-5-5). The person changes the budget, or the work waits"),
        "{:?}",
        spent.some()
    );
    let mut later = estimated(Level::Enforce, 60);
    (later.new, later.spent.unpriced) = (&[], Count::new(1).unwrap_or(Count::ZERO));
    assert!(
        words(&later.some()).contains("and an estimated $60.00 by the tokens that are known of 1 request of unknown cost. The person changes the budget, or the work waits"),
        "{:?}",
        later.some()
    );
}

#[test]
fn an_estimate_is_said_where_it_lowers_a_tier_and_where_money_is_held() {
    let lowered = estimated(Level::Advise, 55).some();
    assert!(
        words(&lowered).ends_with(" That is lowered: the budget of the project's day leaves too little for it, with an estimated $55.00 by the tokens that are known of 12 requests of unknown cost (claude-opus-6 at the price of claude-opus-5-5) counted in."),
        "{lowered:?}"
    );
    let mut held = estimated(Level::Enforce, 50);
    held.held = micros(10_000_000);
    let held = held.some();
    assert!(
        words(&held).contains(" and leaves too little for it, $40.00 of $100.00 spent, and an estimated $50.00 by the tokens that are known of 12 requests of unknown cost (claude-opus-6 at the price of claude-opus-5-5)."),
        "{held:?}"
    );
    assert_eq!(held.record, None, "no budget is reached by what is held");
}

#[test]
fn a_worker_on_a_model_with_no_price_is_weighed_by_its_family_and_that_is_said() {
    let says = " The model claude-opus-6 has no price, so it is weighed at the price of claude-opus-4-1 until it has one.";
    let desk = |spent: u64| {
        let mut desk = Desk::new(Level::Enforce).budget(Place::Project(project()), spent);
        desk.models = ["other-large", "other-mid", "other-small"];
        (desk.asked, desk.new) = (Some("claude-opus-6"), &["claude-opus-6"]);
        desk
    };
    let last = desk(85).some();
    assert!(
        matches!(&last.becomes, Becomes::Advised(text) if text.ends_with(says)),
        "{last:?}"
    );
    assert_eq!(last.hold, dollars(15));
    let over = desk(86).some();
    assert!(
        matches!(&over.becomes, Becomes::Refused(text) if text.ends_with(says)),
        "{over:?}"
    );
    let mut known = desk(85);
    known.new = &[];
    assert!(!words(&known.some()).contains("weighed"));
}

/// A tier whose own model has no price, held for what it costs, says whose price that is, at each level and
/// in each way that a budget holds it, and once also where the worker would start on the same model.
#[test]
fn a_tier_that_is_held_at_the_price_of_another_model_says_whose() {
    let says = " The model claude-opus-6 has no price, so it is weighed at the price of claude-opus-4-1 until it has one.";
    let desk = |level: Level, spent: u64, held: u64| {
        let mut desk = Desk::new(level).budget(Place::Project(project()), spent);
        (desk.models[0], desk.new, desk.pinned) = ("claude-opus-6", &["claude-opus-6"], true);
        desk.held = micros(held * 1_000_000);
        desk
    };
    let times = |outcome: &Outcome, says: &str| words(outcome).matches(says).count();
    for level in [Level::Advise, Level::Enforce] {
        for (case, spent, held) in [("a cap", 95, 0), ("a hold", 60, 35)] {
            let mut of = desk(level, spent, held);
            let got = of.some();
            assert_eq!(times(&got, says), 1, "{level:?}, {case}: {got:?}");
            assert_eq!(
                matches!(got.becomes, Becomes::Refused(_)),
                level == Level::Enforce,
                "{level:?}, {case}: {got:?}"
            );
            of.asked = Some("claude-opus-6");
            let got = of.some();
            assert_eq!(times(&got, says), 1, "{level:?}, {case}: {got:?}");
            // The tier says no more where its model has a price.
            of.new = &[];
            let got = of.some();
            assert!(!words(&got).contains("weighed"), "{level:?}: {got:?}");
        }
        // A reached budget refuses it whatever it costs.
        let reached = desk(level, 100, 0).some();
        assert!(!words(&reached).contains("weighed"), "{reached:?}");
    }
    // A tier that is lowered, one that names its model by a short name, and one that is no way out for a
    // worker of whose model nobody knows anything.
    let mut lowered = desk(Level::Advise, 95, 0);
    lowered.pinned = false;
    let got = lowered.some();
    assert!(
        words(&got).ends_with(&format!(" leaves too little for it.{says}")),
        "{got:?}"
    );
    let mut named = desk(Level::Enforce, 95, 0);
    (named.models[0], named.new) = ("opus", &[]);
    let of_name = " The tier names its model as opus alone, so it is weighed at the price of claude-opus-4-1.";
    assert_eq!(times(&named.some(), of_name), 1, "{:?}", named.some());
    let mut fork = desk(Level::Enforce, 95, 0);
    fork.of = self::fork();
    let got = fork.some();
    assert!(
        matches!(&got.becomes, Becomes::Refused(text) if text.contains(" does not start here either: ") && text.contains(says)),
        "{got:?}"
    );
}

#[test]
fn a_tier_with_no_price_names_a_reached_budget_only_by_the_money_that_is_known() {
    let mut desk = estimated(Level::Enforce, 60);
    (desk.priced, desk.pinned) = (false, true);
    let refusal = refused(&desk.some()).clone();
    assert_eq!(
        (&refusal.bound.cure, &refusal.reached),
        (&BudgetCure::Price, &None)
    );
    // A price for the model of the tier would leave the budget reached by the estimate.
    let got = desk.some();
    assert!(
        words(&got).contains(" The budget is reached as well, so the person also changes the budget, or gives claude-opus-6 a price in the place of the estimate, or the work waits for the next day."),
        "{got:?}"
    );
    desk.spent.money = micros(100_000_000);
    assert!(refused(&desk.some()).reached.is_some());
}

#[test]
fn a_call_names_the_model_of_a_tier_only_by_a_name_that_gives_it() {
    for (model, gives, wanted) in [
        ("claude-opus-5-5", GIVES, Some("opus")),
        ("claude-sonnet-5-5", GIVES, Some("sonnet")),
        ("claude-fable-5-2", GIVES, Some("fable")),
        // The version of the harness, or the agent that spawns, gives another of the family.
        ("claude-opus-5-6", GIVES, None),
        ("claude-opus-4-1", GIVES, None),
        ("claude-opus-5-5", &[("opus", "claude-opus-4-7")], None),
        (
            "claude-opus-4-7",
            &[("opus", "claude-opus-4-7")],
            Some("opus"),
        ),
        // Nobody can say what a name gives, as to an agent that is known by the short name alone.
        ("claude-opus-5-5", &[], None),
        // The dial of the tier is the short name itself, and the call says as much as it does.
        ("opus", GIVES, Some("opus")),
        ("opus", &[], None),
        ("other-large", GIVES, None),
    ] {
        let mut desk = Desk::new(Level::Enforce);
        (desk.models[0], desk.gives) = (model, gives);
        let got = desk.some();
        let level = decided(&got).level;
        match wanted {
            Some(name) => {
                assert_eq!(got.becomes, dial(name, Some("high")), "{model}: {gives:?}");
                assert_eq!(level, Level::Enforce, "{model}: {gives:?}");
            }
            None => {
                assert_eq!(
                    words(&got),
                    format!(
                        "The router places this worker at the tier deep, the model {model}, by the rule reviewers. No name that a call can give is sure to start that model here, so the worker starts as it was asked for."
                    )
                );
                assert_eq!(level, Level::Advise, "{model}: {gives:?}");
            }
        }
        // A definition that Hive wrote names the model by its id, so the tier is applied. One that
        // names a short name says as much as a call by that name does, and no more.
        desk.defined = Some((model, Some("high")));
        let got = desk.some();
        let level = decided(&got).level;
        if (model, gives.is_empty()) == ("opus", true) {
            assert!(matches!(got.becomes, Becomes::Advised(_)), "{got:?}");
            assert_eq!(level, Level::Advise);
        } else {
            assert_eq!(got.becomes, Becomes::Defined, "{model}: {gives:?}");
            assert_eq!(level, Level::Enforce, "{model}: {gives:?}");
        }
    }
}

#[test]
fn a_short_name_in_a_call_is_weighed_as_the_model_that_it_gives() {
    let desk = |level: Level, gives: &'static [(&'static str, &'static str)], spent: u64| {
        let mut desk = Desk::new(level).budget(Place::Project(project()), spent);
        desk.models = ["other-large", "other-mid", "other-small"];
        (desk.asked, desk.gives) = (Some("sonnet"), gives);
        desk.some()
    };
    let fits = desk(Level::Enforce, GIVES, 97);
    assert!(matches!(fits.becomes, Becomes::Advised(_)), "{fits:?}");
    assert_eq!(fits.hold, dollars(3));
    let over = desk(Level::Enforce, GIVES, 98);
    assert!(matches!(over.becomes, Becomes::Refused(_)), "{over:?}");
    assert_eq!(refused(&over).bound.cure, BudgetCure::Cap);
    let unpriced = desk(Level::Enforce, &[("sonnet", "other-new")], 0);
    assert!(
        words(&unpriced).starts_with(
            "Hive starts no worker here: the model other-new that it would start on has no price,"
        ),
        "{unpriced:?}"
    );
    // Where nobody can say what it gives, it is weighed at a price of another of its family, which the coordinator
    // reads: here one of four dollars.
    let so = " Nobody can say which model sonnet gives here, so it is weighed at the price of claude-sonnet-4-1.";
    let last = desk(Level::Enforce, &[], 96);
    assert!(
        matches!(&last.becomes, Becomes::Advised(text) if text.ends_with(so)),
        "{last:?}"
    );
    assert_eq!(
        (decided(&last).level, last.hold),
        (Level::Advise, dollars(4))
    );
    let over = desk(Level::Enforce, &[], 97);
    assert!(
        matches!(&over.becomes, Becomes::Refused(text) if text.contains(" leaves too little for it, $97.00 of $100.00 spent.") && text.ends_with(so)),
        "{over:?}"
    );
    assert_eq!(refused(&over).bound.cure, BudgetCure::Cap);
    let advised = desk(Level::Advise, &[], 97);
    assert!(words(&advised).ends_with(so), "{advised:?}");
    assert_eq!(advised.hold, dollars(4));
    // It is weighed by nothing where no budget holds the work, and by its own price where it is known.
    let mut free = Desk::new(Level::Enforce);
    (free.asked, free.gives) = (Some("sonnet"), &[]);
    assert!(!words(&free.some()).contains("weighed"));
    assert!(!words(&fits).contains("weighed"), "{fits:?}");
}

#[test]
fn the_model_that_a_worker_starts_on_is_weighed_against_each_budget() {
    // The budgets of the runs are asked first and those of the projects after them, so each of the two
    // is once the one that leaves too little, beside one that leaves enough.
    let [run, _] = runs();
    let of_run = (Place::Run(run), BoundPlace::Run { run });
    let of_project = (
        Place::Project(project()),
        BoundPlace::Project { project: project() },
    );
    for ((wide, _), (tight, place), said) in [
        (
            of_project.clone(),
            of_run.clone(),
            "the budget of the run leaves too little for it, $41.00 of $45.00 spent. The person changes the budget.",
        ),
        (
            of_run,
            of_project,
            "the budget of the project's day leaves too little for it, $41.00 of $45.00 spent. The person changes the budget, or the work waits for the next day. The budget stands in acme/.hive/project.toml.",
        ),
    ] {
        let mut desk = Desk::new(Level::Enforce).budget(wide, 41);
        desk.models = ["other-large", "other-mid", "other-small"];
        desk.asked = Some("opus");
        assert!(matches!(desk.some().becomes, Becomes::Advised(_)));
        desk.beside = Some(Budget {
            place: tight,
            cap: micros(45_000_000),
        });
        let got = desk.some();
        assert_eq!(words(&got), format!("Hive starts no worker here: {said}"));
        assert_eq!(refused(&got).bound.place, place);
    }
}

#[test]
fn the_day_of_a_refusal_is_one_of_the_persons_zone() {
    let day = |zone: &'static str| {
        let mut desk = Desk::new(Level::Enforce).budget(Place::Project(project()), 100);
        desk.zone = zone;
        let got = desk.some();
        let refusal = refused(&got);
        let day = reached(refusal).day;
        assert_eq!(refusal.bound.day, day, "{zone}");
        day.unwrap_or_else(|| panic!("a day of a project's budget"))
    };
    let (utc, east) = (day("UTC"), day("Asia/Tokyo"));
    // A day of nine hours east begins nine hours before the one of the same date in UTC.
    let hours = |from: Timestamp| from.unix_millis() / 3_600_000 % 24;
    assert_eq!((hours(utc.from), hours(east.from)), (0, 15));
    assert!(east.from <= at() && at() < east.until, "{east:?}");
}

/// A command may have set it, and then no file says whose it is.
#[test]
fn a_budget_of_another_project_is_named_by_its_file_and_else_by_its_id() {
    let by_file = "of group/.hive/project.toml".to_owned();
    // What a terminal would not show of a name is shown.
    let hidden = "of g\\u{202e}\\u{7}/.hive/project.toml".to_owned();
    for (above, folder, named) in [
        (None, "group", over().to_string()),
        (Some("client"), "group", by_file),
        (Some("client"), "g\u{202e}\u{7}", hidden),
    ] {
        let mut desk = Desk::new(Level::Enforce).budget(Place::Project(over()), 100);
        (desk.above, desk.above_in) = (above, folder);
        let got = desk.some();
        let says = format!(
            "Hive starts no worker here: the budget of the day of the project {named} leaves too little for it, $100.00 of $100.00 spent."
        );
        assert!(words(&got).starts_with(&says), "{got:?}");
    }
}

#[test]
fn a_reached_budget_refuses_a_worker_at_each_level_whatever_account_it_runs_on() {
    let [run, above] = runs();
    for level in [Level::Advise, Level::Enforce] {
        for (place, named) in [
            (Place::Project(project()), "the budget of the project's day"),
            (Place::Run(run), "the budget of the run"),
            (Place::Run(above), "the budget of the run"),
            (Place::Account(own().id), "the budget of the account's day"),
        ] {
            for spent in [100, 500] {
                let mut desk = Desk::new(level).budget(place, spent);
                (desk.allowed, desk.known) = (Some("client"), true);
                desk.asked = Some("opus");
                let got = desk.some();
                let case = format!("{level:?}, {named}, {spent}");
                assert!(
                    words(&got).starts_with(&format!(
                        "Hive starts no worker here: {named} leaves too little for it, ${spent}.00 of $100.00 spent."
                    )),
                    "{case}: {got:?}"
                );
                assert_eq!(refused(&got).tier, Tier::Deep, "{case}");
                assert!(refused(&got).reached.is_some(), "{case}");
                assert_eq!(got.hold, None, "{case}");
            }
        }
    }
}

#[test]
fn a_refusal_names_the_file_whose_list_rules_out_the_account_of_the_session() {
    let mut desk = Desk::new(Level::Enforce);
    (desk.allowed, desk.known) = (Some("client"), true);
    desk.above = Some("own");
    // The file of the project above lets the account through, so it is not the one to change.
    let says = |file: &str| format!(" The accounts of the project stand in {file}.");
    assert!(
        words(&desk.some()).ends_with(&says("acme/.hive/project.toml")),
        "{:?}",
        desk.some()
    );
    (desk.allowed, desk.above) = (Some("own"), Some("client"));
    assert!(
        words(&desk.some()).ends_with(&says("group/.hive/project.toml")),
        "{:?}",
        desk.some()
    );
}

#[test]
fn routes_that_do_not_read_are_said_and_are_no_way_past_a_budget() {
    let desk = |level: Level, spent: u64, held: u64| {
        let mut desk = Desk::new(level).budget(Place::Project(project()), spent);
        desk.held = micros(held * 1_000_000);
        desk.routes = false;
        desk.asked = Some("opus");
        desk.some()
    };
    let says = "The router places this worker nowhere, so it starts as it was asked for: nobody knows the routes of its project, since a file of them does not read, or the checkout of its session is of another project now.";
    for level in [Level::Advise, Level::Enforce] {
        let fits = desk(level, 91, 0);
        assert_eq!(fits.becomes, Becomes::Advised(says.to_owned()), "{level:?}");
        assert_eq!(fits.record, Some(Record::NoRoutes), "{level:?}");
        assert_eq!(fits.hold, dollars(9), "{level:?}");
        // A reached budget refuses it at each level.
        let reached = desk(level, 100, 0);
        assert!(
            words(&reached).starts_with(
                "Hive starts no worker here: the budget of the project's day leaves too little for it, $100.00 of $100.00 spent."
            ),
            "{level:?}: {reached:?}"
        );
        assert_eq!((&reached.record, reached.hold), (&None, None), "{level:?}");
        // The log says that it is reached, and no refusal, which would name a tier.
        assert_eq!(alone(&reached), Some((100, None)), "{level:?}");
        assert_eq!(alone(&fits), None, "{level:?}");
    }
    // So does one that is reached beside another that is not.
    let [run, _] = runs();
    for level in [Level::Advise, Level::Enforce] {
        let mut both = Desk::new(level).budget(Place::Run(run), 60);
        both.routes = false;
        both.asked = Some("opus");
        assert_eq!(both.some().record, Some(Record::NoRoutes), "{level:?}");
        both.beside = Some(Budget {
            place: Place::Project(project()),
            cap: micros(60_000_000),
        });
        let got = both.some();
        assert!(
            words(&got).starts_with(
                "Hive starts no worker here: the budget of the project's day leaves too little for it, $60.00 of $60.00 spent."
            ),
            "{level:?}: {got:?}"
        );
    }
    // One that leaves too little for the worker is reached for it, and one that money is held in is not.
    let over = desk(Level::Enforce, 92, 0);
    assert!(matches!(over.becomes, Becomes::Refused(_)), "{over:?}");
    assert_eq!(alone(&over), Some((92, None)));
    let waits = desk(Level::Enforce, 60, 35);
    assert!(waits.since.is_some(), "{waits:?}");
    assert_eq!(alone(&waits), None);
    let mut of_run = Desk::new(Level::Enforce).budget(Place::Run(run), 100);
    of_run.routes = false;
    assert_eq!(alone(&of_run.some()), Some((100, Some(run))));
    // Where the rules give a tier, the refusal says it all.
    of_run.routes = true;
    let refusal = of_run.some();
    assert!(refused(&refusal).reached.is_some(), "{refusal:?}");
    assert_eq!(alone(&refusal), None);
    assert_eq!(desk(Level::Advise, 92, 0).record, Some(Record::NoRoutes));
}

/// A session can write a file of routes that never loads, so its worker does not start as it was asked
/// for: at `enforce` it waits, and the coordinator reads which file.
#[test]
fn a_worker_whose_routes_nobody_knows_waits_at_enforce_and_reads_the_file() {
    const WHY: &str = "the router file tree/.hive/router.toml never loaded, so nobody knows which rule holds this work.";
    let desk = |level: Level, spent: u64| {
        let mut desk = Desk::new(level).budget(Place::Project(project()), spent);
        desk.asked = Some("opus");
        desk.waits = Some(Why::NeverLoaded {
            file: "tree/.hive/router.toml".to_owned(),
        });
        desk
    };
    let refused = desk(Level::Enforce, 0).some();
    let says = format!(
        "Hive starts no worker here yet: {WHY} Tell the person, who mends it: the same call starts the worker then."
    );
    assert_eq!(refused.becomes, Becomes::Refused(says));
    // The run stays in its project where the file of its checkout declares another one.
    let mut unknown = desk(Level::Enforce, 0);
    let file = "tree/.hive/project.toml".to_owned();
    unknown.waits = Some(Why::Unknown { file });
    assert_eq!(
        words(&unknown.some()),
        "Hive starts no worker here yet: Hive reads no declaration of the project of this work in tree/.hive/project.toml, so nobody knows which rule holds this work. Tell the person, who mends it. The same call starts the worker then where this session is filed under the project of its folder. One that began while the files stood so may not be, and a new session there is needed for it. Where that file reads and declares another project now, a new session there is placed by it. Where the person took it away for good, the person takes the entry of its checkout out of checkouts.json in the home while the daemon is stopped, and starts a new session there."
    );
    // Where that file is there and does not load, the words say what is wrong with it.
    unknown.unread = &["tree/.hive/project.toml"];
    let told = words(&unknown.some()).to_owned();
    let says = "which rule holds this work. The project file tree/.hive/project.toml does not load: expected a name (line 3). `hive check`, run in the folder of the checkout that such a file lies in, shows every problem of it, with its line. Tell the person, who mends it. ";
    assert!(told.contains(says), "{told}");
    unknown.unread = &[];
    // Two clones disagree. The words name both files and what the one says otherwise than the other, once.
    const OTHER: &str =
        "the project file one/.hive/project.toml declares this id with another parent";
    unknown.left_out = &[
        ("two/.hive/project.toml", Code::DuplicateId, OTHER),
        ("two/.hive/project.toml", Code::DuplicateId, OTHER),
    ];
    let says = format!(
        "Hive starts no worker here yet: Hive reads no declaration of the project of this work in tree/.hive/project.toml, so nobody knows which rule holds this work. The project file two/.hive/project.toml is left out of the tree of the projects: {OTHER}. Tell the person, who mends it. The same call starts the worker then where this session is filed under the project of its folder. One that began while the files stood so may not be, and a new session there is needed for it."
    );
    assert_eq!(words(&unknown.some()), says);
    assert_eq!(refused.record, Some(Record::NoRoutes));
    // Nothing is held for it, and no money is waited for.
    assert_eq!((refused.hold, refused.since), (None, None));

    let advice = format!("The router would start no worker here yet: {WHY}");
    let advised = desk(Level::Advise, 0).some();
    assert_eq!(advised.becomes, Becomes::Advised(advice.clone()));
    assert_eq!(advised.record, Some(Record::NoRoutes));
    assert_eq!(advised.hold, dollars(9));
    // The placement of a fork is never applied.
    let mut of_fork = desk(Level::Enforce, 0);
    of_fork.of = fork();
    assert_eq!(of_fork.some().becomes, Becomes::Advised(advice));

    // A reached budget is said before it, at each level.
    for level in [Level::Advise, Level::Enforce] {
        let reached = desk(level, 100).some();
        let says = "Hive starts no worker here: the budget of the project's day leaves too little";
        assert!(words(&reached).starts_with(says), "{level:?}: {reached:?}");
    }
    // So is an account that the project may not use, and a worker in the cloud that a budget holds.
    let mut other = desk(Level::Enforce, 0);
    (other.allowed, other.known) = (Some("client"), true);
    assert!(!words(&other.some()).contains("router.toml"));
    let mut cloud = desk(Level::Enforce, 0);
    cloud.cloud = true;
    assert!(!words(&cloud.some()).contains("router.toml"));

    // Nothing places the workers of a script, and nothing becomes of a spawn in shadow or in a session
    // of the person.
    let mut script = desk(Level::Enforce, 0);
    script.script = true;
    assert_eq!(script.outcome(), None);
    assert_eq!(desk(Level::Shadow, 0).outcome(), None);
    let mut by_hand = desk(Level::Enforce, 0);
    by_hand.launched = false;
    assert_eq!(by_hand.outcome(), None);
}

/// A session that began while the files left its project open is filed under none, or under another one, and waits on
/// once they are mended. So the words promise that the same call starts the worker for no more than is so.
#[test]
fn the_same_call_is_promised_for_a_router_file_alone_and_else_by_the_project_of_the_session() {
    const TREE: &str = "tree/.hive/project.toml";
    const ALWAYS: &str = " Tell the person, who mends it: the same call starts the worker then.";
    const WHERE: &str = " Tell the person, who mends it. The same call starts the worker then where this session is filed under the project of its folder. One that began while the files stood so may not be, and a new session there is needed for it.";
    let path = |text: &str| ProjectPath::new(text).expect("a path");
    let file = || TREE.to_owned();
    let moved = |now: Now| Why::Moved {
        project: path("shop"),
        now,
    };
    let rows = [
        (Why::NeverLoaded { file: file() }, ALWAYS),
        (Why::Unknown { file: file() }, WHERE),
        (
            Why::Undeclared {
                parent: path("acme"),
            },
            WHERE,
        ),
        (Why::Disagree, WHERE),
        (moved(Now::At(path("till"))), WHERE),
        (moved(Now::Gone), WHERE),
        (moved(Now::Open), WHERE),
        (Why::Forgotten { file: file() }, WHERE),
    ];
    for (why, says) in rows {
        let mut desk = Desk::new(Level::Enforce);
        desk.waits = Some(why.clone());
        let words = words(&desk.some()).to_owned();
        assert_eq!(
            words.matches("the same call").count(),
            usize::from(says == ALWAYS),
            "{words}"
        );
        assert!(words.contains(says), "{why:?}: {words}");
        // Beside files that disagree a session may be filed under none, whatever the reason is.
        desk.left_out = &[(TREE, Code::DuplicateId, "it disagrees")];
        let words = self::words(&desk.some()).to_owned();
        assert!(words.ends_with(WHERE), "{why:?}: {words}");
    }
}

/// Of many files the words name the first and say how many more there are, where the worker starts and where it waits.
#[test]
fn a_worker_reads_the_first_files_and_how_many_more_there_are() {
    for waits in [None, Some(Why::Disagree)] {
        let mut desk = Desk::new(Level::Enforce).budget(Place::Project(project()), 0);
        (desk.routes, desk.asked, desk.waits) = (false, Some("opus"), waits);
        desk.unread = &[
            "clone-1/project.toml",
            "clone-2/project.toml",
            "clone-3/project.toml",
            "clone-4/project.toml",
            "clone-5/project.toml",
            "clone-6/project.toml",
        ];
        let words = self::words(&desk.some()).to_owned();
        assert_eq!(words.matches("does not load: ").count(), 5, "{words}");
        assert!(
            words.contains("1 more project file is not named here."),
            "{words}"
        );
    }
}

/// A session gave the file of its worktree another name: the file reads, and says another thing than the
/// one of the main checkout.
#[test]
fn a_project_file_that_disagrees_is_named_with_what_it_says_and_never_as_one_that_does_not_read() {
    const TREE: &str = "tree/.hive/project.toml";
    const WHY: &str = "the project file main/.hive/project.toml declares this id with another name";
    let desk = |asked: Option<&'static str>, spent: u64| {
        let mut desk = Desk::new(Level::Enforce).budget(Place::Project(project()), spent);
        (desk.routes, desk.asked) = (false, asked);
        desk.left_out = &[
            (TREE, Code::DuplicateId, WHY),
            (TREE, Code::DuplicateId, WHY),
        ];
        desk
    };
    let named = format!(
        "The project file {TREE} is left out of the tree of the projects: {WHY}. So the worker was held to what each project file says that reads, and nobody knows whether more holds it. Who changed the file corrects it."
    );
    let routes = "nobody knows the routes of its project, since its project files disagree.";
    let starts = desk(Some("opus"), 0).some();
    let says = format!(
        "The router places this worker nowhere, so it starts as it was asked for: {routes} {named}"
    );
    assert_eq!(starts.becomes, Becomes::Advised(says.clone()));
    // So is one that names a parent which no file declares.
    let mut alone = desk(Some("opus"), 0);
    alone.left_out = &[(TREE, Code::UnknownParent, WHY)];
    assert_eq!(alone.some().becomes, Becomes::Advised(says));
    // With no tier and no name in its call nobody knows its model, and the refusal says why it has none.
    let refused = desk(None, 0).some();
    assert!(
        matches!(refused.becomes, Becomes::Refused(_)),
        "{refused:?}"
    );
    let says = format!(" The router has no tier for it: {routes} {named}");
    assert!(words(&refused).ends_with(&says), "{refused:?}");
    // One that does not read beside it is named as such.
    let mut both = desk(Some("opus"), 0);
    both.unread = &[UNREAD];
    let both = both.some();
    let unread = format!(
        "The project file {UNREAD} does not load: expected a name (line 3). So the worker was held to no"
    );
    assert!(words(&both).contains(&named), "{both:?}");
    assert!(words(&both).contains(&unread), "{both:?}");
    // A reached budget holds it as any other.
    let reached = desk(Some("opus"), 100).some();
    assert!(
        matches!(reached.becomes, Becomes::Refused(_)),
        "{reached:?}"
    );
}

#[test]
fn routes_that_do_not_read_are_no_way_past_the_accounts_of_the_project() {
    let desk = |level: Level, allowed: &'static str| {
        let mut desk = Desk::new(level).budget(Place::Project(project()), 0);
        (desk.allowed, desk.known) = (Some(allowed), true);
        (desk.routes, desk.asked) = (false, Some("opus"));
        desk
    };
    let why = "this session runs on an account that its project does not allow, and a worker runs on the account of its session. The person changes the accounts of the project, or the work goes on in a session on another account. The accounts of the project stand in acme/.hive/project.toml.";
    let refused = desk(Level::Enforce, "client").some();
    let says = format!("Hive starts no worker here: {why}");
    assert_eq!(refused.becomes, Becomes::Refused(says));
    assert_eq!((refused.record, refused.hold), (None, None));
    assert_eq!(refused.lists, OfLists::Asked);
    let advised = desk(Level::Advise, "client").some();
    let says = format!("The router would start no worker here: {why}");
    assert_eq!(advised.becomes, Becomes::Advised(says));
    assert_eq!(advised.record, Some(Record::NoRoutes));
    assert_eq!((advised.hold, advised.lists), (dollars(9), OfLists::Asked));
    for level in [Level::Advise, Level::Enforce] {
        // The list of a project above rules it out as well.
        let mut above = desk(level, "own");
        above.above = Some("client");
        assert!(
            words(&above.some())
                .ends_with(" The accounts of the project stand in group/.hive/project.toml."),
            "{level:?}"
        );
        // A reached budget is said before the list.
        let mut spent = desk(level, "client");
        spent.spent.money = micros(100_000_000);
        assert!(
            words(&spent.some()).starts_with(
                "Hive starts no worker here: the budget of the project's day leaves too little for it"
            ),
            "{level:?}"
        );
        // An account that the list lets through, and one that nobody knows, start.
        let allowed = desk(level, "own").some();
        let mut unknown = desk(level, "client");
        unknown.known = false;
        let unknown = unknown.some();
        for (got, lists) in [(allowed, OfLists::Asked), (unknown, OfLists::Unknown)] {
            assert!(matches!(got.becomes, Becomes::Advised(_)), "{got:?}");
            assert_eq!(got.record, Some(Record::NoRoutes), "{level:?}");
            assert_eq!((got.hold, got.lists), (dollars(9), lists), "{level:?}");
        }
    }
}

#[test]
fn each_way_out_that_a_refusal_for_a_missing_price_names_starts_a_worker() {
    let desk = |asked: Option<&'static str>, spent: u64| {
        let mut desk = Desk::new(Level::Enforce).budget(Place::Project(project()), spent);
        desk.models = ["other-large", "other-mid", "other-small"];
        desk.asked = asked;
        desk
    };
    let haiku: &'static [(&'static str, &'static str)] = &[("haiku", "claude-haiku-5-5")];
    let new: &'static [(&'static str, &'static str)] = &[
        ("haiku", "other-new"),
        ("opus", "other-new"),
        ("sonnet", "other-new"),
    ];
    for (asked, spent, gives, names) in [
        // What is left decides which names help: nine dollars, eight and two.
        (None, 91, GIVES, "opus, sonnet or haiku"),
        (None, 92, GIVES, "sonnet or haiku"),
        (None, 98, GIVES, "haiku"),
        (Some("other-new"), 98, GIVES, "haiku"),
        // Where nobody can say what a name gives each is weighed at a price of its family.
        (None, 85, &[], "opus, sonnet or haiku"),
        (None, 86, &[], "sonnet or haiku"),
        (None, 97, &[], "haiku"),
        (Some("fable"), 97, &[], "haiku"),
        (Some("other-new"), 86, haiku, "sonnet or haiku"),
        // Nothing is left for the cheapest, or nobody knows a price of any model that a name gives.
        (None, 100, GIVES, ""),
        (None, 0, new, ""),
        (Some("other-new"), 0, new, ""),
        (Some("fable"), 0, new, ""),
    ] {
        let mut desk = desk(asked, spent);
        desk.gives = gives;
        let got = desk.some();
        let case = format!("{asked:?}, {spent}, {gives:?}");
        assert!(
            matches!(got.becomes, Becomes::Refused(_)),
            "{case}: {got:?}"
        );
        let starts = format!("orker starts where its call names {names}.");
        assert_eq!(
            words(&got).ends_with(&starts),
            !names.is_empty(),
            "{case}: {got:?}"
        );
        assert_eq!(
            words(&got).contains("its call names"),
            !names.is_empty(),
            "{case}: {got:?}"
        );
        // A call of each name that it says starts a worker, and of any other none.
        for (name, _) in GIVES {
            desk.asked = Some(name);
            let starts = matches!(desk.some().becomes, Becomes::Advised(_));
            assert_eq!(starts, names.contains(name), "{case}: {name}");
        }
    }
}

#[test]
fn a_refusal_for_a_missing_price_says_whose_price_it_is_and_what_lets_a_worker_through() {
    let desk = |asked: Option<&'static str>, spent: u64, held: u64| {
        let mut desk = Desk::new(Level::Enforce).budget(Place::Project(project()), spent);
        desk.models = ["other-large", "other-mid", "other-small"];
        (desk.asked, desk.held, desk.gives) = (asked, micros(held * 10_000), &[]);
        desk
    };
    let through = "so the budget of the project's day does not let it through";
    let unknown = format!("nobody knows the model that it would start on, {through}");
    let fable = format!(
        "nobody can say which model fable gives here, and none of that family has a price, {through}"
    );
    let new = format!("the model other-new that it would start on has no price, {through}");
    let (a, of) = ("$97.00 of $100.00 spent", "The person gives");
    // Without routes the refusal says why the router has no tier, which would have given a model.
    let no_tier = " The router has no tier for it: nobody knows the routes of its project, since a file of them does not read, or the checkout of its session is of another project now.";
    for (asked, spent, held, of, says) in [
        (
            None,
            97,
            0,
            WorkerType::Plain,
            format!("{unknown}, {a}. A worker starts where its call names haiku."),
        ),
        (
            Some("fable"),
            97,
            0,
            WorkerType::Plain,
            format!(
                "{fable}, {a}. {of} a model of that family a price, or a worker starts where its call names haiku."
            ),
        ),
        (
            Some("other-new"),
            97,
            0,
            WorkerType::Plain,
            format!(
                "{new}, {a}. {of} that model a price, or a worker starts where its call names haiku."
            ),
        ),
        // What the call of a fork names helps nothing, so another worker is named with it.
        (
            None,
            97,
            0,
            fork(),
            format!("{unknown}, {a}. A worker that is no fork starts where its call names haiku."),
        ),
        (
            Some("other-new"),
            97,
            0,
            fork(),
            format!(
                "{new}, {a}. {of} that model a price, or a worker that is no fork starts where its call names haiku."
            ),
        ),
        // So does a call whose type reads, where nobody can say what one that does not read starts.
        (
            None,
            97,
            0,
            WorkerType::Unread,
            format!(
                "{unknown}, {a}. A worker of a type that reads starts where its call names haiku."
            ),
        ),
        // Fifty cents are left beside what is held, and no model costs as little. A router that places
        // the worker says so before, so here its routes do not read.
        (
            None,
            97,
            250,
            WorkerType::Plain,
            format!(
                "{unknown}, {a}, and $2.50 held for other work. No model that its call can name fits either: the budget of the project's day holds $2.50 for work that has started and has not spent yet, and leaves too little for it, {a}. The oldest of what is held was taken less than a minute ago, and none of it counts for longer than 10 minutes."
            ),
        ),
        (
            Some("other-new"),
            97,
            250,
            WorkerType::Plain,
            format!("{new}, {a}, and $2.50 held for other work. {of} that model a price."),
        ),
    ] {
        let mut desk = desk(asked, spent, held);
        (desk.of, desk.routes) = (of, held == 0);
        let got = desk.some();
        let more = if held == 0 { "" } else { no_tier };
        assert_eq!(
            got.becomes,
            Becomes::Refused(format!("Hive starts no worker here: {says}{more}"))
        );
        assert_eq!((got.record, got.hold), (None, None), "{says}");
    }
    let mut nothing = desk(None, 0, 0);
    nothing.gives = &[
        ("haiku", "other-new"),
        ("opus", "other-new"),
        ("sonnet", "other-new"),
    ];
    let nothing = nothing.some();
    assert!(
        words(&nothing).ends_with(" $0.00 of $100.00 spent. The person gives the models a price."),
        "{nothing:?}"
    );
    let mut half = desk(None, 99, 0);
    half.routes = false;
    half.spent.money = micros(99_500_000);
    let half = half.some();
    assert!(
        words(&half).ends_with(&format!(" No model that its call can name fits either: the budget of the project's day leaves too little for it, $99.50 of $100.00 spent. The person changes the budget, or the work waits for the next day. The budget stands in acme/.hive/project.toml.{no_tier}")),
        "{half:?}"
    );
}

/// Its requests stand in no transcript of this machine, so a budget would never stop it.
#[test]
fn a_worker_in_the_cloud_is_refused_where_a_budget_holds_it_and_is_never_given_a_tier() {
    let both = |desk: Desk| {
        let mut cloud = Desk {
            cloud: true,
            ..desk
        };
        let of_cloud = cloud.some();
        cloud.cloud = false;
        (of_cloud, cloud.some())
    };
    let run = || Place::Run(runs()[0]);
    let so = "its call runs it in the cloud, where nobody can count what it spends, and the budget of the run holds this work. The same call without the isolation remote asks for a worker here, which each budget counts.";
    // The budget has nearly everything left, and the model of the call would fit.
    let with = |level: Level| {
        let mut desk = Desk::new(level).budget(run(), 1);
        desk.asked = Some("haiku");
        desk
    };
    let (got, _) = both(with(Level::Enforce));
    assert_eq!(
        got.becomes,
        Becomes::Refused(format!("Hive starts no worker here: {so}"))
    );
    assert_eq!((&got.record, got.hold, &got.unasked), (&None, None, &None));
    // Of several budgets it names the one nearest to the work, in whichever order they are given: the one
    // of its run before the one of the day of its project.
    let of_day = Budget {
        place: Place::Project(project()),
        cap: micros(50_000_000),
    };
    for turned in [false, true] {
        let mut several = with(Level::Enforce);
        several.beside = Some(of_day);
        if turned {
            (several.budget, several.beside) = (several.beside, several.budget);
        }
        let (got, _) = both(several);
        assert!(words(&got).ends_with(so), "turned {turned}: {got:?}");
    }
    let (got, here) = both(with(Level::Advise));
    assert_eq!(words(&got), format!("{} But {so}", words(&here)));
    assert_eq!(got.record, here.record, "what is advised is decided");
    assert_eq!(
        (got.hold, here.hold),
        (None, dollars(1)),
        "no request ends it"
    );
    // Where no budget holds the work nothing is said of it, and at enforce the tier is not applied.
    let free = |level: Level| {
        let mut desk = Desk::new(level);
        desk.asked = Some("haiku");
        desk
    };
    let (got, here) = both(free(Level::Advise));
    assert_eq!((&got.becomes, &got.record), (&here.becomes, &here.record));
    let (got, here) = both(free(Level::Enforce));
    assert_eq!(here.becomes, dial("opus", Some("high")));
    assert!(words(&got).ends_with(" Nobody can say that the call sets this tier for a worker in the cloud, so the worker starts as it was asked for."), "{got:?}");
    assert_eq!(decided(&got).level, Level::Advise);
    let mut defined = free(Level::Enforce);
    defined.defined = Some(("claude-opus-5-5", Some("high")));
    let (got, here) = both(defined);
    assert_eq!(here.becomes, Becomes::Defined);
    assert_eq!(decided(&got).level, Level::Advise);
}

#[test]
fn what_refuses_a_worker_here_is_said_before_the_cloud_and_what_only_waits_is_not() {
    let both = |change: &dyn Fn(&mut Desk), spent: u64| {
        let mut desk = Desk::new(Level::Enforce).budget(Place::Project(project()), spent);
        desk.asked = Some("haiku");
        change(&mut desk);
        let here = desk.some();
        desk.cloud = true;
        (desk.some(), here)
    };
    let clouded = |got: &Outcome| {
        let text = words(got);
        text.contains(" runs it in the cloud,") && got.record.is_none() && got.since.is_none()
    };
    // A reached budget, and a list that rules the account of the session out.
    let (got, here) = both(&|_| {}, 100);
    assert_eq!(got, here);
    assert!(refused(&got).reached.is_some());
    let not_allowed = |desk: &mut Desk| {
        desk.known = true;
        desk.allowed = Some("client");
    };
    let (got, here) = both(&not_allowed, 1);
    assert_eq!(got, here);
    assert!(words(&got).contains("does not allow"), "{got:?}");
    // What is left is too little for the tier, or is held for other work: here that may change.
    let (got, here) = both(&|desk| desk.pinned = true, 95);
    assert!(clouded(&got), "{got:?}");
    assert!(words(&here).contains("leaves too little"), "{here:?}");
    let (got, here) = both(&|desk| desk.held = micros(99_000_000), 1);
    assert!(clouded(&got), "{got:?}");
    assert!(here.since.is_some(), "{here:?}");
    // Neither a harness without the tier nor routes that do not read are a way past it.
    let ways: [&dyn Fn(&mut Desk); 2] = [&|desk| desk.dial = false, &|desk| desk.routes = false];
    for way in ways {
        let (got, here) = both(way, 1);
        assert!(clouded(&got), "{got:?}");
        assert!(matches!(here.becomes, Becomes::Advised(_)), "{here:?}");
    }
}

#[test]
fn a_reached_budget_refuses_a_script_with_the_tier_of_a_worker_and_nothing_else_becomes_of_one() {
    let runs = runs();
    for level in [Level::Advise, Level::Enforce] {
        for (place, why) in [
            (
                Place::Project(project()),
                "Hive starts no worker here: the budget of the project's day leaves too little for it, $100.00 of $100.00 spent. The person changes the budget, or the work waits for the next day. The budget stands in acme/.hive/project.toml.",
            ),
            (
                Place::Run(runs[0]),
                "Hive starts no worker here: the budget of the run leaves too little for it, $100.00 of $100.00 spent. The person changes the budget.",
            ),
        ] {
            let mut desk = Desk::new(level).budget(place, 100);
            desk.script = true;
            let got = desk.some();
            assert_eq!(words(&got), why, "{level:?}");
            assert!(matches!(got.becomes, Becomes::Refused(_)), "{level:?}");
            assert_eq!(got.hold, None, "{level:?}");
            let refusal = refused(&got);
            assert_eq!(refusal.tier, Tier::Deep, "{level:?}");
            assert_eq!(reached(refusal).cap, micros(100_000_000));
            // The tier is the one that the rules gave, where the harness has no model of it as well.
            desk.dial = false;
            assert_eq!(refused(&desk.some()).tier, Tier::Deep, "{level:?}");
            // Where no routes read there is no tier to record, and the budget refuses all the same.
            desk.routes = false;
            let got = desk.some();
            assert_eq!(words(&got), why, "{level:?}");
            assert_eq!(got.record, None, "{level:?}");
        }
        // It goes on where a worker would be lowered, refused, or placed nowhere.
        for spent in [0, 95, 99] {
            for (dial, routes) in [(true, true), (false, true), (true, false)] {
                let mut desk = Desk::new(level).budget(Place::Project(project()), spent);
                (desk.script, desk.dial, desk.routes) = (true, dial, routes);
                assert_eq!(desk.outcome(), None, "{level:?}, {spent}");
            }
        }
    }
    let mut shadow = Desk::new(Level::Shadow).budget(Place::Project(project()), 100);
    shadow.script = true;
    assert_eq!(shadow.outcome(), None);
}

#[test]
fn a_script_in_a_session_on_an_account_that_the_project_does_not_allow_is_held_as_a_worker_is() {
    for (dial, routes) in [(true, true), (false, true), (true, false)] {
        let desk = |level: Level, allowed: &'static str| {
            let mut desk = Desk::new(level).budget(Place::Project(project()), 0);
            (desk.allowed, desk.known) = (Some(allowed), true);
            (desk.script, desk.dial, desk.routes) = (true, dial, routes);
            desk.asked = Some("opus");
            desk
        };
        let record = (!routes).then_some(Record::NoRoutes);
        let refused = desk(Level::Enforce, "client").some();
        assert!(
            matches!(&refused.becomes, Becomes::Refused(why) if why.starts_with("Hive starts no worker here: this session runs on an account that its project does not allow")),
            "{refused:?}"
        );
        assert_eq!((refused.record, refused.hold), (None, None));
        let advised = desk(Level::Advise, "client").some();
        assert!(
            matches!(&advised.becomes, Becomes::Advised(why) if why.starts_with("The router would start no worker here: this session runs on an account")),
            "{advised:?}"
        );
        // Nobody knows on which models the script starts its workers, so nothing is held.
        assert_eq!((advised.record, advised.hold), (record, None));
        for level in [Level::Advise, Level::Enforce] {
            assert_eq!(desk(level, "own").outcome(), None, "{level:?}");
            let mut unknown = desk(level, "client");
            unknown.known = false;
            assert_eq!(unknown.outcome(), None, "{level:?}");
        }
        // A reached budget is said before the list.
        let mut spent = desk(Level::Enforce, "client");
        spent.spent.money = micros(100_000_000);
        assert!(
            words(&spent.some()).contains("the budget of the project's day leaves too little"),
            "{routes}"
        );
    }
}

/// What the surfaces say of a budget is what becomes of a worker once it is used up, for each place and at each level. The
/// session runs on a listed account, whose budget holds its workers as the one of a project does. The rows of an account do
/// not say so yet.
#[test]
fn what_is_said_of_a_budget_is_what_becomes_of_a_worker() {
    use hive_tui::actions::budget::{Place as Said, Router, row};
    for (place, said) in [
        (Place::Run(runs()[0]), Said::Run),
        (Place::Project(project()), Said::Project),
        (Place::Account(own().id), Said::Account),
    ] {
        for (level, router) in [
            (Level::Shadow, Router::Shadow),
            (Level::Advise, Router::Advise),
            (Level::Enforce, Router::Enforce),
        ] {
            let refused = |spent| {
                let mut desk = Desk::new(level).budget(place, spent);
                desk.known = said == Said::Account;
                desk.outcome()
                    .is_some_and(|outcome| matches!(outcome.becomes, Becomes::Refused(_)))
            };
            assert!(!refused(0), "{said:?} at {level:?}");
            let says = match said {
                Said::Account => Said::Project,
                _ => said,
            };
            let stops = row(says, router).stops_workers;
            assert_eq!(stops, Some(refused(100)), "{said:?} at {level:?}");
        }
    }
}
