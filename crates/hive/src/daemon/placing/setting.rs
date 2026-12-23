//! The command of the person that sets a budget, `POST /v1/budgets`
//! (`hive_api::contract::budgets`): the event that records it, and what its answer says beside that.
//!
//! - **The event** is `budget.set`, with the place as the command names it. A run that was taken into
//!   another one keeps a budget of its own, so that a command which names the same run changes the same
//!   budget, and that budget holds the run which counts for it ([`super::worker`]).
//! - **What still holds the work** are the caps that stand beside this one, of commands and of project
//!   files: of a project those of each project above it and those of its own files, and of a run those of
//!   each run above it and of each project that holds its work, by the same line as a worker is weighed by
//!   ([`super::line`]). An account has none: no file of the accounts holds a budget in this build.
//! - **What could not be asked** is said by the file. One that never read is said as that, and one that
//!   reads and disagrees with another one as a project of which nobody knows what stands above it.
//! - **An item that waits** since the budget of this place was reached goes with the command that gives it
//!   another cap, since what it says is no longer so. One of a cap that a project file sets stays.
//! - **Whose the command is** the daemon asks the system, as for an answer to an item
//!   (`crate::daemon::inbox::sender`). A session that the budget holds or may hold ([`may_hold`]) and
//!   whose process nobody knows could be the one that sends it.

use std::sync::{Arc, Mutex, PoisonError};

use hive_api::contract::budgets::{
    BudgetBody, BudgetOf, CapPer, CapPlace, CapStands, CapUnit, SetUnit, StillBinds, Unasked,
};
use hive_api::contract::door::{Reached, read_body};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::query::NoQuery;
use hive_api::contract::resource::Resource;
use hive_api::contract::routes::Route;
use hive_api::server::{Asking, problem};
use hive_core::account::Account;
use hive_core::actor::Actor;
use hive_core::cost::Money;
use hive_core::event::budget::{BudgetPlace, BudgetUnit, Set};
use hive_core::event::needs::Withdrawn;
use hive_core::event::{Data, Event, ReadEvent};
use hive_core::id::{ProjectId, RunId, SessionId};
use hive_core::needs::{NeedsYouId, NeedsYouKind};
use hive_core::placement::AccountRef;
use hive_registry::kinds::project::ProjectKind;
use hive_registry::registry::Snapshot;
use hive_router::budget::{Budget, Place, line};
use hive_router::enforce::account_of;
use hive_router::enforce::files::Limited;
use hive_store::contract::{Appended, StoreError};
use hive_store::projections::cost::lines::listed;
use serde_json::{Map, Value};
use uuid::Uuid;

use super::budgets::Told;
use super::files::Grounds;
use super::line::Lines;
use super::runs::Runs;
use super::worker::limits;
use crate::daemon::inbox::serve::{At, read};
use crate::daemon::inbox::{Around, event};
use crate::daemon::parts::Serve;
use crate::daemon::served::{Command, Decided, Deciding, Reply, Serving};

/// The answer to a command whose id came before with another path or body.
const CONFLICT: &str = "This id of a command came before with another path or body.";

/// What the hub gives the command beside the state of the daemon.
#[derive(Clone, Copy)]
pub struct Shown<'a> {
    /// The budgets that the log holds, and the start of each run.
    pub told: &'a Told,
    /// The definition files that the daemon holds, and which projects hold the work of a run, or `None`
    /// where the hub places no worker.
    pub placed: Option<(&'a dyn Grounds, &'a Mutex<Lines>)>,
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
    let stands = match place {
        BudgetOf::Run { run } => runs.tree.run(run).is_some() || runs.started(run).is_some(),
        BudgetOf::Project { project } => {
            let mut projects = state.views.projects().iter();
            projects.any(|one| one.id == project)
        }
        BudgetOf::Account { account } => accounts.iter().any(|one| one.id == account),
    };
    if !stands {
        return Err(Problem::new(
            ErrorCode::NotFound,
            "No place of a budget has this id.",
        ));
    }
    let Some(actor @ Actor::Person { .. }) = serving.actor.cloned() else {
        return Err(Problem::new(
            ErrorCode::CommandRefused,
            "A budget is set by the person: the processes of a session set none.",
        ));
    };
    let of_files = (shown.placed).map(|(grounds, held)| {
        let snapshot = grounds.stands(None).snapshot;
        let held = held.lock().unwrap_or_else(PoisonError::into_inner);
        (snapshot, held)
    });
    let nothing = (Arc::<Snapshot>::default(), Lines::default());
    let (snapshot, held) = match &of_files {
        Some((snapshot, held)) => (snapshot, &**held),
        None => (&nothing.0, &nothing.1),
    };
    let (binds, unweighed) = holds_beside(place, runs, held, snapshot, accounts);
    let says = said(&binds, &unweighed)?;
    let changed = Changed {
        place,
        cap,
        runs_as: match place {
            BudgetOf::Run { run } => Some(runs.counts_as(run)),
            BudgetOf::Project { .. } | BudgetOf::Account { .. } => None,
        },
        accounts: accounts.to_vec(),
        of_files: binds.into_iter().filter_map(of_a_file).collect(),
    };
    let (node, at) = (state.installation.node, state.at);
    let (sanitizer, entropy) = (Arc::clone(inbox.sanitizer), Arc::clone(inbox.entropy));
    let conflict = problem(&Problem::new(ErrorCode::CommandConflict, CONFLICT), &[]);
    Ok(Reply::Command(Command::deciding(
        move |deciding| {
            let around = Around {
                node,
                clock: &At(at),
                entropy: entropy.as_ref(),
                sanitizer: sanitizer.as_ref(),
            };
            recorded(deciding, &changed, actor, says, &around)
        },
        conflict,
    )))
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
    /// The run that counts for the one of the place.
    runs_as: Option<RunId>,
    accounts: Vec<Account>,
    /// The caps of project files that stand at the same place.
    of_files: Vec<(CapPlace, Money)>,
}

