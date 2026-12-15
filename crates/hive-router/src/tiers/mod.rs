//! The tiers: what each of `deep`, `standard`, `fast`, `bulk` and `max` is on each harness, and
//! which of two tiers costs less there.
//!
//! The core gives the tiers no order (note of B03 on ticket #19): which tier is cheaper is the
//! router's to know, against the mapping of tiers to models. Here a dial costs what one million
//! output tokens of its model cost at the time of the decision, by the row of the price table that
//! prices them with no condition and no threshold, in micro-dollars ([`cost_of`]), and nothing
//! else. Two dials of one model cost the same.
//!
//! A model that no row prices costs [`UNPRICED`]. A price is at most `hive_core::cost::MAX_EXACT`,
//! so `UNPRICED` is more than every price. A downgrade goes only to a tier whose dial costs less
//! than the tier it lowers ([`downgrade`]), so a model without a price is never its target, by
//! construction and not by a check: nothing costs more than it.

use core::cmp::Reverse;
use std::collections::BTreeSet;

use hive_core::cost::{PriceTable, TokenClass};
use hive_core::name::HarnessName;
use hive_core::placement::{DialSetting, Tier};
use hive_core::time::Timestamp;

use crate::contract::{Dial, Policy};
use crate::rules::order::Levels;

/// What a dial costs whose model no row of the price table prices.
pub const UNPRICED: u64 = u64::MAX;

/// The tiers a budget may lower to, in the order that settles a tie of cost. `max` is never one.
pub const LOWER: [Tier; 4] = [Tier::Deep, Tier::Standard, Tier::Fast, Tier::Bulk];

/// What a dial of this model costs at a time: the price of one million output tokens, in
/// micro-dollars, by the row in force then with no condition and no threshold, or [`UNPRICED`].
pub fn cost_of(prices: &PriceTable, model: &DialSetting, at: Timestamp) -> u64 {
    match prices.row(model, TokenClass::Output {}, at, &[], 0) {
        Ok(Some(row)) => row.per_million.micros(),
        Ok(None) | Err(_) => UNPRICED,
    }
}

/// The dials of a policy: the installation's first, then the request's project's, then those of
/// each project in reach upward, then the shipped ones, each file in its own order. Of the dials of
/// one harness and one tier the first stands whole, model and effort together, and a later one is
/// left out. So the installation's dial of a tier stands over every project's (D13 of B19): the
/// file of a project is written by whoever wrote its repository, and would otherwise change what
/// a pin or a tier of the person's own file places. Of two projects' the nearer one's stands
/// (B11's D30). Each costs what `cost` gives its model.
pub fn dials(levels: &Levels, cost: &dyn Fn(&DialSetting) -> u64) -> Vec<Dial> {
    let files = core::iter::once(&levels.installation)
        .chain(levels.in_reach())
        .chain(core::iter::once(&levels.shipped));
    let mut dials: Vec<Dial> = Vec::new();
    for def in files.flat_map(|level| &level.dials) {
        let known = dials
            .iter()
            .any(|dial| dial.harness == def.harness && dial.tier == def.tier);
        if !known {
            let price = cost(&def.model);
            dials.push(Dial::new(
                def.harness.clone(),
                def.tier,
                def.model.clone(),
                def.effort.clone(),
                price,
            ));
        }
    }
    dials
}

/// Whether `tier` costs less than `than` on a harness, by their dials: `None` where either has no
/// dial there.
pub fn cheaper(policy: &Policy, harness: &HarnessName, tier: Tier, than: Tier) -> Option<bool> {
    let cost = |tier: Tier| policy.dial(harness, tier).map(|dial| dial.cost);
    Some(cost(tier)? < cost(than)?)
}

/// The tier a budget lowers `from` to on a harness: of the tiers of [`LOWER`] whose dial there
/// costs less than `from`'s and no more than the budget, the one that costs most, and of two that
/// cost the same the first in [`LOWER`]. `None` where `from` has no dial there or no tier does.
///
/// The tier is the least by one key, the cost from the most down and then the place in [`LOWER`],
/// so the answer depends on no order of the policy's dials beyond which dial of a pair stands.
pub fn downgrade(policy: &Policy, harness: &HarnessName, from: Tier, budget: u64) -> Option<Tier> {
    let cost = |tier: Tier| policy.dial(harness, tier).map(|dial| dial.cost);
    let ceiling = cost(from)?;
    LOWER
        .iter()
        .enumerate()
        .filter_map(|(rank, lower)| Some((rank, *lower, cost(*lower)?)))
        .filter(|(_, _, price)| *price < ceiling && *price <= budget)
        .min_by_key(|(rank, _, price)| (Reverse(*price), *rank))
        .map(|(_, lower, _)| lower)
}

