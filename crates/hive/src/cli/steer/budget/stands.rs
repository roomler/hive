//! The budgets that commands set, as the events of the log give them ([`Budgets`]), and what each has spent ([`spent`]).
//!
//! No route of the API lists the budgets. Each change of one is an event, `budget.set`, and so is that one was reached,
//! `budget.reached`, so the command reads these as the daemon does (`daemon/placing/budgets.rs`): of a place the last one
//! holds, by its time and then by its id, and one that was set with no cap was taken away. One is reached where an event says so
//! of its cap, for a run or for the day of the answer, and the person gave it no other cap since.
//!
//! What a place spent is the cost that the API shows of it. The daemon weighs a budget a little more strictly: it estimates
//! the requests of unknown cost, and holds money for work that was placed and has not spent yet. No route says either, so
//! the command says that it leaves them out ([`super::says::LISTED`]).

use std::collections::{BTreeMap, BTreeSet};

use hive_api::contract::budgets::BudgetOf;
use hive_api::contract::cost::{CostKey, CostTable};
use hive_api::contract::error::ErrorCode;
use hive_api::contract::live::{EventItem, EventPage};
use hive_api::contract::views::{
    AccountPage, AccountView, CostSum, One, ProjectPage, ProjectView, RunPage, RunView,
};
use hive_core::cost::Money;
use hive_core::event::budget::BudgetPlace;
use hive_core::event::{Data, EventId, ReadEvent};
use hive_core::id::{AccountId, RunId};
use hive_core::placement::AccountRef;
use hive_core::time::Timestamp;
use hive_tui::page::zone::Zone;

use crate::cli::look::{Fault, Look};

/// The most that a page of the daemon holds.
const PAGE: &str = "1000";

/// The kinds of the events that say how a budget stands.
const KINDS: &str = "budget.set,budget.reached";

/// A budget that a command set and that stands.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Stand {
    /// Its place.
    pub place: BudgetOf,
    /// Its cap.
    pub cap: Money,
    /// The event that set it.
    pub event: EventId,
    /// When it was set.
    pub at: Timestamp,
    /// Whether it refused work, or had none left for it, in its run or today.
    pub reached: bool,
}

/// The budgets that stand, in the order of their places: the runs, the projects, the accounts.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Budgets {
    /// When the daemon answered.
    pub at: Timestamp,
    /// Each that stands.
    pub stands: Vec<Stand>,
    /// How many events of a budget this build or the daemon could not read, so that one may be missing here.
    pub unread: usize,
}

/// What an event says of its budget.
enum What {
    Set(Option<Money>),
    Reached(Money),
}

/// A place in the order of the list.
fn order(place: &BudgetOf) -> (u8, String) {
    match place {
        BudgetOf::Run { run } => (0, run.to_string()),
        BudgetOf::Project { project } => (1, project.to_string()),
        BudgetOf::Account { account } => (2, account.to_string()),
    }
}

impl Budgets {
    /// Reads them from the daemon.
    pub fn read(look: &Look<'_>) -> Result<Self, Fault> {
        let mut items = BTreeMap::new();
        let (mut unread, mut after) = (0, None);
        let at = loop {
            let mut params = vec![("kind", KINDS.to_owned()), ("limit", PAGE.to_owned())];
            params.extend(after.take().map(|after| ("after", after)));
            let page = look
                .get::<EventPage>("events.list", "/v1/events", &params)?
                .typed;
            for item in &page.items {
                let read = match item {
                    EventItem::Read { event, .. } => event.read().ok(),
                    EventItem::Left { .. } => continue,
                    _ => None,
                };
                match read {
                    Some(ReadEvent::Read(event)) => {
                        let fields = event.into_fields();
                        items.insert((fields.at, fields.id), (fields.run, fields.data));
                    }
                    _ => unread += 1,
                }
            }
            match page.next {
                Some(next) => after = Some(next.as_str().to_owned()),
                None => break page.at,
            }
        };
        let mut listed = None;
        let mut stands: BTreeMap<(u8, String), Stand> = BTreeMap::new();
        for ((when, event), (run, data)) in items {
            let (budget, what) = match data {
                Data::BudgetSet(set) => (set.budget, What::Set(set.cap)),
                Data::BudgetReached(reached) => {
                    let is_now = (reached.day).is_none_or(|day| day.from <= at && at < day.until);
                    if !is_now {
                        continue;
                    }
                    (reached.budget, What::Reached(reached.cap))
                }
                _ => continue,
            };
            let place = match budget {
                BudgetPlace::Run {} => run.map(|run| BudgetOf::Run { run }),
                BudgetPlace::Project { project } => Some(BudgetOf::Project { project }),
                BudgetPlace::Account { account } => account_of(look, &mut listed, &account)?
                    .map(|account| BudgetOf::Account { account }),
            };
            // An account that no list names holds no work, so its budget holds none either.
            let Some(place) = place else { continue };
            let key = order(&place);
            match what {
                What::Set(None) => {
                    stands.remove(&key);
                }
                What::Set(Some(cap)) => {
                    // The same cap again leaves what was said of it.
                    let reached =
                        (stands.get(&key)).is_some_and(|one| one.reached && one.cap == cap);
                    let stand = Stand {
                        place,
                        cap,
                        event,
                        at: when,
                        reached,
                    };
                    stands.insert(key, stand);
                }
                What::Reached(cap) => {
                    if let Some(one) = stands.get_mut(&key).filter(|one| one.cap == cap) {
                        one.reached = true;
                    }
                }
            }
        }
        Ok(Self {
            at,
            stands: stands.into_values().collect(),
            unread,
        })
    }

