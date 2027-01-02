//! What a rotation of an agent and the return to its session would do now and what they would cost, as
//! `GET /v1/rotations/{agent}` says it.
//!
//! The way and what holds it up are those of the command itself ([`Carrying::judged`]), over the same facts: the message
//! and the field of the body with which it would be refused. The command looks again when it comes.
//!
//! The return to a session that the person has open somewhere looks at the disk as well, so nothing of this runs under
//! the lock of the hub but the pricing.
//!
//! The costs are those of the requests that differ (`hive_orch::rotation::price`). They hang on the requests of
//! the session and on the prices, which the hub holds, and the way hangs on the log, which is read beside its
//! lock. So each way is priced under the lock, and the way that is decided takes its price.
//!
//! What is not known is not said: a session of which no request named a model and a cache has no price, and a
//! request that the table does not price counts as one without a price, and never as free.

use hive_api::contract::rotation::{DocumentKept, Held as Refusal, Onward, RotationView, WayNow};
use hive_api::contract::views::CostSum;
use hive_api::server::Answer;
use hive_core::cost::{Count, Money};
use hive_core::id::AgentId;
use hive_core::time::Timestamp;
use hive_orch::rotation::decide::{Asked, Decision, Kept, Way, by_hand};
use hive_orch::rotation::price::{self, HANDOFF, Numbers, Prices, Sizes, numbers};
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::amounts::Tokens;

use super::carry::Carrying;
use super::shown::Shown;
use super::wish::Wish;

/// Every way, as it is priced.
const WAYS: [Way; 4] = [Way::Resume, Way::Ask, Way::Latest, Way::Pack];

/// What each way costs for one session.
pub struct Priced(Vec<(Way, Numbers)>);

impl Priced {
    /// What each way costs for the session that is `shown`, at `at`, by the prices of `cost` and the requests
    /// that it holds. Empty where nothing says the context, the model or the cache of the session.
    pub fn of(cost: &Cost, shown: &Shown, at: Timestamp) -> Self {
        Self(ways(cost, shown, at).unwrap_or_default())
    }

    /// What `way` costs.
    fn cost(&self, way: Way) -> Option<CostSum> {
        let (_, numbers) = self.0.iter().find(|(priced, _)| *priced == way)?;
        match way {
            Way::Resume => sum(&numbers.resume, 1),
            // The turn in which the agent writes its handoff is a request of its own.
            Way::Ask => sum(&numbers.rotation, 2),
            Way::Latest | Way::Pack => sum(&numbers.rotation, 1),
        }
    }

    /// What a command would do that was `judged` so, and that goes the way of `meant` once nothing holds it.
    fn onward(&self, judged: Result<Decision, Refusal>, meant: Decision) -> Onward {
        let (Decision { way, .. }, held) = match judged {
            Ok(decision) => (decision, None),
            Err(refusal) => (meant, Some(refusal)),
        };
        Onward {
            way: match way {
                Way::Resume => WayNow::Resume,
                Way::Ask => WayNow::Handoff,
                Way::Latest => WayNow::Latest,
                Way::Pack => WayNow::Pack,
            },
            cost: self.cost(way),
            held,
        }
    }
}

fn ways(cost: &Cost, shown: &Shown, at: Timestamp) -> Option<Vec<(Way, Numbers)>> {
    let session = shown.plan.session;
    let context = shown.context?;
    let mut read =
        (cost.chain(session)?.requests.values()).filter(|request| request.model.is_some());
    let first = read.next()?;
    let last = read.next_back().unwrap_or(first);
    let prices = Prices {
        table: cost.prices(),
        at,
        model: last.model.as_ref()?,
        conditions: &last.billing.conditions,
        lifetime: cost.cache(session, at)?.lifetime,
    };
    let start = u64::try_from(Tokens::of(&first.tokens).prompt()).ok()?;
    let sizes = Sizes {
        context,
        start: start.min(context),
        carried: HANDOFF,
    };
    let priced = WAYS.into_iter().map(|way| {
        let numbers = numbers(way, shown.warm, sizes, &prices, &prices).ok()?;
        Some((way, numbers))
    });
    priced.collect()
}

/// The cost of `requests` as the API gives it. Where the table has no price for one of two, neither has one: the
/// sum of the two is known or it is not.
fn sum(cost: &price::Cost, requests: u64) -> Option<CostSum> {
    Some(match &cost.money {
        Ok(money) => CostSum {
            money: *money,
            unpriced: Count::ZERO,
        },
        Err(_) => CostSum {
            money: Money::ZERO,
            unpriced: Count::new(requests).ok()?,
        },
    })
}

/// The view of an agent of which nothing can be carried on: before its first session, and where the harness
/// gave no id of the one that it has.
pub fn nothing(agent: AgentId) -> RotationView {
    RotationView {
        agent,
        session: None,
        handing_off: false,
        document: DocumentKept::None,
        resume: None,
        on_rotate: None,
        on_continue: None,
    }
}

impl Carrying {
    /// What a rotation of the agent of the session that is `shown` would do now, and a return to that session.
    ///
    /// # Errors
    ///
    /// The answer where the log does not read.
    pub fn viewed(&self, shown: &Shown, priced: &Priced) -> Result<RotationView, Answer> {
        let (looked, now) = self.read(shown)?;
        let (seen, standing) = ((&looked, now.as_ref()), shown.standing(&looked));
        let session = shown.plan.session;
        let names_none = Wish::Rotate {
            word: None,
            asked: Asked::default(),
        };
        let on_rotate = by_hand(None, Asked::default(), &standing, shown.large)
            .ok()
            .map(|meant| priced.onward(self.judged(names_none, shown, seen), meant));
        // A session that this daemon runs takes a prompt.
        let on_continue = (!self.held().contains(&session)).then(|| {
            // One that is open somewhere goes on as one that was closed there.
            let meant = Self::back(shown, &looked, &standing);
            priced.onward(self.judged(Wish::Continue, shown, seen), meant)
        });
        Ok(RotationView {
            session: Some(session),
            handing_off: self.waits(session),
            document: match standing.handoff {
                Kept::None => DocumentKept::None,
                Kept::Behind => DocumentKept::Behind,
                Kept::Current => DocumentKept::Current,
            },
            resume: priced.cost(Way::Resume),
            on_rotate,
            on_continue,
            ..nothing(shown.plan.agent)
        })
    }
}

#[cfg(test)]
mod tests;
