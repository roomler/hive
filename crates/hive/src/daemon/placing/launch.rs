//! What the daemon knows of a launch before there is a session ([`Facts`]), and what becomes of it
//! (`crate::enforce::launch`).
//!
//! The job of the launch asks on the thread of the writer, before it writes anything, as the job of a hook
//! asks for a worker: over the tree and the budgets as the writer sees them, and by the same functions
//! (`super::worker::weighing`, `super::desk`).
//!
//! - **The folder** of the session is one that a project file declares on this node ([`folder`]). It is
//!   resolved, and its files are read, before the job, as those of a worker are (`super::laid`). One that
//!   does not resolve is none to launch in, and no other is taken in its place.
//! - **A folder is named by an id** that is made of a spelling of it, byte for byte, and one folder has many: with
//!   a link in it, a short name of Windows, another case, or `/` for `\`. So the id is taken where it is that of the
//!   folder as the system spells it, as a project file spells it, or as a session reported it that was there
//!   ([`among`]). What counts is where that spelling leads now: to a folder that a file declares, or the launch is
//!   refused. An id does not say which kind of spelling it is of. Where the file writes a folder as the system does,
//!   and a link takes its name after somebody was shown the folder, the launch follows that link to another folder of
//!   the project. So `hive steer launch` looks again right before it sends, and what happens between that look and
//!   this reading nobody sees.
//! - **The work** is of the run that the launch opens, or of the one that it joins and each above it, and
//!   of each project that holds it (`super::line`). A run that the launch opens has spent nothing, and the
//!   cap for each run of its project's files holds it from the start. So does the cap that the launch itself
//!   gives that run ([`ToPlace::cap`]).
//! - **The routes** are those of the project with the files of the folder ([`super::door`]). Where these make a
//!   launch wait, it is refused until they are mended. So it is where they do not give the project the place that
//!   the home keeps of it, until the person says that it moved. No route is guessed.
//! - **In shadow** nothing that was spent is read, since no budget is asked there: whether one holds the launch
//!   is all that it needs.
//! - **The accounts** are those of the person's order that have a profile ([`Listed`]). While nobody lists
//!   one ([`NoneListed`]), the session starts on the person's own profile, and the decision names no
//!   account. Once the accounts file lists one, the order of the person is given (`crate::accounts::launch`), and
//!   the default profile takes a session only where an account of the list names it. Where no account takes the
//!   session, the refusal says why of each, and a question of the order is raised in the inbox beside it
//!   ([`Became::asks`]). No session starts on the account that the question is about before the answer.
//! - **The budget of an account** holds the launch that the order places on it, whether a command set it or the
//!   accounts file (`super::listed`). It is one of the day of the launch, by the clock of the daemon: what was spent
//!   before midnight counts in no launch after it, and a clock that is set back over midnight finds the day before as
//!   it was left.
//! - **An account that pays by a key** costs money with each request and has no window that would stop it. So a launch that
//!   the order places there is refused at every level unless a budget of a day stands on that very account, set by the
//!   accounts file or by a command ([`Facts::pays`]). It is refused as well where the log shows that Hive does not count
//!   what is spent there (`super::uncounted`), since a budget holds nothing that nobody counts. A budget of the run or of the project does not take its place: it
//!   bounds that work and not what the account costs. No other account is taken instead. The place of the account in
//!   the order and its budget are the person's word for it, said once, so nobody is asked at each launch, and each
//!   refusal by that budget names the account, that it pays by a key, and what is left of it today.
//! - **The hold** is taken in the step that places the launch (`super::desk::Desk::launch`), in the name of
//!   its session and its agent. It ends with the first request of them that is counted, with their end, with a
//!   launch that did not begin, or by its time. It is in memory, so a daemon that starts holds nothing.
//! - **What nobody can judge** is refused with what helps: while the places of the other runs are still being
//!   read and a budget holds the launch, or may hold the run that it joins at `enforce` ([`Facts::as_read`]), and
//!   while the file of rules is refused ([`without_rules`]). A budget that nobody could weigh, as one of an account
//!   while none is listed, refuses the launch at `enforce`. At `advise` it does not, and what was spent in a place
//!   whose folder nobody knows, which no wait mends, does at no level. The words for whoever launches say it then
//!   ([`Became::unasked`]).
//! - **A run above the launch** may have a cap that only a file in its own folder says. So where no file of its
//!   project was read, its places are read with the folder of the launch (`super::laid::Others`). At `enforce`
//!   the launch waits for them ([`Facts::as_read`]), and it is refused where they give no such file, with the
//!   folder and what helps ([`Uncapped`]). At any other level it goes and says so.
//! - **What the log gets** ([`events`]) is `placement.decided` in the envelope of the session, and of a
//!   refusal by a budget what a worker's has (`super::step`). Where the launch would have opened its run, no
//!   event names that run. A budget that is reached raises an item of the inbox behind them ([`Became::events`]).
//! - **What a refusal says** names no folder, but for the place of a project file that is to be written
//!   ([`Uncapped`]), since it is the answer to a command.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;
use std::sync::Arc;

