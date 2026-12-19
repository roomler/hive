//! What a group of requests consumed, summed exactly.
//!
//! The cost of one request is priced by `PriceTable::cost` of `hive-core`, exactly over its token
//! classes and its uses and rounded once to a whole micro-dollar. A sum adds those whole amounts
//! and rounds nothing. A request whose cost is unknown is counted apart, never as nothing.
//!
//! Each count and amount of one event is at most 2^53 - 1, and a sum over many events is this
//! block's own: it holds them in integers of 128 bits, which no sum of a store reaches the end
//! of, so that adding never fails inside a projection, and taking away what an earlier addition
//! gave is exact. A sum becomes the `Money`, `Count` and `TokenCounts` of `hive-core` where a
//! reading hands it on, and past what a JSON reader holds exactly that is `CostError::TooLarge`.
//!
//! This is a pure core of the nightly mutation lane (B23).

use std::collections::BTreeMap;

use hive_core::cost::{
    CacheLifetime, CacheWrite, CostError, Count, Money, TokenCountFields, TokenCounts,
};

/// The tokens of a group of requests, by class, a write to the cache by its lifetime.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Tokens {
    /// Fresh input.
    pub input: u128,
    /// Output, thinking included.
    pub output: u128,
    /// Read from the cache.
    pub cache_read: u128,
    /// Written to the cache, by the lifetime they were written with. A lifetime with nothing
    /// written is not in the map.
    pub cache_write: BTreeMap<CacheLifetime, u128>,
}

impl Tokens {
    /// The tokens of one request.
    pub fn of(tokens: &TokenCounts) -> Self {
        Self {
            input: tokens.input.get().into(),
            output: tokens.output.get().into(),
            cache_read: tokens.cache_read.get().into(),
            cache_write: tokens
                .cache_write
                .iter()
                .map(|write| (write.lifetime, u128::from(write.tokens.get())))
                .collect(),
        }
    }

    /// The prompt: the input of every class, fresh, read and written.
    pub fn prompt(&self) -> u128 {
        self.cache_write.values().fold(
            self.input.saturating_add(self.cache_read),
            |sum, written| sum.saturating_add(*written),
        )
    }

    /// Adds the tokens of another group.
    pub fn add(&mut self, other: &Self) {
        self.input = self.input.saturating_add(other.input);
        self.output = self.output.saturating_add(other.output);
        self.cache_read = self.cache_read.saturating_add(other.cache_read);
        for (lifetime, written) in &other.cache_write {
            if *written > 0 {
                let sum = self.cache_write.entry(*lifetime).or_default();
                *sum = sum.saturating_add(*written);
            }
        }
    }

    /// Takes away the tokens that an earlier [`Tokens::add`] of `other` gave.
    pub fn take(&mut self, other: &Self) {
        self.input = self.input.saturating_sub(other.input);
        self.output = self.output.saturating_sub(other.output);
        self.cache_read = self.cache_read.saturating_sub(other.cache_read);
        for (lifetime, written) in &other.cache_write {
            if let Some(sum) = self.cache_write.get_mut(lifetime) {
                *sum = sum.saturating_sub(*written);
                if *sum == 0 {
                    self.cache_write.remove(lifetime);
                }
            }
        }
    }

    /// The tokens as `hive-core` counts them, or [`CostError::TooLarge`] past what a count holds.
    pub fn counts(&self) -> Result<TokenCounts, CostError> {
        let cache_write = self
            .cache_write
            .iter()
            .map(|(lifetime, written)| {
                Ok(CacheWrite {
                    lifetime: *lifetime,
                    tokens: Count::new(narrow(*written)?)?,
                })
            })
            .collect::<Result<Vec<_>, CostError>>()?;
        TokenCounts::new(TokenCountFields {
            input: Count::new(narrow(self.input)?)?,
            output: Count::new(narrow(self.output)?)?,
            cache_read: Count::new(narrow(self.cache_read)?)?,
            cache_write,
        })
    }
}

/// A sum as a number of 64 bits, or [`CostError::TooLarge`] where it holds more.
fn narrow(sum: u128) -> Result<u64, CostError> {
    u64::try_from(sum).map_err(|_| CostError::TooLarge)
}

