//! The caps that stand, with what was spent of each (`docs/concepts/cost.md`).
//!
//! `GET /v1/caps` lists every cap that the person set on what a place may spend, by a command
//! ([`crate::contract::budgets`]), in the file of a project or in the file of the accounts, and says of
//! each what the router weighs it against now.
//!
//! - **The figures are those by which work is placed.** What is left of a cap here is what the router
//!   has for new work, so what an unpriced request is weighed at and what is held for work that was
//!   placed are taken off, and each stands beside it ([`CapFigures`]).
//! - **What is not known is never nothing.** A cap has no figures where the server has no sums yet. A
//!   request of unknown cost is counted beside the money, and whoever shows that money says "at least".
//! - **A cap of a file is changed in that file** ([`StandingCap::stands`]). `POST /v1/budgets` changes or
//!   takes away one that a command set and no other.
//! - **The list is the person's.** It says which command set a cap and when, and the files that hold one. So a
//!   process of a session is refused it with `403 origin_refused`, as the inbox is. The three fields that say so
//!   can be `null` all the same ([`StandingCap::stands`], [`StandingCap::set`] and [`CapPage::unweighed`]), so a
//!   later server can answer somebody who is not to know them.
//! - **What a cap does is a matter of the level of the router** ([`CapPage::level`]). The answer reads that
//!   setting, and no route turns it.
//! - **What a later revision can add** is a value of each list of words, which an older client reads as one
//!   that it does not know, and a field.
//!
//! The resource is of phase 2. Its route is in the table, and a server that does not serve it, which
//! `GET /v1/installation` then does not name under `serves`, answers it `501 not_built`
//! ([`crate::contract::resource::Resource::built`]).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use hive_core::cost::{Count, Money};
use hive_core::event::EventId;
use hive_core::id::{PersonId, RunId};
use hive_core::placement::DialSetting;
use hive_core::time::Timestamp;

use super::budgets::{CapPer, CapPlace, CapStands, CapUnit, Unasked};
use super::views::CostSum;

/// The most caps of one answer. Where more stand, those of runs that ended are left out first, and
/// [`CapPage::left_out`] counts what is missing.
pub const CAPS_MOST: usize = 1000;

/// Every cap that stands: `GET /v1/caps`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CapPage {
    /// The time of the answer.
    pub at: Timestamp,
    /// What the router does with a worker now, or `null` where the file of its rules does not read.
    pub level: Option<CapLevel>,
    /// The caps, those of runs first, then those of projects and of accounts. Two of one place stand beside
    /// each other, and both hold.
    pub items: Vec<StandingCap>,
    /// How many caps stand that `items` leaves out, 0 where it holds them all.
    pub left_out: Count,
    /// What nobody could ask for a cap, each once, so that `items` may leave one out. Empty where
    /// everything could be asked, and `null` where the answer does not say whether a cap is missing.
    pub unweighed: Option<Vec<Unasked>>,
}

/// What the router does with the worker that an agent asks for, and so what a cap does to one. Serialised
/// as its name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CapLevel {
    /// The router reports and changes nothing: it asks no cap before a worker, and a launch that a cap holds is
    /// refused.
    Shadow,
    /// The router says what it would choose, and who asked decides. A launch, and a worker of a session that
    /// the server launched, is refused where a cap is reached.
    Advise,
    /// The router chooses, and refuses work for which a cap has too little left. It holds no worker of a session
    /// that the server did not launch, at this level or any other.
    Enforce,
    /// A level that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// A cap that stands.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct StandingCap {
    /// Its place.
    pub place: CapPlace,
    /// The run into which the run of the place was taken, or `null`. What that one spends is what counts.
    pub counts_as: Option<RunId>,
    /// The cap, a whole number of `unit`. It says nothing to a client that does not know the unit.
    pub cap: Money,
    /// What it counts.
    pub unit: CapUnit,
    /// The time over which it counts. A cap of a project that counts over a run holds each run of that
    /// project by itself.
    pub per: CapPer,
    /// Where it stands, and so where the person changes it, or `null` where the answer does not say it.
    pub stands: Option<CapStands>,
    /// The command that set it, or `null` for a cap of a file and where the answer does not say it.
    pub set: Option<CapSet>,
    /// The event `budget.reached` of this cap, of this day where it counts over a day, or `null` where no
    /// event says so. That does not say that the cap took all work: one whose rest is all held for other work
    /// refuses work without that event. What it has for new work now is `left` of its figures.
    pub reached: Option<EventId>,
    /// What it is weighed against now, or `null` where the server has no sums yet, and for a cap that holds
    /// each run of a project by itself. `null` never means that nothing was spent.
    pub figures: Option<CapFigures>,
}

/// The command that set a cap.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CapSet {
    /// The event `budget.set`.
    pub event: EventId,
    /// When.
    pub at: Timestamp,
    /// Who.
    pub by: PersonId,
}