use hive_adapter::Declaration;
use hive_api::contract::cost::CostLine;
use hive_api::contract::error::Problem;
use hive_api::contract::views::CostSum;
use hive_core::account::{Account, AccountKind};
use hive_core::clock::{Clock, Entropy};
use hive_core::cost::{Money, PriceTable};
use hive_core::event::budget::{BoundPlace, Reached};
use hive_core::event::placement::Level;
use hive_core::event::{Data, Event};
use hive_core::id::{
    AccountId, AgentId, NodeId, PersonId, ProjectId, RunId, SessionId, WorkspaceId,
};
use hive_core::name::RoleName;
use hive_core::place::Folder as Path;
use hive_core::placement::{AccountRef, DialSetting, Placement, Tier};
use hive_core::spine::AgentRole;
use hive_core::time::Timestamp;
use hive_registry::problem::printable;
use hive_router::accounts::Item;
use hive_router::budget::{Budget, Place, Spending, Standing, Work, line};
use hive_router::contract::{AccountState, For, NodeState, Request, Router, State};
use hive_router::enforce::accounts::{Line, through};
use hive_router::enforce::files::{of_list, steps};
use hive_router::enforce::{Limits, account_of, pins};
use hive_router::rules::Rules;
use hive_router::rules::ways::{Answer, Ways};
use hive_router::shadow::kind;
use hive_store::projections::cost::day::Zone;
use hive_store::projections::tree::places::Place as Folder;
use hive_tui::page::words;

use super::came::is_masked;
use super::item::Estimated;
use super::laid::Said;
use super::learning::places_of;
use super::prices::Prices;
use super::runs::Runs;
use super::spent::{Holds, Weighed};
use super::step;
use super::uncounted::Shown;
use super::worker::{Around, NoFacts, Weighing, estimated, places, weighing, without_a_place};
use crate::accounts::launch::OfOrder;
use crate::enforce::launch::{Known, Launch, Left, NoLaunch, Uncapped, outcome};
use crate::enforce::record::ReachedBudget;
use crate::rules::hook::NotRecorded;

/// The person's accounts, as a launch may take one.
pub trait Listed: Send + Sync {
    /// Those of the person's order that have a profile, in that order, each with its headroom at `at`.
    /// `allowed` says whether the project may use one. One that it may not use stays in the list, so that
    /// a refusal names it.
    fn states(&self, at: Timestamp, allowed: &dyn Fn(&Account) -> bool) -> Vec<AccountState>;

    /// Whether the person's own profile on this node holds the account, as far as anybody knows.
    fn is_own(&self, account: &AccountRef) -> bool;
}

/// No account is listed: a session starts on the person's own profile.
#[derive(Clone, Copy, Debug)]
pub struct NoneListed;

impl Listed for NoneListed {
    fn states(&self, _: Timestamp, _: &dyn Fn(&Account) -> bool) -> Vec<AccountState> {
        Vec::new()
    }

    fn is_own(&self, _: &AccountRef) -> bool {
        false
    }
}

/// A launch as it is to be placed.
#[derive(Clone, Debug)]
pub struct ToPlace {
    /// The project in which the session works.
    pub project: ProjectId,
    /// The role of its agent.
    pub role: Option<RoleName>,
    /// The tier that the person named, who that is beside it. It stands above every route.
    pub tier: Option<(Tier, PersonId)>,
    /// The node.
    pub node: NodeId,
    /// The run.
    pub run: RunId,
    /// Whether the launch opens this run. The log holds nothing of it then.
    pub opens: bool,
    /// The cap that the launch gives its run, for all of its time. The job of the launch writes it (`budget.set`)
    /// beside the start of the run, so the log does not hold it yet. It holds the launch as if it did, beside the
    /// cap for each run of the project's files.
    pub cap: Option<Money>,
    /// How many events of the log are lost as the person was shown it, where they said yes to that (`super::lost`).
    pub knows: Option<NonZeroU32>,
    /// The agent.
    pub agent: AgentId,
    /// Hive's id of the session.
    pub session: SessionId,
}

/// Where the person finds the folders of a project, which a refusal does not name (the module doc).
const DECLARED: &str = "The folders of a project are its checkouts that hold a .hive/project.toml, and those that a [[workspace]] of its project file names. The page docs/concepts/project.md of Hive describes both.";

/// What makes the daemon know a folder that the file of its own repository alone declares, in which no session was yet
/// (`defined/tried.rs`). A launch that names it in another way than by that command says no text of it.
pub const FROM_THEN_ON: &str = "A folder that the project file of its own repository declares, and in which no session was yet, is known to Hive once hive steer launch started a session there, typed in that folder.";

/// The id by which `declared`, the folders of the project as the disk has them now, holds the folder that a launch
/// names by `id`, or `id` as it came where they do not hold it. `leads` gives the key ([`Folder::key`]) of the folder
/// to which the spelling with this id leads now (`Grounds::spelled`), and is asked where no folder has the id itself.
pub fn among(
    id: WorkspaceId,
    declared: &[Folder],
    leads: impl FnOnce(WorkspaceId) -> Option<String>,
) -> WorkspaceId {
    if declared.iter().any(|one| one.workspace == id) {
        return id;
    }
    let key = leads(id);
    let one = key.and_then(|key| declared.iter().find(|one| one.key == key));
    one.map_or(id, |one| one.workspace)
}