/// What a group of requests consumed: the amounts of the API's `CostAmounts`, summed exactly.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Amounts {
    /// The micro-dollars of the requests whose cost is known.
    pub money: u128,
    /// The requests whose cost is unknown, which `money` leaves out.
    pub unpriced: u64,
    /// The requests.
    pub requests: u64,
    /// Their tokens.
    pub tokens: Tokens,
    /// The requests that found the cache of their model in their session cold and wrote to it.
    pub cold_starts: u64,
    /// The micro-dollars of those of them whose cost is known.
    pub cold_money: u128,
    /// Those of them whose cost is unknown.
    pub cold_unpriced: u64,
}

impl Amounts {
    /// What one request consumed: its cost, or one request whose cost is unknown, its tokens, and
    /// a cold start where it found the cache cold.
    pub fn of<E>(cost: &Result<Money, E>, tokens: &TokenCounts, cold: bool) -> Self {
        let (money, unpriced) = match cost {
            Ok(money) => (u128::from(money.micros()), 0),
            Err(_) => (0, 1),
        };
        Self {
            money,
            unpriced,
            requests: 1,
            tokens: Tokens::of(tokens),
            cold_starts: u64::from(cold),
            cold_money: if cold { money } else { 0 },
            cold_unpriced: if cold { unpriced } else { 0 },
        }
    }

    /// Adds another group.
    pub fn add(&mut self, other: &Self) {
        self.money = self.money.saturating_add(other.money);
        self.unpriced = self.unpriced.saturating_add(other.unpriced);
        self.requests = self.requests.saturating_add(other.requests);
        self.tokens.add(&other.tokens);
        self.cold_starts = self.cold_starts.saturating_add(other.cold_starts);
        self.cold_money = self.cold_money.saturating_add(other.cold_money);
        self.cold_unpriced = self.cold_unpriced.saturating_add(other.cold_unpriced);
    }

    /// Takes away what an earlier [`Amounts::add`] of `other` gave.
    pub fn take(&mut self, other: &Self) {
        self.money = self.money.saturating_sub(other.money);
        self.unpriced = self.unpriced.saturating_sub(other.unpriced);
        self.requests = self.requests.saturating_sub(other.requests);
        self.tokens.take(&other.tokens);
        self.cold_starts = self.cold_starts.saturating_sub(other.cold_starts);
        self.cold_money = self.cold_money.saturating_sub(other.cold_money);
        self.cold_unpriced = self.cold_unpriced.saturating_sub(other.cold_unpriced);
    }

    /// The money, or [`CostError::TooLarge`] past `MAX_EXACT`.
    pub fn money(&self) -> Result<Money, CostError> {
        Money::from_micros(narrow(self.money)?)
    }

    /// The money of the cold starts, or [`CostError::TooLarge`].
    pub fn cold_money(&self) -> Result<Money, CostError> {
        Money::from_micros(narrow(self.cold_money)?)
    }

    /// A count of the sum, or [`CostError::TooLarge`].
    pub fn count(n: u64) -> Result<Count, CostError> {
        Count::new(n)
    }
}

/// Hive's price beside the harness's own figure of cost, over the requests that have both: a
/// cost that Hive knows and a figure that a source reported. Hive's number is the one shown; the
/// harness's stands beside it where the two differ by more than 2 % (the open point of the
/// ticket, taken as recommended).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Beside {
    /// The requests that have both.
    pub requests: u64,
    /// Hive's micro-dollars for them.
    pub hive: u128,
    /// The harness's micro-dollars for them.
    pub harness: u128,
}

impl Beside {
    /// The one request whose cost Hive knows and whose figure a source reported, or nothing where
    /// it lacks either.
    pub fn of<E>(cost: &Result<Money, E>, figure: Option<Money>) -> Self {
        match (cost, figure) {
            (Ok(hive), Some(harness)) => Self {
                requests: 1,
                hive: u128::from(hive.micros()),
                harness: u128::from(harness.micros()),
            },
            _ => Self::default(),
        }
    }

    /// Adds another group.
    pub fn add(&mut self, other: &Self) {
        self.requests = self.requests.saturating_add(other.requests);
        self.hive = self.hive.saturating_add(other.hive);
        self.harness = self.harness.saturating_add(other.harness);
    }

    /// Takes away what an earlier [`Beside::add`] of `other` gave.
    pub fn take(&mut self, other: &Self) {
        self.requests = self.requests.saturating_sub(other.requests);
        self.hive = self.hive.saturating_sub(other.hive);
        self.harness = self.harness.saturating_sub(other.harness);
    }

