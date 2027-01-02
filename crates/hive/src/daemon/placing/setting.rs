//! The command of the person that sets a budget, `POST /v1/budgets`
//! (`hive_api::contract::budgets`): the event that records it, and what its answer says beside that.
//!
//! - **The event** is `budget.set`, with the place as the command names it. The last one of a place holds, by
//!   its time, so each stands after all that the log says of that budget, also where the clock was set back in
//!   between ([`Told::after`]). A run that was taken into another one keeps a budget of its own, so that a command
//!   which names the same run changes the same budget, and that budget holds the run which counts for it
//!   ([`super::worker`]).
//! - **What still holds the work** are the caps that stand beside this one, of commands and of files:
//!   of a project those of each project above it and those of its own files, and of a run those of
//!   each run above it and of each project that holds its work, by the same line as a worker is weighed by
//!   ([`super::line`]). Of an account it is the budget of a day that the accounts file sets for it
//!   ([`super::listed`]).
//! - **What could not be asked** is said by the file. One that never read is said as that, and one that
//!   reads and disagrees with another one as a project of which nobody knows what stands above it. The file of a
//!   checkout that did not answer since the daemon started counts as one that never read, for the project to
//!   which the home holds it ([`Grounds::unread`]), also where another file gives that project. The accounts file
//!   counts as never read where it stands and never loaded.
//! - **What was not asked yet.** The file that sets a cap may lie in a checkout, which the daemon reads once it asks the
//!   place of a run there ([`super::learning`]), and any checkout may declare any project. The budget of a run or
//!   of a project is set at once all the same, since a folder may never answer, as on a drive that is away, and the
//!   person has to be able to stop what is spent. It holds from then on, and so do the caps of all files, whenever they
//!   are read. The answer names the caps that are known by then, and one run whose place was not asked
//!   ([`Unasked::RunFolder`]): no reading asked it yet, the log leaves its folder out, or the list in force does not
//!   hold the rule of the router. The run of the budget, or one above it, is named as well where nothing stood at its
//!   place, since the drive may be away. It names each project that neither a tree nor a file gives as well, since nobody
//!   knows what stands above it ([`Unasked::ProjectUnknown`]). A hub that places no worker has no folder to name
//!   ([`Unasked::Other`]).
//! - **An item that waits** since the budget of this place was reached goes with the command that gives it
//!   another cap, since what it says is no longer so. It stays while the cap that it names still holds the same
//!   work: one that a project file sets, or one that a command gave the same run by its other name. Where a file and
//!   the command before gave the same cap, one item was raised for both, and it goes: no event says of that cap that it
//!   is reached from then on ([`Told::reached`]), so the next work that the file refuses raises it anew. The item of
//!   any other cap stays as well while something was not asked or the file of a project never read, since a file may
//!   set that one.
//! - **Whose the command is** the daemon asks the system, as for an answer to an item
//!   (`crate::daemon::inbox::sender`). A session that the budget holds or may hold ([`may_hold`]) and
//!   whose process nobody knows could be the one that sends it. Where nothing in the log or in the files names the
//!   place ([`stands`]), its budget is about no session, and it is answered `404 not_found`: by the look at whose
//!   the command is, so that no command goes on for which nobody was looked for, and by the route where the place
//!   went after that. In both cases what came of the same id before is asked first.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hive_api::contract::budgets::{
    BudgetBody, BudgetOf, CapPer, CapPlace, CapStands, CapUnit, SetUnit, StillBinds, Unasked,
};
use hive_api::contract::door::{Reached, read_body};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::query::NoQuery;
use hive_api::contract::resource::Resource;
use hive_api::contract::routes::Route;
use hive_api::server::{Answer, Asking, problem, refuse};
use hive_core::account::Account;
use hive_core::actor::Actor;
use hive_core::cost::Money;
use hive_core::event::budget::{BudgetPlace, BudgetUnit, Set};
use hive_core::event::needs::Withdrawn;
use hive_core::event::{Data, Event, ReadEvent};
use hive_core::id::{AccountId, NodeId, ProjectId, RunId, SessionId};
use hive_core::needs::{NeedsYouId, NeedsYouKind};
use hive_core::placement::AccountRef;
use hive_core::spine::Project;
use hive_registry::kinds::project::ProjectKind;
use hive_registry::registry::Snapshot;
use hive_router::budget::{Budget, Place, line};
use hive_router::enforce::account_of;
use hive_router::enforce::files::Limited;
use hive_store::contract::{Appended, StoreError};
use hive_store::projections::cost::lines::listed;
use hive_store::projections::tree::Tree;
use serde_json::{Map, Value};
use uuid::Uuid;