/// The folder in which a launch runs, of those that the files of its project declare on this node. `named`
/// is the one that the person named, where they named one. One that is not there now counts as declared, so
/// that no launch goes to another folder for it.
///
/// # Errors
///
/// Why there is none, in words for the person.
pub fn folder(declared: Vec<Folder>, named: Option<WorkspaceId>) -> Result<Folder, NoLaunch> {
    let no = |why: &str| NoLaunch::saying(format!("Hive launches nothing here: {why}"));
    let of_the_declared = |why: &str| no(&format!("{why} {DECLARED}"));
    let there = |one: Folder| {
        one.resolved.then_some(one).ok_or_else(|| {
            of_the_declared(
                "the folder that the files of its project declare for it is not there now, or is on another machine. Once it is there you can launch this again.",
            )
        })
    };
    if declared.is_empty() {
        return Err(no(&format!(
            "no project file that Hive has read declares a folder of this project on this node. A file .hive/project.toml in the folder declares it. {FROM_THEN_ON}"
        )));
    }
    let mut declared = declared.into_iter();
    if let Some(named) = named {
        let named = declared.find(|one| one.workspace == named);
        return named
            .ok_or_else(|| {
                of_the_declared(&format!(
                    "no project file declares the folder of this launch for its project on this node. You can name one that a file declares, written as the file writes it or as the system does. {FROM_THEN_ON}"
                ))
            })
            .and_then(there);
    }
    match (declared.next(), declared.next()) {
        (Some(one), None) => there(one),
        _ => Err(of_the_declared(
            "the files of this project declare more than one folder on this node. You can name the one that the session is to run in.",
        )),
    }
}

/// The router's request for a launch into `project` in the role `role`, which runs in `folder`: `For::Launch`,
/// with the kind that shadow mode gives a session of that role once it started, which today is none. Whoever shows the person the tier
/// of a launch before it is asked for asks with this one, so that both read the same routes.
pub fn request(project: ProjectId, role: Option<&RoleName>, folder: WorkspaceId) -> Request {
    let mut request = Request::new(For::Launch, project);
    request.role = role.cloned();
    let role = role.cloned().map(|role| AgentRole::Role { role });
    request.kind = kind::of(role.as_ref());
    request.workspaces = vec![folder];
    request
}

/// What the daemon knows of a launch at one time (the module doc).
#[derive(Clone, Debug)]
pub struct Facts {
    asked: ToPlace,
    /// The time of the daemon, by which the budgets, the holds and the prices go.
    at: Timestamp,
    folder: WorkspaceId,
    runs: Vec<RunId>,
    runs_whole: bool,
    /// The budget that the launch gives its run.
    gives: Option<Budget>,
    of: Weighing,
    ways: Arc<Ways>,
    /// What the person can do where the ways wait ([`super::door::Door::way_out`]).
    way_out: Option<String>,
    accounts: Vec<Account>,
    zone: Zone,
    prices: Option<PriceTable>,
    harnesses: Vec<Declaration>,
    /// Whether the place of each run that may count in a budget was asked, which in shadow is none.
    all: bool,
    /// The runs above the launch of whose projects no file was read.
    unread: Vec<RunId>,
    /// Those projects.
    uncapped: Vec<Uncapped>,
    /// The folders in which the runs above the launch work, as the log shows them.
    above: BTreeSet<Path>,
    /// What the launch says that goes while other places are still being read ([`Self::as_read`]).
    reads: Option<String>,
    /// The accounts that pay by a key with a budget of a day and on which Hive does not count what is spent, each with a
    /// session that shows it (`super::uncounted`).
    uncounted: BTreeMap<AccountId, Shown>,
}

/// The facts of the launch `asked` in the folder `folder`, whose files `around` holds. `at` is the time of the
/// daemon, and `level` the one of the router.
///
/// # Errors
///
/// Where the log holds no start of the run that the launch joins, or one in another project, and where what was
/// spent does not read.
pub fn facts(
    asked: &ToPlace,
    folder: &Folder,
    (at, level): (Timestamp, Level),
    around: &Around<'_>,
) -> Result<Facts, NoFacts> {
    let unread = Around {
        answered: None,
        kept: None,
        lines: &no_lines,
        uncounted: &|_, _| None,
        ..*around
    };
    let around = if level == Level::Shadow {
        &unread
    } else {
        around
    };
    let known = Runs {
        tree: around.tree,
        told: around.told,
    };
    let run = known.counts_as(asked.run);
    let place = Place::Run(run);
    let gives = asked.cap.map(|cap| Budget { place, cap });
    let around = &Around {
        answered: None,
        gives,
        ..*around
    };
    let (runs, runs_whole) = if asked.opens {
        (vec![run], true)
    } else {
        let of = known.started(run).filter(|of| of.project == asked.project);
        of.ok_or(NoFacts::Unknown)?;
        line(run, &|run| known.above(run))
    };
    let of = weighing((run, asked.project), (&runs, runs_whole), at, around)?;
    let all = around.all || level == Level::Shadow;
    let of_run = |run: &RunId| Some((*run, known.started(*run)?.project));
    let mut unread: Vec<_> = runs.iter().skip(1).filter_map(of_run).collect();
    unread.retain(|(_, project)| of.uncapped.contains(project));
    let looked = |project: &ProjectId| {
        let runs = unread.iter().filter(|(_, of)| of == project);
        let places = runs.flat_map(|(run, _)| places_of(around.tree, *run));
        looked_for(*project, places, (asked.node, around.unnamed))
    };
    let uncapped = of.uncapped.iter().map(looked).collect();
    let holds =
        |account: &Account| (of.budgets.iter()).any(|one| one.place == Place::Account(account.id));
    let paid = (around.accounts.iter()).filter(|one| one.kind == AccountKind::Api && holds(one));
    let uncounted = paid.filter_map(|one| Some((one.id, (around.uncounted)(one.id, at)?)));
    let uncounted = uncounted.collect();
    let (ways, way_out) = (around.stands).ways_and_way_out(asked.project, Some(at));
    let above = (runs.iter().skip(1))
        .flat_map(|run| places_of(around.tree, *run))
        .map(|place| place.folder)
        .collect();
    Ok(Facts {
        asked: asked.clone(),
        at,
        folder: folder.workspace,
        runs,
        runs_whole,
        gives,
        of,
        ways,
        way_out,
        accounts: around.accounts.to_vec(),
        zone: around.zone.clone(),
        prices: around.prices.cloned(),
        harnesses: around.harnesses.to_vec(),
        all,
        unread: unread.into_iter().map(|(run, _)| run).collect(),
        uncapped,
        above,
        reads: None,
        uncounted,
    })
}

