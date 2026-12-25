//! The words of the item of the inbox that a reached budget raises, for the person
//! (`docs/concepts/needs-you.md`). The item names the event `budget.reached`, which has the place, the
//! cap and what was spent. Its words say the place by its name, what a surface that shows the event
//! alone cannot say, and which sessions go on: those that Hive launched in a version of their harness
//! that it was not tested with, where no budget holds a worker (`super::step::Untested`). The event
//! holds the money that is known, so the words say as well what of a budget is an estimate, for requests
//! of unknown cost ([`Estimated`]). Else a budget would be reached at nothing spent. A budget is reached as
//! well where something is left of it, and too little for the worker that was refused. A cheaper one may
//! start then, and the words say so. The item stays the only one of its budget and day once that is spent
//! whole, so they say as well that no worker starts from then on.
//!
//! A worker or a launch meets a budget first ([`Met`]), and the other raises no second item. A launch that is
//! refused says so to whoever asked for it, and a worker says it to its session alone. So the words that a
//! launch raises are of the workers too, and those that a worker raises are of workers alone.

use std::collections::BTreeSet;

use hive_api::contract::views::CostSum;
use hive_core::account::Account;
use hive_core::cost::Money;
use hive_core::event::budget::{BudgetPlace, Reached};
use hive_core::id::{RunId, SessionId};
use hive_core::placement::{AccountRef, DialSetting};
use hive_core::spine::Project;
use hive_router::budget::{Above, line};
use hive_router::enforce::account_of;
use hive_store::projections::cost::lines::listed;
use hive_store::projections::tree::Tree;
use hive_tui::page::words;

use super::line::Lines;

/// What the budget stopped first, which raises its item.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Met {
    /// A worker that a session was to start.
    Worker,
    /// A session that was to be launched.
    Launch,
}

/// What the words are made of beside the event: the runs and the sessions, the project tree and the
/// person's accounts.
#[derive(Clone, Copy)]
pub struct Named<'a> {
    /// The runs and the sessions.
    pub tree: &'a Tree,
    /// The project tree.
    pub projects: &'a [Project],
    /// Which projects hold the work of a run.
    pub held: &'a Lines,
    /// The person's accounts.
    pub accounts: &'a [Account],
}

/// What of a reached budget is an estimate, for its requests of unknown cost
/// (`hive_router::budget::weigh`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Estimated {
    /// The estimate, which stands beside the money that is known.
    pub money: Money,
    /// The models of those requests that have no price now.
    pub models: Vec<DialSetting>,
}

/// The words of the item for `reached`, which `met` met first, whose envelope names `run` where it is the budget
/// of one, and of which `estimated` is an estimate where any of it is. `untested` are the sessions in a version that
/// Hive was not tested with.
pub fn of(
    met: Met,
    (reached, run): (&Reached, Option<RunId>),
    estimated: Option<&Estimated>,
    untested: impl IntoIterator<Item = SessionId>,
    named: Named<'_>,
) -> String {
    let place = place_of(&reached.budget, run, named);
    let unknown = match reached.unpriced.get() {
        1 => "1 request of unknown cost".to_owned(),
        many => format!("{many} requests of unknown cost"),
    };
    let spent = format!("{} of {} spent", said(reached.spent), said(reached.cap));
    let spent = match estimated {
        Some(of) => format!(
            "{spent}, and an estimated {} by the tokens that are known of {unknown}",
            said(of.money)
        ),
        None if reached.unpriced.get() == 0 => spent,
        None => format!("at least, with {unknown}, {spent}"),
    };
    let mut ends = Vec::new();
    if reached.day.is_some() {
        ends.push("the next day begins".to_owned());
    }
    ends.push("its cap is raised".to_owned());
    // Where the money that is known leaves something, a price in the place of the estimate may end it.
    let models = estimated.filter(|of| reached.spent < reached.cap && !of.models.is_empty());
    if let Some(of) = models {
        let models: Vec<&str> = of.models.iter().map(DialSetting::as_str).collect();
        let have = match models[..] {
            [_] => "has a price that takes",
            _ => "have prices that take",
        };
        let models = models.join(" and ");
        ends.push(format!("{models} {have} the place of the estimate"));
    }
    let last = ends.pop().unwrap_or_default();
    let until = match ends.join(", ") {
        first if first.is_empty() => last,
        first => format!("{first} or {last}"),
    };
    let counted = estimated.map_or(0, |of| of.money.micros());
    let is_spent = reached.spent.micros().saturating_add(counted) >= reached.cap.micros();
    let mut words = match (met, is_spent) {
        (Met::Worker, true) => format!(
            "{place} is reached: {spent}. In the sessions that Hive launched, no new worker starts under it until {until}. The workers that have started go on."
        ),
        (Met::Worker, false) => format!(
            "{place} left too little for a worker that a session was to start when this item was raised: {spent}. In the sessions that Hive launched, a cheaper one may start under it as long as something is left, and none once it is spent whole, until {until}. The workers that have started go on."
        ),
        (Met::Launch, true) => format!(
            "{place} is reached: {spent}. Hive launches no session under it, and no new worker starts under it in the sessions that Hive launched, until {until}. The sessions and the workers that have started go on."
        ),
        (Met::Launch, false) => format!(
            "{place} left too little for a session that was to be launched when this item was raised: {spent}. A cheaper one may start under it as long as something is left, and so may a worker in the sessions that Hive launched. None does once it is spent whole, until {until}. The sessions and the workers that have started go on."
        ),
    };
    let on: BTreeSet<String> = (untested.into_iter())
        .filter(|session| is_of(*session, &reached.budget, run, named))
        .map(|session| session.to_string())
        .collect();
    if !on.is_empty() {
        let sessions: Vec<String> = on.into_iter().collect();
        words.push_str(&format!(
            " These of them start workers all the same, since Hive was not tested with the version of their harness and holds nothing there: {}. Stop them by hand where they are to spend no more.",
            sessions.join(", ")
        ));
    }
    words
}