use super::budgets::Told;
use super::door::Door;
use super::files::{Grounds, Stands};
use super::learning::Unlearned;
use super::line::Lines;
use super::listed::{never_read, of_account};
use super::runs::Runs;
use super::worker::limits;
use crate::daemon::inbox::serve::{At, read};
use crate::daemon::inbox::{Around, event};
use crate::daemon::parts::Serve;
use crate::daemon::served::{self, Command, Decided, Deciding, Reply, Serving};

/// The answer to a command whose id came before with another path or body.
const CONFLICT: &str = "This id of a command came before with another path or body.";

/// The answer to a command whose place nothing names.
const NO_PLACE: &str = "No place of a budget has this id.";

/// What the hub gives the command beside the state of the daemon.
#[derive(Clone, Copy)]
pub struct Shown<'a> {
    /// The budgets that the log holds, and the start of each run.
    pub told: &'a Told,
    /// What the hub places workers by, or `None` where it places none.
    pub placed: Option<Placed<'a>>,
}

/// What the hub places workers by.
#[derive(Clone, Copy)]
pub struct Placed<'a> {
    /// The definition files that the daemon holds.
    pub grounds: &'a dyn Grounds,
    /// Which projects hold the work of a run, by the trees that the hub holds now and the files that it is given.
    pub lines: &'a dyn Fn(&Stands) -> MutexGuard<'a, Lines>,
    /// The places that the daemon has yet to ask for them.
    pub unlearned: &'a Mutex<Unlearned>,
}

impl Placed<'_> {
    /// A run of `tree` with a place on the node `here` that was not asked ([`Unlearned::not_asked`]), the first of `line`
    /// that is one, which holds the run of the budget and those above it.
    fn not_asked(&self, tree: &Tree, here: NodeId, line: &[RunId]) -> Option<RunId> {
        let unlearned = self.unlearned.lock();
        let unlearned = unlearned.unwrap_or_else(PoisonError::into_inner);
        unlearned.not_asked(tree, here, line)
    }
}

/// The route of the budgets.
#[derive(Default)]
pub struct BudgetsServe;

impl Serve for BudgetsServe {
    fn resources(&self) -> &'static [Resource] {
        &[Resource::Budgets]
    }

    fn answer(&self, asking: Asking<'_>, serving: &Serving<'_>) -> Reply {
        let (query, body) = (asking.query, asking.body);
        let route = match asking.passed.reach() {
            Reached::Credential { route, .. } | Reached::Code { route, .. } => route,
            Reached::Refused {
                problem: refused,
                allow,
            } => return Reply::Whole(problem(&refused, &allow)),
        };
        command(route, query, body, serving)
            .unwrap_or_else(|refused| Reply::Whole(problem(&refused, &[])))
    }
}