    /// Whether the harness's figure differs from Hive's by more than 2 % of Hive's: exactly, as
    /// `50 * |hive - harness| > hive`. A group without such a request differs in nothing.
    pub fn differs(&self) -> bool {
        self.hive.abs_diff(self.harness).saturating_mul(50) > self.hive
    }
}

#[cfg(test)]
mod tests {
    use hive_core::cost::{
        Billing, BillingFields, Condition, MAX_EXACT, PriceTable, PriceTableFields, TokenClass,
        TokenRow, UseCount,
    };
    use hive_core::id::ExternalId;
    use hive_core::placement::DialSetting;
    use hive_core::strategy::{config, token_counts};
    use hive_core::time::{Duration, Timestamp};
    use proptest::prelude::*;

    use super::*;

    fn money(micros: u64) -> Money {
        Money::from_micros(micros).expect("an amount")
    }

    fn lifetime(millis: u64) -> CacheLifetime {
        CacheLifetime::new(Duration::from_millis(millis).expect("a duration")).expect("a lifetime")
    }

    fn tokens(input: u64, output: u64, read: u64, writes: &[(u64, u64)]) -> TokenCounts {
        TokenCounts::new(TokenCountFields {
            input: Count::new(input).expect("a count"),
            output: Count::new(output).expect("a count"),
            cache_read: Count::new(read).expect("a count"),
            cache_write: writes
                .iter()
                .map(|(millis, written)| CacheWrite {
                    lifetime: lifetime(*millis),
                    tokens: Count::new(*written).expect("a count"),
                })
                .collect(),
        })
        .expect("a count of tokens")
    }

    fn text(word: &str) -> ExternalId {
        ExternalId::from_reported(word).expect("an id")
    }

    /// One request of the property: its cost, known or not, its tokens, whether it was cold, and
    /// the harness's figure of it.
    fn request()
    -> impl Strategy<Value = (Result<Money, CostError>, TokenCounts, bool, Option<Money>)> {
        let cost = prop_oneof![
            3 => (0..=MAX_EXACT).prop_map(|micros| Ok(money(micros))),
            1 => Just(Err(CostError::NoPrice(TokenClass::Output {}))),
        ];
        let figure = proptest::option::of((0..=MAX_EXACT).prop_map(money));
        (cost, token_counts(), any::<bool>(), figure)
    }

    proptest! {
        #![proptest_config(config())]

        /// Requests added one by one and then taken away in another order leave each sum as it
        /// was before them, and the sum of all is the sum of its two parts, cut anywhere.
        #[test]
        fn taking_away_what_was_added_leaves_what_was_there(
            requests in proptest::collection::vec(request(), 0..12),
            cut in any::<prop::sample::Index>(),
        ) {
            let amounts: Vec<(Amounts, Beside)> = requests
                .iter()
                .map(|(cost, tokens, cold, figure)| {
                    (Amounts::of(cost, tokens, *cold), Beside::of(cost, *figure))
                })
                .collect();
            let cut = cut.index(amounts.len() + 1);
            let sum = |part: &[(Amounts, Beside)]| {
                let mut sum = (Amounts::default(), Beside::default());
                for (amounts, beside) in part {
                    sum.0.add(amounts);
                    sum.1.add(beside);
                }
                sum
            };
            let (before, after) = amounts.split_at(cut);
            let mut whole = sum(&amounts);
            let mut parts = sum(before);
            let rest = sum(after);
            parts.0.add(&rest.0);
            parts.1.add(&rest.1);
            prop_assert_eq!(&parts, &whole, "the sum of the parts is the sum of the whole");
            for (amounts, beside) in after.iter().rev() {
                whole.0.take(amounts);
                whole.1.take(beside);
            }
            prop_assert_eq!(&whole, &sum(before), "taken away, the later requests leave the earlier");
            for (amounts, beside) in before {
                whole.0.take(amounts);
                whole.1.take(beside);
            }
            prop_assert_eq!(whole, (Amounts::default(), Beside::default()));
        }
    }

    /// A table that prices `model` without condition for every class, with a row for fast mode on
    /// input alone, and one for a long prompt on input alone, and a use row for searches.
    fn table(at: Timestamp) -> PriceTable {
        let model = DialSetting::from_reported("model-a").expect("a model");
        let row = |class: TokenClass, conditions: Vec<Condition>, above: Option<u64>| TokenRow {
            model: model.clone(),
            class,
            conditions,
            prompt_above: above,
            from: at,
            per_million: money(1_000_000),
        };
        let fast = Condition {
            name: text("speed"),
            setting: text("fast"),
        };
        PriceTable::new(PriceTableFields {
            as_of: at,
            neutral: Vec::new(),
            tokens: vec![
                row(TokenClass::Input {}, Vec::new(), None),
                row(TokenClass::Output {}, Vec::new(), None),
                row(TokenClass::Input {}, vec![fast], None),
                row(TokenClass::Input {}, Vec::new(), Some(100)),
            ],
            uses: Vec::new(),
        })
        .expect("a table")
    }