/// Every model that a dial of the policy names, each once, in the order of their text.
pub fn models(policy: &Policy) -> Vec<DialSetting> {
    let texts: BTreeSet<&str> = policy
        .dials
        .iter()
        .map(|dial| dial.model.as_str())
        .collect();
    texts
        .into_iter()
        .filter_map(|text| DialSetting::try_from(text.to_owned()).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use hive_core::cost::{MAX_EXACT, Money, PriceTableFields, TokenRow};
    use hive_core::strategy::{self as generate, config};
    use proptest::prelude::*;

    use super::*;
    use crate::rules::draw;
    use crate::rules::order::{DialDef, Level};

    fn at(millis: i64) -> Timestamp {
        Timestamp::from_unix_millis(millis).unwrap_or_else(|error| panic!("{millis}: {error}"))
    }

    fn model(text: &str) -> DialSetting {
        DialSetting::from_reported(text).unwrap_or_else(|error| panic!("{text}: {error:?}"))
    }

    fn harness(text: &str) -> HarnessName {
        text.parse()
            .unwrap_or_else(|error| panic!("{text} is a harness: {error:?}"))
    }

    /// A file with these dials and nothing else.
    fn with_dials(dials: Vec<DialDef>) -> Level {
        Level {
            dials,
            ..Level::default()
        }
    }

    /// The day the kit's prices hold from in these tests.
    const FROM: i64 = 1_700_000_000_000;

    /// A policy of dials of one harness, each a tier at a cost, with no route.
    fn costed(dials: &[(Tier, u64)]) -> Policy {
        let dials = dials
            .iter()
            .map(|(tier, cost)| Dial::new(harness("cli"), *tier, model("m"), None, *cost))
            .collect();
        Policy::new(Tier::Standard, dials)
    }

    /// A policy of dials of one harness, each a tier on a model, costed by the kit's prices.
    fn kit_policy(dials: &[(Tier, &str)], now: Timestamp) -> Policy {
        let prices = hive_testkit::runner::bench::prices(at(FROM));
        let level = with_dials(
            dials
                .iter()
                .map(|(tier, text)| DialDef {
                    harness: harness("cli"),
                    tier: *tier,
                    model: model(text),
                    effort: None,
                })
                .collect(),
        );
        let levels = Levels {
            shipped: level,
            ..Levels::default()
        };
        Policy::new(
            Tier::Standard,
            dials_of(&levels, &|model| cost_of(&prices, model, now)),
        )
    }

    fn dials_of(levels: &Levels, cost: &dyn Fn(&DialSetting) -> u64) -> Vec<Dial> {
        dials(levels, cost)
    }

    #[test]
    fn opus_is_dearer_than_sonnet_by_the_kit_prices() {
        let prices = hive_testkit::runner::bench::prices(at(FROM));
        let now = at(FROM + 1);
        let (opus, sonnet, haiku) = (
            cost_of(&prices, &model("opus-5.5"), now),
            cost_of(&prices, &model("sonnet-5.5"), now),
            cost_of(&prices, &model("haiku-5.5"), now),
        );
        assert_eq!((opus, sonnet, haiku), (25_000_000, 15_000_000, 5_000_000));
        let policy = kit_policy(
            &[
                (Tier::Deep, "opus-5.5"),
                (Tier::Standard, "sonnet-5.5"),
                (Tier::Fast, "haiku-5.5"),
            ],
            now,
        );
        let cli = harness("cli");
        assert_eq!(
            cheaper(&policy, &cli, Tier::Standard, Tier::Deep),
            Some(true)
        );
        assert_eq!(
            cheaper(&policy, &cli, Tier::Deep, Tier::Standard),
            Some(false)
        );
        assert_eq!(
            cheaper(&policy, &cli, Tier::Fast, Tier::Standard),
            Some(true)
        );
        assert_eq!(cheaper(&policy, &cli, Tier::Bulk, Tier::Standard), None);
        assert_eq!(cheaper(&policy, &cli, Tier::Standard, Tier::Bulk), None);
    }

    #[test]
    fn a_model_with_no_row_is_never_a_downgrade() {
        let prices = hive_testkit::runner::bench::prices(at(FROM));
        let now = at(FROM + 1);
        assert_eq!(cost_of(&prices, &model("no-such-model"), now), UNPRICED);
        assert_eq!(cost_of(&prices, &model("opus-5.5"), at(FROM - 1)), UNPRICED);
        let policy = kit_policy(
            &[
                (Tier::Deep, "opus-5.5"),
                (Tier::Standard, "no-such-model"),
                (Tier::Fast, "haiku-5.5"),
                (Tier::Max, "no-such-model"),
            ],
            now,
        );
        let cli = harness("cli");
        for budget in [5_000_000, 24_999_999, MAX_EXACT, UNPRICED - 1, UNPRICED] {
            assert_eq!(
                downgrade(&policy, &cli, Tier::Deep, budget),
                Some(Tier::Fast),
                "{budget}"
            );
        }
        for budget in [25_000_000, MAX_EXACT, UNPRICED - 1, UNPRICED] {
            assert_eq!(
                downgrade(&policy, &cli, Tier::Max, budget),
                Some(Tier::Deep),
                "{budget}"
            );
        }
        assert_eq!(downgrade(&policy, &cli, Tier::Deep, 4_999_999), None);
        assert_eq!(
            downgrade(&policy, &cli, Tier::Standard, UNPRICED),
            Some(Tier::Deep)
        );
    }

    #[test]
    fn a_price_change_on_its_date_changes_the_order() {
        let change = FROM + 86_400_000;
        let row = |text: &str, from: i64, micros: u64| TokenRow {
            model: model(text),
            class: TokenClass::Output {},
            conditions: Vec::new(),
            prompt_above: None,
            from: at(from),
            per_million: Money::from_micros(micros).unwrap_or_else(|error| panic!("{error}")),
        };
        let prices = PriceTable::new(PriceTableFields {
            as_of: at(change),
            neutral: Vec::new(),
            tokens: vec![
                row("opus-5.5", FROM, 25_000_000),
                row("sonnet-5.5", FROM, 15_000_000),
                row("sonnet-5.5", change, 30_000_000),
            ],
            uses: Vec::new(),
        })
        .unwrap_or_else(|error| panic!("a table: {error}"));
        let sonnet = model("sonnet-5.5");
        assert_eq!(cost_of(&prices, &sonnet, at(change - 1)), 15_000_000);
        assert_eq!(cost_of(&prices, &sonnet, at(change)), 30_000_000);
        let policy_at = |now: i64| {
            let level = with_dials(
                [(Tier::Deep, "opus-5.5"), (Tier::Standard, "sonnet-5.5")]
                    .iter()
                    .map(|(tier, text)| DialDef {
                        harness: harness("cli"),
                        tier: *tier,
                        model: model(text),
                        effort: None,
                    })
                    .collect(),
            );
            let levels = Levels {
                installation: level,
                ..Levels::default()
            };
            let cost = |model: &DialSetting| cost_of(&prices, model, at(now));
            Policy::new(Tier::Standard, dials(&levels, &cost))
        };
        let cli = harness("cli");
        assert_eq!(
            cheaper(&policy_at(change - 1), &cli, Tier::Standard, Tier::Deep),
            Some(true)
        );
        assert_eq!(
            cheaper(&policy_at(change), &cli, Tier::Standard, Tier::Deep),
            Some(false)
        );
        assert_eq!(
            downgrade(&policy_at(change), &cli, Tier::Standard, 26_000_000),
            Some(Tier::Deep)
        );
    }

    #[test]
    fn downgrade_never_gives_max() {
        let cli = harness("cli");
        let cheap_max = costed(&[(Tier::Deep, 50), (Tier::Standard, 40), (Tier::Max, 1)]);
        assert_eq!(downgrade(&cheap_max, &cli, Tier::Deep, 10), None);
        assert_eq!(
            downgrade(&cheap_max, &cli, Tier::Deep, 45),
            Some(Tier::Standard)
        );
        let with_fast = costed(&[(Tier::Deep, 50), (Tier::Fast, 5), (Tier::Max, 1)]);
        assert_eq!(
            downgrade(&with_fast, &cli, Tier::Deep, 10),
            Some(Tier::Fast)
        );
    }

    #[test]
    fn downgrade_picks_the_dearest_tier_within_the_budget() {
        let cli = harness("cli");
        let policy = costed(&[
            (Tier::Bulk, 10),
            (Tier::Fast, 30),
            (Tier::Standard, 60),
            (Tier::Deep, 100),
        ]);
        assert_eq!(
            downgrade(&policy, &cli, Tier::Deep, 70),
            Some(Tier::Standard)
        );
        assert_eq!(
            downgrade(&policy, &cli, Tier::Deep, 60),
            Some(Tier::Standard)
        );
        assert_eq!(downgrade(&policy, &cli, Tier::Deep, 59), Some(Tier::Fast));
        assert_eq!(downgrade(&policy, &cli, Tier::Deep, 10), Some(Tier::Bulk));
        assert_eq!(downgrade(&policy, &cli, Tier::Deep, 9), None);
        assert_eq!(downgrade(&policy, &cli, Tier::Fast, 100), Some(Tier::Bulk));
        assert_eq!(downgrade(&policy, &cli, Tier::Bulk, 100), None);
        assert_eq!(downgrade(&policy, &cli, Tier::Max, 100), None);
        assert_eq!(downgrade(&policy, &harness("other"), Tier::Deep, 70), None);
    }

    #[test]
    fn downgrade_ties_break_deep_standard_fast_bulk() {
        let cli = harness("cli");
        let all = costed(&[
            (Tier::Bulk, 10),
            (Tier::Fast, 10),
            (Tier::Standard, 10),
            (Tier::Deep, 10),
            (Tier::Max, 100),
        ]);
        assert_eq!(downgrade(&all, &cli, Tier::Max, 50), Some(Tier::Deep));
        let below_deep = costed(&[
            (Tier::Bulk, 10),
            (Tier::Fast, 10),
            (Tier::Standard, 10),
            (Tier::Deep, 100),
        ]);
        assert_eq!(
            downgrade(&below_deep, &cli, Tier::Deep, 50),
            Some(Tier::Standard)
        );
        let fast_and_bulk = costed(&[(Tier::Bulk, 10), (Tier::Fast, 10), (Tier::Deep, 100)]);
        assert_eq!(
            downgrade(&fast_and_bulk, &cli, Tier::Deep, 50),
            Some(Tier::Fast)
        );
    }

    /// The installation's dial of a tier stands over every project's (D13 of B19), a nearer
    /// project's over a farther one's, and the shipped one's last, each whole.
    #[test]
    fn the_installations_dial_stands_first_and_a_nearer_one_replaces_the_farther_whole() {
        let def = |tier: Tier, text: &str, effort: Option<&str>| DialDef {
            harness: harness("cli"),
            tier,
            model: model(text),
            effort: effort.map(model),
        };
        let own = with_dials(vec![
            def(Tier::Deep, "near", None),
            def(Tier::Max, "near-max", None),
        ]);
        let parent = with_dials(vec![
            def(Tier::Deep, "parent", Some("high")),
            def(Tier::Fast, "parent-fast", None),
            def(Tier::Max, "parent-max", Some("high")),
        ]);
        let installation = with_dials(vec![
            def(Tier::Deep, "far", Some("max")),
            def(Tier::Standard, "middle", Some("medium")),
            def(Tier::Standard, "later", None),
        ]);
        let shipped = with_dials(vec![
            def(Tier::Bulk, "shipped", None),
            def(Tier::Deep, "shipped", None),
        ]);
        let levels = Levels {
            projects: vec![own, parent],
            installation,
            shipped,
        };
        let made = dials(&levels, &|model| {
            u64::try_from(model.as_str().len()).unwrap_or(0)
        });
        let got: Vec<(Tier, &str, Option<&str>, u64)> = made
            .iter()
            .map(|dial| {
                (
                    dial.tier,
                    dial.model.as_str(),
                    dial.effort.as_ref().map(DialSetting::as_str),
                    dial.cost,
                )
            })
            .collect();
        assert_eq!(
            got,
            vec![
                (Tier::Deep, "far", Some("max"), 3),
                (Tier::Standard, "middle", Some("medium"), 6),
                (Tier::Max, "near-max", None, 8),
                (Tier::Fast, "parent-fast", None, 11),
                (Tier::Bulk, "shipped", None, 7),
            ]
        );
    }

    #[test]
    fn the_models_of_a_policy_are_each_named_once_in_order() {
        let policy = kit_policy(
            &[
                (Tier::Deep, "opus-5.5"),
                (Tier::Max, "opus-5.5"),
                (Tier::Fast, "haiku-5.5"),
            ],
            at(FROM),
        );
        let models = models(&policy);
        let named: Vec<&str> = models.iter().map(DialSetting::as_str).collect();
        assert_eq!(named, vec!["haiku-5.5", "opus-5.5"]);
    }

    /// A policy over drawn dials, one of its harnesses, a tier, and a budget near the costs.
    fn budgeted() -> impl Strategy<Value = (Policy, HarnessName, Tier, u64)> {
        draw::pools().prop_flat_map(|pools| {
            let harnesses = pools.harnesses.clone();
            (
                draw::policy(&pools),
                proptest::sample::select(harnesses),
                draw::tier(),
                prop_oneof![0_u64..=110, Just(UNPRICED)],
            )
        })
    }

    /// A price table drawn by the generators of `hive-core`, with a model of one of its rows or any
    /// model, and any time.
    fn priced() -> impl Strategy<Value = (PriceTable, DialSetting, Timestamp)> {
        generate::any_price_table_fields()
            .prop_filter_map("a table", |fields| PriceTable::new(fields).ok())
            .prop_flat_map(|table| {
                let rows: Vec<DialSetting> =
                    table.tokens.iter().map(|row| row.model.clone()).collect();
                let model = if rows.is_empty() {
                    generate::dial().boxed()
                } else {
                    prop_oneof![proptest::sample::select(rows), generate::dial()].boxed()
                };
                (Just(table), model, generate::timestamp())
            })
    }

    proptest! {
        #![proptest_config(config())]

        /// A downgrade gives a tier of [`LOWER`] that costs less than the tier it lowers and no
        /// more than the budget, the dearest of them and the first of a tie; or none, where no such
        /// tier is.
        #[test]
        fn downgrade_gives_a_tier_cheaper_and_within_the_budget_or_none(
            (policy, harness, from, budget) in budgeted()
        ) {
            let cost = |tier: Tier| policy.dial(&harness, tier).map(|dial| dial.cost);
            let fits = |tier: Tier| {
                cost(from).zip(cost(tier)).is_some_and(|(ceiling, price)| price < ceiling && price <= budget)
            };
            let fitting: Vec<Tier> = LOWER.into_iter().filter(|tier| fits(*tier)).collect();
            match downgrade(&policy, &harness, from, budget) {
                Some(tier) => {
                    prop_assert!(tier != Tier::Max);
                    prop_assert!(fits(tier));
                    let price = cost(tier);
                    for other in &fitting {
                        prop_assert!(cost(*other) <= price);
                    }
                    let first = fitting.iter().find(|other| cost(**other) == price);
                    prop_assert_eq!(first, Some(&tier));
                }
                None => prop_assert!(fitting.is_empty()),
            }
            let again = policy.clone();
            let once = downgrade(&policy, &harness, from, budget);
            let twice = downgrade(&again, &harness, from, budget);
            prop_assert_eq!(once, twice);
        }

        /// A dial costs the price of its row, which is never [`UNPRICED`], or `UNPRICED` where no
        /// row prices it, and the same twice.
        #[test]
        fn cost_of_is_the_price_of_the_row_or_unpriced((prices, model, now) in priced()) {
            let once = cost_of(&prices, &model, now);
            let twice = cost_of(&prices, &model, now);
            prop_assert_eq!(once, twice);
            match prices.row(&model, TokenClass::Output {}, now, &[], 0) {
                Ok(Some(row)) => {
                    prop_assert_eq!(once, row.per_million.micros());
                    prop_assert!(once <= MAX_EXACT);
                }
                _ => prop_assert_eq!(once, UNPRICED),
            }
        }

        /// The dials of the same files are the same twice, and the first of each pair stands.
        #[test]
        fn dials_are_the_same_twice_and_each_pair_once((pools, policy, _) in draw::asked()) {
            let level = with_dials(policy
                .dials
                .iter()
                .map(|dial| DialDef {
                    harness: dial.harness.clone(),
                    tier: dial.tier,
                    model: dial.model.clone(),
                    effort: dial.effort.clone(),
                })
                .collect());
            let levels = Levels {
                projects: vec![level.clone()],
                installation: level,
                ..Levels::default()
            };
            let cost = |model: &DialSetting| u64::try_from(model.as_str().len()).unwrap_or(0);
            let once = dials(&levels, &cost);
            let twice = dials(&levels, &cost);
            prop_assert_eq!(&once, &twice);
            for harness in &pools.harnesses {
                for tier in draw::TIERS {
                    let pairs = once.iter().filter(|dial| &dial.harness == harness && dial.tier == tier);
                    prop_assert!(pairs.count() <= 1);
                    let stands = once.iter().find(|dial| &dial.harness == harness && dial.tier == tier);
                    let first = policy.dial(harness, tier);
                    prop_assert_eq!(stands.map(|dial| (&dial.model, &dial.effort)), first.map(|dial| (&dial.model, &dial.effort)));
                }
            }
        }
    }
}