/// The command, whose job writes its event.
fn command(
    route: &Route,
    query: &str,
    body: &[u8],
    serving: &Serving<'_>,
) -> Result<Reply, Problem> {
    read::<NoQuery>(route, query)?;
    let BudgetBody { place, cap, unit } = read_body(body)?;
    let SetUnit::Money = unit;
    let (state, inbox, shown) = (serving.state, &serving.inbox, &serving.budgets);
    let runs = Runs {
        tree: inbox.facts.tree,
        told: shown.told,
    };
    let accounts = inbox.facts.accounts;
    let actor = the_person(serving.actor)?;
    if !stands(place, runs, state.views.projects(), accounts) {
        return Ok(Reply::Command(Command::refused(
            not_there(served::Found::New),
            conflict(),
        )));
    }
    // Before the lines are read: a place that counts as asked here has said by then what holds its runs.
    let node = state.installation.node;
    let line = match place {
        BudgetOf::Run { run } => runs.line(run),
        _ => Vec::new(),
    };
    let not_asked = match (place, &shown.placed) {
        // No file in a checkout holds an account.
        (BudgetOf::Account { .. }, _) => None,
        (_, Some(placed)) => {
            let run = placed.not_asked(runs.tree, node, &line);
            run.map(|run| Unasked::RunFolder { run })
        }
        (_, None) => Some(Unasked::Other),
    };
    let away = (shown.placed).map_or_else(Vec::new, |placed| placed.grounds.unread());
    let of_files = (shown.placed).map(|placed| {
        let stands = placed.grounds.stands(None);
        let held = (placed.lines)(&stands);
        (stands, held)
    });
    let nothing = Lines::default();
    let (stands, held) = match &of_files {
        Some((stands, held)) => (Some(stands), &**held),
        None => (None, &nothing),
    };
    let (binds, mut unweighed) = holds_beside(place, runs, held, (stands, &away), accounts);
    unweighed.extend(not_asked);
    let is_asked = is_all_read(&unweighed);
    let says = said(&binds, &unweighed)?;
    let changed = Changed {
        place,
        cap,
        accounts: accounts.to_vec(),
        of_files: binds.into_iter().filter_map(of_a_file).collect(),
        is_asked,
    };
    let at = state.at;
    let (sanitizer, entropy) = (Arc::clone(inbox.sanitizer), Arc::clone(inbox.entropy));
    Ok(Reply::Command(
        Command::deciding(
            move |deciding| {
                let around = Around {
                    node,
                    clock: &At(at),
                    entropy: entropy.as_ref(),
                    sanitizer: sanitizer.as_ref(),
                };
                recorded(deciding, &changed, actor, &around)
            },
            conflict(),
        )
        .saying(says),
    ))
}

/// The person who sends the command, by the credential that passed the door: nobody else sets a budget.
fn the_person(actor: Option<&Actor>) -> Result<Actor, Problem> {
    match actor {
        Some(actor @ Actor::Person { .. }) => Ok(actor.clone()),
        _ => Err(Problem::new(
            ErrorCode::CommandRefused,
            "A budget is set by the person: the processes of a session set none.",
        )),
    }
}

fn conflict() -> Answer {
    problem(&Problem::new(ErrorCode::CommandConflict, CONFLICT), &[])
}

/// The answer to a command whose place nothing names, of whose id the ledger of the commands knows `found`. The
/// same command came before only where the log is about to name its place: it is asked to come again.
pub(crate) fn not_there(found: served::Found) -> Answer {
    match found {
        served::Found::New => problem(&Problem::new(ErrorCode::NotFound, NO_PLACE), &[]),
        served::Found::Conflict => conflict(),
        served::Found::Again(..) => refuse(ErrorCode::Busy),
    }
}

/// What the answer says beside what every command is answered with
/// (`hive_api::contract::budgets::BudgetAccepted`).
fn said(binds: &[StillBinds], unweighed: &[Unasked]) -> Result<Map<String, Value>, Problem> {
    let value = |of: serde_json::Result<Value>| {
        of.map_err(|_| Problem::new(ErrorCode::Internal, "The answer was not made."))
    };
    let mut says = Map::new();
    says.insert("binds".to_owned(), value(serde_json::to_value(binds))?);
    says.insert(
        "unweighed".to_owned(),
        value(serde_json::to_value(unweighed))?,
    );
    Ok(says)
}