    #[test]
    fn a_request_of_unknown_cost_is_counted_apart_and_adds_no_money() {
        let at = Timestamp::MIN;
        let prices = table(at);
        let model = DialSetting::from_reported("model-a").expect("a model");
        let other = DialSetting::from_reported("model-b").expect("a model");
        let plain = tokens(10, 20, 0, &[]);
        let long = tokens(200, 0, 0, &[]);
        let billing = |conditions: Vec<Condition>, uses: Vec<UseCount>| {
            Billing::new(BillingFields { conditions, uses }).expect("a billing")
        };
        let fast = Condition {
            name: text("speed"),
            setting: text("fast"),
        };
        let geo = Condition {
            name: text("inference_geo"),
            setting: text("us"),
        };
        let search = UseCount {
            unit: text("web_search_requests"),
            count: Count::new(2).expect("a count"),
        };
        let unknown = [
            (
                prices.cost(&other, at, &plain, &Billing::NONE),
                CostError::NoPrice(TokenClass::Input {}),
            ),
            (
                prices.cost(&model, at, &plain, &billing(vec![geo.clone()], Vec::new())),
                CostError::UnknownCondition(geo),
            ),
            (
                prices.cost(&model, at, &plain, &billing(Vec::new(), vec![search])),
                CostError::NoUsePrice(text("web_search_requests")),
            ),
            (
                prices.cost(&model, at, &long, &billing(vec![fast], Vec::new())),
                CostError::TwoPrices,
            ),
        ];
        let priced = prices.cost(&model, at, &plain, &Billing::NONE);
        // 10 input and 20 output tokens at a dollar a million: 30 micro-dollars.
        assert_eq!(priced, Ok(money(30)));
        for (cost, why) in unknown {
            assert_eq!(cost, Err(why.clone()), "the table cannot price it: {why:?}");
            let one = Amounts::of(&cost, &plain, true);
            assert_eq!(
                (one.money, one.unpriced, one.requests),
                (0, 1, 1),
                "a request whose cost is unknown adds no money and counts apart: {why:?}"
            );
            assert_eq!(
                (one.cold_starts, one.cold_money, one.cold_unpriced),
                (1, 0, 1),
                "a cold start whose cost is unknown is counted apart too: {why:?}"
            );
            let mut sum = Amounts::of(&priced, &plain, false);
            sum.add(&one);
            assert_eq!(
                sum.money(),
                Ok(money(30)),
                "the sum is the known cost alone"
            );
            assert_eq!((sum.unpriced, sum.requests), (1, 2));
            assert_eq!(sum.tokens, {
                let mut both = Tokens::of(&plain);
                both.add(&Tokens::of(&plain));
                both
            });
            assert_eq!(sum.cold_money(), Ok(Money::ZERO));
            assert_eq!(
                Beside::of(&cost, Some(money(5))),
                Beside::default(),
                "a request whose cost Hive does not know stands beside no figure"
            );
        }
        // A cost of nothing is a known cost, and no request whose cost is unknown.
        let nothing = Amounts::of(&Ok::<_, CostError>(Money::ZERO), &plain, false);
        assert_eq!((nothing.money, nothing.unpriced), (0, 0));
    }