/// What a cap is weighed against. Every amount is a whole number of the unit of the cap.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CapFigures {
    /// The time that they are of: for a cap of each day that day, in the zone of the installation. `null` for a
    /// run, of which they are of the whole life. From its end on they are no longer those of the cap.
    pub span: Option<CapSpan>,
    /// What the requests of known cost spent, and how many of unknown cost there are beside them. Where those
    /// are not 0 the money is the least that was spent.
    pub spent: CostSum,
    /// What the requests of unknown cost are weighed at. It is no cost, and is never added to `spent` where
    /// that is shown.
    pub estimate: Money,
    /// Of the requests of unknown cost, the models that the price table has no price for now, each once. Not
    /// every such request has one, so this can be empty where `spent` counts some.
    pub unpriced_models: Vec<CapUnpriced>,
    /// What is held for work that was placed and has not spent yet, or `null` where nothing is. It is no spend.
    pub held: Option<CapHeld>,
    /// What the router has for new work: the cap less the money that was spent, the estimate and what is held,
    /// and 0 where these reach it. Less may be left than the cheapest tier costs, and then no work is placed.
    pub left: Money,
}

/// The time over which a cap counts, from its beginning to its end.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CapSpan {
    /// When it began, which is part of it.
    pub from: Timestamp,
    /// When the next one begins, which is no part of it.
    pub until: Timestamp,
}

/// A model with no price.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CapUnpriced {
    /// The model, or `null` where the harness named none that reads.
    pub model: Option<DialSetting>,
    /// The model by whose price its tokens are weighed, or `null` where nothing was weighed.
    pub by: Option<DialSetting>,
}

/// What is held of a cap.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CapHeld {
    /// How much.
    pub money: Money,
    /// Since when, for the oldest of it.
    pub since: Timestamp,
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::contract::resource::Resource;
    use crate::contract::routes::route;

    const ID: &str = "019af463-8f9b-7001-8203-040506070809";

    fn page() -> Value {
        json!({
            "at": "2026-12-22T09:00:00.000Z",
            "level": "shadow",
            "items": [
                {
                    "place": { "kind": "project", "project": ID },
                    "counts_as": null,
                    "cap": 250_000_000,
                    "unit": "money",
                    "per": "day",
                    "stands": { "kind": "command" },
                    "set": { "event": ID, "at": "2026-12-20T09:00:00.000Z", "by": ID },
                    "reached": null,
                    "figures": {
                        "span": {
                            "from": "2026-12-21T23:00:00.000Z",
                            "until": "2026-12-22T23:00:00.000Z"
                        },
                        "spent": { "money": 229_120_000, "unpriced": 3 },
                        "estimate": 1_000_000,
                        "unpriced_models": [{ "model": "model-of-a-test", "by": null }],
                        "held": { "money": 15_000_000, "since": "2026-12-22T08:59:00.000Z" },
                        "left": 4_880_000
                    }
                },
                {
                    "place": { "kind": "account", "account": ID },
                    "counts_as": null,
                    "cap": 20_000_000,
                    "unit": "money",
                    "per": "day",
                    "stands": { "kind": "accounts_file", "file": "accounts.toml" },
                    "set": null,
                    "reached": null,
                    "figures": null
                }
            ],
            "left_out": 0,
            "unweighed": []
        })
    }

    #[test]
    fn a_page_reads_and_writes_as_it_is() {
        let read: CapPage = serde_json::from_value(page()).expect("a page reads");
        assert_eq!(read.level, Some(CapLevel::Shadow));
        let set = [0, 1].map(|at| read.items[at].set.is_some());
        assert_eq!(
            set,
            [true, false],
            "the cap of a command says who set it, and that of a file does not"
        );
        assert_eq!(read.items[1].figures, None, "no sums are not nothing spent");
        assert_eq!(serde_json::to_value(read).expect("it writes"), page());
        // What an answer says to somebody who is not to know who set a cap and where.
        let mut told = page();
        told["unweighed"] = Value::Null;
        for item in told["items"].as_array_mut().expect("the caps") {
            item["stands"] = Value::Null;
            item["set"] = Value::Null;
        }
        let read: CapPage = serde_json::from_value(told.clone()).expect("it reads");
        assert_eq!(serde_json::to_value(read).expect("it writes"), told);
    }

    /// What a later server says more is no fault of an older client.
    #[test]
    fn a_word_of_a_later_revision_reads_as_one_that_is_not_known() {
        let mut later = page();
        later["level"] = json!("plan");
        later["zone"] = json!("a field of a later revision");
        let item = &mut later["items"][0];
        item["place"] = json!({ "kind": "swarm", "swarm": ID });
        item["unit"] = json!("share");
        item["per"] = json!("week");
        item["stands"] = json!({ "kind": "organisation" });
        let read: CapPage = serde_json::from_value(later).expect("a later page reads");
        assert_eq!(read.level, Some(CapLevel::Other));
        let item = &read.items[0];
        assert_eq!(
            (item.place, item.unit, item.per, item.stands.as_ref()),
            (
                CapPlace::Other,
                CapUnit::Other,
                CapPer::Other,
                Some(&CapStands::Other)
            )
        );
    }

    /// The resource `budgets` is served already, and none that is served answers `501`, so the list could not
    /// stand below it before a server answers it.
    #[test]
    fn the_list_is_a_resource_of_its_own() {
        let list = route("caps.list").expect("the route of the caps");
        assert_eq!(list.resource, Resource::Caps);
        let served = (Resource::Caps.built(), Resource::Caps.phase());
        assert_eq!(
            served,
            (true, Some(2)),
            "it is served, in the phase of the budgets"
        );
    }
}