/// A budget that a command changes.
struct Changed {
    place: BudgetOf,
    cap: Option<Money>,
    accounts: Vec<Account>,
    /// The caps of files that stand at the same place.
    of_files: Vec<(CapPlace, Money)>,
    /// Whether every place and every checkout was asked whose files may set one more, and each file read.
    is_asked: bool,
}

/// Whether each file was read that may set a cap: none never read, and none lies in a folder that was not asked.
fn is_all_read(unweighed: &[Unasked]) -> bool {
    !unweighed.iter().any(|one| {
        matches!(
            one,
            Unasked::ProjectFile { .. }
                | Unasked::AccountsFile { .. }
                | Unasked::RunFolder { .. }
                | Unasked::Other
        )
    })
}

/// The place and the cap of one that a file sets.
fn of_a_file(one: StillBinds) -> Option<(CapPlace, Money)> {
    let is_of_a_file = matches!(
        one.stands,
        CapStands::ProjectFile { .. } | CapStands::AccountsFile { .. }
    );
    is_of_a_file.then_some((one.place, one.cap))
}

impl Changed {
    /// The place as the event names it, and the run of its envelope.
    fn named(&self) -> (BudgetPlace, Option<RunId>) {
        match self.place {
            BudgetOf::Run { run } => (BudgetPlace::Run {}, Some(run)),
            BudgetOf::Project { project } => (BudgetPlace::Project { project }, None),
            BudgetOf::Account { account } => {
                let account = AccountRef::Listed { account };
                (BudgetPlace::Account { account }, None)
            }
        }
    }

    /// The place as the enforcement weighs it.
    fn weighed(&self) -> Place {
        match self.place {
            BudgetOf::Run { run } => Place::Run(run),
            BudgetOf::Project { project } => Place::Project(project),
            BudgetOf::Account { account } => Place::Account(account),
        }
    }

    /// The cap that a command gave this place until now, by `runs`.
    fn before(&self, runs: Runs<'_>) -> Option<Money> {
        let own = self.weighed();
        let before = runs.told.budgets(&self.accounts, |place| *place == own);
        before.first().map(|one| one.cap)
    }

    /// Whether `reached`, an event `budget.reached`, is of the budget that a command gave this place, that
    /// one has another cap now, and nothing else holds or may hold the same work to the cap of before. A run that was taken into
    /// another one since is that one, by `runs`.
    fn takes_away(&self, reached: &Event, runs: Runs<'_>) -> bool {
        let Data::BudgetReached(budget) = &reached.data else {
            return false;
        };
        let place = match (&budget.budget, self.place) {
            (BudgetPlace::Run {}, BudgetOf::Run { run: own }) => {
                let run = reached.run.map(|run| runs.counts_as(run));
                let run = run.filter(|run| *run == runs.counts_as(own));
                run.map(|run| CapPlace::Run { run })
            }
            (BudgetPlace::Project { project }, BudgetOf::Project { project: own }) => {
                (*project == own).then_some(CapPlace::Project { project: own })
            }
            (BudgetPlace::Account { account }, BudgetOf::Account { account: own }) => {
                let is_own = listed(&self.accounts, account) == AccountRef::Listed { account: own };
                is_own.then_some(CapPlace::Account { account: own })
            }
            _ => None,
        };
        place.is_some_and(|place| {
            let may_be_of_a_file = !self.is_asked || self.of_files.contains(&(place, budget.cap));
            self.cap != Some(budget.cap)
                && (!may_be_of_a_file || self.before(runs) == Some(budget.cap))
                && !self.holds_by_another_name(budget.cap, runs)
        })
    }

