//! What the daemon knows of a worker that a session is about to spawn ([`Facts`]), and what becomes
//! of it (`crate::enforce::worker`).
//!
//! The job of the hook lays the facts ready before it asks the rules, since the rule of the router
//! answers on a thread of its own, which takes no lock of the hub (`crate::enforce::Spawns`). They
//! are read once, for one spawn:
//!
//! - **the work** is of the run of the session and of each run above it, as their starts say
//!   (`super::budgets`), also of one that the tree forgot since it folded, and of each project that holds
//!   it (`super::line`), by the files and by the project tree, so that a budget holds the work by either;
//! - **the budgets** are those that the person set by a command (`super::budgets`), the cap of a day
//!   of each project file of the line, the cap of a run of the files of each run's own project, and the cap of a
//!   day of each account in the accounts file (`super::listed`), which holds the work on that account;
//! - **what was spent** is read only where one of those budgets holds the work: every line of cost for the
//!   budget of a run, and else those of the day of the spawn. The start of a run is no bound for its lines,
//!   since a request may be older: a run opens at the first event of its session that comes;
//! - **a project that has no place yet** (`super::line`), since neither a file nor the tree gives it, is
//!   named with its work of the day, which a budget of a project may lack, and with a run above this one,
//!   whose file may cap it. The worker starts all the same, held to the rest, and the coordinator reads which
//!   project it is;
//! - **the policy** is the one of the project with the routes of the checkout that the session runs
//!   in, as a launch has it ([`super::door`]). Where the files of the project give it more than one, it is
//!   the way by which this worker is placed, with its pins. Where a launch there waits, as for these files, for the
//!   word of the person on a project that moved, or since the run is filed under none, no router is asked and the
//!   enforcement is told why (`crate::enforce::worker::waits`). The kind of the work is the one that shadow mode
//!   gives a worker of that type.
//!
//! # The model that a worker starts on
//!
//! The model of a worker whose call stays as it is ([`Facts::asked`]) is:
//!
//! - of a fork the one of the agent that spawns it;
//! - the one that the call names: the one of the agent for `inherit`, and else as it is named. A short
//!   name is taken for the model that it gives to that agent in the version of the session
//!   (`hive_claude::versions::worker::given`), for the price as for the tier that a call can name;
//! - of any other the one that the definition of its type names, and the one of the agent where that
//!   names none (`super::types`). A worker of no type has the one that the harness gives it. Nobody
//!   knows the model of a type that has no definition and that the harness does not bring itself, or
//!   of one that a definition may give which does not read.
//!
//! The definitions are read only where a budget holds the work, or where a rule of the file reads what a
//! worker starts on, since nothing else asks for the model. For such a rule ([`starts_on`]) a short name
//! is the model that it gives, and stands as it is written where nobody can say which that is. Of a
//! script nobody knows it: it starts workers of several models, and its call names none of them.
//!
//! The agent is the one that asks, which is the agent of the session or a worker in it. Its model is the
//! one that answered it last. Before the first answer the agent of the session runs on the one of the
//! placement of its session, and of a worker nobody knows it, as nobody does where the hook names no
//! agent that Hive knows.

use std::collections::BTreeSet;
use std::sync::Arc;

use hive_adapter::{Declaration, Tested};
use hive_api::contract::cost::CostLine;
use hive_api::contract::error::Problem;
use hive_claude::versions::definition::Model;
use hive_claude::versions::worker::given;
use hive_core::account::Account;
use hive_core::cost::{Count, Money, PriceTable};
use hive_core::event::budget::Reached;
use hive_core::id::{AccountId, AgentId, ProjectId, ReportedName, RunId, SessionId, WorkspaceId};
use hive_core::placement::{AccountRef, DialSetting, Placement, PlacementFields};
use hive_core::spine::{AgentRole, Project};
use hive_core::time::Timestamp;
use hive_registry::file::Root;
use hive_registry::kinds::project::project_of;
use hive_registry::problem;
use hive_registry::registry::{Origin, Snapshot};
use hive_router::budget::{Budget, Holding, Place, Spending, Work, line};
#[cfg(test)]
use hive_router::budget::{Spent, Unpriced};
use hive_router::contract::{For, Request, Router};
use hive_router::enforce::accounts::Line;
use hive_router::enforce::files::{
    Limited, OfFile, Unread, limited, not_loaded, of_days, of_run, steps,
};
use hive_router::enforce::{Limits, account_of, pins};
use hive_router::rules::Rules;
use hive_router::rules::ways::{Answer, Ways};
use hive_router::shadow::kind;
use hive_router::tiers::UNPRICED;
use hive_rules::contract::{SaidBy, StartsOn};
use hive_store::projections::cost::day::{Day, Zone};
use hive_store::projections::cost::lines::listed;
use hive_store::projections::tree::Tree;

use super::budgets::Told;
use super::door::Door;
use super::files::Stands;
use super::item::Estimated;
use super::kept::{Asked, Kept};
use super::line::Lines;
use super::listed::of_accounts;
use super::prices::Prices;
use super::runs::Runs;
use super::spent::{Holds, Spends, Weighed};
use super::step::stands;
use super::types::Types;
use super::uncounted::Shown;
use crate::enforce::worker::{Known, Outcome, Record, outcome, waits};
use crate::enforce::{Becomes, Spawn, WorkerType};

/// The type of a worker whose call names none.
const PLAIN: &str = "general-purpose";

/// The type that a call names, or the one that the harness takes where it names none. `None` where
/// what it names does not read.
fn named(of: &WorkerType) -> Option<&str> {
    match of {
        WorkerType::Plain => Some(PLAIN),
        WorkerType::Named(name) => Some(name),
        WorkerType::Unread => None,
    }
}

/// The word of a call that asks for the model of the agent that spawns the worker.
const INHERIT: &str = "inherit";

/// What the daemon reads the facts of a spawn from.
pub struct Around<'a> {
    /// Whether Hive launched the session.
    pub launched: bool,
    /// The runs, the sessions and the placements.
    pub tree: &'a Tree,
    /// The budgets that the person set.
    pub told: &'a Told,
    /// The budget that a launch gives its run, which its job writes and the log does not hold yet.
    pub gives: Option<Budget>,
    /// The definition files that stand for the place of the session.
    pub stands: &'a Stands,
    /// The project tree of the daemon, with the project of the work that is filed nowhere. A tree of the
    /// files alone would name that one as a project that no file gives.
    pub projects: &'a [Project],
    /// Which projects hold the work of a run, which learned the tree and the files of `stands`.
    pub held: &'a Lines,
    /// Whether the place of each run was asked for them.
    pub all: bool,
    /// The places that were not, since nobody knows their folder (`super::learning`).
    pub unnamed: &'a BTreeSet<WorkspaceId>,
    /// The person's accounts.
    pub accounts: &'a [Account],
    /// The prices, or `None` where no table loads.
    pub prices: Option<&'a PriceTable>,
    /// The zone of the installation.
    pub zone: &'a Zone,
    /// What each harness declares.
    pub harnesses: &'a [Declaration],
    /// The agent that asks, as far as it is known: the one of the session or a worker in it.
    pub agent: Option<AgentId>,
    /// The model that answered that agent last, where one did.
    pub answered: Option<DialSetting>,
    /// The version of the harness of the session, where it is one that Hive was tested with.
    pub tested: Option<&'a Tested>,
    /// The sums that are kept, where they stand at the position of the projections.
    pub kept: Option<Kept<'a>>,
    /// The lines of cost: those whose last request lies on the day of a time or after it, or every one. They
    /// are summed where the sums that are kept lack a part.
    pub lines: &'a dyn Fn(Option<Timestamp>) -> Result<Vec<CostLine>, Problem>,
    /// The types of workers that the session can call, read when it is called.
    pub types: &'a dyn Fn() -> Types,
    /// A session that shows at a time that Hive does not count what is spent on an account (`super::uncounted`). It is
    /// asked of an account that pays by a key, as a launch goes there.
    pub uncounted: &'a dyn Fn(AccountId, Timestamp) -> Option<Shown>,
}

/// What the daemon knows of a spawn of one session at one time (the module doc).
#[derive(Clone, Debug)]
pub struct Facts {
    session: SessionId,
    /// The time of the daemon, by which the budgets, the holds and the prices go.
    at: Timestamp,
    launched: bool,
    /// The agent that asks, as far as it is known.
    agent: Option<AgentId>,
    parent: AgentId,
    placement: Placement,
    runs: Vec<RunId>,
    runs_whole: bool,
    projects: Vec<ProjectId>,
    /// What the files of routes give, by each way up from the project, or why its launches wait.
    ways: Arc<Ways>,
    /// What the person can do where they wait ([`super::door::Door::way_out`]).
    way_out: Option<String>,
    /// The version of the harness, where it is one that Hive was tested with.
    tested: Option<Tested>,
    files: Vec<Limited>,
    /// The problems of the files where the limits are not known.
    unread: Option<Vec<problem::Problem>>,
    accounts: Vec<Account>,
    budgets: Vec<Budget>,
    zone: Zone,
    prices: Option<PriceTable>,
    harnesses: Vec<Declaration>,
    spends: Spends,
    /// The model of the agent that spawns, or `None` where nobody knows it.
    model: Option<DialSetting>,
    /// The types of workers that the session can call, none where no budget holds the work.
    types: Types,
    /// The projects that hold the work by a limit, and that no file and no tree of now gives.
    left: Vec<ProjectId>,
    /// The projects that no file and no tree ever gave, whose work of the day a budget may lack.
    unplaced: BTreeSet<ProjectId>,
    /// Those of a run above the work, whose files may cap it.
    uncapped: BTreeSet<ProjectId>,
    /// Whether the place of each run was asked for the projects that hold it.
    all: bool,
}

/// Why the daemon has no facts of a spawn, so that the worker starts as it was asked for.
#[derive(Clone, PartialEq, Debug)]
pub enum NoFacts {
    /// The tree does not hold the session, its run or its placement.
    Unknown,
    /// What was spent does not read.
    NoSpend(Problem),
    /// The files of its place were not read in the time that its hook has.
    Late,
    /// Its session came to its place after the files for its call were read.
    Moved,
    /// The log does not hold the folder that its session works in.
    NoPlace,
    /// The log holds that folder without a value of the vault, and nobody knows it as it came
    /// (`super::came`).
    Masked,
    /// The harness names the agent that makes the call by an id that was withheld or that does not read, so nobody
    /// knows which one of the session it is.
    NoCaller,
    /// That folder is gone or behind a link that is not followed (`super::near`), and nothing says which files held it
    /// (`super::files::Stands::is_nowhere`).
    Gone,
}

/// The facts of a spawn that `session` asks for. `at` is the time of the daemon, and never the one that
/// the hook of the ask names: which day is weighed and which holds count goes by it.
///
/// # Errors
///
/// Where the daemon has none.
pub fn facts(session: SessionId, at: Timestamp, around: &Around<'_>) -> Result<Facts, NoFacts> {
    let tree = around.tree;
    let (run, own_agent) = tree.run_and_agent(session).ok_or(NoFacts::Unknown)?;
    let known = Runs {
        tree,
        told: around.told,
    };
    let started = |run: RunId| known.started(run);
    let project = started(run).ok_or(NoFacts::Unknown)?.project;
    let (_, placement) = tree.placements(session).pop().ok_or(NoFacts::Unknown)?;
    let above = |run: RunId| known.above(run);
    let (runs, runs_whole) = line(run, &above);
    let model = around
        .agent
        .and_then(|agent| of_agent(tree, session, agent, around.answered.clone()));
    let sessions = tree.sessions(own_agent);
    let began = (sessions.iter().find(|one| one.id == session)).map(|one| one.started_at);
    let (ways, way_out) = around.stands.ways_and_way_out(project, began);
    let of = weighing((run, project), (&runs, runs_whole), at, around)?;
    let types = if of.budgets.is_empty() {
        Types::default()
    } else {
        (around.types)()
    };
    Ok(Facts {
        session,
        at,
        launched: around.launched,
        agent: around.agent,
        parent: around.agent.unwrap_or(own_agent),
        placement,
        runs,
        runs_whole,
        projects: of.projects,
        ways,
        way_out,
        tested: around.tested.cloned(),
        files: of.files,
        unread: of.unread,
        accounts: around.accounts.to_vec(),
        budgets: of.budgets,
        zone: around.zone.clone(),
        prices: around.prices.cloned(),
        harnesses: around.harnesses.to_vec(),
        spends: of.spends,
        model,
        types,
        left: of.left,
        unplaced: of.unplaced,
        uncapped: of.uncapped,
        all: around.all,
    })
}