/// The budget by the name of its place.
fn place_of(budget: &BudgetPlace, run: Option<RunId>, named: Named<'_>) -> String {
    match budget {
        BudgetPlace::Run {} => {
            let run = run.and_then(|run| named.tree.run(run));
            run.map_or_else(
                || "The budget of a run".to_owned(),
                |run| format!("The budget of the run {}", run.name.as_str()),
            )
        }
        BudgetPlace::Project { project } => {
            let project = named.projects.iter().find(|one| one.id == *project);
            project.map_or_else(
                || "The budget of a project for the day".to_owned(),
                |project| {
                    format!(
                        "The budget of the project {} for the day",
                        project.name.as_str()
                    )
                },
            )
        }
        BudgetPlace::Account { account } => {
            let of = match listed(named.accounts, account) {
                AccountRef::Listed { account } => {
                    named.accounts.iter().find(|one| one.id == account)
                }
                AccountRef::Fingerprint { .. } => None,
            };
            of.map_or_else(
                || "The budget of an account for the day".to_owned(),
                |account| {
                    format!(
                        "The budget of the account {} for the day",
                        account.name.as_str()
                    )
                },
            )
        }
    }
}

/// Whether the work of `session` counts in the budget at `budget`, that of the run `run` where it is
/// one of a run.
fn is_of(session: SessionId, budget: &BudgetPlace, run: Option<RunId>, named: Named<'_>) -> bool {
    let Some((own, _)) = named.tree.run_and_agent(session) else {
        return false;
    };
    match budget {
        BudgetPlace::Run {} => {
            let above = |run: RunId| match named.tree.run(run) {
                Some(run) => run.parent.map_or(Above::First, Above::Run),
                None => Above::Unknown,
            };
            run.is_some_and(|run| line(own, &above).0.contains(&run))
        }
        BudgetPlace::Project { project } => {
            let own = named.tree.run(own);
            own.is_some_and(|own| named.held.of(own.id, own.project).contains(project))
        }
        BudgetPlace::Account { account } => {
            let own = named.tree.placements(session).pop();
            let own = own.and_then(|(_, placement)| account_of(&placement).cloned());
            own.is_some_and(|own| listed(named.accounts, &own) == listed(named.accounts, account))
        }
    }
}

/// An amount as every page of Hive says it.
fn said(money: Money) -> String {
    words::money(&CostSum {
        money,
        ..CostSum::default()
    })
}

#[cfg(test)]
mod tests {
    use hive_core::cost::Count;
    use hive_core::event::budget::{BudgetDay, BudgetUnit};

    use super::super::world::{
        World, account_id, at, fingerprint, project_id, run_id, session_id, tree_of_projects,
    };
    use super::*;

    /// Where the rules are stated.
    const RULES: &str = "the module doc of crates/hive/src/daemon/placing/item.rs";

    fn dollars(dollars: u64) -> Money {
        Money::from_micros(dollars * 1_000_000).expect("an amount of a test")
    }

    fn reached(budget: BudgetPlace, unpriced: u64) -> Reached {
        let is_of_a_run = matches!(budget, BudgetPlace::Run {});
        Reached {
            budget,
            day: (!is_of_a_run).then(|| BudgetDay {
                from: at(0),
                until: at(24 * 60),
            }),
            cap: dollars(10),
            unit: BudgetUnit::Money,
            spent: dollars(12),
            unpriced: Count::new(unpriced).expect("a count of a test"),
        }
    }