    /// Whether a command gave `cap` to the same run by another name, as to one that was taken into it.
    fn holds_by_another_name(&self, cap: Money, runs: Runs<'_>) -> bool {
        let BudgetOf::Run { run: own } = self.place else {
            return false;
        };
        let is_the_same = |run| run != own && runs.counts_as(run) == runs.counts_as(own);
        let beside = |place: &Place| matches!(place, Place::Run(run) if is_the_same(*run));
        let beside = runs.told.budgets(&self.accounts, beside);
        beside.iter().any(|one| one.cap == cap)
    }
}

/// Writes the event of the command, and beside it the withdrawal of each item that waits since the budget
/// was reached at its cap of before.
fn recorded(
    deciding: &mut dyn Deciding,
    changed: &Changed,
    actor: Actor,
    around: &Around<'_>,
) -> Result<Decided, StoreError> {
    let (budget, run) = changed.named();
    let set = Data::BudgetSet(Set {
        budget,
        cap: changed.cap,
        unit: BudgetUnit::Money,
    });
    let mut waiting: Vec<(NeedsYouId, Uuid, Option<RunId>)> = Vec::new();
    deciding.inbox(&mut |inbox| {
        for entry in inbox.waiting() {
            if let NeedsYouKind::Budget { reached } = entry.raised.kind {
                waiting.push((
                    entry.raised.id,
                    Uuid::from_bytes(*reached.as_bytes()),
                    entry.run,
                ));
            }
        }
    })?;
    let mut over = Vec::new();
    for (item, reached, run) in waiting {
        let mut found = Ok(None);
        deciding.view(&mut |reader| found = reader.get(reached));
        if let Some(ReadEvent::Read(reached)) = found?.map(|stored| stored.event) {
            over.push((item, reached, run));
        }
    }
    let mut at = around.clock.now();
    deciding.runs(&mut |runs| {
        at = runs.after(at, changed.weighed(), &changed.accounts);
        over.retain(|(_, reached, _)| changed.takes_away(reached, runs));
    })?;
    let set = event(around, at, (run, None, None, None), Some(actor), set);
    let mut events = vec![set.map_err(StoreError::new)?];
    for (item, _, run) in over {
        let withdrawn = Data::NeedsYouWithdrawn(Withdrawn {
            item,
            cause: events[0].id,
        });
        let withdrawn = event(around, at, (run, None, None, None), None, withdrawn);
        events.push(withdrawn.map_err(StoreError::new)?);
    }
    let texts: Result<Vec<String>, _> = events.iter().map(serde_json::to_string).collect();
    let texts = texts.map_err(StoreError::new)?;
    match deciding.writer().append(texts)?.first() {
        Some(Appended::New(at)) => Ok(Decided::Recorded {
            event: events[0].id,
            at: *at,
        }),
        other => Err(StoreError::new(format!(
            "the event of the command that sets a budget was not new: {other:?}"
        ))),
    }
}