/// What holds a piece of work at one time, and what was spent of it.
#[derive(Clone, Debug)]
pub struct Weighing {
    /// The projects that hold the work, its own first.
    pub projects: Vec<ProjectId>,
    /// What the files of those say.
    pub files: Vec<Limited>,
    /// The problems of the files where the limits are not known.
    pub unread: Option<Vec<problem::Problem>>,
    /// The budgets that hold it, or may hold it.
    pub budgets: Vec<Budget>,
    /// What was spent of them, or nothing where there is none.
    pub spends: Spends,
    /// [`Facts::left`].
    pub left: Vec<ProjectId>,
    /// The projects that no file and no tree ever gave, whose work of the day a budget may lack.
    pub unplaced: BTreeSet<ProjectId>,
    /// Those of a run above the work, whose files may cap it.
    pub uncapped: BTreeSet<ProjectId>,
}

/// What of a budget at a place, over a run or on a day, is an estimate, where that is `money`: the models of its
/// requests that have no price stand in `spends`. `None` where nothing of it is one.
pub(super) fn estimated(
    spends: &Spends,
    (place, day): (Place, Option<Day>),
    money: Money,
) -> Option<Estimated> {
    let weighed = Weighed {
        spends,
        holds: &Holds::default(),
    };
    let unpriced = weighed.unpriced(place, day).into_iter();
    (money > Money::ZERO).then(|| Estimated {
        money,
        models: unpriced.filter_map(|one| one.model).collect(),
    })
}

/// What holds work of the run `run` of `project`, whose line of runs is `runs`, that one first, at the time
/// `at` of the daemon. The log need not hold a start of `run`, as before a launch that opens it: nothing was
/// spent in it then.
///
/// # Errors
///
/// Where what was spent does not read.
pub fn weighing(
    (run, project): (RunId, ProjectId),
    (runs, runs_whole): (&[RunId], bool),
    at: Timestamp,
    around: &Around<'_>,
) -> Result<Weighing, NoFacts> {
    let known = Runs {
        tree: around.tree,
        told: around.told,
    };
    let started = |run: RunId| known.started(run);
    let above = |run: RunId| known.above(run);
    // The runs that may have spent something.
    let is_new = started(run).is_none();
    let of_log = &runs[usize::from(is_new)..];
    let snapshot = &around.stands.snapshot;
    let own = around.stands.own.as_ref();
    let prices = Prices {
        table: around.prices,
        at,
    };
    let projects = around.held.of(run, project);
    let (files, unread) = limits(
        (snapshot, Some(&*around.stands.door)),
        &projects,
        (own, &around.stands.mains),
    );
    // The budgets of other work are left out, however many there are. One of any run may be that of a run
    // above the work which nobody knows.
    let holds = |place: &Place| match place {
        Place::Run(run) => !runs_whole || runs.contains(run),
        Place::Project(project) => projects.contains(project),
        // Which account the work runs on is weighed once the router named it.
        Place::Account(_) => true,
    };
    let mut budgets = known.budgets(around.accounts, holds);
    budgets.extend(around.gives);
    budgets.extend(of_days(&files));
    budgets.extend(of_accounts(snapshot));
    for one in runs {
        // The cap of a run stands in the files of the projects that hold its own work.
        let of = (*one == run).then_some(project);
        let Some(of) = of.or_else(|| Some(started(*one)?.project)) else {
            continue;
        };
        if (*one, of) == (run, project) {
            budgets.extend(of_run(&files, *one));
        } else {
            let held = around.held.of(*one, of);
            budgets.extend(of_run(
                &limits((snapshot, None), &held, (None, &[])).0,
                *one,
            ));
        }
    }
    let mut once: Vec<Budget> = Vec::new();
    for budget in budgets.into_iter().filter(|one| holds(&one.place)) {
        if !once.contains(&budget) {
            once.push(budget);
        }
    }
    let mut unplaced = BTreeSet::new();
    let spends = if once.is_empty() {
        Spends::default()
    } else {
        let of_run = |one: &Budget| matches!(one.place, Place::Run(run) if of_log.contains(&run));
        let of_project = |one: &Budget| matches!(one.place, Place::Project(_));
        let is_of_project = once.iter().any(of_project);
        let asked = Asked {
            day: around.zone.day(at),
            runs: of_log,
            projects: &projects,
            held: around.held,
        };
        let kept = (around.kept).and_then(|kept| Some((kept, kept.spends(asked, known, prices)?)));
        if let Some((kept, spends)) = kept {
            if is_of_project {
                unplaced.extend(kept.projects_on(asked.day));
            }
            spends
        } else {
            let from = (!once.iter().any(of_run)).then_some(at);
            let mut lines = (around.lines)(from).map_err(NoFacts::NoSpend)?;
            for line in &mut lines {
                line.run = known.counts_as(line.run);
            }
            if is_of_project {
                let of_today = |line: &&CostLine| {
                    let cost = &line.amounts.cost;
                    let spent = cost.money != Money::ZERO || cost.unpriced != Count::ZERO;
                    spent && around.zone.day(line.last_at) == asked.day
                };
                unplaced.extend(lines.iter().filter(of_today).map(|line| line.project));
            }
            Spends::of(&lines, &above, around.held, around.zone, prices)
        }
    };
    let over = runs.iter().skip(1).filter_map(|one| started(*one));
    let mut uncapped: BTreeSet<ProjectId> = over.map(|run| run.project).collect();
    for projects in [&mut unplaced, &mut uncapped] {
        projects.retain(|one| !around.held.gives(*one));
    }
    let mut left = around.held.left(run, project, around.projects);
    left.retain(|one| {
        let budget = |of: &Budget| of.place == Place::Project(*one);
        let of_file = |file: &OfFile| {
            file.per_run.is_some() || file.per_day.is_some() || file.accounts.is_some()
        };
        let limits = |of: &Limited| of.project == *one && of.files.iter().any(of_file);
        once.iter().any(budget) || files.iter().any(limits)
    });
    Ok(Weighing {
        projects,
        files,
        unread,
        budgets: once,
        spends,
        left,
        unplaced,
        uncapped,
    })
}

/// The limits of the projects `line` that hold a piece of work, the one of its run first, and the
/// problems of the files where they are not known. `own` and `mains` are the checkouts of the work: where
/// the file of one does not read, nobody knows what it says.
///
/// A project that no file names any more as one above holds the work by its caps, and by its lists
/// unless a project before it is sealed, since a list crosses no seal.
///
/// Each other checkout of these projects holds the work as well, so what its file says is not known either where
/// that never loaded, as after a start of the daemon. No file gives its project then: `door` does, by what the home
/// keeps ([`Door::declared_by`]). One without a project file says nothing, and holds no work but its own.
pub(in crate::daemon) fn limits(
    (snapshot, door): (&Snapshot, Option<&dyn Door>),
    line: &[ProjectId],
    (own, mains): (Option<&Origin>, &[Origin]),
) -> (Vec<Limited>, Option<Vec<problem::Problem>>) {
    let Some(first) = line.first().copied() else {
        return (Vec::new(), None);
    };
    let of_main = |main| (project_of(snapshot, main).unwrap_or(first), Some(main));
    let mut asked = vec![(first, own)];
    asked.extend(mains.iter().map(of_main));
    let of_checkouts = asked.len();
    asked.extend(line.iter().map(|project| (*project, None)));
    let mut files: Vec<Limited> = Vec::new();
    let mut unread: Vec<problem::Problem> = Vec::new();
    for (n, (project, checkout)) in asked.into_iter().enumerate() {
        let is_named = n < of_checkouts;
        if !is_named && files.iter().any(|one| one.project == project) {
            continue;
        }
        let is_sealed =
            |one: &Limited| !one.files.is_empty() && one.files.iter().all(|file| file.sealed);
        let crosses = !is_named && files.iter().any(is_sealed);
        let (more, problems) = match limited(snapshot, project, checkout) {
            Ok(more) => (more, Vec::new()),
            Err(Unread { line, problems }) => (line, problems),
        };
        for mut one in more {
            one.lists &= !crosses;
            match files.iter_mut().find(|known| known.project == one.project) {
                Some(known) => known.lists |= one.lists,
                None => files.push(one),
            }
        }
        for one in problems {
            if !unread.contains(&one) {
                unread.push(one);
            }
        }
    }
    let others = snapshot.roots().iter().filter_map(|root| match root {
        Root::Repository(checkout) => {
            let declared = door?.declared_by(checkout)?;
            let is_of_the_line =
                line.contains(&declared) || files.iter().any(|one| one.project == declared);
            let checkout = Origin::Root(root.clone());
            (is_of_the_line && project_of(snapshot, &checkout).is_none()).then_some(checkout)
        }
        Root::Home(_) | Root::Kept { .. } => None,
    });
    let others: Vec<Origin> = others.collect();
    for one in not_loaded(snapshot, &others) {
        if !unread.contains(&one) {
            unread.push(one);
        }
    }
    (files, (!unread.is_empty()).then_some(unread))
}

/// The places whose budgets hold work of these runs and projects on `account`, where the person's list
/// `accounts` names that one.
pub fn places(
    (runs, projects): (&[RunId], &[ProjectId]),
    account: Option<&AccountRef>,
    accounts: &[Account],
) -> Vec<Place> {
    let runs = runs.iter().copied().map(Place::Run);
    let projects = projects.iter().copied().map(Place::Project);
    let account = account.map(|named| listed(accounts, named));
    let account = account.and_then(|named| match named {
        AccountRef::Listed { account } => Some(Place::Account(account)),
        AccountRef::Fingerprint { .. } => None,
    });
    runs.chain(projects).chain(account).collect()
}

/// What nobody could hold a piece of `work`, a worker or a launch, to since a project has no place yet:
/// `unasked` where the place of a run was not asked, and what [`Weighing::unplaced`] and
/// [`Weighing::uncapped`] name.
pub fn without_a_place(
    work: &str,
    unasked: Option<&str>,
    (unplaced, uncapped): (&BTreeSet<ProjectId>, &BTreeSet<ProjectId>),
) -> Option<String> {
    let mut said = Vec::from_iter(unasked.map(str::to_owned));
    if !unplaced.is_empty() {
        said.push(format!(
            "Hive has read no file of {}, so the budgets of this {work} may lack what was spent there today.",
            names(unplaced)
        ));
    }
    if !uncapped.is_empty() {
        said.push(format!(
            "Hive has read no file of {}, where a run above this one works, so the {work} was not held to any cap that it may set.",
            names(uncapped)
        ));
    }
    (!said.is_empty()).then(|| said.join(" "))
}

/// The most projects that are named in one sentence.
const MOST_NAMED: usize = 3;

/// Projects in words, by their ids, since nobody knows their names.
fn names(projects: &BTreeSet<ProjectId>) -> String {
    let named: Vec<String> = projects.iter().map(ToString::to_string).collect();
    let (first, more) = named.split_at(named.len().min(MOST_NAMED));
    let of = if named.len() == 1 {
        "the project"
    } else {
        "the projects"
    };
    let more = match more.len() {
        0 => String::new(),
        more => format!(" and of {more} more"),
    };
    format!("{of} {}{more}", first.join(", "))
}

/// The model of `agent`, which asks in `session` and which the model `answered` last, or `None` where
/// nobody knows it (the module doc).
pub fn of_agent(
    tree: &Tree,
    session: SessionId,
    agent: AgentId,
    answered: Option<DialSetting>,
) -> Option<DialSetting> {
    answered.or_else(|| {
        let (_, own) = tree.run_and_agent(session)?;
        if tree.joined(agent) != own {
            return None;
        }
        let (_, placement) = tree.placements(session).pop()?;
        match &*placement {
            PlacementFields::Chosen { model, .. } => Some(model.clone()),
            PlacementFields::Observed { model, .. } => model.clone(),
        }
    })
}

