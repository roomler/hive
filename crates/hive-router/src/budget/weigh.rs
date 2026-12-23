//! What a budget takes work to cost whose model has no price of its own.
//!
//! A new model comes before its price: a harness that is updated starts it, and the price table names
//! it days later. Work that cost nothing until then would pass every cap, and work that is refused
//! until then would stop with every update. So for the comparison with a cap, and for nothing else:
//!
//! - **a model costs** what its own row says. Where it has none it costs what the dearest model of its
//!   family does ([`price_of`]). A short name, such as `opus`, says a family and no model, so it costs
//!   the dearest of it. Where nobody knows the family, or no model of it has a price, nobody knows a
//!   price, and the enforcement starts no worker on such a model;
//! - **a request that was made** is weighed by its tokens ([`Rates`]), each class of token at its own
//!   price, by the prices of the one model that a start is weighed by, and where nobody knows the family
//!   by those of the dearest of the whole table. Its tokens never weigh nothing while the table has a price
//!   at all.
//!
//! **Whose price is taken** is said in one place, [`taken`], and whoever shows an estimate names that
//! model. The dearest is the one with the dearest output, and it is sought among the models of the family
//! that its harness starts today ([`Families::current`]), and only where none of them has a price among
//! all of them. A price table keeps the models of the past for the requests of the past, and an old one
//! may cost several times what the one of today does, so it would stop work for no reason.
//!
//! Each price is the one in force at the time of the decision, with no condition and for the shortest
//! prompt. So a price that comes later takes the place of the estimate also for the requests that were
//! counted before. **What is weighed too low** until its own row is there: a model that is dearer than the
//! dearest of its family, a request in a faster mode that costs more, and one with a long prompt where the
//! price goes by the length.
//!
//! **Where some requests of a model have a price and others have none**, the caller has the tokens of all
//! of them in one sum, and the money of the ones with a price ([`Rates::estimate`]). What that money leaves
//! of the weight is what the others weigh, as long as no request cost more than these prices say.
//!
//! An estimate is no cost. It is said beside the money that is known and as what it is
//! ([`super::Spent::estimate`]), and no view and no event adds the two.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::cost::{Count, MAX_EXACT, Money, PriceTable, TokenClass, TokenCounts, TokenRow};
use hive_core::placement::DialSetting;
use hive_core::time::Timestamp;

use super::Spent;
use crate::tiers::{UNPRICED, cost_of};

/// What the adapter of a harness says of the families of its models.
#[derive(Clone, Copy)]
pub struct Families<'a> {
    /// The family of a model, by the short name that its harness has for it, or `None` where nobody
    /// knows one.
    pub of: &'a dyn Fn(&DialSetting) -> Option<&'static str>,
    /// Whether the harness starts the model today where a call names its family.
    pub current: &'a dyn Fn(&DialSetting) -> bool,
}

/// The model whose price is taken for another, or for itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Taken<'a> {
    /// That model, as the price table names it.
    pub model: &'a DialSetting,
    /// What it costs, as [`cost_of`] says it.
    pub price: u64,
}

/// Whose price a model takes at a time (the module doc): its own, or the one of the dearest of its
/// family. `None` where nobody knows either.
pub fn taken<'a>(
    prices: &'a PriceTable,
    families: Families<'_>,
    model: &DialSetting,
    at: Timestamp,
) -> Option<Taken<'a>> {
    let family = (families.of)(model);
    let all = priced(prices, at);
    // A short name says a family and no model.
    let named = family == Some(model.as_str());
    let own = all.iter().find(|one| one.model == model && !named);
    let of_family = all
        .iter()
        .filter(|one| family.is_some() && (families.of)(one.model) == family);
    let current = of_family
        .clone()
        .filter(|one| (families.current)(one.model));
    own.or_else(|| dearest(current))
        .or_else(|| dearest(of_family))
        .copied()
}

/// The dearest of some models, and of two that cost the same the one whose name comes last.
fn dearest<'a, 'b>(of: impl Iterator<Item = &'b Taken<'a>>) -> Option<&'b Taken<'a>>
where
    'a: 'b,
{
    of.max_by_key(|one| one.price)
}