/// Every other cap that holds all the work of `place`, and what could not be asked for one (the module
/// doc), by the files that stand, where any do, and those of the checkouts that did not answer
/// ([`Grounds::unread`]).
fn holds_beside(
    place: BudgetOf,
    runs: Runs<'_>,
    held: &Lines,
    (stands, away): (Option<&Stands>, &[(ProjectId, String)]),
    accounts: &[Account],
) -> (Vec<StillBinds>, Vec<Unasked>) {
    let none = Snapshot::default();
    let files: (&Snapshot, Option<&dyn Door>) = match stands {
        Some(stands) => (&stands.snapshot, Some(&*stands.door)),
        None => (&none, None),
    };
    let (snapshot, _) = files;
    let mut found = Found {
        binds: Vec::new(),
        unweighed: Vec::new(),
    };
    let by_command = runs.told.budgets(accounts, |_| true);
    let projects = match place {
        BudgetOf::Run { run } => {
            let own = runs.counts_as(run);
            let (over, is_whole) = line(own, &|run| runs.above(run));
            for one in &over {
                let at_the_run = |of: &Budget| match of.place {
                    Place::Run(of) if of != run && runs.counts_as(of) == *one => {
                        Some(CapPlace::Run { run: of })
                    }
                    _ => None,
                };
                found.of_commands(&by_command, CapPer::Run, at_the_run);
                let Some(of) = runs.started(*one) else {
                    continue;
                };
                let line = held.of(*one, of.project);
                found.given(held, &line);
                found.away(away, &line);
                let (files, unread) = limits(files, &line, (None, &[]));
                let place = CapPlace::Run { run: *one };
                for file in files.iter().flat_map(|of| &of.files) {
                    found.of_file(place, CapPer::Run, file.per_run, &file.file);
                }
                found.unread(snapshot, unread.unwrap_or_default());
            }
            if !is_whole {
                found.unweighed.push(Unasked::RunAbove {});
            }
            let own = runs.started(own).map(|of| held.of(own, of.project));
            own.unwrap_or_default()
        }
        BudgetOf::Project { project } => held.over(project),
        BudgetOf::Account { account } => {
            found.of_the_accounts(snapshot, account);
            Vec::new()
        }
    };
    found.given(held, &projects);
    found.away(away, &projects);
    let (files, unread) = limits(files, &projects, (None, &[]));
    let of_files = files.iter().map(|one: &Limited| one.project);
    let mut over: Vec<ProjectId> = Vec::new();
    for one in projects.iter().copied().chain(of_files) {
        if !over.contains(&one) {
            over.push(one);
        }
    }
    for one in over {
        let at_the_project = |of: &Budget| {
            let is_other = place != BudgetOf::Project { project: one };
            (is_other && of.place == Place::Project(one))
                .then_some(CapPlace::Project { project: one })
        };
        found.of_commands(&by_command, CapPer::Day, at_the_project);
        let of_one = files.iter().filter(|of| of.project == one);
        for file in of_one.flat_map(|of| &of.files) {
            let place = CapPlace::Project { project: one };
            found.of_file(place, CapPer::Day, file.per_day, &file.file);
        }
    }
    found.unread(snapshot, unread.unwrap_or_default());
    (found.binds, found.unweighed)
}

/// What was found beside a budget, each once.
struct Found {
    binds: Vec<StillBinds>,
    unweighed: Vec<Unasked>,
}

impl Found {
    /// The caps of `budgets`, those of commands, whose place `of` gives.
    fn of_commands(
        &mut self,
        budgets: &[Budget],
        per: CapPer,
        of: impl Fn(&Budget) -> Option<CapPlace>,
    ) {
        for one in budgets {
            if let Some(place) = of(one) {
                self.binds(place, per, one.cap, CapStands::Command {});
            }
        }
    }

    /// The cap that a file sets, where it sets one.
    fn of_file(&mut self, place: CapPlace, per: CapPer, cap: Option<Money>, file: &str) {
        if let Some(cap) = cap {
            let file = file.to_owned();
            self.binds(place, per, cap, CapStands::ProjectFile { file });
        }
    }

    /// The cap that the accounts file sets for `account`, where it sets one, or the file where it never read.
    fn of_the_accounts(&mut self, snapshot: &Snapshot, account: AccountId) {
        if let Some((cap, file)) = of_account(snapshot, account) {
            let stands = CapStands::AccountsFile {
                file: file.to_owned(),
            };
            self.binds(CapPlace::Account { account }, CapPer::Day, cap, stands);
        }
        let never = never_read(snapshot).map(str::to_owned);
        (self.unweighed).extend(never.map(|file| Unasked::AccountsFile { file }));
    }

    fn binds(&mut self, place: CapPlace, per: CapPer, cap: Money, stands: CapStands) {
        let one = StillBinds {
            place,
            cap,
            unit: CapUnit::Money,
            per,
            stands,
        };
        if !self.binds.contains(&one) {
            self.binds.push(one);
        }
    }