    /// The words of the item of `reached` in the world of the tests, where the session 31 and one that
    /// the log does not hold run in a version that Hive was not tested with.
    fn said_of(reached: &Reached, run: Option<RunId>) -> String {
        said_with(reached, run, None)
    }

    fn said_with(reached: &Reached, run: Option<RunId>, estimated: Option<&Estimated>) -> String {
        let account = AccountRef::Listed {
            account: account_id(1),
        };
        said_on(Met::Worker, account, (reached, run), estimated)
    }

    /// [`said_with`], where `met` met the budget and the session runs on `account`.
    fn said_on(
        met: Met,
        account: AccountRef,
        (reached, run): (&Reached, Option<RunId>),
        estimated: Option<&Estimated>,
    ) -> String {
        let mut world = World::new("item-words");
        world.account = Some(account);
        let (tree, projects, accounts) = (world.tree(), tree_of_projects(), World::accounts());
        let mut held = Lines::default();
        held.knows(std::slice::from_ref(&projects));
        let named = Named {
            tree: &tree,
            projects: &projects,
            held: &held,
            accounts: &accounts,
        };
        let untested = [session_id(31), session_id(39)];
        of(met, (reached, run), estimated, untested, named)
    }

    #[test]
    fn the_words_name_the_place_what_was_spent_and_until_when_no_worker_starts() {
        let of_run = said_of(&reached(BudgetPlace::Run {}, 0), Some(run_id(11)));
        let starts = "The budget of the run run-1 is reached: $12.00 of $10.00 spent. In the sessions that Hive launched, no new worker starts under it until its cap is raised. The workers that have started go on.";
        assert!(of_run.starts_with(starts), "{RULES}: {of_run}");
        let project = BudgetPlace::Project {
            project: project_id(1),
        };
        let of_project = said_of(&reached(project, 2), None);
        let starts = "The budget of the project shop for the day is reached: at least, with 2 requests of unknown cost, $12.00 of $10.00 spent. In the sessions that Hive launched, no new worker starts under it until the next day begins or its cap is raised.";
        assert!(of_project.starts_with(starts), "{RULES}: {of_project}");
        let account = BudgetPlace::Account {
            account: AccountRef::Listed {
                account: account_id(1),
            },
        };
        let of_listed = said_of(&reached(account, 1), None);
        let starts = "The budget of the account api for the day is reached: at least, with 1 request of unknown cost, $12.00";
        assert!(of_listed.starts_with(starts), "{RULES}: {of_listed}");
    }

    #[test]
    fn the_words_say_what_of_a_reached_budget_is_an_estimate_and_whose_price_would_end_it() {
        let model = |name: &str| DialSetting::from_reported(name).expect("a model of a test");
        let project = BudgetPlace::Project {
            project: project_id(1),
        };
        let mut of_day = reached(project, 2);
        let words = |reached: &Reached, models: Vec<DialSetting>| {
            let estimated = Estimated {
                money: dollars(9),
                models,
            };
            said_with(reached, Some(run_id(11)), Some(&estimated))
        };
        let new = || vec![model("model-a"), model("model-b")];
        // The money that is known reaches it alone, so no price ends it.
        let spent_by_money = words(&of_day, new());
        let says = "is reached: $12.00 of $10.00 spent, and an estimated $9.00 by the tokens that are known of 2 requests of unknown cost. In the sessions that Hive launched, no new worker starts under it until the next day begins or its cap is raised. The";
        assert!(spent_by_money.contains(says), "{RULES}: {spent_by_money}");
        of_day.spent = dollars(1);
        let by_estimate = words(&of_day, new());
        let says = "is reached: $1.00 of $10.00 spent, and an estimated $9.00 by the tokens that are known of 2 requests of unknown cost. In the sessions that Hive launched, no new worker starts under it until the next day begins, its cap is raised or model-a and model-b have prices that take the place of the estimate. The";
        assert!(by_estimate.contains(says), "{RULES}: {by_estimate}");
        // A model that has a price now and requests that have none, as in another mode of speed.
        let priced = words(&of_day, Vec::new());
        assert!(
            !priced.contains("the place of the estimate"),
            "{RULES}: {priced}"
        );
        let mut of_run = reached(BudgetPlace::Run {}, 1);
        of_run.spent = dollars(1);
        let words = words(&of_run, vec![model("model-a")]);
        let says = "known of 1 request of unknown cost. In the sessions that Hive launched, no new worker starts under it until its cap is raised or model-a has a price that";
        assert!(words.contains(says), "{RULES}: {words}");
    }