/// Where Hive looked for a file of `project`, of which runs above a launch on the node `here` work in `places`.
/// `unnamed` are the places whose folder the daemon did not know.
fn looked_for(
    project: ProjectId,
    places: impl Iterator<Item = Folder>,
    (here, unnamed): (NodeId, &BTreeSet<WorkspaceId>),
) -> Uncapped {
    let mut one = Uncapped::of(project);
    for place in places {
        let folder = place.folder.as_str().to_owned();
        if place.node != here {
            one.elsewhere = true;
        } else if unnamed.contains(&place.workspace) && is_masked(&folder) {
            one.hidden = true;
        } else {
            one.looked.insert(folder);
        }
    }
    one
}

/// The lines of cost where nobody asks what was spent.
fn no_lines(_: Option<Timestamp>) -> Result<Vec<CostLine>, Problem> {
    Ok(Vec::new())
}

impl Facts {
    /// The launch that they are of.
    pub fn asked(&self) -> &ToPlace {
        &self.asked
    }

    /// The time of the daemon that they are of.
    pub fn at(&self) -> Timestamp {
        self.at
    }

    /// The projects that hold the work by a limit and that no file names there now, as `Facts::left` of a
    /// worker.
    pub fn left(&self) -> &[ProjectId] {
        &self.of.left
    }

    /// What nobody could hold the launch to since a project has no place yet, in words.
    fn without_a_place(&self) -> Option<String> {
        // One waits for the places that are still to be read, so what is left are those that no reading finds
        // (`super::came`).
        let unasked = if self.all {
            None
        } else if self.has_budgets() {
            Some(
                "A run works in a folder whose path holds a value of the vault, so Hive does not know where that is, and the budgets of this launch may lack what was spent there. It knows once a session works in that folder again, and work in a folder without a value in its path is always counted.",
            )
        } else if self.uncapped.iter().any(|one| one.hidden) {
            Some(
                "A run above this one works in a folder whose path holds a value of the vault, so Hive does not know where that is. It knows once a session works in that folder again.",
            )
        } else {
            None
        };
        without_a_place("launch", unasked, (&self.of.unplaced, &self.of.uncapped))
    }

    /// What of the budget that is `reached`, of the run `run` where it is one of a run, is an estimate, or `None`
    /// where all that it spent is known.
    pub fn estimated(&self, reached: &Reached, run: Option<RunId>) -> Option<Estimated> {
        let place = step::stands(reached, run)?.place;
        let day = reached.day.as_ref().map(|day| self.zone.day(day.from));
        let weighed = Weighed {
            spends: &self.of.spends,
            holds: &Holds::default(),
        };
        let spent = match place {
            Place::Run(run) => weighed.run(run),
            Place::Project(project) => weighed.project(project, day?),
            Place::Account(account) => weighed.account(account, day?),
        };
        estimated(&self.of.spends, (place, day), spent.estimate)
    }

    /// Whether a budget holds the launch.
    fn has_budgets(&self) -> bool {
        !self.of.budgets.is_empty()
    }

    /// The facts by which the launch is judged at `level`, where the other places, of which `files` says what was
    /// read, need no wait. `at` is the place that is being read now, where one is.
    ///
    /// Those that are still being read may say more in a while: what a budget of the launch has spent, and which
    /// budgets hold the run that it joins. That a file of the project of a run above was read elsewhere says nothing
    /// of the latter, since each checkout may have its own. So at `enforce` each launch into a run waits for them. At
    /// `advise` one that no budget holds goes, and says that they are still being read.
    ///
    /// A run above that came since they were read was not looked at. In shadow nothing is waited for, since a launch
    /// that a budget holds is refused there whatever it has left (`crate::enforce::launch`).
    ///
    /// # Errors
    ///
    /// The refusal of a launch that is to be asked for again.
    pub fn as_read(self, files: &Said, level: Level, at: Option<&Reads>) -> Result<Self, NoLaunch> {
        let is_enforced = level == Level::Enforce;
        let is_new = self.unread.iter().any(|run| !files.above.contains(run));
        let joins = files.late && !self.asked.opens;
        let is_late = files.late && self.has_budgets() || joins && is_enforced;
        if level != Level::Shadow && is_late || is_enforced && is_new {
            return Err(self.unread_yet(at));
        }
        let reads = (joins && level == Level::Advise).then(|| still_reads(at));
        Ok(Self { reads, ..self })
    }