    /// The budget that a command set at `place`, where one stands.
    pub fn of(&self, place: BudgetOf) -> Option<&Stand> {
        self.stands.iter().find(|one| one.place == place)
    }
}

/// The account of the person's list that `account` names. The list is asked once, and only for an account that is named by its
/// fingerprint.
fn account_of(
    look: &Look<'_>,
    listed: &mut Option<Vec<AccountView>>,
    account: &AccountRef,
) -> Result<Option<AccountId>, Fault> {
    let print = match account {
        AccountRef::Listed { account } => return Ok(Some(*account)),
        AccountRef::Fingerprint { fingerprint } => fingerprint,
    };
    if listed.is_none() {
        *listed = Some(accounts(look)?);
    }
    let mut views = listed
        .iter()
        .flatten()
        .filter_map(|view| view.account.as_ref());
    Ok(views
        .find(|one| one.fingerprint.as_ref() == Some(print))
        .map(|one| one.id))
}

/// Every project, by its path.
pub fn projects(look: &Look<'_>) -> Result<Vec<ProjectView>, Fault> {
    let page = look.get::<ProjectPage>("projects.list", "/v1/projects", &[])?;
    Ok(page.typed.items)
}

/// Every account, also those that no list names.
pub fn accounts(look: &Look<'_>) -> Result<Vec<AccountView>, Fault> {
    let page = look.get::<AccountPage>("accounts.list", "/v1/accounts", &[])?;
    Ok(page.typed.items)
}

/// The words of a query for the page after `next`.
fn page_after(next: &mut Option<String>) -> Vec<(&'static str, String)> {
    let mut params = vec![("limit", PAGE.to_owned())];
    params.extend(next.take().map(|next| ("next", next)));
    params
}

/// The run of the id `run`, or `None` where the daemon shows none. One that was taken into another run is that other one.
pub fn run(look: &Look<'_>, run: RunId) -> Result<Option<RunView>, Fault> {
    match look.get::<One<RunView>>("runs.get", &format!("/v1/runs/{run}"), &[]) {
        Ok(one) => Ok(Some(one.typed.item)),
        Err(Fault::Refused { problem, .. }) if problem.error == ErrorCode::NotFound => Ok(None),
        Err(fault) => Err(fault),
    }
}

/// What `place` spent: a run with every run below it over its life, and a project with those below it or an account on the day
/// that holds `at` in the zone of the installation. `None` where the daemon shows no such run, and where the sum is more than an
/// answer holds.
pub fn spent(look: &Look<'_>, place: BudgetOf, at: Timestamp) -> Result<Option<CostSum>, Fault> {
    let day = Zone::or_utc(&look.installation.typed.zone).day(at);
    let day = day.as_str();
    let today = [("from", day.to_owned()), ("to", day.to_owned())];
    match place {
        BudgetOf::Run { run: id } => match run(look, id)? {
            Some(top) => of_run(look, top),
            None => Ok(None),
        },
        BudgetOf::Project { project } => {
            let mut params = vec![("project", project.to_string())];
            params.extend(today);
            let table = look.get::<CostTable>("cost.get", "/v1/cost", &params)?;
            Ok(Some(table.typed.total.cost))
        }
        BudgetOf::Account { account } => {
            let mut params = vec![("by", "account".to_owned())];
            params.extend(today);
            let table = look.get::<CostTable>("cost.get", "/v1/cost", &params)?;
            let own = CostKey::Account {
                account: Some(AccountRef::Listed { account }),
            };
            let row = table.typed.rows.iter().find(|row| row.key == [own.clone()]);
            Ok(Some(
                row.map_or_else(CostSum::default, |row| row.amounts.cost),
            ))
        }
    }
}

/// What `top` and every run below it spent. The list gives the newest run first and a run starts no earlier than the one above
/// it, so no page after the start of `top` is read. A run whose parent was taken into another run stands below that one.
pub fn of_run(look: &Look<'_>, top: RunView) -> Result<Option<CostSum>, Fault> {
    let since = top.run.started_at;
    let mut views: BTreeMap<RunId, RunView> = BTreeMap::new();
    let mut next = None;
    loop {
        let page = look
            .get::<RunPage>("runs.list", "/v1/runs", &page_after(&mut next))?
            .typed;
        let is_past = (page.items.last()).is_some_and(|last| last.run.started_at < since);
        let later = page.items.into_iter();
        views.extend(
            later
                .filter(|view| view.run.started_at >= since)
                .map(|view| (view.run.id, view)),
        );
        match page.next {
            Some(token) if !is_past => next = Some(token.as_str().to_owned()),
            _ => break,
        }
    }
    let own = top.run.id;
    let mut sum = top.cost;
    // The run that each parent counts as which is in no page, asked once.
    let mut away: BTreeMap<RunId, Option<RunId>> = BTreeMap::new();
    for view in views.values().filter(|view| view.run.id != own) {
        let mut seen = BTreeSet::from([view.run.id]);
        let mut above = view.run.parent;
        while let Some(parent) = above {
            let parent = match (
                views.contains_key(&parent) || parent == own,
                away.get(&parent),
            ) {
                (true, _) => parent,
                (false, Some(known)) => match known {
                    Some(known) => *known,
                    None => break,
                },
                (false, None) => {
                    let stands = run(look, parent)?.map(|one| one.run.id);
                    away.insert(parent, stands);
                    match stands {
                        Some(stands) => stands,
                        None => break,
                    }
                }
            };
            if parent == own {
                let Ok(both) = sum.checked_add(view.cost) else {
                    return Ok(None);
                };
                sum = both;
                break;
            }
            if !seen.insert(parent) {
                break;
            }
            above = views.get(&parent).and_then(|view| view.run.parent);
        }
    }
    Ok(Some(sum))
}