/// The model that the worker of `spawn` starts on where its call stays as it is, a short name as it is
/// written, and what says it, or `None` where nobody knows it. `agent` is the model of the agent that
/// spawns it (the module doc).
fn asked(
    spawn: &Spawn,
    agent: Option<&DialSetting>,
    types: &Types,
) -> Option<(DialSetting, SaidBy)> {
    let of_agent = || Some((agent?.clone(), SaidBy::Agent));
    if spawn.of.is_fork() {
        return of_agent();
    }
    match spawn.model.as_deref() {
        Some(INHERIT) => of_agent(),
        Some(named) => Some((DialSetting::from_reported(named).ok()?, SaidBy::Call)),
        None => match types.model(named(&spawn.of)?)? {
            Model::OfTheAgent => of_agent(),
            Model::Named(model) => Some((model, SaidBy::Definition)),
            Model::Unclear => None,
        },
    }
}

/// What the worker of `spawn` starts on where its call stays as it is, for the rules that read it.
/// `agent` is the model of the agent that spawns it, in a session of the version `tested` (the module
/// doc).
pub fn starts_on(
    spawn: &Spawn,
    agent: Option<&DialSetting>,
    types: &Types,
    tested: Option<&Tested>,
) -> StartsOn {
    if spawn.script {
        return StartsOn::NotKnown;
    }
    let Some((model, by)) = asked(spawn, agent, types) else {
        return StartsOn::NotKnown;
    };
    let gives = || given(model.as_str(), agent?, tested?);
    StartsOn::Model {
        model: gives().unwrap_or(model),
        by,
    }
}

impl Facts {
    /// Whether they are those of this spawn: of its session and its agent.
    pub fn are_of(&self, spawn: &Spawn) -> bool {
        (self.session, self.agent) == (spawn.session, spawn.agent)
    }

    /// The time of the daemon that they are of.
    pub fn at(&self) -> Timestamp {
        self.at
    }

    /// The projects without a place whose work of the day spent something.
    #[cfg(test)]
    pub fn unplaced(&self) -> &BTreeSet<ProjectId> {
        &self.unplaced
    }

    /// What each place that holds the work and has a budget has spent.
    #[cfg(test)]
    pub fn spent(&self) -> Vec<(Place, Spent, Vec<Unpriced>)> {
        let holds = Holds::default();
        let weighed = Weighed {
            spends: &self.spends,
            holds: &holds,
        };
        let day = self.zone.day(self.at);
        let runs = self.runs.iter().map(|run| Place::Run(*run));
        let projects = self.projects.iter().map(|one| Place::Project(*one));
        let accounts = self.accounts.iter().map(|one| Place::Account(one.id));
        let of = |place: Place| {
            let (spent, day) = match place {
                Place::Run(run) => (weighed.run(run), None),
                Place::Project(project) => (weighed.project(project, day), Some(day)),
                Place::Account(account) => (weighed.account(account, day), Some(day)),
            };
            (place, spent, weighed.unpriced(place, day))
        };
        let has_budget = |place: &Place| self.budgets.iter().any(|one| one.place == *place);
        let places = runs.chain(projects).chain(accounts).filter(has_budget);
        places.map(of).collect()
    }

    /// The places whose budgets hold the worker: its runs, its projects, and the account of its
    /// session, where the person's list names it.
    pub fn places(&self) -> Vec<Place> {
        let account = account_of(&self.placement);
        places((&self.runs, &self.projects), account, &self.accounts)
    }

    /// Whether the start of each run above the work is known, so that each budget of them was looked for.
    pub fn knows_its_runs(&self) -> bool {
        self.runs_whole
    }

    /// The projects that hold the work by a limit since they stood above it before, and that no file names
    /// there now: after a restart of the daemon they hold it no more (`super::line`).
    pub fn left(&self) -> &[ProjectId] {
        &self.left
    }

    /// What nobody could hold the worker to since a project has no place yet, in words for the coordinator.
    fn without_a_place(&self) -> Option<String> {
        let unasked = "Hive has not read yet where each run works, so the budgets of this worker may lack what was spent there.";
        let is_whole = self.all || self.budgets.is_empty();
        let unasked = (!is_whole).then_some(unasked);
        without_a_place("worker", unasked, (&self.unplaced, &self.uncapped))
    }

    /// The model whose price a budget took for one that has none of its own, or `None` where it has one,
    /// where nobody knows any, or where no budget holds the work.
    pub fn price_by(&self, model: &DialSetting) -> Option<DialSetting> {
        if self.budgets.is_empty() {
            return None;
        }
        let prices = Prices {
            table: self.prices.as_ref(),
            at: self.at,
        };
        prices.by(model, self.model.as_ref())
    }

    /// What of the budget that is `reached`, in the run beside it where it is one of a run, is an estimate, by the
    /// budgets of `holding` as they stood, or `None` where all that it spent is known.
    pub fn estimated(
        &self,
        (reached, run): (&Reached, Option<RunId>),
        holding: &Holding,
    ) -> Option<Estimated> {
        let budget = stands(reached, run)?;
        let standing = holding.standing.iter().find(|one| one.budget == budget)?;
        let money = standing.spent.estimate;
        estimated(&self.spends, (budget.place, standing.day), money)
    }

    /// How many definitions of types do not read, where a budget holds the work.
    pub fn unread_types(&self) -> usize {
        self.types.unread()
    }

    /// What a budget holds for the worker where its call stays as it is: the price of the model that it
    /// starts on, and of the dearest one where nobody knows that model or its price. `None` where no budget
    /// holds the work, and of a script or a worker in the cloud, whose requests nothing here counts by the
    /// call.
    pub fn price_as_asked(&self, spawn: &Spawn) -> Option<Money> {
        if self.budgets.is_empty() || spawn.script || spawn.cloud {
            return None;
        }
        let prices = Prices {
            table: self.prices.as_ref(),
            at: self.at,
        };
        let price = self.asked(spawn).map(|model| {
            let model = self.gives(model.as_str()).unwrap_or(model);
            prices.of(&model, self.model.as_ref())
        });
        // A table need not list the model, nor any of its family. Where none loads, nothing is held.
        let price = price.filter(|price| *price < UNPRICED);
        Money::from_micros(price.or_else(|| prices.dearest())?).ok()
    }

    /// The model that a short name gives in a call of the agent that spawns.
    fn gives(&self, name: &str) -> Option<DialSetting> {
        given(name, self.model.as_ref()?, self.tested.as_ref()?)
    }

    /// What becomes of the spawn, with what is held for other work.
    pub fn outcome(&self, spawn: &Spawn, holds: &Holds) -> Option<Outcome> {
        let mut request = Request::new(
            For::Worker {
                parent: self.parent,
                placement: self.placement.clone(),
            },
            self.projects[0],
        );
        request.run = self.runs.first().copied();
        // The kind that shadow mode gives the worker once it started, by the name that its harness
        // reports then.
        let role = named(&spawn.of)
            .and_then(ReportedName::from_reported)
            .map(|name| AgentRole::Reported { name });
        request.kind = kind::of(role.as_ref());
        let steps = steps(&self.files);
        let line = match &self.unread {
            None => Line::Read(&steps),
            Some(problems) => Line::Unread {
                steps: &steps,
                problems,
            },
        };
        let prices = Prices {
            table: self.prices.as_ref(),
            at: self.at,
        };
        let price = |model: &DialSetting| prices.of(model, self.model.as_ref());
        let spending = Weighed {
            spends: &self.spends,
            holds,
        };
        let (router, pins, why) = match self.ways.of(&request, &price) {
            Answer::By { levels, policy } => (Some(Rules::new(policy)), pins(levels), None),
            Answer::Waits(why) => (None, Vec::new(), Some(why)),
        };
        let limits = Limits {
            pins: &pins,
            line,
            accounts: &self.accounts,
            budgets: &self.budgets,
            zone: &self.zone,
            spending: &spending,
            price: &price,
        };
        let work = Work {
            runs: &self.runs,
            runs_whole: self.runs_whole,
            projects: &self.projects,
            accounts: &[],
            at: self.at,
        };
        let asked = self.asked(spawn);
        let known = Known {
            level: spawn.level,
            launched: self.launched,
            at: self.at,
            request: &request,
            router: router.as_ref(),
            gives: &|name| self.gives(name),
            harnesses: &self.harnesses,
            work: &work,
            limits: &limits,
            files: &self.files,
            // Hive writes no definition of a worker yet.
            defined: None,
            of: &spawn.of,
            cloud: spawn.cloud,
            script: spawn.script,
            asked: asked.as_ref(),
            price_by: &|model| prices.by(model, self.model.as_ref()),
        };
        let mut outcome = match &why {
            None => outcome(&known),
            Some(why) => waits(&known, why),
        }?;
        if let (Some(Record::NoRoutes), Some(way_out)) = (&outcome.record, &self.way_out)
            && let Becomes::Refused(words) | Becomes::Advised(words) = &mut outcome.becomes
        {
            words.push(' ');
            words.push_str(way_out);
        }
        if let Some(more) = self.without_a_place() {
            match &mut outcome.becomes {
                Becomes::Advised(words) => {
                    words.push(' ');
                    words.push_str(&more);
                }
                Becomes::Dial { .. } | Becomes::Defined => {
                    let known = outcome.unasked.take().into_iter();
                    let words: Vec<String> = known.chain([more]).collect();
                    outcome.unasked = Some(words.join(" "));
                }
                Becomes::Refused(_) => {}
            }
        }
        Some(outcome)
    }