    /// Why nothing is launched while the places of the other runs are still being read (`super::learning`): what was
    /// spent there may count in a budget of this one, and a file there may cap a run above it. `at` is the place
    /// that is being read, where one is: a disk that does not answer holds up each launch there, and the person has
    /// to know whose it is.
    fn unread_yet(&self, at: Option<&Reads>) -> NoLaunch {
        let mut said = vec![
            "Hive launched nothing yet, since it still reads where each run works, so nobody knows which budgets hold this session and what they have spent."
                .to_owned(),
        ];
        said.extend(at.map(reads_now));
        said.push("You can ask again in some seconds.".to_owned());
        if at.is_some() {
            said.push(
                "Where it still reads there then, the disk of that folder may not answer."
                    .to_owned(),
            );
        }
        // The folder of a run above is read anew for each launch below it, and where no budget holds the launch a run
        // of its own waits for no folder at all.
        let is_above = at.is_some_and(|at| self.above.contains(&at.folder));
        if !self.asked.opens && (is_above || !self.has_budgets()) {
            said.push("You can launch this into a run of its own.".to_owned());
        }
        NoLaunch::saying(said.join(" "))
    }

    /// What `asks` says of the accounts, where the files of the project are read, or `None` where they make the launch
    /// wait or do not read: nobody knows then which accounts the project may use. `asks` is told whether the project
    /// may use one.
    pub fn by_the_accounts<T>(
        &self,
        asks: impl FnOnce(&dyn Fn(&Account) -> bool) -> T,
    ) -> Option<T> {
        let asked = &self.asked;
        let request = request(asked.project, asked.role.as_ref(), self.folder);
        let prices = Prices {
            table: self.prices.as_ref(),
            at: self.at,
        };
        let answer = self.ways.of(&request, &|model| prices.of(model, None));
        if self.of.unread.is_some() || matches!(answer, Answer::Waits(_)) {
            return None;
        }
        let steps = steps(&self.of.files);
        Some(asks(&|account| through(Some(account), &steps)))
    }

    /// The files whose lists keep an account of the person from the project, in a sentence, or nothing where the project may
    /// use each of them.
    pub fn of_the_lists(&self) -> String {
        let mut files: Vec<&str> = Vec::new();
        for account in &self.accounts {
            for file in of_list(&self.of.files, Some(account)) {
                if !files.contains(&file) {
                    files.push(file);
                }
            }
        }
        if files.is_empty() {
            return String::new();
        }
        let files: Vec<_> = files.into_iter().map(printable).collect();
        format!(
            " You can change the accounts of the project. The accounts of the project stand in {}.",
            files.join(" and ")
        )
    }

    /// The places whose budgets hold the session on `account`.
    pub fn places(&self, account: Option<&AccountRef>) -> Vec<Place> {
        places((&self.runs, &self.of.projects), account, &self.accounts)
    }

    /// What becomes of the launch at `level`, with the accounts that `listed` gives and what is held for
    /// other work.
    ///
    /// # Errors
    ///
    /// Why it is refused.
    pub fn outcome(
        &self,
        level: Level,
        listed: &dyn Listed,
        holds: &Holds,
    ) -> Result<Launch, NoLaunch> {
        let asked = &self.asked;
        let mut request = request(asked.project, asked.role.as_ref(), self.folder);
        request.run = self.runs.first().copied();
        let prices = Prices {
            table: self.prices.as_ref(),
            at: self.at,
        };
        let price = |model: &DialSetting| prices.of(model, None);
        let answer = self.ways.of(&request, &price);
        let (router, pins) = match &answer {
            Answer::By { levels, policy } => (Ok(Rules::new(policy.clone())), pins(levels)),
            Answer::Waits(why) => (Err(why), Vec::new()),
        };
        let steps = steps(&self.of.files);
        let line = match &self.of.unread {
            None => Line::Read(&steps),
            Some(problems) => Line::Unread {
                steps: &steps,
                problems,
            },
        };
        let allowed =
            |account: &Account| self.of.unread.is_none() && through(Some(account), &steps);
        let accounts = listed.states(self.at, &allowed);
        let mut node = NodeState::new(self.asked.node);
        node.harnesses = (self.harnesses.iter())
            .map(|one| one.harness.clone())
            .collect();
        node.workspaces = vec![self.folder];
        let nodes = [node];
        // While places are still being read nobody knows yet which budgets hold the run that is joined, so the router
        // does not say that none does. It refuses nothing for it at `advise`.
        let joined = [Uncapped::of(asked.project)];
        let uncapped = if self.reads.is_some() && self.uncapped.is_empty() {
            &joined[..]
        } else {
            &self.uncapped
        };
        let launch = outcome(&Known {
            level,
            request: &request,
            opens: self.asked.opens,
            gives: self.gives,
            named: self.asked.tier,
            router: router.as_ref().map_err(|why| *why),
            state: &State::new(self.at, &self.harnesses, &accounts, &nodes),
            work: &Work {
                runs: &self.runs,
                runs_whole: self.runs_whole,
                projects: &self.of.projects,
                accounts: &[],
                at: self.at,
            },
            limits: &Limits {
                pins: &pins,
                line,
                accounts: &self.accounts,
                budgets: &self.of.budgets,
                zone: &self.zone,
                spending: &Weighed {
                    spends: &self.of.spends,
                    holds,
                },
                price: &price,
            },
            files: &self.of.files,
            uncapped,
            own: &|account| listed.is_own(account),
            price_by: &|model| prices.by(model, None),
        })
        .map_err(|no| match (&router, &self.way_out) {
            (Err(_), Some(way_out)) => NoLaunch {
                words: format!("{} {way_out}", no.words),
                ..no
            },
            _ => no,
        })
        .map_err(|no| self.by_its_budget(no, holds))
        .and_then(|launch| self.pays(launch, holds))?;
        let lacks = self.reads.clone().into_iter().chain(self.without_a_place());
        let said: Vec<String> = lacks.chain(launch.unasked).collect();
        Ok(Launch {
            unasked: (!said.is_empty()).then(|| said.join(" ")),
            ..launch
        })
    }