/// What a budget takes a model to cost at a time, as [`cost_of`] says it, or [`UNPRICED`] where nobody
/// knows a price for it ([`taken`]).
pub fn price_of(
    prices: &PriceTable,
    families: Families<'_>,
    model: &DialSetting,
    at: Timestamp,
) -> u64 {
    taken(prices, families, model, at).map_or(UNPRICED, |taken| taken.price)
}

/// The models that have a price at a time, each once and by their names.
fn priced(prices: &PriceTable, at: Timestamp) -> Vec<Taken<'_>> {
    let rows = prices.tokens.iter();
    let named: BTreeMap<&str, &DialSetting> =
        rows.map(|row| (row.model.as_str(), &row.model)).collect();
    named
        .into_values()
        .map(|model| Taken {
            model,
            price: cost_of(prices, model, at),
        })
        .filter(|one| one.price < UNPRICED)
        .collect()
}

/// What each class of token is taken to cost of the requests of one model that have no price, in
/// micro-dollars for a million.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Rates {
    by: Option<DialSetting>,
    rates: Vec<(TokenClass, u64)>,
    /// Whether a request of the model that has a price may have cost more than these rates say.
    is_dearer: bool,
}

impl Rates {
    /// The rates of a model at a time, or of requests that name none.
    pub fn of(
        prices: &PriceTable,
        families: Families<'_>,
        model: Option<&DialSetting>,
        at: Timestamp,
    ) -> Self {
        let all = priced(prices, at);
        let taken = model.and_then(|model| taken(prices, families, model, at));
        let by = taken.or_else(|| dearest(all.iter()).copied());
        let by = by.map(|taken| taken.model);
        let classes: BTreeSet<TokenClass> = prices.tokens.iter().map(|row| row.class).collect();
        let rate = |class: TokenClass| {
            let price = |one: &DialSetting| {
                let row = prices.row(one, class, at, &[], 0).ok().flatten();
                row.map(|row| row.per_million.micros())
            };
            by.and_then(price)
                .or_else(|| all.iter().filter_map(|one| price(one.model)).max())
                .map(|rate| (class, rate))
        };
        let mut rates = Self {
            by: by.filter(|by| Some(*by) != model).cloned(),
            rates: classes.into_iter().filter_map(rate).collect(),
            is_dearer: false,
        };
        // A row for a condition, for a longer prompt, or of an earlier day.
        let is_of_it = |row: &TokenRow| {
            let one = Some(&row.model);
            row.from <= at && (one == model || one == by)
        };
        let costs_more = |row: &TokenRow| row.per_million.micros() > rates.rate(row.class);
        let is_dearer = prices
            .tokens
            .iter()
            .any(|row| is_of_it(row) && costs_more(row));
        rates.is_dearer = is_dearer;
        rates
    }

    /// The model whose prices these are, or `None` where they are the model's own or no model has any.
    pub fn by(&self) -> Option<&DialSetting> {
        self.by.as_ref()
    }

    /// What tokens weigh. A class that the table never names, such as a write to the cache with a
    /// lifetime that is new, weighs what the dearest of its kind does here, else what the dearest of all does.
    pub fn weigh(&self, tokens: &TokenCounts) -> Money {
        let sum = tokens.by_class().fold(0_u128, |sum, (class, count)| {
            let part = u128::from(count).saturating_mul(u128::from(self.rate(class)));
            sum.saturating_add(part)
        });
        Money::from_millionths(sum).unwrap_or_else(|_| most())
    }

    fn rate(&self, class: TokenClass) -> u64 {
        let dearest = |counts: &dyn Fn(TokenClass) -> bool| {
            let of = self.rates.iter().filter(|(one, _)| counts(*one));
            of.map(|(_, rate)| *rate).max()
        };
        let writes = |one: TokenClass| matches!(one, TokenClass::CacheWrite { .. });
        dearest(&|one| one == class)
            .or_else(|| dearest(&|one| writes(one) && writes(class)))
            .or_else(|| dearest(&|_| true))
            .unwrap_or(0)
    }