    #[test]
    fn the_words_name_each_session_of_the_place_that_nothing_holds() {
        let session = session_id(31).to_string();
        let project = |n: u8| BudgetPlace::Project {
            project: project_id(n),
        };
        let listed = |n: u8| BudgetPlace::Account {
            account: AccountRef::Listed {
                account: account_id(n),
            },
        };
        for (budget, run, is_named) in [
            // The session stands in the run 12 of the project 2, below the run 11 of the project 1.
            (BudgetPlace::Run {}, Some(run_id(12)), true),
            (BudgetPlace::Run {}, Some(run_id(11)), true),
            (BudgetPlace::Run {}, Some(run_id(19)), false),
            (project(2), None, true),
            (project(1), None, true),
            (project(3), None, false),
            (listed(1), None, true),
            (listed(2), None, false),
        ] {
            let words = said_of(&reached(budget.clone(), 0), run);
            let says = words.contains(&session);
            assert_eq!(says, is_named, "{budget:?}: {RULES}: {words}");
            assert!(!words.contains(&session_id(39).to_string()), "{words}");
            assert_eq!(words.contains("Stop them by hand"), is_named, "{words}");
        }
    }

    /// The price of one worker alone may not fit, and that of the next one may.
    #[test]
    fn the_words_say_that_a_cheaper_worker_may_start_where_something_is_left() {
        let project = BudgetPlace::Project {
            project: project_id(1),
        };
        let mut of_day = reached(project, 0);
        of_day.spent = dollars(9);
        let left = said_of(&of_day, None);
        let starts = "The budget of the project shop for the day left too little for a worker that a session was to start when this item was raised: $9.00 of $10.00 spent. In the sessions that Hive launched, a cheaper one may start under it as long as something is left, and none once it is spent whole, until the next day begins or its cap is raised.";
        assert!(left.starts_with(starts), "{RULES}: {left}");
        for (estimated, is_left) in [(0, true), (1, false)] {
            let estimated = Estimated {
                money: dollars(estimated),
                models: Vec::new(),
            };
            let words = said_with(&of_day, None, Some(&estimated));
            let says = words.contains("a cheaper one may start");
            assert_eq!(says, is_left, "{RULES}: {words}");
            assert_eq!(words.contains("no new worker starts"), !is_left, "{words}");
        }
    }

    /// No worker that the same budget refuses later raises an item, so the one of a launch says it of both.
    #[test]
    fn the_words_that_a_launch_raises_are_of_sessions_and_of_their_workers() {
        let project = BudgetPlace::Project {
            project: project_id(1),
        };
        let mut of_day = reached(project, 0);
        let words = |reached: &Reached| {
            let account = AccountRef::Listed {
                account: account_id(1),
            };
            said_on(Met::Launch, account, (reached, None), None)
        };
        let whole = words(&of_day);
        let starts = "The budget of the project shop for the day is reached: $12.00 of $10.00 spent. Hive launches no session under it, and no new worker starts under it in the sessions that Hive launched, until the next day begins or its cap is raised. The sessions and the workers that have started go on. These of them start workers all the same,";
        assert!(whole.starts_with(starts), "{RULES}: {whole}");
        of_day.spent = dollars(9);
        let left = words(&of_day);
        let starts = "The budget of the project shop for the day left too little for a session that was to be launched when this item was raised: $9.00 of $10.00 spent. A cheaper one may start under it as long as something is left, and so may a worker in the sessions that Hive launched. None does once it is spent whole, until the next day begins or its cap is raised. The sessions and the workers";
        assert!(left.starts_with(starts), "{RULES}: {left}");
    }

    /// A budget and a session may name one account in two ways: as the list of the person has it, and by the
    /// fingerprint of its credential.
    #[test]
    fn a_session_is_one_of_its_account_by_whichever_name_the_log_has() {
        let session = session_id(31).to_string();
        let listed = AccountRef::Listed {
            account: account_id(1),
        };
        let by_print = AccountRef::Fingerprint {
            fingerprint: fingerprint(),
        };
        for (of_session, of_budget) in [(&by_print, &listed), (&listed, &by_print)] {
            let account = of_budget.clone();
            let reached = reached(BudgetPlace::Account { account }, 0);
            let words = said_on(Met::Worker, of_session.clone(), (&reached, None), None);
            let case = format!("{of_session:?} under {of_budget:?}: {RULES}: {words}");
            assert!(words.contains(&session), "{case}");
            assert!(
                words.starts_with("The budget of the account api "),
                "{case}"
            );
        }
    }
}