    /// What becomes of the launch ([`Self::outcome`]) by the person's order, where a budget is no yes to another
    /// subscription. The first answer says of each account of the list whether its own budget leaves it out, and by the
    /// `order` that knows all of them the launch is placed.
    ///
    /// # Errors
    ///
    /// Why it is refused.
    pub fn by_the_order(
        &self,
        level: Level,
        order: &mut OfOrder,
        holds: &Holds,
    ) -> Result<Launch, NoLaunch> {
        let became = self.outcome(level, order, holds);
        let by_budget = match &became {
            Ok(launch) => &launch.by_budget,
            Err(no) => &no.by_budget,
        };
        if by_budget.is_empty() {
            return became;
        }
        *order = order.clone().beside(level, by_budget);
        self.outcome(level, order, holds)
    }
}

impl Facts {
    /// The tightest budget of a day that stands on `account`.
    fn day_of(&self, account: &Account) -> Option<Budget> {
        let place = Place::Account(account.id);
        let of_it = self.of.budgets.iter().filter(|one| one.place == place);
        of_it.min_by_key(|one| one.cap).copied()
    }

    /// The account of `placement`, where that one pays by a key. A launch goes there under a budget of a day of that
    /// account alone ([`Self::by_the_order`]).
    pub fn payer(&self, placement: &Placement) -> Option<&Account> {
        let Some(AccountRef::Listed { account }) = account_of(placement) else {
            return None;
        };
        let of = |one: &&Account| one.id == *account && one.kind == AccountKind::Api;
        self.accounts.iter().find(of)
    }

    /// The launch that was placed, unless it pays by a key on an account on which no budget of a day stands, or on one on
    /// which Hive does not count what is spent. That refusal names the accounts that their own budget leaves out as the
    /// launch did, since the order is asked with them.
    fn pays(&self, launch: Launch, holds: &Holds) -> Result<Launch, NoLaunch> {
        let Some(payer) = self.payer(&launch.placement) else {
            return Ok(launch);
        };
        let refused = |words| {
            Err(NoLaunch {
                by_budget: launch.by_budget.clone(),
                ..NoLaunch::saying(words)
            })
        };
        let Some(budget) = self.day_of(payer) else {
            return refused(format!(
                "Hive launches nothing here: the account {} pays by an API key, so each request of this session costs money, and no budget of a day stands on that account, so nothing says what it may cost today. Write budget_per_day_usd = with the most dollars of a day in the block of that account in accounts.toml in the home of Hive, above its [[account.profile]], and launch this again. That line is your word that Hive may spend money there.",
                payer.name
            ));
        };
        if let Some(shown) = self.uncounted.get(&payer.id) {
            let file = shown.file.as_ref();
            let file = file.map(|file| format!(", in a file {file}"));
            return refused(format!(
                "Hive launches nothing here: the account {} pays by an API key, so each request of this session costs money, and Hive cannot count what is spent there. The model answered in the session {} on that account today, and no request of it is counted, so nobody knows what is left of the budget of the day. Launch this again in a minute, as Hive may still be reading what the session wrote. Where it stays so, look whether Claude Code wrote the conversation of that session below the folder projects of the profile of that account{}. If it did, the log of the daemon says why Hive does not read it. If it did not, as where a setting switches that off, Hive has nothing to count by. The account takes a launch again once a request of that session is counted, and by itself on the next day.",
                payer.name,
                shown.session,
                file.unwrap_or_default()
            ));
        }
        let left = match launch.left {
            Left::Unknown(why) => {
                Left::Unknown(format!("{} {why}", self.left_today(payer, budget, holds)))
            }
            left @ (Left::Unheld | Left::Within(_)) => left,
        };
        Ok(Launch { left, ..launch })
    }

    /// The refusal `no`, with who pays where the budget of an account that pays by a key refuses it, or money that is
    /// held of that budget.
    fn by_its_budget(&self, no: NoLaunch, holds: &Holds) -> NoLaunch {
        let weighed = Weighed {
            spends: &self.of.spends,
            holds,
        };
        let refuses = |account: &Account| match &no.record {
            Some(record) => {
                let of = AccountRef::Listed {
                    account: account.id,
                };
                matches!(&record.bound.place, BoundPlace::Account { account } if *account == of)
            }
            None => {
                let held = || weighed.held(Place::Account(account.id), self.at);
                no.since.is_some() && held().is_some()
            }
        };
        let pays = self
            .accounts
            .iter()
            .filter(|one| one.kind == AccountKind::Api);
        let refusing = pays.filter(|one| refuses(one));
        let said = refusing.filter_map(|one| Some(self.left_today(one, self.day_of(one)?, holds)));
        let said: String = said.map(|one| format!(" {one}")).collect();
        NoLaunch {
            words: no.words + &said,
            ..no
        }
    }