    /// The estimate of the requests of unknown cost among `requests` of one model that consumed `tokens`
    /// together, of which `known` says the money of the others and how many have no price. It is what
    /// all of the tokens weigh less that money.
    ///
    /// Where the model has a price that is higher than these rates, as for a faster mode, the others may
    /// have cost more than they weigh, and that would be taken off these. So it is no less there than the
    /// share of these requests by their number. Elsewhere that share would only weigh small requests as
    /// large ones.
    ///
    /// One more request of unknown cost never makes it smaller, so none opens a budget that is reached. One
    /// more of known cost may make the share smaller by more than it cost, and a paid use of the others,
    /// such as a search, is taken off these as well. The sums hold the tokens of both together.
    pub fn estimate(&self, tokens: &TokenCounts, requests: Count, known: &Spent) -> Money {
        if known.is_whole() {
            return Money::ZERO;
        }
        let all = self.weigh(tokens).micros();
        let left = all.saturating_sub(known.money.micros());
        let part = u128::from(known.unpriced.get().min(requests.get()));
        let share = u128::from(all) * part / u128::from(requests.get().max(1));
        let share = u64::try_from(share).unwrap_or(MAX_EXACT);
        let estimate = if self.is_dearer {
            left.max(share)
        } else {
            left
        };
        Money::from_micros(estimate).unwrap_or_else(|_| most())
    }
}

/// The largest amount.
fn most() -> Money {
    Money::from_micros(MAX_EXACT).unwrap_or(Money::ZERO)
}

#[cfg(test)]
mod tests {
    use hive_core::cost::{
        CacheLifetime, CacheWrite, Condition, PriceTableFields, TokenCountFields,
    };

    use hive_core::id::ExternalId;
    use hive_core::strategy::config;
    use hive_core::time::Duration;
    use proptest::option;
    use proptest::prelude::*;
    use proptest::sample::select;

    use super::*;

    /// Where the rules are stated.
    const RULES: &str = "the module doc of crates/hive-router/src/budget/weigh.rs";

    fn at(millis: i64) -> Timestamp {
        Timestamp::from_unix_millis(1_797_895_800_000 + millis)
            .unwrap_or_else(|error| panic!("{error}"))
    }

    fn model(text: &str) -> DialSetting {
        DialSetting::try_from(text.to_owned()).unwrap_or_else(|error| panic!("{text}: {error:?}"))
    }

    fn external(text: &str) -> ExternalId {
        ExternalId::try_from(text.to_owned()).unwrap_or_else(|error| panic!("{text}: {error:?}"))
    }

    fn micros(amount: u64) -> Money {
        Money::from_micros(amount).unwrap_or_else(|error| panic!("{amount}: {error:?}"))
    }

    fn count<const LEAST: u64>(n: u64) -> Count<LEAST> {
        Count::new(n).unwrap_or_else(|error| panic!("{n}: {error:?}"))
    }

    fn write(millis: u64) -> TokenClass {
        TokenClass::CacheWrite {
            lifetime: lifetime(millis),
        }
    }

    fn lifetime(millis: u64) -> CacheLifetime {
        let duration = Duration::from_millis(millis).unwrap_or_else(|error| panic!("{error:?}"));
        CacheLifetime::new(duration).unwrap_or_else(|error| panic!("{millis}: {error:?}"))
    }