    /// The model that the worker starts on where its call stays as it is, a short name as it is
    /// written, or `None` where nobody knows it (the module doc).
    pub fn asked(&self, spawn: &Spawn) -> Option<DialSetting> {
        asked(spawn, self.model.as_ref(), &self.types).map(|(model, _)| model)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use hive_claude::versions::worker::NAMES;
    use hive_core::cost::Money;
    use hive_core::event::budget::BudgetPlace;
    use hive_core::event::placement::Level;
    use hive_core::placement::Tier;
    use hive_registry::kinds::project::ProjectPath;
    use hive_router::rules::stood::Stood;

    use super::super::world::{
        UNFILED, World, account_id, agent_id, at, declares, id_of, model, project_id,
        project_of_tree, run_id, spawn, tree_of_projects,
    };
    use super::*;

    /// Where the rules are stated.
    const RULES: &str = "the module doc of crates/hive/src/daemon/placing/worker.rs";

    /// What becomes of a spawn of the type `reviewer` at ten minutes, with nothing held.
    fn of_reviewer(world: &World) -> Outcome {
        let facts = world.facts(at(10)).expect("the facts of a test");
        let outcome = facts.outcome(&spawn(at(10), Some("reviewer"), None), &Holds::default());
        outcome.expect("something becomes of the spawn")
    }

    /// The same where the router only advises.
    fn advised(world: &World) -> Outcome {
        let facts = world.facts(at(10)).expect("the facts of a test");
        let spawn = Spawn {
            level: Level::Advise,
            ..spawn(at(10), Some("reviewer"), None)
        };
        let outcome = facts.outcome(&spawn, &Holds::default());
        outcome.expect("something becomes of the spawn")
    }

    /// What the coordinator reads of a spawn of the type `reviewer`: the advice, or what is said beside the
    /// call.
    fn said(world: &World) -> String {
        let outcome = of_reviewer(world);
        let words = match outcome.becomes {
            Becomes::Advised(words) => Some(words),
            _ => outcome.unasked,
        };
        words.unwrap_or_default()
    }

    /// The tier that a worker got, or `None` where a budget refused it.
    fn tier(outcome: &Outcome) -> Option<Tier> {
        match (&outcome.becomes, &outcome.record) {
            (Becomes::Refused(_), _) => None,
            (_, Some(Record::Decided(decided))) => Some(decided.placement.tier),
            other => panic!("neither a tier nor a refusal: {other:?}"),
        }
    }

    /// Whether a worker of the type `reviewer` starts, whose model the person defines: so it does where a
    /// budget has room, also where no routes are known, as of a project whose checkouts disagree.
    fn starts(world: &World) -> bool {
        world.defines("reviewer", &format!("model: {}\n", id_of("sonnet")));
        !matches!(of_reviewer(world).becomes, Becomes::Refused(_))
    }

    #[test]
    fn a_worker_is_routed_by_the_kind_that_its_type_gives_and_the_routes_of_its_project() {
        let world = World::new("placing-routed");
        let facts = world.facts(at(10)).expect("the facts of a test");
        let of = |of: Option<&str>| {
            let outcome = facts.outcome(&spawn(at(10), of, None), &Holds::default());
            tier(&outcome.expect("something becomes of the spawn"))
        };
        assert_eq!(of(Some("reviewer")), Some(Tier::Deep), "{RULES}");
        assert_eq!(of(Some("Reviewer")), Some(Tier::Deep), "the name is folded");
        assert_eq!(of(Some("Explore")), Some(Tier::Standard), "{RULES}");
        assert_eq!(of(None), Some(Tier::Standard), "{RULES}");
        assert!(world.asked.borrow().is_empty(), "no budget holds the work");
    }

    /// The checkout of the session gives the routes of its project, and the main checkout those of a
    /// session in it.
    #[test]
    fn a_worker_is_routed_by_the_checkout_of_its_session() {
        let mut world = World::new("placing-own-routes");
        world.in_a_worktree(2, "name = \"web\"\nparent = \"shop\"\n");
        for (checkout, tier) in [("tree", "fast"), ("main", "standard")] {
            let rule = format!(
                "[[rule]]\nname = \"here\"\nmatch = {{ kind = \"reviewer\" }}\ntier = \"{tier}\"\n"
            );
            world.writes(&format!("{checkout}/.hive/router.toml"), &rule);
        }
        assert_eq!(tier(&of_reviewer(&world)), Some(Tier::Fast), "{RULES}");
        world.checkouts = vec!["main", "tree"];
        assert_eq!(tier(&of_reviewer(&world)), Some(Tier::Standard), "{RULES}");
    }

    /// The person gave this work its tier, so a budget that has no room for it refuses the worker.
    #[test]
    fn a_worker_that_a_pin_places_starts_on_no_lower_tier() {
        let rule = |more: &str| {
            format!(
                "[[rule]]\nname = \"pinned\"\n{more}match = {{ kind = \"reviewer\" }}\ntier = \"deep\"\n"
            )
        };
        for (n, (more, wanted)) in [("", Some(Tier::Standard)), ("pin = true\n", None)]
            .into_iter()
            .enumerate()
        {
            let mut world = World::new(&format!("placing-pinned-{n}"));
            world.set = vec![(BudgetPlace::Run {}, Some(run_id(12)), world.price("sonnet"))];
            world.writes("projects/shop/router.toml", &rule(more));
            assert_eq!(tier(&of_reviewer(&world)), wanted, "{more:?}: {RULES}");
        }
    }

    #[test]
    fn a_worker_of_a_session_that_the_person_started_is_left_as_it_is() {
        let mut world = World::new("placing-not-launched");
        world.set = vec![(BudgetPlace::Run {}, Some(run_id(12)), 1)];
        world.spent = vec![(12, at(6), 1)];
        assert_eq!(tier(&of_reviewer(&world)), None, "{RULES}");
        world.launched = false;
        let facts = world.facts(at(10)).expect("the facts of a test");
        let becomes = facts.outcome(&spawn(at(10), Some("reviewer"), None), &Holds::default());
        assert_eq!(becomes, None, "{RULES}");
    }

    /// A list of a project file names an account as the person's list does.
    #[test]
    fn a_worker_starts_on_an_account_that_its_project_allows_and_on_no_other() {
        let mut world = World::new("placing-allowed");
        world.account = Some(AccountRef::Listed {
            account: account_id(1),
        });
        for (list, wanted) in [("api", Some(Tier::Deep)), ("tag:work", None)] {
            world.limits(&format!("[limits]\naccounts = [\"{list}\"]\n"));
            assert_eq!(tier(&of_reviewer(&world)), wanted, "{list}: {RULES}");
        }
    }

    /// A spend that nobody can read is not taken for none.
    #[test]
    fn what_was_spent_and_does_not_read_gives_no_facts_where_a_budget_holds_the_work() {
        let mut world = World::new("placing-no-spend");
        world.no_spend = true;
        assert!(world.facts(at(10)).is_ok(), "{RULES}");
        world.set = vec![(BudgetPlace::Run {}, Some(run_id(12)), 1)];
        let facts = world.facts(at(10));
        assert!(matches!(facts, Err(NoFacts::NoSpend(_))), "{RULES}");
    }

    #[test]
    fn what_the_worker_was_not_held_to_is_said_with_it() {
        let unasked = |world: &World| of_reviewer(world).unasked;
        let mut world = World::new("placing-run-lost");
        world.set = vec![(BudgetPlace::Run {}, Some(run_id(11)), 100_000_000)];
        assert_eq!(unasked(&world), None, "{RULES}");
        // The budget of a run that stands somewhere, which may be one above the work.
        world.set.push((BudgetPlace::Run {}, Some(run_id(14)), 1));
        assert_eq!(unasked(&world), None, "{RULES}");
        world.lost = vec![11];
        let said = unasked(&world).unwrap_or_default();
        assert!(said.contains("A run above this one is not known"), "{said}");
        let facts = world.facts(at(10)).expect("the facts of a test");
        assert!(!facts.knows_its_runs(), "{RULES}");

        let mut world = World::new("placing-not-loaded");
        world.in_a_worktree(2, "name = \"web\"\nparent = \"shop\"\n");
        let unread = |world: &World| {
            let facts = world.facts(at(10)).expect("the facts of a test");
            facts.unread.map(|problems| problems.len())
        };
        assert_eq!(unread(&world), None, "{RULES}");
        world.unloaded = true;
        assert_eq!(unread(&world), Some(2), "of either checkout: {RULES}");
        // Its launches wait then, and so does a worker, unless the router only advises.
        assert_eq!(tier(&of_reviewer(&world)), None, "{RULES}");
        let Becomes::Advised(words) = advised(&world).becomes else {
            panic!("no words for the coordinator: {RULES}");
        };
        assert!(
            words.contains(" do not read, so the worker was held to no account"),
            "{words}"
        );
    }

    /// Another checkout of the project whose file never loaded may set a limit, so a worker is placed as beside any
    /// file that does not read: held to what is known, and said with it.
    #[test]
    fn a_checkout_that_never_loaded_is_said_with_a_worker_of_the_project_that_it_declared_last() {
        let mut world = World::new("placing-lost-clone");
        world.in_a_worktree(2, "name = \"web\"\nparent = \"shop\"\n");
        world.writes("clone/.hive/project.toml", "id = \n");
        world.other = vec!["clone"];
        let known = of_reviewer(&world);
        assert_eq!(
            (tier(&known), known.unasked),
            (Some(Tier::Deep), None),
            "{RULES}"
        );
        for (project, is_said) in [(2, true), (1, true), (3, false)] {
            world.declared = vec![("clone", project)];
            let of = of_reviewer(&world);
            assert_eq!(tier(&of), Some(Tier::Deep), "project {project}: {RULES}");
            let said = of.unasked.unwrap_or_default();
            assert_eq!(
                said.contains("clone"),
                is_said,
                "project {project}: {said}: {RULES}"
            );
        }
    }

    #[test]
    fn a_budget_of_each_place_of_the_line_holds_the_worker() {
        let project = |n: u8| BudgetPlace::Project {
            project: project_id(n),
        };
        let account = AccountRef::Listed {
            account: account_id(1),
        };
        let of_account = BudgetPlace::Account {
            account: account.clone(),
        };
        let cases = [
            ("its run", BudgetPlace::Run {}, Some(run_id(12)), 12),
            ("the run above", BudgetPlace::Run {}, Some(run_id(11)), 12),
            ("its project", project(2), None, 12),
            ("the project above", project(1), None, 12),
            ("the account", of_account, None, 11),
        ];
        for (n, (what, place, run, spender)) in cases.into_iter().enumerate() {
            let mut world = World::new(&format!("placing-place-{n}"));
            world.account = Some(account.clone());
            let deep = world.price("opus");
            // The cap leaves the price of the deep tier, and then a micro-dollar less.
            world.set = vec![(place, run, deep + 7)];
            world.spent = vec![(spender, at(6), 7)];
            assert_eq!(tier(&of_reviewer(&world)), Some(Tier::Deep), "{what}");
            world.spent = vec![(spender, at(6), 8)];
            assert_eq!(tier(&of_reviewer(&world)), Some(Tier::Standard), "{what}");
            world.spent = vec![(spender, at(6), deep + 7)];
            let reached = of_reviewer(&world);
            assert_eq!(tier(&reached), None, "{what}");
            let Some(Record::Refused(refusal)) = &reached.record else {
                panic!("{what}: {reached:?}");
            };
            assert_eq!(refusal.run, run, "{what}");
        }
    }

    /// The budget of a day that the accounts file sets for an account holds the work on it, as one that a command
    /// sets there, and the tighter of the two binds. A session on another account, or on one that nobody knows, is not
    /// held by it.
    #[test]
    fn a_budget_of_the_accounts_file_holds_the_worker_on_its_account_alone() {
        let on = |n: u8| {
            Some(AccountRef::Listed {
                account: account_id(n),
            })
        };
        let mut world = World::new("placing-accounts-file");
        world.account = on(1);
        let (deep, standard) = (world.price("opus"), world.price("sonnet"));
        world.spent = vec![(11, at(6), 7)];
        world.lists(None);
        assert_eq!(tier(&of_reviewer(&world)), Some(Tier::Deep), "no budget");
        for (cap, wanted) in [
            (deep + 7, Some(Tier::Deep)),
            (deep + 6, Some(Tier::Standard)),
            (7, None),
        ] {
            world.lists(Some(cap));
            assert_eq!(tier(&of_reviewer(&world)), wanted, "{cap}: {RULES}");
        }

        let by_command = |cap| {
            let account = on(1).expect("an account");
            vec![(BudgetPlace::Account { account }, None, cap)]
        };
        for (in_the_file, of_the_command) in [(deep + 7, standard + 7), (standard + 7, deep + 7)] {
            world.lists(Some(in_the_file));
            world.set = by_command(of_the_command);
            assert_eq!(tier(&of_reviewer(&world)), Some(Tier::Standard), "{RULES}");
        }

        world.set = Vec::new();
        world.lists(Some(1));
        for other in [on(2), None] {
            world.account = other;
            assert_eq!(tier(&of_reviewer(&world)), Some(Tier::Deep), "{RULES}");
        }
    }

    #[test]
    fn a_script_is_refused_by_a_reached_budget_of_its_line_alone() {
        let mut world = World::new("placing-script");
        world.set = vec![(BudgetPlace::Run {}, Some(run_id(11)), 1_000_000)];
        let becomes = |world: &World| {
            let mut spawn = spawn(at(10), None, None);
            spawn.script = true;
            let facts = world.facts(at(10)).expect("the facts of a test");
            facts.outcome(&spawn, &Holds::default())
        };
        assert_eq!(becomes(&world), None, "{RULES}");
        world.spent = vec![(12, at(6), 1_000_000)];
        let refused = becomes(&world).expect("the budget is reached");
        assert!(matches!(refused.becomes, Becomes::Refused(_)), "{RULES}");
        assert_eq!(refused.hold, None, "{RULES}");
    }

    #[test]
    fn a_budget_of_another_run_another_project_or_another_account_holds_nothing() {
        let mut world = World::new("placing-other-places");
        world.spent = vec![(11, at(6), 100), (12, at(6), 100)];
        world.set = vec![
            (BudgetPlace::Run {}, Some(run_id(13)), 1),
            (
                BudgetPlace::Project {
                    project: project_id(3),
                },
                None,
                1,
            ),
        ];
        assert_eq!(tier(&of_reviewer(&world)), Some(Tier::Deep), "{RULES}");
        assert!(world.asked.borrow().is_empty(), "nothing is read for them");
    }

    #[test]
    fn the_caps_of_the_files_hold_the_worker_beside_the_budgets_of_a_command() {
        // The day of the project above, by its file, in dollars.
        let mut world = World::new("placing-file-day");
        world.limits("[limits]\nbudget_per_day_usd = 100\n");
        world.spent = vec![(12, at(6), 100_000_000)];
        assert_eq!(tier(&of_reviewer(&world)), None, "{RULES}");
        world.spent = vec![(12, at(6), 1_000_000)];
        assert_eq!(tier(&of_reviewer(&world)), Some(Tier::Deep), "{RULES}");
        world.set = vec![(
            BudgetPlace::Project {
                project: project_id(1),
            },
            None,
            1_000_000,
        )];
        assert_eq!(tier(&of_reviewer(&world)), None, "both hold: {RULES}");
        world.set[0].2 = 100_000_000;
        assert_eq!(tier(&of_reviewer(&world)), Some(Tier::Deep), "{RULES}");
        world.limits("[limits]\nbudget_per_day_usd = 1\n");
        assert_eq!(tier(&of_reviewer(&world)), None, "both hold: {RULES}");

        // The cap of a run of the project above holds each run of the line by itself.
        let mut world = World::new("placing-file-run");
        world.limits("[limits]\nbudget_per_run_usd = 100\n");
        world.spent = vec![(11, at(6), 100_000_000)];
        let above = of_reviewer(&world);
        let Some(Record::Refused(refusal)) = &above.record else {
            panic!("{above:?}");
        };
        assert_eq!(refusal.run, Some(run_id(11)), "{RULES}");
        world.spent = vec![(11, at(6), 1), (12, at(6), 1)];
        assert_eq!(tier(&of_reviewer(&world)), Some(Tier::Deep), "{RULES}");
    }

    /// A session writes in its worktree, and nothing that it writes there takes a limit off: not the cap of
    /// a project above, and not what counts against it.
    #[test]
    fn what_a_worktree_says_of_its_project_takes_no_work_out_of_the_day_of_a_project_above() {
        let as_in_main = "name = \"web\"\nparent = \"shop\"\n";
        for (n, (project, text)) in [
            (2, as_in_main),
            (2, "name = \"other\"\nparent = \"shop\"\n"),
            (2, "name = \"web\"\n"),
            (2, "name = \"web\"\nparent = \"none\"\n"),
            (9, as_in_main),
            (9, "name = \"mine\"\n"),
            (9, "name = \"shop\"\n"),
        ]
        .into_iter()
        .enumerate()
        {
            let mut world = World::new(&format!("placing-worktree-{n}"));
            world.in_a_worktree(project, text);
            world.limits("[limits]\nbudget_per_day_usd = 100\n");
            for (spent, wanted) in [(100_000_000, false), (1_000_000, true)] {
                world.spent = vec![(12, at(6), spent)];
                let case = format!("{project}, {text:?}, {spent}");
                assert_eq!(starts(&world), wanted, "{case}: {RULES}");
                let facts = world.facts(at(10)).expect("the facts of a test");
                let holds = Holds::default();
                let spending = Weighed {
                    spends: &facts.spends,
                    holds: &holds,
                };
                let of_day = spending.project(project_id(1), Zone::utc().day(at(6)));
                assert_eq!(of_day.money.micros(), spent, "{case}: {RULES}");
                // A call that names its model is held as well.
                let spawn = spawn(at(10), Some("reviewer"), Some("opus"));
                let outcome = facts.outcome(&spawn, &holds).expect("an outcome");
                let is_refused = matches!(outcome.becomes, Becomes::Refused(_));
                assert_eq!(!is_refused, wanted, "{case}: {RULES}");
            }
        }
    }

    /// The main checkout declares a project at the place of the session, and its worktree has none there.
    /// The project holds the run, and its day counts what that run spent and no other of the project that
    /// the worktree says.
    #[test]
    fn a_project_that_the_worktree_lacks_holds_the_run_that_works_at_its_place() {
        let mut world = World::new("placing-below-gone");
        world.in_a_worktree(2, "name = \"web\"\nparent = \"shop\"\n");
        let api = "name = \"api\"\nparent = \"shop/web\"\n[limits]\nbudget_per_day_usd = 100\n";
        world.writes("main/api/.hive/project.toml", &declares(3, api));
        world.checkouts = vec!["tree", "main/api", "main"];
        for (run, wanted) in [(12, None), (13, Some(Tier::Deep))] {
            world.spent = vec![(run, at(6), 100_000_000)];
            assert_eq!(tier(&of_reviewer(&world)), wanted, "{run}: {RULES}");
        }
        // Where its file there does not read, the coordinator is told that nobody knows its limits.
        world.writes("main/api/.hive/project.toml", "id = 3\n");
        world.spent.clear();
        let facts = world.facts(at(10)).expect("the facts of a test");
        assert!(facts.unread.is_some(), "{RULES}");
    }

    /// A branch brings two projects, the one below the other. The main checkout has neither, and the cap of
    /// the upper one holds the work of the lower.
    #[test]
    fn a_project_that_the_worktree_alone_has_holds_the_work_below_it() {
        let mut world = World::new("placing-of-a-branch");
        world.in_a_worktree(2, "name = \"web\"\nparent = \"shop\"\n");
        let site = "name = \"site\"\nparent = \"shop/web\"\n[limits]\nbudget_per_day_usd = 100\n";
        world.writes("tree/site/.hive/project.toml", &declares(3, site));
        let app = "name = \"app\"\nparent = \"shop/web/site\"\n";
        world.writes("tree/site/app/.hive/project.toml", &declares(4, app));
        world.checkouts = vec!["tree/site/app", "main", "tree/site"];
        world.alone = true;
        // One that is filed under none waits for the files, and the cap is asked before that.
        for (project, spent, wanted, is_by_the_cap) in [
            (4, 100_000_000, false, true),
            (4, 1_000_000, true, false),
            (UNFILED, 100_000_000, false, true),
            (UNFILED, 1_000_000, false, false),
        ] {
            world.project = project;
            world.spent = vec![(12, at(6), spent)];
            let case = format!("{project}, {spent}: {RULES}");
            assert_eq!(starts(&world), wanted, "{case}");
            let refused = match of_reviewer(&world).becomes {
                Becomes::Refused(words) => Some(words.contains("the budget of")),
                _ => None,
            };
            assert_eq!(refused, (!wanted).then_some(is_by_the_cap), "{case}");
        }
    }

    /// A run that is filed under no project waits in a checkout, whatever that one declares, since the session may have
    /// written it. So does one that is filed under a project which nothing declares any more. In a folder that is no
    /// checkout the rules of the installation place it.
    #[test]
    fn work_that_is_filed_nowhere_waits_in_a_checkout() {
        let mut world = World::new("placing-routes-nowhere");
        let site = declares(3, "name = \"site\"\nparent = \"shop\"\n");
        world.writes("tree/.hive/project.toml", &site);
        let here = "[[rule]]\nname = \"here\"\nmatch = { kind = \"reviewer\" }\ntier = \"fast\"\n";
        world.writes("tree/.hive/router.toml", here);
        world.checkouts = vec!["tree"];
        world.alone = true;
        for (project, wanted) in [(3, Some(Tier::Fast)), (UNFILED, None), (8, None)] {
            world.project = project;
            assert_eq!(tier(&of_reviewer(&world)), wanted, "{project}: {RULES}");
        }
        world.project = UNFILED;
        world.writes("tree/.hive/project.toml", "no file of a project");
        assert_eq!(tier(&of_reviewer(&world)), None, "{RULES}");
        world.checkouts.clear();
        assert_eq!(tier(&of_reviewer(&world)), Some(Tier::Deep), "{RULES}");
    }

    /// The run is filed under no project, and works in a worktree whose main checkout has a project file at that folder.
    /// It waits whatever the two say: the session can write the file of the main checkout as well as its own.
    #[test]
    fn work_that_is_filed_nowhere_waits_in_a_worktree_whatever_its_main_checkout_says() {
        let mut world = World::new("placing-routes-of-main");
        let another = "name = \"another\"\n";
        world.in_a_worktree(5, another);
        let here = "[[rule]]\nname = \"here\"\nmatch = { kind = \"reviewer\" }\ntier = \"fast\"\n";
        world.writes("projects/shop/router.toml", here);
        assert_eq!(tier(&of_reviewer(&world)), Some(Tier::Fast), "{RULES}");
        world.project = UNFILED;
        let web = "name = \"web\"\nparent = \"shop\"\n";
        for (project, says) in [(2, web), (5, another)] {
            world.writes("main/.hive/project.toml", &declares(project, says));
            assert_eq!(tier(&of_reviewer(&world)), None, "{says:?}: {RULES}");
        }
    }

    /// The project file of a checkout is gone, and not broken. Its work waits, whether the run is filed under the
    /// project that it declared or under none, and the reason names that file, also where the checkout above it still
    /// has its own. Work that is filed under the upper project is placed by that one.
    #[test]
    fn work_in_a_checkout_that_lost_its_project_file_waits() {
        let mut world = World::new("placing-lost");
        let of_main = declares(3, "name = \"site\"\nparent = \"shop\"\n");
        world.writes("main/.hive/project.toml", &of_main);
        world.writes("main/till/notes.md", "");
        world.alone = true;
        let of_till = "till/.hive/project.toml";
        let refused = |world: &World| match of_reviewer(world).becomes {
            Becomes::Refused(words) => words.as_str().replace('\\', "/"),
            other => panic!("the worker does not wait: {other:?}: {RULES}"),
        };
        // One that is filed under the project above it waits as well: nobody knows the pins of the nearer one.
        for project in [3, 4, UNFILED] {
            world.project = project;
            (world.checkouts, world.roots) = (Vec::new(), vec![("main/till", None)]);
            assert!(refused(&world).contains(of_till), "{project}: {RULES}");
            (world.checkouts, world.roots) =
                (vec!["main"], vec![("main/till", None), ("main", None)]);
            assert!(refused(&world).contains(of_till), "{project}: {RULES}");
        }
        world.project = 3;
        world.roots = vec![("main", None)];
        assert_eq!(tier(&of_reviewer(&world)), Some(Tier::Deep), "{RULES}");
    }

    /// The session began in a folder without a project file at five minutes. Where the folder is a checkout since
    /// later, the session is placed as before, and waits where it was one before. A file that does not load makes it
    /// wait whenever the folder became one. An earlier session of the agent does not say when this one began.
    #[test]
    fn a_checkout_that_came_after_the_session_is_none_of_work_that_is_filed_nowhere() {
        let mut world = World::new("placing-came-later");
        let site = declares(3, "name = \"site\"\nparent = \"shop\"\n");
        let here = "[[rule]]\nname = \"here\"\nmatch = { kind = \"reviewer\" }\ntier = \"fast\"\n";
        world.writes("tree/.hive/router.toml", here);
        world.checkouts = vec!["tree"];
        world.alone = true;
        world.resumed = true;
        for (since, wanted) in [
            (None, None),
            (Some(4), None),
            (Some(5), Some(Tier::Deep)),
            (Some(6), Some(Tier::Deep)),
        ] {
            world.roots = vec![("tree", since.map(at))];
            world.writes("tree/.hive/project.toml", &site);
            world.project = UNFILED;
            assert_eq!(tier(&of_reviewer(&world)), wanted, "{since:?}: {RULES}");
            // One that is filed under the project is of its checkout.
            world.project = 3;
            assert_eq!(tier(&of_reviewer(&world)), Some(Tier::Fast), "{RULES}");
            world.project = UNFILED;
            world.writes("tree/.hive/project.toml", "no file of a project");
            assert_eq!(tier(&of_reviewer(&world)), None, "{since:?}: {RULES}");
        }
    }

    /// The home keeps that the project 2 stood at `path` below the projects `above`.
    fn kept(path: &str, above: &[u8]) -> BTreeMap<ProjectId, Stood> {
        let stood = Stood {
            path: ProjectPath::new(path).expect("a path"),
            above: above.iter().copied().map(project_id).collect(),
        };
        [(project_id(2), stood)].into()
    }

    /// The files name other projects above this one than it had, so its pins may be gone.
    #[test]
    fn a_worker_of_a_project_that_moved_waits_for_the_person() {
        let mut world = World::new("placing-moved");
        world.stood = kept("shop/web", &[1]);
        assert_eq!(tier(&of_reviewer(&world)), Some(Tier::Deep), "{RULES}");
        world.stood = kept("shop/web", &[1, 9]);
        let says = "the project shop/web has other projects above it than it had";
        let waits = of_reviewer(&world);
        assert_eq!(waits.record, Some(Record::NoRoutes), "{RULES}");
        assert!(
            matches!(&waits.becomes, Becomes::Refused(words) if words.as_str().contains(says)),
            "{RULES}: {waits:?}"
        );
        let advised = advised(&world);
        assert!(
            matches!(&advised.becomes, Becomes::Advised(words) if words.as_str().contains(says)),
            "{RULES}: {advised:?}"
        );
    }

    /// The daemon starts, so it has no tree of before, and the files name the project 1 above the project 2. The
    /// home keeps that it stood below the project 3, whose budget holds its work still.
    #[test]
    fn the_budget_of_the_project_that_a_file_left_holds_a_worker_after_a_restart() {
        let mut world = World::new("placing-left-kept");
        let capped = declares(3, "[limits]\nbudget_per_day_usd = 5\n");
        world.writes("projects/site/project.toml", &capped);
        let held = |world: &World| {
            let facts = world.facts(at(10)).expect("the facts of a test");
            let is_held = facts.projects.contains(&project_id(3));
            (is_held, facts.left().to_vec())
        };
        assert_eq!(held(&world), (false, Vec::new()), "{RULES}");
        world.stood = kept("site/web", &[3]);
        assert_eq!(held(&world), (true, vec![project_id(3)]), "{RULES}");
    }

    /// Two files disagree about what stands above the project, so there are two ways up. The one of the lowest tier
    /// holds, with its own pins: a budget that has no room for them refuses the worker, and lowers it where the pin
    /// stands on the other way alone.
    #[test]
    fn a_worker_is_held_by_the_pins_of_the_way_that_places_it() {
        let mut world = World::new("placing-pins-of-a-way");
        world.writes("projects/play/project.toml", &declares(4, ""));
        let kept = world.home.folder().join("projects/shop/web");
        std::fs::remove_dir_all(kept).expect("a folder of a test goes");
        world.writes(
            "one/.hive/project.toml",
            &declares(2, "name = \"web\"\nparent = \"shop\"\n"),
        );
        world.writes(
            "two/.hive/project.toml",
            &declares(2, "name = \"web\"\nparent = \"play\"\n"),
        );
        world.checkouts = vec!["one"];
        world.other = vec!["two"];
        world.alone = true;
        let rule = |tier: &str, pin: bool| {
            format!(
                "[[rule]]\nname = \"held\"\npin = {pin}\nmatch = {{ kind = \"reviewer\" }}\ntier = \"{tier}\"\n"
            )
        };
        // Room for a worker of the tier fast and for none of the tier standard.
        let room = world.price("sonnet") - 1;
        assert!(
            world.price("haiku") <= room,
            "the prices of the test: {RULES}"
        );
        world.set = vec![(BudgetPlace::Run {}, Some(run_id(12)), room)];
        for lowest in ["shop", "play"] {
            for (pins_lowest, wanted) in [(true, None), (false, Some(Tier::Fast))] {
                let of = |project: &str| {
                    let is_lowest = project == lowest;
                    let tier = if is_lowest { "standard" } else { "deep" };
                    rule(tier, is_lowest == pins_lowest)
                };
                for project in ["shop", "play"] {
                    world.writes(&format!("projects/{project}/router.toml"), &of(project));
                }
                let placed = tier(&of_reviewer(&world));
                assert_eq!(placed, wanted, "{lowest}, {pins_lowest}: {RULES}");
            }
        }
    }

    /// A file of a worktree that disagrees leaves the project out of the tree for each checkout of it, so a
    /// run that begins in the main checkout then is filed under another project than the one declared there.
    #[test]
    fn a_run_in_the_main_checkout_is_held_by_the_project_that_is_declared_there() {
        let mut world = World::new("placing-filed-elsewhere");
        let limits = "name = \"lone\"\n[limits]\nbudget_per_day_usd = 100\n";
        world.writes("main/.hive/project.toml", &declares(4, limits));
        world.writes("tree/.hive/project.toml", &declares(4, "name = \"mine\"\n"));
        world.checkouts = vec!["main"];
        for beside in [None, Some("tree")] {
            world.other = Vec::from_iter(beside);
            for (run, wanted) in [(12, false), (13, true)] {
                world.spent = vec![(run, at(6), 100_000_000)];
                assert_eq!(starts(&world), wanted, "{beside:?} {run}: {RULES}");
            }
        }
    }

    /// The project stood below another one and names it no more: that one holds its work until the daemon
    /// starts again, and the daemon knows that it does by no file of now.
    #[test]
    fn a_project_that_stood_above_holds_the_work_by_its_caps_and_is_told_from_the_others() {
        let mut world = World::new("placing-moved");
        world.limits("[limits]\nbudget_per_day_usd = 100\n");
        world.spent = vec![(12, at(6), 100_000_000)];
        let left = |world: &World| world.facts(at(10)).expect("the facts of a test").left;
        assert_eq!(left(&world), [], "{RULES}");
        let kept = world.home.folder().join("projects/shop/web");
        std::fs::remove_dir_all(kept).expect("a folder of a test goes");
        world.writes("projects/web/project.toml", &declares(2, ""));
        assert_eq!(tier(&of_reviewer(&world)), Some(Tier::Deep), "{RULES}");
        world.trees = vec![tree_of_projects()];
        assert_eq!(tier(&of_reviewer(&world)), None, "{RULES}");
        assert_eq!(left(&world), [project_id(1)], "{RULES}");
        // One that is sealed was held by no list above it, and is held by none now.
        let list = "[limits]\nbudget_per_day_usd = 100\naccounts = [\"tag:work\"]\n";
        world.limits(list);
        let lists = |world: &World| {
            let facts = world.facts(at(10)).expect("the facts of a test");
            let of_above = facts.files.iter().find(|one| one.project == project_id(1));
            of_above.map(|one| one.lists)
        };
        assert_eq!(lists(&world), Some(true), "{RULES}");
        world.writes("projects/web/project.toml", &declares(2, "sealed = true\n"));
        assert_eq!(lists(&world), Some(false), "{RULES}");
        // It is told of a list as of a cap.
        world.limits("[limits]\naccounts = [\"tag:work\"]\n");
        assert_eq!(left(&world), [project_id(1)], "{RULES}");
        // A project that holds nothing is not told.
        world.limits("");
        assert_eq!(left(&world), [], "{RULES}");
    }

    /// As after a restart, where the registry holds the files of the home and of no other checkout.
    #[test]
    fn a_project_that_nothing_gives_is_named_where_a_budget_may_lack_its_work() {
        let named = |world: &World| {
            let of_lab = format!("no file of the project {}, so the budgets", project_id(3));
            said(world).contains(&of_lab)
        };
        let mut world = World::new("placing-no-place");
        world.elsewhere = vec![(14, 3, at(6), 1)];
        assert!(!named(&world), "no budget holds the work: {RULES}");
        world.set = vec![(BudgetPlace::Run {}, Some(run_id(12)), 100_000_000)];
        assert!(!named(&world), "it is in no budget of a run: {RULES}");
        world.limits("[limits]\nbudget_per_day_usd = 100\n");
        assert!(named(&world), "{RULES}");
        let of_nothing = core::mem::replace(&mut world.elsewhere, vec![(14, 3, at(6), 0)]);
        assert!(!named(&world), "it cost nothing: {RULES}");
        world.elsewhere = of_nothing;
        let of_today = core::mem::replace(&mut world.elsewhere, vec![(14, 3, at(6 - 24 * 60), 1)]);
        assert!(!named(&world), "it is of the day before: {RULES}");
        world.elsewhere = of_today;
        let of_today = core::mem::take(&mut world.elsewhere);
        world.unpriced = vec![(14, 3, at(6))];
        assert!(named(&world), "nobody knows what it cost: {RULES}");
        world.unpriced.clear();
        world.elsewhere = of_today;
        // A tree gives it, or a file does.
        world.trees = vec![vec![project_of_tree(3, "lab", None)]];
        assert!(!named(&world), "{RULES}");
        world.trees.clear();
        assert!(named(&world), "{RULES}");
        world.writes("projects/lab/project.toml", &declares(3, ""));
        assert!(!named(&world), "{RULES}");
    }

    #[test]
    fn a_run_above_the_work_whose_project_nothing_gives_is_named() {
        let world = World::new("placing-run-no-place");
        let of_shop = format!(
            "no file of the project {}, where a run above",
            project_id(1)
        );
        assert!(!said(&world).contains(&of_shop), "{RULES}");
        let shop = world.home.folder().join("projects/shop/project.toml");
        std::fs::remove_file(shop).expect("a file of a test goes");
        // No file declares the parent then, so a worker waits unless the router only advises.
        let Becomes::Advised(said) = advised(&world).becomes else {
            panic!("no words for the coordinator: {RULES}");
        };
        assert!(said.contains(&of_shop), "{said}: {RULES}");
    }

    /// What nobody could ask was to be said already, of a run above the work that nobody knows.
    #[test]
    fn a_project_with_no_place_is_named_beside_what_nobody_could_ask() {
        let mut world = World::new("placing-both-said");
        world.limits("[limits]\nbudget_per_day_usd = 100\n");
        world.set = vec![(BudgetPlace::Run {}, Some(run_id(14)), 1)];
        world.lost = vec![11];
        world.elsewhere = vec![(15, 3, at(6), 1)];
        let said = said(&world);
        for part in [
            "A run above this one is not known",
            "no file of the project",
        ] {
            assert!(said.contains(part), "{said}: {RULES}");
        }
    }

    /// The model of the version costs less here than the one of today.
    #[test]
    fn what_is_held_for_a_short_name_is_the_price_of_the_model_that_the_version_gives() {
        let mut world = World::new("placing-held-by-name");
        world.writes(
            "prices.toml",
            "as_of = 2029-12-31\n\n[[model]]\nnames = [\"claude-opus-5-5\"]\nwindow = 100000\n\n[[model.price]]\nfrom = 2029-12-01\ninput = \"0.01\"\noutput = \"0.01\"\ncache_read = \"0.01\"\n",
        );
        world.set = vec![(BudgetPlace::Run {}, Some(run_id(12)), 100_000_000)];
        world.answered = Some(model("sonnet"));
        let asked = spawn(at(10), None, Some("opus"));
        let held = |world: &World| {
            let facts = world.facts(at(10)).expect("the facts of a test");
            facts.price_as_asked(&asked).map(Money::micros)
        };
        assert_eq!(held(&world), Some(world.price("opus")), "{RULES}");
        world.version = Some("2.1.347");
        assert_eq!(held(&world), Some(10_000), "{RULES}");
        // Where no table loads nobody knows a price, and nothing is held.
        let mut facts = world.facts(at(10)).expect("the facts of a test");
        facts.prices = None;
        assert_eq!(facts.price_as_asked(&asked), None, "{RULES}");
    }

    /// The table lists no such model and none of its family, so it may cost as much as any.
    #[test]
    fn what_is_held_for_a_model_with_no_price_is_the_price_of_the_dearest_one() {
        let mut world = World::new("placing-held-unlisted");
        world.set = vec![(BudgetPlace::Run {}, Some(run_id(12)), 100_000_000)];
        let dearest = NAMES.map(|name| world.price(name)).into_iter().max();
        let facts = world.facts(at(10)).expect("the facts of a test");
        for name in ["my-own-model", "claude-nova-1"] {
            let held = facts.price_as_asked(&spawn(at(10), None, Some(name)));
            assert_eq!(held.map(Money::micros), dearest, "{name}: {RULES}");
        }
    }

    /// The worktree declares a sealed project, and its main checkout one that stands below the same list.
    #[test]
    fn a_list_that_one_checkout_seals_off_holds_the_work_by_the_other_one() {
        let below = "name = \"web\"\nparent = \"shop\"\n";
        let sealed = format!("{below}sealed = true\n");
        for (of_main, text, wanted) in [(3, below, true), (2, sealed.as_str(), false)] {
            let mut world = World::new(&format!("placing-seal-{of_main}"));
            world.limits("[limits]\naccounts = [\"tag:work\"]\n");
            world.in_a_worktree(2, &sealed);
            let text = text.replace("web", if of_main == 3 { "other" } else { "web" });
            world.writes("main/.hive/project.toml", &declares(of_main, &text));
            let facts = world.facts(at(10)).expect("the facts of a test");
            let of_above = facts.files.iter().find(|one| one.project == project_id(1));
            let lists = of_above.map(|one| one.lists);
            assert_eq!(lists, Some(wanted), "{of_main}: {RULES}");
        }
    }

    /// Whoever reads it tells the person, so its words end with what helps, as those of a launch do.
    #[test]
    fn a_worker_that_waits_for_what_the_home_keeps_is_told_the_way_out() {
        use hive_router::rules::ways::Why;

        use super::super::door::testing::WAY_OUT;

        let mut world = World::new("worker-way-out");
        let file = "/far/file".to_owned();
        for why in [Why::Unknown { file: file.clone() }, Why::Forgotten { file }] {
            world.waits = Some(why.clone());
            for level in [Level::Advise, Level::Enforce] {
                let facts = world.facts(at(10)).expect("the facts of a test");
                let asked = Spawn {
                    level,
                    ..spawn(at(10), None, None)
                };
                let of = facts.outcome(&asked, &Holds::default());
                let words = match (level, of.expect("an outcome").becomes) {
                    (Level::Enforce, Becomes::Refused(words))
                    | (Level::Advise, Becomes::Advised(words)) => words,
                    (_, becomes) => panic!("{level:?}: {becomes:?}: {RULES}"),
                };
                assert!(words.contains(&why.to_string()), "{words}: {RULES}");
                assert!(words.ends_with(WAY_OUT), "{words}: {RULES}");
            }
        }
    }

    /// The project of the run above stood below another one, whose file caps each run.
    #[test]
    fn a_run_above_the_work_is_held_by_the_files_above_its_own_project() {
        let mut world = World::new("placing-over");
        let limits = "[limits]\nbudget_per_run_usd = 100\n";
        world.writes("projects/over/project.toml", &declares(3, limits));
        world.spent = vec![(11, at(6), 100_000_000)];
        assert_eq!(tier(&of_reviewer(&world)), Some(Tier::Deep), "{RULES}");
        world.trees = vec![vec![
            project_of_tree(3, "over", None),
            project_of_tree(1, "shop", Some(3)),
        ]];
        assert_eq!(tier(&of_reviewer(&world)), None, "{RULES}");
    }

    /// The tree forgets a run a day after its end, and its start stays known.
    #[test]
    fn a_run_that_folded_holds_and_counts_as_it_did_before() {
        let run = |n: u8, cap: u64| (BudgetPlace::Run {}, Some(run_id(n)), cap);
        // The budget of the run above, by a command and by its file.
        let mut world = World::new("placing-folded");
        world.folded = vec![11, 13];
        world.set = vec![run(11, 1_000_000)];
        world.spent = vec![(11, at(1), 1_000_000)];
        assert_eq!(tier(&of_reviewer(&world)), None, "{RULES}");
        assert_eq!(*world.asked.borrow(), [None], "each line: {RULES}");
        world.set.clear();
        world.limits("[limits]\nbudget_per_run_usd = 1\n");
        assert_eq!(tier(&of_reviewer(&world)), None, "{RULES}");
        // What a run below spent counts in the one of the session.
        world.limits("");
        world.set = vec![run(12, 1_000_000)];
        assert_eq!(tier(&of_reviewer(&world)), Some(Tier::Fast), "{RULES}");
        world.spent = vec![(13, at(6), 1_000_000)];
        assert_eq!(tier(&of_reviewer(&world)), None, "{RULES}");
        // Also where the tree forgot each run but the one of the session, every one above is known.
        let facts = world.facts(at(10)).expect("the facts of a test");
        assert_eq!(
            (facts.runs.len(), facts.knows_its_runs()),
            (2, true),
            "{RULES}"
        );
    }

    /// A run opens at the first event of its session that comes, and what the transcript says of the days
    /// before that comes later.
    #[test]
    fn a_request_that_is_older_than_the_start_of_its_run_counts_towards_its_budget() {
        let (days_before, cap) = (at(-2 * 24 * 60), 100_000_000);
        for (name, spent, held, folded) in [
            ("own", 12, 12, vec![]),
            ("below", 13, 12, vec![13]),
            ("above", 11, 11, vec![]),
            ("folded", 11, 11, vec![11]),
        ] {
            let mut world = World::new(&format!("placing-older-{name}"));
            world.folded = folded;
            world.set = vec![(BudgetPlace::Run {}, Some(run_id(held)), cap)];
            assert!(starts(&world), "{name}: it has room: {RULES}");
            world.spent = vec![(spent, days_before, cap)];
            assert!(!starts(&world), "{name}: nothing is left: {RULES}");
        }
    }

    #[test]
    fn every_line_is_read_for_the_budget_of_a_run_and_else_those_of_the_day() {
        let project = BudgetPlace::Project {
            project: project_id(2),
        };
        let run = |n: u8| (BudgetPlace::Run {}, Some(run_id(n)), 1_000_000_000);
        for (name, set, from) in [
            (
                "day",
                vec![(project.clone(), None, 1_000_000_000)],
                Some(at(10)),
            ),
            ("run", vec![(project, None, 1_000_000_000), run(12)], None),
            ("above", vec![run(12), run(11)], None),
        ] {
            let mut world = World::new(&format!("placing-from-{name}"));
            world.set = set;
            of_reviewer(&world);
            assert_eq!(*world.asked.borrow(), [from], "{name}: {RULES}");
        }
    }

    /// A rule of the file reads the model by its id, also where a short name was said of it, and what says
    /// it.
    #[test]
    fn a_rule_reads_the_model_that_a_worker_starts_on_by_its_id_and_what_says_it() {
        let mut world = World::new("placing-starts-on");
        world.set = vec![held()];
        world.defines("reviewer", "model: haiku\n");
        world.defines("tester", "");
        world.defines("writer", "model: [opus]\n");
        let facts = world.facts(at(10)).expect("the facts of a test");
        let on = |spawn: &Spawn, tested: Option<&Tested>| {
            starts_on(spawn, facts.model.as_ref(), &facts.types, tested)
        };
        let tested = facts.tested.as_ref();
        assert!(tested.is_some(), "the version of the session is tested");
        let is = |model: DialSetting, by: SaidBy| StartsOn::Model { model, by };
        for (of, call, wanted) in [
            ("reviewer", None, is(model("haiku"), SaidBy::Definition)),
            (
                "reviewer",
                Some("sonnet"),
                is(model("sonnet"), SaidBy::Call),
            ),
            (
                "reviewer",
                Some("inherit"),
                is(model("opus"), SaidBy::Agent),
            ),
            ("tester", None, is(model("opus"), SaidBy::Agent)),
            ("fork", Some("haiku"), is(model("opus"), SaidBy::Agent)),
            ("writer", None, StartsOn::NotKnown),
            ("other", None, StartsOn::NotKnown),
        ] {
            let got = on(&spawn(at(10), Some(of), call), tested);
            assert_eq!(got, wanted, "{of} {call:?}: {RULES}");
        }
        // In a version that nobody tested a short name stands as it is written.
        let short = DialSetting::from_reported("sonnet").expect("a name of a test");
        let named = spawn(at(10), Some("reviewer"), Some("sonnet"));
        assert_eq!(on(&named, None), is(short, SaidBy::Call), "{RULES}");
        let mut script = spawn(at(10), None, None);
        script.script = true;
        assert_eq!(on(&script, tested), StartsOn::NotKnown, "{RULES}");
    }

    #[test]
    fn the_model_that_a_worker_starts_on_is_known_by_its_call_its_type_and_its_agent() {
        let mut world = World::new("placing-asked");
        world.set = vec![held()];
        let facts = world.facts(at(10)).expect("the facts of a test");
        let asked = |facts: &Facts, of: Option<&str>, named: Option<&str>| {
            let asked = facts.asked(&spawn(at(10), of, named));
            asked.map(|model| model.as_str().to_owned())
        };
        let named = |family: &str| Some(model(family).as_str().to_owned());
        for (of, call, wanted) in [
            // A short name stands as it is written.
            (None, Some("haiku"), Some("haiku".to_owned())),
            (Some("Explore"), Some("sonnet"), Some("sonnet".to_owned())),
            // The agent ran on Opus, by the report on its session.
            (None, Some("inherit"), named("opus")),
            (None, None, named("opus")),
            (Some("general-purpose"), None, named("opus")),
            (Some("General Purpose"), None, named("opus")),
            // The harness brings this one, and nobody defines the other.
            (Some("Explore"), None, named("opus")),
            (Some("web-fetch"), None, Some("haiku".to_owned())),
            (Some("reviewer"), None, None),
            (
                None,
                Some("made-up-model"),
                Some("made-up-model".to_owned()),
            ),
            (None, Some("claude"), Some("claude".to_owned())),
            // A fork runs on the model of its agent, whatever its call names.
            (Some("fork"), Some("haiku"), named("opus")),
            (Some("Fork"), Some("haiku"), named("opus")),
        ] {
            assert_eq!(asked(&facts, of, call), wanted, "{of:?} {call:?}: {RULES}");
        }
        // Of a type that does not read nobody knows the definition, but the call still names a model.
        // Its work is of no kind, so the default tier of the project is the one that is advised.
        for (call, wanted) in [(None, None), (Some("haiku"), Some("haiku".to_owned()))] {
            let mut unread = spawn(at(10), None, call);
            unread.of = WorkerType::Unread;
            let got = facts.asked(&unread).map(|model| model.as_str().to_owned());
            assert_eq!(got, wanted, "{call:?}: {RULES}");
            let outcome = facts.outcome(&unread, &Holds::default());
            let outcome = outcome.expect("something becomes of the spawn");
            // A budget holds the work, and nobody can weigh a model that nobody knows.
            assert_eq!(tier(&outcome), call.map(|_| Tier::Standard), "{RULES}");
        }
        // The model that answered last stands over the one of the placement.
        world.answered = Some(model("sonnet"));
        let facts = world.facts(at(10)).expect("the facts of a test");
        assert_eq!(asked(&facts, None, None), named("sonnet"), "{RULES}");
        // A definition names the model of its type, also of one that the harness brings.
        world.defines("reviewer", "model: haiku\n");
        world.defines("tester", "");
        world.defines("writer", "model: [opus]\n");
        world.defines("Explore", "model: claude-opus-4-7\n");
        let facts = world.facts(at(10)).expect("the facts of a test");
        for (of, call, wanted) in [
            ("reviewer", None, Some("haiku".to_owned())),
            ("Reviewer", None, Some("haiku".to_owned())),
            ("reviewer", Some("opus"), Some("opus".to_owned())),
            ("tester", None, named("sonnet")),
            ("writer", None, None),
            ("Explore", None, Some("claude-opus-4-7".to_owned())),
            ("other", None, None),
        ] {
            let got = asked(&facts, Some(of), call);
            assert_eq!(got, wanted, "{of:?} {call:?}: {RULES}");
        }
    }

    /// A worker may start workers too, and it runs on another model than the agent of its session.
    #[test]
    fn the_model_of_an_agent_that_asks_is_its_own_and_of_no_other() {
        let mut world = World::new("placing-asks");
        world.set = vec![held()];
        // What a worker with no model named starts on, and whether a call can name the tier.
        let knows = |world: &World| {
            let facts = world.facts(at(10)).expect("the facts of a test");
            let mut spawn = spawn(at(10), Some("Explore"), None);
            spawn.agent = world.agent;
            assert!(facts.are_of(&spawn), "{RULES}");
            let model = facts.asked(&spawn).map(|model| model.as_str().to_owned());
            spawn.model = Some("haiku".to_owned());
            let outcome = facts.outcome(&spawn, &Holds::default());
            let outcome = outcome.expect("something becomes of the spawn");
            (model, matches!(outcome.becomes, Becomes::Dial { .. }))
        };
        let own = |family: &str| Some(model(family).as_str().to_owned());
        assert_eq!(knows(&world), (own("opus"), true), "the session's: {RULES}");
        for agent in [Some(agent_id(22)), None] {
            world.agent = agent;
            assert_eq!(knows(&world), (None, false), "{agent:?}: {RULES}");
        }
        world.answered = Some(model("sonnet"));
        assert_eq!(knows(&world), (None, false), "no agent: {RULES}");
        world.agent = Some(agent_id(22));
        assert_eq!(knows(&world), (own("sonnet"), true), "a worker: {RULES}");
        // An ask of one agent is not answered by the facts of another.
        let facts = world.facts(at(10)).expect("the facts of a test");
        assert!(!facts.are_of(&spawn(at(10), None, None)), "{RULES}");
    }

    #[test]
    fn the_definitions_are_read_where_a_budget_holds_the_work_alone() {
        let mut world = World::new("placing-definitions");
        world.defines("reviewer", "model: haiku\n");
        world.set.clear();
        let asked = |world: &World| {
            let facts = world.facts(at(10)).expect("the facts of a test");
            facts.asked(&spawn(at(10), Some("reviewer"), None))
        };
        assert_eq!(asked(&world), None, "{RULES}");
        world.set = vec![held()];
        assert!(asked(&world).is_some(), "{RULES}");
    }

    /// A budget of the run of the session that nothing reaches.
    fn held() -> (BudgetPlace, Option<RunId>, u64) {
        (BudgetPlace::Run {}, Some(run_id(12)), 1_000_000_000)
    }

    #[test]
    fn a_worker_whose_tier_no_call_can_name_is_weighed_by_the_model_of_its_definition() {
        let mut world = World::new("placing-by-definition");
        // Nobody tested the version, so no call is sure to give a model.
        world.version = None;
        let (haiku, opus) = (world.weighs("haiku"), world.weighs("opus"));
        world.set = vec![(BudgetPlace::Run {}, Some(run_id(12)), haiku)];
        assert!(haiku < opus, "the prices of the test");
        for (model, starts) in [("haiku", true), ("opus", false), ("inherit", false)] {
            world.defines("reviewer", &format!("model: {model}\n"));
            let becomes = of_reviewer(&world).becomes;
            assert_eq!(
                matches!(becomes, Becomes::Advised(_)),
                starts,
                "{model}: {becomes:?}: {RULES}"
            );
        }
    }

    #[test]
    fn a_short_name_gives_what_the_version_of_the_session_and_its_agent_say() {
        let mut world = World::new("placing-names");
        let becomes = |world: &World| of_reviewer(world).becomes;
        let named = |model: &str| Becomes::Dial {
            model: model.to_owned(),
            effort: Some("high".to_owned()),
        };
        // The agent runs on the Opus of the tier, so the name gives that one in each version.
        assert_eq!(becomes(&world), named("opus"), "{RULES}");
        world.version = Some("2.1.347");
        assert_eq!(becomes(&world), named("opus"), "{RULES}");
        // On a Sonnet the name gives the Opus of the version, which is an older one here.
        world.answered = Some(model("sonnet"));
        assert!(matches!(becomes(&world), Becomes::Advised(_)), "{RULES}");
        world.version = Some("2.1.354");
        assert_eq!(becomes(&world), named("opus"), "{RULES}");
        // On an older Opus it gives that one, and in an untested version nobody can say it.
        world.answered = Some(DialSetting::from_reported("claude-opus-4-7").expect("a model"));
        assert!(matches!(becomes(&world), Becomes::Advised(_)), "{RULES}");
        // Of an agent that is known by the short name alone nobody knows the version it runs on.
        world.answered = Some(DialSetting::from_reported("opus").expect("a model"));
        assert!(matches!(becomes(&world), Becomes::Advised(_)), "{RULES}");
        (world.answered, world.version) = (Some(model("sonnet")), None);
        assert!(matches!(becomes(&world), Becomes::Advised(_)), "{RULES}");
    }

    /// Its model has a price now, and the request was counted before it had one.
    #[test]
    fn a_request_of_unknown_cost_of_a_model_with_a_price_reaches_a_budget_by_its_estimate() {
        let mut world = World::new("placing-estimate-priced");
        let of_project = BudgetPlace::Project {
            project: project_id(2),
        };
        world.set = vec![(of_project, None, world.price("opus"))];
        for (tokens, wanted) in [(0, Some(Tier::Deep)), (2_000_000, None)] {
            world.new = vec![(12, 21, at(6), id_of("opus"), tokens)];
            assert_eq!(tier(&of_reviewer(&world)), wanted, "{tokens}: {RULES}");
        }
    }

    #[test]
    fn a_model_with_no_price_reaches_a_budget_by_an_estimate_of_its_tokens() {
        let project = BudgetPlace::Project {
            project: project_id(2),
        };
        // The coordinator is the agent 21, and a worker of it the agent 22.
        for (n, agent) in [21, 22].into_iter().enumerate() {
            let mut world = World::new(&format!("placing-estimate-{n}"));
            let dearest = world.weighs("opus");
            world.set = vec![(project.clone(), None, 2 * dearest)];
            for (named, tokens, stops) in [
                ("claude-opus-99", 2_000_000, true),
                // So much is left that the cheapest tier fits.
                ("claude-opus-99", 1_000_000, false),
                // Nobody knows the family, so it is weighed as the dearest model of the table.
                ("made-up-model", 2_000_000, true),
                // Nobody knows its tokens, so it stands in the count alone.
                ("claude-opus-99", 0, false),
            ] {
                let case = format!("{agent}: {named}, {tokens}");
                world.new = vec![(12, agent, at(6), named, tokens)];
                let got = of_reviewer(&world);
                let Becomes::Refused(words) = &got.becomes else {
                    assert!(!stops, "{case}: {got:?}: {RULES}");
                    continue;
                };
                assert!(stops, "{case}: {got:?}: {RULES}");
                assert!(
                    words.contains(" of 1 request of unknown cost ("),
                    "{case}: {words}"
                );
                assert!(
                    words.contains(&format!("({named} at the price of ")),
                    "{case}: {words}"
                );
                // The log holds the money that is known, which is none, and the count.
                let Some(Record::Refused(refusal)) = &got.record else {
                    panic!("{case}: no refusal in {got:?}");
                };
                assert_eq!(
                    (refusal.bound.spent, refusal.bound.unpriced.get()),
                    (Money::ZERO, 1)
                );
                // The item of the inbox reads what of it is an estimate, and for which models.
                let facts = world.facts(at(10)).expect("the facts of a test");
                let reached = refusal.reached.as_ref().expect("a reached budget");
                let estimated = facts.estimated((reached, refusal.run), &got.holding);
                let estimated = estimated.unwrap_or_else(|| panic!("{case}: no estimate"));
                assert!(
                    estimated.money >= refusal.bound.cap,
                    "{case}: {estimated:?}"
                );
                let models = estimated.models.iter().map(DialSetting::as_str);
                assert_eq!(models.collect::<Vec<_>>(), [named], "{case}: {RULES}");
            }
            // The price that the person gives the model takes the place of the estimate.
            world.new = vec![(12, agent, at(6), "claude-opus-99", 2_000_000)];
            assert_eq!(tier(&of_reviewer(&world)), None);
            world.writes(
                "prices.toml",
                "as_of = 2029-12-31\n\n[[model]]\nnames = [\"claude-opus-99\"]\nwindow = 100000\n\n[[model.price]]\nfrom = 2029-12-01\ninput = \"0.01\"\noutput = \"0.01\"\ncache_read = \"0.01\"\n",
            );
            assert_eq!(tier(&of_reviewer(&world)), Some(Tier::Deep), "{RULES}");
        }
    }

    #[test]
    fn each_way_out_that_a_refusal_names_starts_a_worker_in_a_version_that_nobody_tested() {
        let mut world = World::new("placing-untested");
        world.version = None;
        let sonnet = world.weighs("sonnet");
        assert!(sonnet < world.weighs("opus"), "the prices of the test");
        world.set = vec![(
            BudgetPlace::Project {
                project: project_id(2),
            },
            None,
            sonnet,
        )];
        // Nobody defines the type, so nobody knows its model.
        let refused = of_reviewer(&world).becomes;
        assert!(
            matches!(&refused, Becomes::Refused(words) if words.ends_with(" A worker starts where its call names sonnet or haiku.")),
            "{refused:?}"
        );
        let facts = world.facts(at(10)).expect("the facts of a test");
        for (name, starts) in [("opus", false), ("sonnet", true), ("haiku", true)] {
            let spawn = spawn(at(10), Some("reviewer"), Some(name));
            let outcome = facts.outcome(&spawn, &Holds::default());
            let becomes = outcome.expect("something becomes of the spawn").becomes;
            assert_eq!(
                matches!(becomes, Becomes::Advised(_)),
                starts,
                "{name}: {becomes:?}"
            );
        }
    }

    /// A file of routes that never loaded makes the launches of its project wait, and so the workers at
    /// `enforce`. At `advise` the worker starts, and at `enforce` a script that starts workers does. A
    /// reached budget is said before the file, and holds each of them.
    #[test]
    fn a_file_of_routes_that_never_loaded_holds_a_worker_and_a_reached_budget_is_said_before_it() {
        let mut world = World::new("placing-no-routes");
        world.writes("projects/shop/router.toml", "this is no file of routes");
        let of = |world: &World, level: Level, script: bool| {
            let facts = world.facts(at(10)).expect("the facts of a test");
            let spawn = Spawn {
                level,
                script,
                ..spawn(at(10), Some("reviewer"), None)
            };
            facts.outcome(&spawn, &Holds::default())
        };
        let waits = of(&world, Level::Enforce, false).expect("it waits");
        assert_eq!(waits.record, Some(Record::NoRoutes), "{RULES}");
        assert_eq!(waits.hold, None, "{RULES}");
        let of_shop = |words: &str| words.contains("projects/shop/router.toml never loaded");
        let file = |words: &str| of_shop(&words.replace('\\', "/"));
        assert!(
            matches!(&waits.becomes, Becomes::Refused(words) if file(words.as_str())),
            "{RULES}: {waits:?}"
        );
        let advised = of(&world, Level::Advise, false).expect("it is advised");
        assert!(
            matches!(&advised.becomes, Becomes::Advised(words) if file(words.as_str())),
            "{RULES}: {advised:?}"
        );
        assert_eq!(of(&world, Level::Enforce, true), None, "a script: {RULES}");
        world.limits("[limits]\nbudget_per_day_usd = 1\n");
        world.spent = vec![(12, at(6), 1_000_000)];
        for (level, script) in [
            (Level::Advise, false),
            (Level::Enforce, false),
            (Level::Enforce, true),
        ] {
            let reached = of(&world, level, script).expect("the budget holds it");
            assert!(
                matches!(&reached.becomes, Becomes::Refused(words) if !file(words.as_str())),
                "{level:?}, {script}: {RULES}: {reached:?}"
            );
        }
        // The same call starts it once the file is mended.
        world.limits("");
        world.writes("projects/shop/router.toml", "");
        let placed = of(&world, Level::Enforce, false).expect("the router places it");
        assert!(
            matches!(placed.record, Some(Record::Decided(_))),
            "{placed:?}"
        );
    }

    #[test]
    fn a_session_that_the_tree_does_not_hold_gives_no_facts() {
        let world = World::new("placing-unknown");
        let mut other = spawn(at(10), None, None);
        other.session = super::super::world::session_id(99);
        let facts = world.facts(at(10)).expect("the facts of a test");
        assert!(!facts.are_of(&other), "{RULES}");
        assert!(facts.are_of(&spawn(at(10), None, None)), "{RULES}");
    }

    #[test]
    fn what_is_held_for_a_worker_stands_in_each_place_of_its_line() {
        let mut world = World::new("placing-places");
        let places = |world: &World| {
            let facts = world.facts(at(10)).expect("the facts of a test");
            facts.places()
        };
        let mut line = vec![
            Place::Run(run_id(12)),
            Place::Run(run_id(11)),
            Place::Project(project_id(2)),
            Place::Project(project_id(1)),
        ];
        assert_eq!(places(&world), line, "{RULES}");
        world.account = Some(AccountRef::Listed {
            account: account_id(1),
        });
        line.push(Place::Account(account_id(1)));
        assert_eq!(places(&world), line, "{RULES}");
    }
}