    /// Who pays on the account `payer`, and what is left today of its `budget`, in a sentence each.
    fn left_today(&self, payer: &Account, budget: Budget, holds: &Holds) -> String {
        let weighed = Weighed {
            spends: &self.of.spends,
            holds,
        };
        let day = self.zone.day(self.at);
        let standing = Standing {
            budget,
            day: Some(day),
            spent: weighed.account(payer.id, day),
            held: weighed.held(budget.place, self.at),
        };
        let amount = |money| {
            words::money(&CostSum {
                money,
                ..CostSum::default()
            })
        };
        // A request that nobody can estimate weighs nothing, so the sum says more than is left.
        let is_known = standing.spent.is_whole() || standing.spent.estimate != Money::ZERO;
        let left = Money::from_micros(standing.left())
            .ok()
            .filter(|_| is_known);
        let left = left.map_or_else(|| "nobody knows how much".to_owned(), amount);
        format!(
            "The account {} pays by an API key, so each request costs money. Of its budget of {} a day {left} is left today.",
            payer.name,
            amount(budget.cap)
        )
    }
}

/// Which kind of reason refuses a launch. The code knows it, so it is said also where the words of the refusal may
/// not be, since nobody can say whether a value of the vault stands in them (`crate::daemon::through`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Events of the log are lost, and the person did not say yes to that (`super::lost`).
    Lost,
    /// There is no folder to launch in ([`folder`]).
    Folder,
    /// Nobody could judge it ([`unjudged`]).
    Unjudged,
    /// The places of other runs are still being read ([`Facts::as_read`]).
    Reads,
    /// The file of rules is refused ([`without_rules`]).
    Rules,
    /// The accounts file does not load (`crate::accounts::launch::OfFile::does_not_load`).
    Accounts,
    /// Money of a budget is held for other work.
    Held,
    /// A budget is reached, or has too little left.
    Budget,
    /// Anything else for which the router refuses it.
    Router,
}

impl Kind {
    /// The kind of a refusal of the router. It says of a budget by what it gives for the log and for the wait, and
    /// of one that the log does not hold it gives neither.
    pub fn of(no: &NoLaunch) -> Self {
        if no.since.is_some() {
            Self::Held
        } else if no.record.is_some() {
            Self::Budget
        } else {
            Self::Router
        }
    }

    /// The kind in words, which name nothing of the launch, of a file or of a person.
    pub const fn says(self) -> &'static str {
        match self {
            Self::Lost => {
                "Hive launched nothing, since what some events of its log said is lost. The command hive db accept, at a terminal of yours, shows what is lost and what ends this."
            }
            Self::Folder => {
                "Hive launched nothing, since its project has no folder here to launch in, or more than one."
            }
            Self::Unjudged => {
                "Hive launched nothing, since it could not ask which budgets and limits hold the session."
            }
            Self::Reads => {
                "Hive launched nothing yet, since it still reads where each run works. You can ask again in some seconds."
            }
            Self::Rules => {
                "Hive launched nothing, since its file of rules is refused. The command hive rules says why."
            }
            Self::Accounts => {
                "Hive launched nothing, since its accounts file does not load. The command hive check says why."
            }
            Self::Held => {
                "Hive launched nothing yet, since money of a budget is held for other work. You can launch this again in a while."
            }
            Self::Budget => {
                "Hive launched nothing, since a budget is reached or leaves too little for this session."
            }
            Self::Router => {
                "Hive launched nothing, since the router refuses this session by a budget, by a limit, by the accounts or by a file."
            }
        }
    }
}

/// The fixed words of a launch that goes and is not held to something ([`Became::unasked`]).
pub const NOT_HELD: &str =
    "This session may be held by no budget, or not in every way that its budgets ask for.";

/// The fixed words of a launch for which the order passed an account over ([`Became::passes`]).
pub const PASSED_OVER: &str =
    "An account that stands before the one of this session in your order was passed over.";

/// The fixed words of a budget of which nobody knows what it has left ([`Left::Unknown`]).
pub const NOT_KNOWN: &str = "Nobody knows what is left of a budget of this session.";

/// What became of a launch in its job.
#[derive(Clone, PartialEq, Debug)]
pub struct Became {
    /// What the session starts with, or why nothing is launched.
    pub placed: Result<Placement, NoLaunch>,
    /// Which kind of reason refuses it, where one does.
    pub kind: Option<Kind>,
    /// What the log gets of it ([`events`]), and behind that the item of the inbox for each budget that it says is
    /// reached. The job writes it in its own append: before `session.launched` where the launch goes on, and alone
    /// where it is refused.
    pub events: Vec<Event>,
    /// What the session is not held to, in whole sentences for whoever launches ([`Launch::unasked`]). They name
    /// projects by their ids, and the file of a project above the one of the launch.
    pub unasked: Option<String>,
    /// What the budgets leave the session to spend, and `Unheld` where nothing is launched.
    pub left: Left,
    /// What the order of the accounts asks the person, where this launch is the first that meets the step. The job
    /// raises it in the inbox, where the setting steer is on.
    pub asks: Option<Item>,
    /// The accounts before the one of the launch that the order passed over since no session can start on them here, or
    /// since their budget leaves them out, in a sentence for whoever launches.
    pub passes: Option<String>,
    /// Whether it goes on an account that pays by a key, so under a budget of a day of that account ([`Facts::payer`]).
    /// No other launch is given a key, whatever the accounts file says by the time the session starts.
    pub pays: bool,
}