    /// The families that an adapter would say: the first part of a name, of the two that it knows.
    fn family(model: &DialSetting) -> Option<&'static str> {
        let of = |name: &&str| model.as_str().split('-').next() == Some(*name);
        ["large", "small"].into_iter().find(of)
    }

    /// Every model is one that the harness starts today, but the ones of the past.
    const FAMILIES: Families<'static> = Families {
        of: &family,
        current: &|model| !model.as_str().ends_with("-old"),
    };

    const INPUT: TokenClass = TokenClass::Input {};
    const OUTPUT: TokenClass = TokenClass::Output {};

    fn row(name: &str, class: TokenClass, from: i64, amount: u64) -> TokenRow {
        TokenRow {
            model: model(name),
            class,
            conditions: Vec::new(),
            prompt_above: None,
            from: at(from),
            per_million: micros(amount),
        }
    }

    /// Two models of the family `large`, one of `small`, and a dearer one of a family that nobody
    /// knows. The older `large` has the dearer output and the newer the dearer input.
    fn rows() -> Vec<TokenRow> {
        vec![
            row("large-1", INPUT, 0, 3_000_000),
            row("large-1", OUTPUT, 0, 15_000_000),
            row("large-2", INPUT, 0, 5_000_000),
            row("large-2", OUTPUT, 0, 9_000_000),
            row("small-1", INPUT, 0, 1_000_000),
            row("small-1", OUTPUT, 0, 2_000_000),
            row("small-1", write(300_000), 0, 1_250_000),
            row("small-1", write(3_600_000), 0, 2_500_000),
            row("other", INPUT, 0, 7_000_000),
            row("other", OUTPUT, 0, 40_000_000),
        ]
    }

    /// The same row for a request in fast mode.
    fn fast(row: TokenRow) -> TokenRow {
        let speed = Condition {
            name: external("speed"),
            setting: external("fast"),
        };
        TokenRow {
            conditions: vec![speed],
            ..row
        }
    }

    fn table(tokens: Vec<TokenRow>) -> PriceTable {
        PriceTable::new(PriceTableFields {
            as_of: at(0),
            neutral: Vec::new(),
            tokens,
            uses: Vec::new(),
        })
        .unwrap_or_else(|error| panic!("{error}"))
    }

    fn tokens(input: u64, output: u64, writes: &[(u64, u64)]) -> TokenCounts {
        TokenCounts::new(TokenCountFields {
            input: count(input),
            output: count(output),
            cache_read: Count::ZERO,
            cache_write: writes
                .iter()
                .map(|(millis, tokens)| CacheWrite {
                    lifetime: lifetime(*millis),
                    tokens: count(*tokens),
                })
                .collect(),
        })
        .unwrap_or_else(|error| panic!("{error}"))
    }

    #[test]
    fn a_model_with_no_row_costs_what_the_dearest_of_its_family_does() {
        let prices = table(rows());
        let of = |name: &str| price_of(&prices, FAMILIES, &model(name), at(1));
        for (name, wanted) in [
            // Its own row, though another of the family is dearer.
            ("large-2", 9_000_000),
            ("small-1", 2_000_000),
            ("other", 40_000_000),
            // A new one of the family, and the short name of it.
            ("large-3", 15_000_000),
            ("large", 15_000_000),
            ("small-9", 2_000_000),
            ("another", UNPRICED),
        ] {
            assert_eq!(of(name), wanted, "{name}: {RULES}");
        }
        let before = price_of(&prices, FAMILIES, &model("large-3"), at(-1));
        assert_eq!(before, UNPRICED, "no row is in force yet");
        // A row for the short name is one of the family and hides no dearer one, and a condition is none
        // that the work is known to meet.
        let mut more = rows();
        more.push(row("large", OUTPUT, 0, 4_000_000));
        more.push(fast(row("large-1", OUTPUT, 0, 90_000_000)));
        let prices = table(more);
        let named = price_of(&prices, FAMILIES, &model("large"), at(1));
        assert_eq!(named, 15_000_000, "{RULES}");
    }

    #[test]
    fn a_request_with_no_price_is_weighed_by_class_and_never_at_nothing() {
        let prices = table(rows());
        let weigh = |name: Option<&str>, tokens: &TokenCounts| {
            let model = name.map(model);
            Rates::of(&prices, FAMILIES, model.as_ref(), at(1)).weigh(tokens)
        };
        let some = tokens(1_000_000, 100_000, &[]);
        for (name, wanted) in [
            (Some("large-2"), 5_900_000),
            // The dearest of the family is the one with the dearest output, and its input counts.
            (Some("large-3"), 4_500_000),
            (Some("large"), 4_500_000),
            (Some("small-2"), 1_200_000),
            // A family that nobody knows, and a request that names no model: the dearest of the table.
            (Some("another"), 11_000_000),
            (None, 11_000_000),
        ] {
            assert_eq!(weigh(name, &some), micros(wanted), "{name:?}: {RULES}");
        }
        // A class that the family has no price for is weighed as the table has it, one of a lifetime
        // that the table does not know as the dearest write, and one of a kind that it does not know as
        // the dearest of all.
        let writes = tokens(0, 0, &[(300_000, 1_000_000)]);
        assert_eq!(weigh(Some("large-3"), &writes), micros(1_250_000));
        let new = tokens(0, 0, &[(600_000, 1_000_000)]);
        assert_eq!(weigh(Some("large-3"), &new), micros(2_500_000));
        let mut read = TokenCountFields::clone(&some);
        (read.input, read.output, read.cache_read) = (Count::ZERO, Count::ZERO, count(1_000_000));
        let read = TokenCounts::new(read).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(weigh(Some("small-1"), &read), micros(2_500_000));
        assert_eq!(weigh(Some("large-3"), &TokenCounts::ZERO), Money::ZERO);
        assert_eq!(
            Rates::default().weigh(&some),
            Money::ZERO,
            "no price at all"
        );
        let most = tokens(MAX_EXACT, MAX_EXACT, &[]);
        assert_eq!(weigh(None, &most), most_of_all(), "it never overflows");
    }

    fn most_of_all() -> Money {
        micros(MAX_EXACT)
    }

    #[test]
    fn a_model_of_the_past_makes_a_family_no_dearer_while_a_current_one_has_a_price() {
        let mut more = rows();
        for (name, class, amount) in [
            ("large-old", INPUT, 30_000_000),
            ("large-old", OUTPUT, 75_000_000),
            ("small-old", write(60_000), 9_000_000),
        ] {
            more.push(row(name, class, 0, amount));
        }
        let of = |rows: Vec<TokenRow>, tokens: &TokenCounts| {
            let prices = table(rows);
            let large = model("large-3");
            let weighed = Rates::of(&prices, FAMILIES, Some(&large), at(1)).weigh(tokens);
            (price_of(&prices, FAMILIES, &large, at(1)), weighed.micros())
        };
        let some = tokens(1_000_000, 100_000, &[]);
        assert_eq!(of(more.clone(), &some), (15_000_000, 4_500_000), "{RULES}");
        // Where no current one has a price, the old one is what the family has.
        more.retain(|row| !["large-1", "large-2"].contains(&row.model.as_str()));
        assert_eq!(of(more, &some), (75_000_000, 37_500_000), "{RULES}");
    }

    #[test]
    fn the_model_whose_price_is_taken_is_named_the_same_for_a_start_and_for_requests() {
        let mut more = rows();
        // Of two that cost the same it is the one whose name comes last.
        more.push(row("small-2", OUTPUT, 0, 2_000_000));
        let prices = table(more);
        for (name, start, requests) in [
            ("large-2", Some("large-2"), None),
            ("large-3", Some("large-1"), Some("large-1")),
            ("large", Some("large-1"), Some("large-1")),
            ("small-9", Some("small-2"), Some("small-2")),
            ("another", None, Some("other")),
        ] {
            let of = model(name);
            let started = taken(&prices, FAMILIES, &of, at(1));
            assert_eq!(
                started.map(|taken| taken.model.as_str()),
                start,
                "{name}: {RULES}"
            );
            let rates = Rates::of(&prices, FAMILIES, Some(&of), at(1));
            assert_eq!(
                rates.by().map(DialSetting::as_str),
                requests,
                "{name}: {RULES}"
            );
        }
        let nameless = Rates::of(&prices, FAMILIES, None, at(1));
        assert_eq!(nameless.by().map(DialSetting::as_str), Some("other"));
        assert_eq!(Rates::default().by(), None);
    }

    #[test]
    fn a_price_that_comes_later_takes_the_place_of_the_estimate() {
        let some = tokens(1_000_000, 100_000, &[]);
        let new = model("large-3");
        let mut later = rows();
        later.push(row("large-3", INPUT, 10, 2_000_000));
        later.push(row("large-3", OUTPUT, 10, 8_000_000));
        let prices = table(later);
        let weigh = |millis: i64| Rates::of(&prices, FAMILIES, Some(&new), at(millis)).weigh(&some);
        assert_eq!(weigh(9), micros(4_500_000));
        assert_eq!(weigh(10), micros(2_800_000), "{RULES}");
    }

    /// Requests of known cost that cost so much, beside so many of unknown cost.
    fn known(money: u64, unpriced: u64) -> Spent {
        Spent {
            money: micros(money),
            unpriced: count(unpriced),
            estimate: Money::ZERO,
        }
    }

    #[test]
    fn the_estimate_is_what_the_requests_with_a_price_leave_of_the_weight() {
        let prices = table(rows());
        let some = tokens(1_000_000, 100_000, &[]);
        for name in ["large-1", "large-3"] {
            let rates = Rates::of(&prices, FAMILIES, Some(&model(name)), at(1));
            let of = |money: u64, unpriced: u64| {
                let estimate = rates.estimate(&some, count(10), &known(money, unpriced));
                estimate.micros()
            };
            for (money, unpriced, wanted) in [
                (0, 10, 4_500_000),
                // One small request of ten is weighed as what it is, and no more.
                (4_499_000, 1, 1_000),
                (4_000_000, 9, 500_000),
                // Each has a price, so nothing is estimated, whatever the tokens weigh.
                (2_000_000, 0, 0),
                // The requests with a price are the weight, so the others have no tokens that are known.
                (4_500_000, 2, 0),
            ] {
                let case = format!("{name}: {money}, {unpriced}");
                assert_eq!(of(money, unpriced), wanted, "{case}: {RULES}");
            }
        }
    }

    /// Ten equal requests, some of them in a mode that costs more, or with a longer prompt, or of a day when
    /// the model cost more.
    #[test]
    fn requests_that_cost_more_than_they_weigh_leave_the_others_their_share() {
        let output = |amount: u64| row("large-1", OUTPUT, 1, amount);
        let long = TokenRow {
            prompt_above: Some(200_000),
            ..output(30_000_000)
        };
        let of_before = row("large-1", OUTPUT, -1, 30_000_000);
        let some = tokens(0, 10_000_000, &[]);
        for (case, dearer) in [
            ("a mode", fast(output(30_000_000))),
            ("a length", long),
            ("a day", of_before),
        ] {
            let mut more = rows();
            more.push(dearer);
            let prices = table(more);
            // A new model takes the prices of that one, and its own requests in that mode have none.
            for name in ["large-1", "large-3"] {
                let rates = Rates::of(&prices, FAMILIES, Some(&model(name)), at(1));
                let of = |money: u64, unpriced: u64| {
                    let estimate = rates.estimate(&some, count(10), &known(money, unpriced));
                    estimate.micros()
                };
                for (money, unpriced, wanted) in [
                    // Four at twice the price: the six others weigh 90 dollars, and not 30.
                    (120_000_000, 6, 90_000_000),
                    (149_999_999, 5, 75_000_000),
                    (150_000_000, 5, 75_000_000),
                    (900_000_000, 1, 15_000_000),
                    // What is left is more than the share where the others were the small ones.
                    (1_000_000, 5, 149_000_000),
                    (150_000_000, 0, 0),
                ] {
                    let case = format!("{case}, {name}: {money}, {unpriced}");
                    assert_eq!(of(money, unpriced), wanted, "{case}: {RULES}");
                }
            }
        }
        // A price that is dearer only later, or that is another model's, changes nothing.
        let mut more = rows();
        more.push(row("large-1", OUTPUT, 2, 30_000_000));
        more.push(fast(row("large-2", OUTPUT, 0, 90_000_000)));
        let rates = Rates::of(&table(more), FAMILIES, Some(&model("large-1")), at(1));
        let estimate = rates.estimate(&some, count(10), &known(149_000_000, 5));
        assert_eq!(estimate, micros(1_000_000), "{RULES}");
    }

    proptest! {
        #![proptest_config(config())]

        /// A budget that is reached is not opened by more work: one more request of unknown cost never makes
        /// what a cap is compared with smaller, whatever the others cost.
        #[test]
        fn one_more_request_of_unknown_cost_never_makes_the_estimate_smaller(
            (name, is_fast) in (select(vec!["large-1", "large-3", "small-1", "another"]), any::<bool>()),
            (input, output) in (0..5_000_000_u64, 0..500_000_u64),
            (more_input, more_output) in (0..50_000_u64, 0..5_000_u64),
            (priced, unpriced) in (0..40_u64, 0..40_u64),
            money in prop_oneof![Just(0), 0..100_000_000_u64],
            near in option::of(-2..=2_i64),
        ) {
            let mut all = rows();
            if is_fast {
                all.extend(["large-1", "small-1", "other"].map(|name| {
                    fast(row(name, OUTPUT, 0, 90_000_000))
                }));
            }
            let rates = Rates::of(&table(all), FAMILIES, Some(&model(name)), at(1));
            let before = tokens(input, output, &[]);
            // Also where the money is all but what the tokens weigh.
            let weight = rates.weigh(&before).micros();
            let money = near.map_or(money, |near| weight.saturating_add_signed(near));
            let after = tokens(input + more_input, output + more_output, &[]);
            let of = |tokens: &TokenCounts, unpriced: u64| {
                rates.estimate(tokens, count(priced + unpriced), &known(money, unpriced))
            };
            let (before, after) = (of(&before, unpriced), of(&after, unpriced + 1));
            prop_assert!(after >= before, "{:?} after {:?}: {}", after, before, RULES);
        }
    }
}