    /// Of one of `projects` that neither a tree nor a file gives, nobody knows what stands above it.
    fn given(&mut self, held: &Lines, projects: &[ProjectId]) {
        for project in projects.iter().copied().filter(|one| !held.gives(*one)) {
            let one = Unasked::ProjectUnknown { project };
            if !self.unweighed.contains(&one) {
                self.unweighed.push(one);
            }
        }
    }

    /// The files of `away` that declared one of `projects` last.
    fn away(&mut self, away: &[(ProjectId, String)], projects: &[ProjectId]) {
        for (_, file) in away.iter().filter(|(of, _)| projects.contains(of)) {
            let one = Unasked::ProjectFile { file: file.clone() };
            if !self.unweighed.contains(&one) {
                self.unweighed.push(one);
            }
        }
    }

    /// The files of `problems`, for which the limits of a project are not known.
    fn unread(&mut self, snapshot: &Snapshot, problems: Vec<hive_registry::problem::Problem>) {
        let files = snapshot.all::<ProjectKind>().into_iter();
        let reads: Vec<&str> = files
            .filter_map(|one| snapshot.shown(&one.origin, &one.path))
            .collect();
        for one in problems {
            let file = one.file.as_str().to_owned();
            let one = if reads.contains(&file.as_str()) {
                Unasked::ProjectAbove { file }
            } else {
                Unasked::ProjectFile { file }
            };
            if !self.unweighed.contains(&one) {
                self.unweighed.push(one);
            }
        }
    }
}

/// Whether the log or the files name such a `place`: a run whose start the log holds, one of the `projects` that
/// stand or of which the log holds a run or a budget, and one of the person's `accounts` or of which the log holds a
/// budget. A project that the tree leaves out, as while two files disagree about it, is still held to its budget, so
/// the person can still change that one. The budget of any other place holds no work, so it is about no session.
pub fn stands(place: BudgetOf, runs: Runs<'_>, projects: &[Project], accounts: &[Account]) -> bool {
    match place {
        BudgetOf::Run { run } => runs.started(run).is_some(),
        BudgetOf::Project { project } => {
            projects.iter().any(|one| one.id == project) || runs.told.names_project(project)
        }
        BudgetOf::Account { account } => {
            accounts.iter().any(|one| one.id == account) || runs.told.names_account(account)
        }
    }
}

/// Whether the budget of `place`, which [`stands`], holds the work of `session`, or may hold it: where nobody
/// knows the run, a run above it, what stands above its project or its account. `held` is what the daemon learned
/// of the projects that hold a run, and whether it asked each place of one by now: until then the main checkout beside
/// a worktree may declare any project.
pub fn may_hold(
    place: BudgetOf,
    session: SessionId,
    runs: Runs<'_>,
    held: Option<(&Lines, &dyn Fn(RunId) -> bool)>,
    accounts: &[Account],
) -> bool {
    let tree = runs.tree;
    let Some((own, _)) = tree.run_and_agent(session) else {
        return true;
    };
    match place {
        BudgetOf::Run { run } => {
            let (over, is_whole) = line(own, &|run| runs.above(run));
            !is_whole || over.contains(&runs.counts_as(run))
        }
        BudgetOf::Project { project } => {
            let (Some(of), Some((held, is_asked))) = (runs.started(own), held) else {
                return true;
            };
            !is_asked(own) || !held.gives(of.project) || held.of(own, of.project).contains(&project)
        }
        BudgetOf::Account { account } => {
            let placed = tree.placements(session).pop();
            let placed = placed.and_then(|(_, placement)| account_of(&placement).cloned());
            // One that the list does not name may be this one, which the list knows by no fingerprint.
            match placed.map(|placed| listed(accounts, &placed)) {
                Some(AccountRef::Listed { account: own }) => own == account,
                Some(AccountRef::Fingerprint { .. }) | None => true,
            }
        }
    }
}

#[cfg(test)]
mod tests;