impl Became {
    /// Nothing is launched, and the log gets nothing of it. The kind is the one of a refusal of the router.
    pub fn refused(no: NoLaunch) -> Self {
        Self::refused_as(Kind::of(&no), no)
    }

    /// [`Self::refused`], by a reason of this `kind`.
    pub fn refused_as(kind: Kind, no: NoLaunch) -> Self {
        Self {
            placed: Err(no),
            kind: Some(kind),
            events: Vec::new(),
            unasked: None,
            left: Left::Unheld,
            asks: None,
            passes: None,
            pays: false,
        }
    }
}

/// Why nothing is launched that nobody could judge, and what helps.
pub fn unjudged(why: &NoFacts) -> NoLaunch {
    let (since, helps) = match why {
        NoFacts::Unknown => (
            "the log does not hold the run that it is to join as one of its project",
            "You can launch it into another run, or into one of its own.",
        ),
        NoFacts::NoSpend(_) => (
            "what its budgets have spent does not read",
            "Where that goes on, hive doctor looks at the store.",
        ),
        NoFacts::Gone => (
            "its folder is gone, or is behind a link that Hive does not follow",
            "Once the folder is there again, and no such link leads to it, you can launch this again.",
        ),
        // The others are of a worker, and of no launch.
        NoFacts::Late | NoFacts::Moved | NoFacts::NoPlace | NoFacts::Masked | NoFacts::NoCaller => {
            (
                step::why_none(&NoFacts::Late),
                "You can ask again in some seconds.",
            )
        }
    };
    NoLaunch::saying(format!(
        "Hive launched nothing, since it could not ask which budgets and limits hold the session: {since}. {helps}"
    ))
}

/// Why nothing is launched into `project`, where its files and the folders that they name were not read in time. Nobody knows which
/// of them gave no answer, and the project is named (the module doc).
pub fn late(project: &str) -> NoLaunch {
    NoLaunch::saying(format!(
        "Hive launched nothing: the files of the project {project}, and the folders that they name, were not read in time. One of them may lie on a drive or a share that gives no answer. Launch again once it does."
    ))
}

/// The place of other runs that is being read now (`super::learning`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Reads {
    /// Its folder.
    pub folder: Path,
    /// The projects of the runs there, by their names.
    pub projects: Vec<String>,
}

/// What is being read now, in words. They name the project and not the folder (the module doc).
fn reads_now(at: &Reads) -> String {
    let of = match &at.projects[..] {
        [one] => format!("the project {one}"),
        each => format!("the projects {}", each.join(" and ")),
    };
    format!("It now reads a folder of {of}.")
}

/// What a launch into a run says that no budget holds as far as anybody knows, while the places of the other runs are
/// still being read, the place `at` now.
fn still_reads(at: Option<&Reads>) -> String {
    let says = "Hive still reads where each run works, so nobody knows yet whether a budget holds this session.";
    let said: Vec<String> = [says.to_owned()]
        .into_iter()
        .chain(at.map(reads_now))
        .collect();
    said.join(" ")
}

/// Why nothing is launched while the list in force stands in for a file of rules that is refused
/// (`crate::rules::start`): that file says the level of the router, so nobody knows it.
pub fn without_rules() -> NoLaunch {
    NoLaunch::saying(
        "Hive launches nothing here yet: Hive's file of rules is refused, so nobody knows whether a budget holds this session. The command hive rules says why. Once the file is mended you can launch this again."
            .to_owned(),
    )
}

/// The events of what became of the launch `asked`, at `at`: of one that is placed, the reached budgets of
/// the accounts that were passed over and then `placement.decided`, and of one that is refused what the log
/// keeps of a budget that refused it. None names a run, an agent or a session that a refusal leaves unmade.
///
/// # Errors
///
/// Where `entropy` gives no bytes, or an event does not hold together.
pub fn events(
    asked: &ToPlace,
    at: Timestamp,
    placed: Result<&Launch, &NoLaunch>,
    around: (Runs<'_>, &Zone, &[Account]),
    made: (&dyn Clock, &dyn Entropy),
) -> Result<Vec<Event>, NotRecorded> {
    let stood = |of: Option<(RunId, Option<(AgentId, SessionId)>)>| step::Stood {
        node: asked.node,
        run: of.map(|(run, _)| run),
        agent: of.and_then(|(_, of)| Some(of?.0)),
        session: of.and_then(|(_, of)| Some(of?.1)),
        turn: None,
    };
    let launch = match placed {
        Ok(launch) => launch,
        Err(no) => {
            let Some(refusal) = &no.record else {
                return Ok(Vec::new());
            };
            let of_run = (!asked.opens).then_some((asked.run, None));
            return step::of_refusal(refusal, stood(of_run), around, made);
        }
    };
    let mut events = Vec::new();
    for reached in &launch.reached {
        // That of an account, which is of no run.
        let alone = ReachedBudget {
            reached: reached.clone(),
            run: None,
        };
        events.extend(step::of_reached(&alone, asked.node, around, made)?);
    }
    if let Some(decided) = &launch.decided {
        let of_session = Some((asked.run, Some((asked.agent, asked.session))));
        let data = Data::PlacementDecided(decided.clone());
        events.push(step::event(stood(of_session), at, data, made)?);
    }
    Ok(events)
}

#[cfg(test)]
mod tests;