    #[test]
    fn a_sum_past_what_a_json_reader_holds_is_too_large_where_it_is_handed_on() {
        let most = u128::from(MAX_EXACT);
        let mut amounts = Amounts {
            money: most,
            cold_money: most,
            ..Amounts::default()
        };
        assert_eq!(amounts.money(), Ok(money(MAX_EXACT)));
        assert_eq!(amounts.cold_money(), Ok(money(MAX_EXACT)));
        // One micro-dollar more, 2^53, is past what a JSON reader holds exactly.
        amounts.add(&Amounts {
            money: 1,
            cold_money: 1,
            ..Amounts::default()
        });
        assert_eq!(amounts.money(), Err(CostError::TooLarge));
        assert_eq!(amounts.cold_money(), Err(CostError::TooLarge));
        amounts.money = u128::MAX;
        assert_eq!(amounts.money(), Err(CostError::TooLarge));
        assert_eq!(Amounts::count(MAX_EXACT).map(Count::get), Ok(MAX_EXACT));
        assert_eq!(Amounts::count(MAX_EXACT + 1), Err(CostError::TooLarge));
        let hour = lifetime(3_600_000);
        let mut many = Tokens::of(&tokens(
            MAX_EXACT,
            MAX_EXACT,
            MAX_EXACT,
            &[(3_600_000, MAX_EXACT)],
        ));
        assert_eq!(
            many.counts(),
            Ok(tokens(
                MAX_EXACT,
                MAX_EXACT,
                MAX_EXACT,
                &[(3_600_000, MAX_EXACT)]
            ))
        );
        for past in [
            Tokens {
                input: most + 1,
                ..many.clone()
            },
            Tokens {
                output: most + 1,
                ..many.clone()
            },
            Tokens {
                cache_read: most + 1,
                ..many.clone()
            },
            Tokens {
                cache_write: [(hour, most + 1)].into(),
                ..many.clone()
            },
            Tokens {
                input: u128::MAX,
                ..many.clone()
            },
        ] {
            assert_eq!(past.counts(), Err(CostError::TooLarge), "{past:?}");
        }
        // The prompt is summed whole, however large.
        many.input = u128::MAX;
        assert_eq!(many.prompt(), u128::MAX);
    }

    #[test]
    fn the_harness_figure_differs_past_two_percent_and_not_at_it() {
        let beside = |hive: u128, harness: u128| Beside {
            requests: 1,
            hive,
            harness,
        };
        // Two per cent of a dollar is twenty thousand micro-dollars, either way.
        assert!(!beside(1_000_000, 1_020_000).differs());
        assert!(beside(1_000_000, 1_020_001).differs());
        assert!(!beside(1_000_000, 980_000).differs());
        assert!(beside(1_000_000, 979_999).differs());
        assert!(!beside(1_000_000, 1_000_000).differs());
        // A group of none differs in nothing, and a figure beside a price of nothing differs.
        assert!(!Beside::default().differs());
        assert!(beside(0, 1).differs());
        // The figure stands beside the price of a request that has both.
        let figure = Beside::of(
            &Ok::<_, CostError>(money(1_000_000)),
            Some(money(1_020_001)),
        );
        assert_eq!(figure, beside(1_000_000, 1_020_001));
        assert_eq!(
            Beside::of(&Ok::<_, CostError>(money(1)), None),
            Beside::default()
        );
    }

    #[test]
    fn the_tokens_of_a_request_are_its_classes_and_its_prompt_every_input() {
        let five = 300_000;
        let hour = 3_600_000;
        let one = Tokens::of(&tokens(12, 3400, 171_000, &[(five, 2200), (hour, 1)]));
        assert_eq!((one.input, one.output, one.cache_read), (12, 3400, 171_000));
        assert_eq!(
            one.cache_write,
            [(lifetime(five), 2200), (lifetime(hour), 1)].into()
        );
        assert_eq!(one.prompt(), 173_213);
        let mut two = one.clone();
        two.add(&Tokens::of(&tokens(0, 0, 0, &[(five, 1)])));
        assert_eq!(two.cache_write[&lifetime(five)], 2201);
        two.take(&one);
        assert_eq!(two, Tokens::of(&tokens(0, 0, 0, &[(five, 1)])));
        two.take(&Tokens::of(&tokens(0, 0, 0, &[(five, 1)])));
        assert_eq!(
            two,
            Tokens::default(),
            "a lifetime with nothing left leaves the map"
        );
    }

    /// A group with a lifetime of the cache that it wrote nothing with adds no entry for it, so
    /// that a sum holds no lifetime with nothing written, as its doc says.
    #[test]
    fn a_group_with_a_zero_cache_write_adds_no_lifetime() {
        let five = 300_000;
        let zero = Tokens {
            input: 7,
            cache_write: [(lifetime(five), 0)].into(),
            ..Tokens::default()
        };
        let mut sum = Tokens::default();
        sum.add(&zero);
        assert_eq!(
            sum,
            Tokens {
                input: 7,
                ..Tokens::default()
            },
            "a lifetime with nothing written stays out of the sum: Tokens::add in crates/hive-store/src/projections/cost/amounts.rs"
        );
    }
}