/// The place and the cap of one that a project file sets.
fn of_a_file(one: StillBinds) -> Option<(CapPlace, Money)> {
    matches!(one.stands, CapStands::ProjectFile { .. }).then_some((one.place, one.cap))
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

    /// Whether `reached`, an event `budget.reached`, is of the budget that a command gave this place, and
    /// that one has another cap now.
    fn takes_away(&self, reached: &Event) -> bool {
        let Data::BudgetReached(budget) = &reached.data else {
            return false;
        };
        let place = match (&budget.budget, self.place) {
            (BudgetPlace::Run {}, BudgetOf::Run { .. }) => {
                let run = reached.run.filter(|run| Some(*run) == self.runs_as);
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
            self.cap != Some(budget.cap) && !self.of_files.contains(&(place, budget.cap))
        })
    }
}

/// Writes the event of the command, and beside it the withdrawal of each item that waits since the budget
/// was reached at its cap of before.
fn recorded(
    deciding: &mut dyn Deciding,
    changed: &Changed,
    actor: Actor,
    says: Map<String, Value>,
    around: &Around<'_>,
) -> Result<Decided, StoreError> {
    let (budget, run) = changed.named();
    let set = Data::BudgetSet(Set {
        budget,
        cap: changed.cap,
        unit: BudgetUnit::Money,
    });
    let at = around.clock.now();
    let set = event(around, at, (run, None, None, None), Some(actor), set);
    let set = set.map_err(StoreError::new)?;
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
    let mut events = vec![set];
    for (item, reached, run) in waiting {
        let mut found = Ok(None);
        deciding.view(&mut |reader| found = reader.get(reached));
        let is_over = match found?.map(|stored| stored.event) {
            Some(ReadEvent::Read(reached)) => changed.takes_away(&reached),
            _ => false,
        };
        if is_over {
            let withdrawn = Data::NeedsYouWithdrawn(Withdrawn {
                item,
                cause: events[0].id,
            });
            let withdrawn = event(around, at, (run, None, None, None), None, withdrawn);
            events.push(withdrawn.map_err(StoreError::new)?);
        }
    }
    let texts: Result<Vec<String>, _> = events.iter().map(serde_json::to_string).collect();
    let texts = texts.map_err(StoreError::new)?;
    match deciding.writer().append(texts)?.first() {
        Some(Appended::New(at)) => Ok(Decided::Said {
            event: events[0].id,
            at: *at,
            says,
        }),
        other => Err(StoreError::new(format!(
            "the event of the command that sets a budget was not new: {other:?}"
        ))),
    }
}

/// Every other cap that holds all the work of `place`, and what could not be asked for one (the module
/// doc).
fn holds_beside(
    place: BudgetOf,
    runs: Runs<'_>,
    held: &Lines,
    snapshot: &Snapshot,
    accounts: &[Account],
) -> (Vec<StillBinds>, Vec<Unasked>) {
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
                let (files, unread) = limits(snapshot, &held.of(*one, of.project), (None, &[]));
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
        BudgetOf::Account { .. } => Vec::new(),
    };
    let (files, unread) = limits(snapshot, &projects, (None, &[]));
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

/// Whether the budget of `place` holds the work of `session`, or may hold it: where nobody knows the run,
/// a run above it, what stands above its project or its account.
pub fn may_hold(
    place: BudgetOf,
    session: SessionId,
    runs: Runs<'_>,
    held: Option<&Lines>,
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
            let (Some(of), Some(held)) = (runs.started(own), held) else {
                return true;
            };
            !held.gives(of.project) || held.of(own, of.project).contains(&project)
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
