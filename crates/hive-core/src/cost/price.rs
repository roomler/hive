//! The dated price table.

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::billing::names_once;
use super::{Billing, Condition, CostError, MAX_EXACT, Money, TokenClass, TokenCounts};
use crate::check::checked_by;
use crate::id::ExternalId;
use crate::placement::DialSetting;
use crate::time::Timestamp;

checked_by! {
    /// List prices, each row holding from its date (`docs/concepts/cost.md`, Prices).
    ///
    /// A row for tokens holds for a model, a class of tokens, a set of conditions and, where the
    /// price changes with the length of the prompt, the number of prompt tokens above which it
    /// holds. A row for a use that is no token holds for a unit. A price is a whole number of
    /// micro-dollars per million tokens or per million uses. A row stands until a later row of the
    /// same key, where the key is all of a row but its date and its price.
    ///
    /// A row matches the model as the harness wrote it, exactly. So the table lists every
    /// spelling it prices, a dated id beside the plain one.
    ///
    /// The table multiplies nothing. Where the vendor multiplies a price, by a factor for the
    /// region where the inference ran or a discount for batch, whoever makes the table writes the
    /// product out as a row of its own. A combination that the table has no row for is unknown, and
    /// is never guessed. The conditions that change no price, such as a standard speed, are listed
    /// once, each name with its setting, in `neutral`.
    ///
    /// A table has no two rows of one key from one time. Hive ships one, and the person can lay
    /// another over it with [`PriceTable::laid_over`]. It is a record read from a file, neither the
    /// facts of an event nor a projection of events: an event carries the counts and the billing
    /// of a request, and the cost is computed from them. Serialised as
    /// `{"as_of":"...","neutral":[{"name":"speed","setting":"standard"}],"tokens":[{"model":"claude-sonnet-4-5","class":{"kind":"input"},"conditions":[],"prompt_above":null,"from":"...","per_million":3000000}],"uses":[{"unit":"web_search_requests","from":"...","per_million":10000000000}]}`.
    PriceTable(PriceTableFields) = "PriceTableFields", CostError
}

/// The fields of a price table, as they are written. [`PriceTable::new`] checks them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PriceTableFields {
    /// When the table was made: the date it carries, by which it is told from another table.
    pub as_of: Timestamp,
    /// The conditions that change no price, sorted, each once.
    pub neutral: Vec<Condition>,
    /// The rows for tokens, in any order.
    pub tokens: Vec<TokenRow>,
    /// The rows for uses that are no tokens, in any order.
    pub uses: Vec<UseRow>,
}

/// The price of one class of tokens of one model under a set of conditions, from a point in time
/// on.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TokenRow {
    /// The model, as the harness wrote it, such as `claude-sonnet-4-5`.
    pub model: DialSetting,
    /// The class of tokens.
    pub class: TokenClass,
    /// The conditions a request meets for this price, sorted by name, each name once. None for
    /// the price without a condition.
    pub conditions: Vec<Condition>,
    /// The number of prompt tokens above which the price holds, or `None` where it holds at any
    /// length.
    pub prompt_above: Option<u64>,
    /// From when the price holds.
    pub from: Timestamp,
    /// The price of a million tokens, a whole number of micro-dollars: 3000000 is $3 per million.
    pub per_million: Money,
}

/// The price of a use that is no token, from a point in time on.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UseRow {
    /// The unit, as the harness names it, such as `web_search_requests`.
    pub unit: ExternalId,
    /// From when the price holds.
    pub from: Timestamp,
    /// The price of a million uses, a whole number of micro-dollars: $10 per thousand searches
    /// is 10000000000.
    pub per_million: Money,
}

/// What a row of tokens holds for: all of it but its date and its price.
type TokenKey<'a> = (&'a str, TokenClass, &'a [Condition], Option<u64>);

impl TokenRow {
    fn key(&self) -> TokenKey<'_> {
        (
            self.model.as_str(),
            self.class,
            &self.conditions,
            self.prompt_above,
        )
    }

    /// Whether a request with these conditions and this prompt meets the row's conditions and
    /// exceeds its threshold. A row without a threshold fits any prompt.
    fn fits(&self, conditions: &[Condition], prompt: u128) -> bool {
        self.conditions.iter().all(|c| conditions.contains(c))
            && self
                .prompt_above
                .is_none_or(|above| prompt > u128::from(above))
    }

    /// Whether this row is at least as specific as `other`: it names every condition that `other`
    /// names, and its threshold is at least `other`'s, no threshold being the lowest.
    fn covers(&self, other: &Self) -> bool {
        other.conditions.iter().all(|c| self.conditions.contains(c))
            && self.prompt_above >= other.prompt_above
    }
}

impl PriceTableFields {
    /// The rules of a table: conditions in order, thresholds that fit, and one price per key from
    /// one time.
    fn check(&self) -> Result<(), CostError> {
        if !self.neutral.windows(2).all(|pair| pair[0] < pair[1]) {
            return Err(CostError::Conditions);
        }
        if !self.tokens.iter().all(|row| names_once(&row.conditions)) {
            return Err(CostError::Conditions);
        }
        if self
            .tokens
            .iter()
            .any(|row| row.prompt_above.is_some_and(|above| above > MAX_EXACT))
        {
            return Err(CostError::TooLarge);
        }
        let mut keys = BTreeSet::new();
        let mut units = BTreeSet::new();
        let once = self
            .tokens
            .iter()
            .all(|row| keys.insert((row.key(), row.from)))
            && self
                .uses
                .iter()
                .all(|row| units.insert((&row.unit, row.from)));
        if once {
            Ok(())
        } else {
            Err(CostError::TwoPrices)
        }
    }
}

/// The sum of two amounts in millionths of a micro-dollar, checked.
fn add(sum: u128, part: u128) -> Result<u128, CostError> {
    sum.checked_add(part).ok_or(CostError::TooLarge)
}

impl PriceTable {
    /// The row that prices a class of tokens of one request. A row fits the request where it is of
    /// the request's model and class, in force at its time, names only conditions that the
    /// request meets, and has a threshold that the prompt exceeds or none. A row is at least as
    /// specific as another where it names every condition that the other names and its threshold
    /// is at least the other's, no threshold being the lowest. The price is that of the fitting
    /// row that is at least as specific as every other fitting row.
    ///
    /// `Ok(None)` where no row fits. Where rows fit and none of them is at least as specific as
    /// all the others, the answer is [`CostError::TwoPrices`]: two rows fit and neither is the
    /// more specific, such as a row for fast mode and a row for a long prompt without a row for
    /// both. The table has no price for that combination, and none is guessed.
    pub fn row(
        &self,
        model: &DialSetting,
        class: TokenClass,
        at: Timestamp,
        conditions: &[Condition],
        prompt: u128,
    ) -> Result<Option<&TokenRow>, CostError> {
        let in_force = |row: &&TokenRow| {
            row.model == *model
                && row.class == class
                && row.from <= at
                && !self.tokens.iter().any(|later| {
                    later.key() == row.key() && row.from < later.from && later.from <= at
                })
        };
        let fitting: Vec<&TokenRow> = self
            .tokens
            .iter()
            .filter(in_force)
            .filter(|row| row.fits(conditions, prompt))
            .collect();
        if fitting.is_empty() {
            return Ok(None);
        }
        // Two rows in force that cover each other have one key, and a table holds one key once
        // from one time, so at most one row covers all.
        fitting
            .iter()
            .find(|row| fitting.iter().all(|other| row.covers(other)))
            .map(|row| Some(*row))
            .ok_or(CostError::TwoPrices)
    }

    /// The row that prices a unit of use at a time: the latest one at or before it, or `None`.
    pub fn use_row(&self, unit: &ExternalId, at: Timestamp) -> Option<&UseRow> {
        self.uses
            .iter()
            .filter(|row| row.unit == *unit && row.from <= at)
            .max_by_key(|row| row.from)
    }

    /// The cost of one request of a model at a time: each class's count of tokens times the price
    /// of its row, and each use's count times the price of its unit, summed exactly and rounded
    /// once by [`Money::from_millionths`]. The cost of a run is the sum of the costs of its
    /// requests.
    ///
    /// The cost is unknown, and never a cost of nothing, where the billing says that the uses of
    /// the request are not reported ([`CostError::UsesUnreported`]), whatever the table prices and
    /// whatever uses it lists, a class with tokens has no row ([`CostError::NoPrice`]), a condition
    /// of the request is neither named by the row that prices a class nor listed as neutral
    /// ([`CostError::UnknownCondition`]), or a unit has no row ([`CostError::NoUsePrice`]). A class
    /// with no tokens costs nothing, priced or not.
    ///
    /// The check of the conditions holds for the request as a whole. A request without tokens of
    /// any class has no row that could name a condition, so any condition of it that is not
    /// neutral makes its cost unknown. A use is priced by its unit alone, since a use row names no
    /// model: a request with uses and no tokens, under a model that the table does not list, is
    /// priced by its units.
    pub fn cost(
        &self,
        model: &DialSetting,
        at: Timestamp,
        tokens: &TokenCounts,
        billing: &Billing,
    ) -> Result<Money, CostError> {
        if billing.uses_unreported() {
            return Err(CostError::UsesUnreported);
        }
        let prompt = tokens.prompt();
        let mut millionths: u128 = 0;
        let mut classes = tokens.by_class().filter(|(_, count)| *count > 0).peekable();
        if classes.peek().is_none() {
            let unknown = billing
                .conditions
                .iter()
                .find(|c| !self.neutral.contains(c));
            if let Some(condition) = unknown {
                return Err(CostError::UnknownCondition(condition.clone()));
            }
        }
        for (class, count) in classes {
            let row = self
                .row(model, class, at, &billing.conditions, prompt)?
                .ok_or(CostError::NoPrice(class))?;
            let unknown = billing
                .conditions
                .iter()
                .find(|c| !row.conditions.contains(c) && !self.neutral.contains(c));
            if let Some(condition) = unknown {
                return Err(CostError::UnknownCondition(condition.clone()));
            }
            millionths = add(
                millionths,
                u128::from(count) * u128::from(row.per_million.micros()),
            )?;
        }
        for used in &billing.uses {
            let row = self
                .use_row(&used.unit, at)
                .ok_or_else(|| CostError::NoUsePrice(used.unit.clone()))?;
            millionths = add(
                millionths,
                u128::from(used.count.get()) * u128::from(row.per_million.micros()),
            )?;
        }
        Money::from_millionths(millionths)
    }

    /// This table laid over `base`, as one table: for each key of a row that this table prices,
    /// its rows hold from the first of them on, and the rows of `base` hold before that. So a
    /// person's price stands until the person changes it, and a time before it keeps the shipped
    /// price. The neutral conditions of both hold. The result carries the later date.
    pub fn laid_over(&self, base: &Self) -> Result<Self, CostError> {
        let first_token = |key: TokenKey<'_>| {
            let own = self.tokens.iter().filter(|own| own.key() == key);
            own.map(|own| own.from).min()
        };
        let tokens = base
            .tokens
            .iter()
            .filter(|row| first_token(row.key()).is_none_or(|first| row.from < first));
        let first_use = |unit: &ExternalId| {
            let own = self.uses.iter().filter(|own| own.unit == *unit);
            own.map(|own| own.from).min()
        };
        let uses = base
            .uses
            .iter()
            .filter(|row| first_use(&row.unit).is_none_or(|first| row.from < first));
        let neutral: BTreeSet<_> = base.neutral.iter().chain(&self.neutral).cloned().collect();
        Self::new(PriceTableFields {
            as_of: self.as_of.max(base.as_of),
            neutral: neutral.into_iter().collect(),
            tokens: tokens.chain(&self.tokens).cloned().collect(),
            uses: uses.chain(&self.uses).cloned().collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cost::{BillingFields, CacheLifetime, UseCount};
    use crate::strategy::{any_price_table_fields, config, token_counts};
    use crate::time::Duration;
    use proptest::prelude::*;

    const SONNET: &str = "claude-sonnet-4-5";

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    fn model(text: &str) -> DialSetting {
        text.to_owned().try_into().unwrap()
    }

    fn text(text: &str) -> ExternalId {
        text.to_owned().try_into().unwrap()
    }

    fn condition(name: &str, setting: &str) -> Condition {
        Condition {
            name: text(name),
            setting: text(setting),
        }
    }

    fn write(millis: u64) -> TokenClass {
        let lifetime = CacheLifetime::new(Duration::from_millis(millis).unwrap()).unwrap();
        TokenClass::CacheWrite { lifetime }
    }

    fn row(class: TokenClass, from: &str, micros: u64) -> TokenRow {
        TokenRow {
            model: model(SONNET),
            class,
            conditions: vec![],
            prompt_above: None,
            from: at(from),
            per_million: micros.try_into().unwrap(),
        }
    }

    fn under(row: TokenRow, conditions: &[(&str, &str)]) -> TokenRow {
        let conditions = conditions.iter().map(|(n, s)| condition(n, s)).collect();
        TokenRow { conditions, ..row }
    }

    fn above(row: TokenRow, prompt: u64) -> TokenRow {
        TokenRow {
            prompt_above: Some(prompt),
            ..row
        }
    }

    fn use_row(unit: &str, from: &str, micros: u64) -> UseRow {
        UseRow {
            unit: text(unit),
            from: at(from),
            per_million: micros.try_into().unwrap(),
        }
    }

    fn table(tokens: Vec<TokenRow>) -> Result<PriceTable, CostError> {
        PriceTable::new(PriceTableFields {
            as_of: at("2026-12-01T00:00:00.000Z"),
            neutral: vec![],
            tokens,
            uses: vec![],
        })
    }

    fn with(table: PriceTable, neutral: Vec<Condition>, uses: Vec<UseRow>) -> PriceTable {
        let fields = PriceTableFields {
            neutral,
            uses,
            ..table.into_fields()
        };
        PriceTable::new(fields).unwrap()
    }

    fn counts(json: &str) -> TokenCounts {
        serde_json::from_str(json).unwrap()
    }

    fn billing(conditions: &[(&str, &str)], uses: &[(&str, u64)]) -> Billing {
        Billing::new(BillingFields {
            conditions: conditions.iter().map(|(n, s)| condition(n, s)).collect(),
            uses: uses
                .iter()
                .map(|(unit, count)| UseCount {
                    unit: text(unit),
                    count: (*count).try_into().unwrap(),
                })
                .collect(),
        })
        .unwrap()
    }

    fn micros(micros: u64) -> Money {
        Money::from_micros(micros).unwrap()
    }

    const Y25: &str = "2025-01-01T00:00:00.000Z";
    const Y26: &str = "2026-01-01T00:00:00.000Z";
    const INPUT: TokenClass = TokenClass::Input {};
    const OUTPUT: TokenClass = TokenClass::Output {};
    /// One input token and one output token, the fresh input being the whole prompt.
    const ONE_EACH: &str = r#"{"input":1000000,"output":1000000,"cache_read":0,"cache_write":[]}"#;

    /// A request whose billing says that its uses are not reported has an unknown cost: with a row
    /// for its unit in the table or without one, with uses of its own or none, and with tokens or
    /// none. The same request with its uses reported is priced as before.
    #[test]
    fn a_request_whose_uses_are_not_reported_has_an_unknown_cost() {
        let tokens = || vec![row(INPUT, Y25, 3_000_000), row(OUTPUT, Y25, 15_000_000)];
        let search = use_row("web_search_requests", Y25, 10_000_000_000);
        let priced = with(table(tokens()).unwrap(), vec![], vec![search]);
        let bare = table(tokens()).unwrap();
        let one_each = counts(ONE_EACH);
        let none = counts(r#"{"input":0,"output":0,"cache_read":0,"cache_write":[]}"#);
        let sonnet = model(SONNET);
        let cases = [
            (billing(&[], &[]), &one_each, micros(18_000_000)),
            (
                billing(&[], &[("web_search_requests", 1)]),
                &one_each,
                micros(18_010_000),
            ),
            (
                billing(&[], &[("web_search_requests", 2)]),
                &none,
                micros(20_000),
            ),
        ];
        for (reported, tokens, known) in cases {
            assert_eq!(priced.cost(&sonnet, at(Y26), tokens, &reported), Ok(known));
            let unreported = reported.with_uses_unreported();
            for table in [&priced, &bare] {
                assert_eq!(
                    table.cost(&sonnet, at(Y26), tokens, &unreported),
                    Err(CostError::UsesUnreported),
                    "{unreported:?}"
                );
            }
        }
        assert_eq!(
            priced.cost(&sonnet, at(Y26), &none, &Billing::NONE),
            Ok(Money::ZERO)
        );
    }

    #[test]
    fn a_price_table_is_written_as_its_rows() {
        let json = r#"{"as_of":"2026-12-01T00:00:00.000Z","neutral":[{"name":"speed","setting":"standard"}],"tokens":[{"model":"claude-sonnet-4-5","class":{"kind":"cache_write","lifetime":300000},"conditions":[],"prompt_above":null,"from":"2025-01-01T00:00:00.000Z","per_million":3750000},{"model":"claude-sonnet-4-5","class":{"kind":"input"},"conditions":[{"name":"speed","setting":"fast"}],"prompt_above":100000,"from":"2025-01-01T00:00:00.000Z","per_million":12000000}],"uses":[{"unit":"web_search_requests","from":"2025-01-01T00:00:00.000Z","per_million":10000000000}]}"#;
        let read: PriceTable = serde_json::from_str(json).unwrap();
        let expected = table(vec![
            row(write(300_000), Y25, 3_750_000),
            above(
                under(row(INPUT, Y25, 12_000_000), &[("speed", "fast")]),
                100_000,
            ),
        ])
        .unwrap();
        let uses = vec![use_row("web_search_requests", Y25, 10_000_000_000)];
        let expected = with(expected, vec![condition("speed", "standard")], uses);
        assert_eq!(read, expected);
        assert_eq!(serde_json::to_string(&read).unwrap(), json);
        assert!(serde_json::from_str::<PriceTable>(&json.replace("3750000", "3.75")).is_err());
        assert!(serde_json::from_str::<PriceTable>(&json.replace("100000,", "0.5,")).is_err());
    }

    #[test]
    fn a_price_holds_from_its_date_until_the_next_row() {
        let prices = table(vec![row(INPUT, Y26, 2_000_000), row(INPUT, Y25, 3_000_000)]).unwrap();
        let price = |class, model: &str, when: &str| {
            let row = prices.row(&self::model(model), class, at(when), &[], 0);
            row.unwrap().map(|row| row.per_million.micros())
        };
        assert_eq!(price(INPUT, SONNET, "2024-12-31T23:59:59.999Z"), None);
        assert_eq!(price(INPUT, SONNET, Y25), Some(3_000_000));
        assert_eq!(
            price(INPUT, SONNET, "2025-12-31T23:59:59.999Z"),
            Some(3_000_000)
        );
        assert_eq!(price(INPUT, SONNET, Y26), Some(2_000_000));
        assert_eq!(price(OUTPUT, SONNET, Y26), None);
    }

    #[test]
    fn the_model_is_matched_as_the_harness_wrote_it() {
        let prices = table(vec![row(INPUT, Y25, 3_000_000)]).unwrap();
        let cost =
            |name: &str| prices.cost(&model(name), at(Y26), &counts(ONE_EACH), &Billing::NONE);
        let input = r#"{"input":1,"output":0,"cache_read":0,"cache_write":[]}"#;
        let one = |name: &str| prices.cost(&model(name), at(Y26), &counts(input), &Billing::NONE);
        assert_eq!(one(SONNET), Ok(micros(3)));
        for other in [
            "claude-sonnet-4-5-20250929",
            "Claude-Sonnet-4-5",
            "claude-opus-4-5",
        ] {
            assert_eq!(one(other), Err(CostError::NoPrice(INPUT)), "{other}");
        }
        assert_eq!(cost(SONNET), Err(CostError::NoPrice(OUTPUT)));
    }

    #[test]
    fn the_cost_of_a_request_is_rounded_once() {
        let prices = table(vec![
            row(INPUT, Y25, 3_000_000),
            row(OUTPUT, Y25, 15_000_000),
            row(TokenClass::CacheRead {}, Y25, 300_000),
            row(write(300_000), Y25, 3_750_000),
            row(write(3_600_000), Y25, 6_000_000),
        ])
        .unwrap();
        let cost = |json: &str| prices.cost(&model(SONNET), at(Y26), &counts(json), &Billing::NONE);
        // 1,234 tokens read from the cache at $0.30 per million cost 370.2 micro-dollars.
        let read = r#"{"input":0,"output":0,"cache_read":1234,"cache_write":[]}"#;
        assert_eq!(cost(read), Ok(micros(370)));
        // 1,235 cost 370.5, and a half rounds up.
        assert_eq!(cost(&read.replace("1234", "1235")), Ok(micros(371)));
        // 3.702 + 8.505 + 51.3 + 8.25 thousand micro-dollars, summed before the one rounding.
        let request = r#"{"input":1234,"output":567,"cache_read":171000,"cache_write":[{"lifetime":300000,"tokens":2200}]}"#;
        assert_eq!(cost(request), Ok(micros(71_757)));
        let one = r#"{"input":1,"output":1,"cache_read":1,"cache_write":[]}"#;
        assert_eq!(cost(one), Ok(micros(18)));
    }

    #[test]
    fn the_cost_of_a_run_is_the_sum_of_the_costs_of_its_requests() {
        // A token at $0.50 per million costs half a micro-dollar, which rounds up to one. Ten such
        // requests cost ten micro-dollars, where the ten tokens priced as one count would cost five:
        // a run is priced request by request, and each request is within half a micro-dollar of
        // its exact cost.
        let prices = table(vec![row(INPUT, Y25, 500_000)]).unwrap();
        let request = counts(r#"{"input":1,"output":0,"cache_read":0,"cache_write":[]}"#);
        let cost = |counts: &TokenCounts| {
            prices
                .cost(&model(SONNET), at(Y26), counts, &Billing::NONE)
                .unwrap()
        };
        let run = (0..10).try_fold(Money::ZERO, |sum, _| sum.checked_add(cost(&request)));
        assert_eq!(run, Ok(micros(10)));
        let ten = counts(r#"{"input":10,"output":0,"cache_read":0,"cache_write":[]}"#);
        assert_eq!(cost(&ten), micros(5));
    }

    #[test]
    fn an_unknown_price_is_not_a_cost_of_nothing() {
        let free = row(INPUT, Y25, 0);
        let prices = table(vec![free, row(write(300_000), Y25, 3_750_000)]).unwrap();
        let cost = |json| prices.cost(&model(SONNET), at(Y26), &counts(json), &Billing::NONE);
        let hour = r#"{"input":5,"output":0,"cache_read":0,"cache_write":[{"lifetime":3600000,"tokens":1}]}"#;
        assert_eq!(cost(hour), Err(CostError::NoPrice(write(3_600_000))));
        let output = r#"{"input":5,"output":1,"cache_read":0,"cache_write":[]}"#;
        assert_eq!(cost(output), Err(CostError::NoPrice(OUTPUT)));
        let only_free = r#"{"input":5,"output":0,"cache_read":0,"cache_write":[]}"#;
        assert_eq!(cost(only_free), Ok(Money::ZERO));
        let before = prices.cost(
            &model(SONNET),
            at("2024-06-01T00:00:00.000Z"),
            &counts(only_free),
            &Billing::NONE,
        );
        assert_eq!(before, Err(CostError::NoPrice(INPUT)));
    }

    #[test]
    fn a_request_is_priced_by_the_row_that_covers_every_other_row_that_fits() {
        let fast = [("speed", "fast")];
        let us = [("inference_geo", "us")];
        let both = [("inference_geo", "us"), ("speed", "fast")];
        let prices = table(vec![
            row(INPUT, Y25, 4_000_000),
            row(OUTPUT, Y25, 20_000_000),
            under(row(INPUT, Y25, 8_000_000), &fast),
            under(row(OUTPUT, Y25, 40_000_000), &fast),
            // A region costs 1.1 times the price: the product is written out as a row.
            under(row(INPUT, Y25, 4_400_000), &us),
            under(row(OUTPUT, Y25, 22_000_000), &us),
        ])
        .unwrap();
        let prices = with(prices, vec![condition("speed", "standard")], vec![]);
        let cost = |prices: &PriceTable, conditions: &[(&str, &str)]| {
            let billing = billing(conditions, &[]);
            let cost = prices.cost(&model(SONNET), at(Y26), &counts(ONE_EACH), &billing);
            cost.map(Money::micros)
        };
        assert_eq!(cost(&prices, &[]), Ok(24_000_000));
        assert_eq!(cost(&prices, &[("speed", "standard")]), Ok(24_000_000));
        assert_eq!(cost(&prices, &fast), Ok(48_000_000));
        assert_eq!(cost(&prices, &us), Ok(26_400_000));
        // A fast request in one region fits both rows, and neither is the more specific.
        assert_eq!(cost(&prices, &both), Err(CostError::TwoPrices));
        // A condition that no row names and that is not neutral makes the cost unknown.
        let batch = [("service_tier", "batch")];
        let unknown = Err(CostError::UnknownCondition(condition(
            "service_tier",
            "batch",
        )));
        assert_eq!(cost(&prices, &batch), unknown);
        let fast_up = [("speed", "fast"), ("speed_tier", "x")];
        let unknown = Err(CostError::UnknownCondition(condition("speed_tier", "x")));
        assert_eq!(cost(&prices, &fast_up), unknown);
        // With a row of its own, the combination is priced by that row and nothing is multiplied.
        let mut fields = prices.into_fields();
        fields.tokens.push(under(row(INPUT, Y25, 8_800_000), &both));
        fields
            .tokens
            .push(under(row(OUTPUT, Y25, 44_000_000), &both));
        let prices = PriceTable::new(fields).unwrap();
        assert_eq!(cost(&prices, &both), Ok(52_800_000));
        // A condition priced for one class and not for the other is unknown for the other.
        let half = table(vec![
            row(INPUT, Y25, 4_000_000),
            row(OUTPUT, Y25, 20_000_000),
            under(row(INPUT, Y25, 8_000_000), &fast),
        ])
        .unwrap();
        let unknown = Err(CostError::UnknownCondition(condition("speed", "fast")));
        assert_eq!(cost(&half, &fast), unknown);
    }

    #[test]
    fn a_long_prompt_is_priced_by_the_row_above_its_length() {
        let prices = table(vec![
            row(INPUT, Y25, 1_000_000),
            row(OUTPUT, Y25, 5_000_000),
            row(TokenClass::CacheRead {}, Y25, 100_000),
            row(write(300_000), Y25, 1_250_000),
            above(row(INPUT, Y25, 2_000_000), 100_000),
            above(row(OUTPUT, Y25, 7_500_000), 100_000),
            above(row(TokenClass::CacheRead {}, Y25, 200_000), 100_000),
            above(row(write(300_000), Y25, 2_500_000), 100_000),
        ])
        .unwrap();
        let cost = |json: &str| {
            let cost = prices.cost(&model(SONNET), at(Y26), &counts(json), &Billing::NONE);
            cost.map(Money::micros)
        };
        // The prompt is every input class: 50,000 + 40,000 + 10,000 = 100,000, not above it.
        let at_edge = r#"{"input":50000,"output":1000,"cache_read":40000,"cache_write":[{"lifetime":300000,"tokens":10000}]}"#;
        assert_eq!(cost(at_edge), Ok(50_000 + 5_000 + 4_000 + 12_500));
        // One more written token makes the prompt longer than 100,000, and every class of the
        // request takes the higher price, the output as well.
        let past = at_edge.replace(r#""tokens":10000"#, r#""tokens":10001"#);
        assert_eq!(cost(&past), Ok(100_000 + 7_500 + 8_000 + 25_003));
        let rows = |prompt| {
            let row = prices.row(&model(SONNET), INPUT, at(Y26), &[], prompt);
            row.unwrap().map(|row| row.per_million.micros())
        };
        assert_eq!(rows(100_000), Some(1_000_000));
        assert_eq!(rows(100_001), Some(2_000_000));
        // Of two thresholds that a prompt exceeds, the higher holds.
        let mut fields = prices.into_fields();
        fields
            .tokens
            .push(above(row(INPUT, Y25, 3_000_000), 200_000));
        let prices = PriceTable::new(fields).unwrap();
        let row = |prompt| {
            let row = prices.row(&model(SONNET), INPUT, at(Y26), &[], prompt);
            row.unwrap().map(|row| row.per_million.micros())
        };
        assert_eq!(row(150_000), Some(2_000_000));
        assert_eq!(row(200_001), Some(3_000_000));
    }

    #[test]
    fn a_condition_and_a_long_prompt_without_a_row_for_both_have_no_price() {
        let fast = [("speed", "fast")];
        let prices = table(vec![
            row(INPUT, Y25, 3_000_000),
            row(OUTPUT, Y25, 15_000_000),
            above(row(INPUT, Y25, 6_000_000), 100_000),
            above(row(OUTPUT, Y25, 22_500_000), 100_000),
            under(row(INPUT, Y25, 18_000_000), &fast),
            under(row(OUTPUT, Y25, 90_000_000), &fast),
        ])
        .unwrap();
        let short = counts(r#"{"input":1000,"output":1000,"cache_read":0,"cache_write":[]}"#);
        let long = counts(r#"{"input":200000,"output":1000,"cache_read":0,"cache_write":[]}"#);
        let cost = |prices: &PriceTable, tokens: &TokenCounts, conditions: &[(&str, &str)]| {
            let billing = billing(conditions, &[]);
            let cost = prices.cost(&model(SONNET), at(Y26), tokens, &billing);
            cost.map(Money::micros)
        };
        assert_eq!(cost(&prices, &short, &fast), Ok(18_000 + 90_000));
        assert_eq!(cost(&prices, &long, &[]), Ok(1_200_000 + 22_500));
        // A fast request with a long prompt fits the fast row and the long row, and neither names
        // all of the other: the table has no price for the two together.
        assert_eq!(cost(&prices, &long, &fast), Err(CostError::TwoPrices));
        // With the row for both, that row prices it.
        let mut fields = prices.into_fields();
        fields
            .tokens
            .push(above(under(row(INPUT, Y25, 36_000_000), &fast), 100_000));
        fields
            .tokens
            .push(above(under(row(OUTPUT, Y25, 135_000_000), &fast), 100_000));
        let prices = PriceTable::new(fields).unwrap();
        assert_eq!(cost(&prices, &long, &fast), Ok(7_200_000 + 135_000));
        assert_eq!(cost(&prices, &short, &fast), Ok(18_000 + 90_000));
        // Batch above a threshold, likewise: the short batch price is not the long one.
        let batch = [("service_tier", "batch")];
        let prices = table(vec![
            row(INPUT, Y25, 3_000_000),
            above(row(INPUT, Y25, 6_000_000), 200_000),
            under(row(INPUT, Y25, 1_500_000), &batch),
        ])
        .unwrap();
        let input = counts(r#"{"input":300000,"output":0,"cache_read":0,"cache_write":[]}"#);
        assert_eq!(cost(&prices, &input, &batch), Err(CostError::TwoPrices));
        let mut fields = prices.into_fields();
        fields
            .tokens
            .push(above(under(row(INPUT, Y25, 3_000_000), &batch), 200_000));
        let prices = PriceTable::new(fields).unwrap();
        assert_eq!(cost(&prices, &input, &batch), Ok(900_000));
    }

    #[test]
    fn a_request_without_tokens_is_priced_by_its_uses_under_its_conditions() {
        let prices = table(vec![row(INPUT, Y25, 3_000_000)]).unwrap();
        let uses = vec![use_row("web_search_requests", Y25, 10_000_000_000)];
        let prices = with(prices, vec![condition("speed", "standard")], uses);
        let none = counts(r#"{"input":0,"output":0,"cache_read":0,"cache_write":[]}"#);
        let cost = |name: &str, conditions: &[(&str, &str)]| {
            let billing = billing(conditions, &[("web_search_requests", 1)]);
            prices.cost(&model(name), at(Y26), &none, &billing)
        };
        // No row prices a class, so no row names a condition: one that is not neutral is unknown.
        let unknown = Err(CostError::UnknownCondition(condition(
            "service_tier",
            "batch",
        )));
        assert_eq!(cost(SONNET, &[("service_tier", "batch")]), unknown);
        assert_eq!(cost(SONNET, &[("speed", "standard")]), Ok(micros(10_000)));
        // A use row names no model, so a model that the table does not list is priced by its units.
        assert_eq!(cost("claude-opus-4-5", &[]), Ok(micros(10_000)));
    }

    #[test]
    fn a_use_is_priced_per_million_uses_beside_the_tokens() {
        let prices = table(vec![row(INPUT, Y25, 3_000_000)]).unwrap();
        // $10 per thousand searches, and a second of running time at $0.05 an hour, which is
        // 13,888,889 micro-dollars a million seconds.
        let uses = vec![
            use_row("web_search_requests", Y25, 10_000_000_000),
            use_row("runtime_seconds", Y25, 13_888_889),
        ];
        let prices = with(prices, vec![], uses);
        let input = counts(r#"{"input":1000,"output":0,"cache_read":0,"cache_write":[]}"#);
        let cost = |uses: &[(&str, u64)]| {
            let billing = billing(&[], uses);
            let cost = prices.cost(&model(SONNET), at(Y26), &input, &billing);
            cost.map(Money::micros)
        };
        assert_eq!(cost(&[]), Ok(3_000));
        assert_eq!(cost(&[("web_search_requests", 3)]), Ok(3_000 + 30_000));
        // 13.888889 micro-dollars for one second, and 3,000.000 for the tokens: rounded once.
        assert_eq!(cost(&[("runtime_seconds", 1)]), Ok(3_014));
        assert_eq!(cost(&[("runtime_seconds", 36)]), Ok(3_500));
        let unknown = Err(CostError::NoUsePrice(text("web_fetch_requests")));
        assert_eq!(cost(&[("web_fetch_requests", 1)]), unknown);
        let early = prices.cost(
            &model(SONNET),
            at("2024-06-01T00:00:00.000Z"),
            &counts(r#"{"input":0,"output":0,"cache_read":0,"cache_write":[]}"#),
            &billing(&[], &[("web_search_requests", 1)]),
        );
        assert_eq!(
            early,
            Err(CostError::NoUsePrice(text("web_search_requests")))
        );
        // A use row holds from its very time on.
        let from_its_time = prices.cost(
            &model(SONNET),
            at(Y25),
            &counts(r#"{"input":0,"output":0,"cache_read":0,"cache_write":[]}"#),
            &billing(&[], &[("web_search_requests", 1)]),
        );
        assert_eq!(from_its_time, Ok(micros(10_000)));
    }

    #[test]
    fn a_sum_of_parts_is_checked() {
        assert_eq!(add(1, 2), Ok(3));
        assert_eq!(add(u128::MAX - 1, 1), Ok(u128::MAX));
        assert_eq!(add(u128::MAX, 1), Err(CostError::TooLarge));
    }

    #[test]
    fn a_table_laid_over_another_holds_from_its_own_first_row() {
        let shipped = table(vec![
            row(INPUT, Y25, 3_000_000),
            row(INPUT, Y26, 2_000_000),
            row(OUTPUT, Y25, 15_000_000),
            under(row(INPUT, Y25, 6_000_000), &[("speed", "fast")]),
        ])
        .unwrap();
        let search = |from, micros| use_row("web_search_requests", from, micros);
        let shipped = with(
            shipped,
            vec![condition("speed", "standard")],
            vec![search(Y25, 10_000_000_000)],
        );
        let mut own = table(vec![row(INPUT, "2025-06-01T00:00:00.000Z", 2_500_000)])
            .unwrap()
            .into_fields();
        own.as_of = at("2026-12-05T00:00:00.000Z");
        own.neutral = vec![condition("service_tier", "standard")];
        own.uses = vec![search("2025-06-01T00:00:00.000Z", 5_000_000_000)];
        let merged = PriceTable::new(own.clone())
            .unwrap()
            .laid_over(&shipped)
            .unwrap();
        let price = |class, conditions: &[Condition], when: &str| {
            let row = merged.row(&model(SONNET), class, at(when), conditions, 0);
            row.unwrap().map(|row| row.per_million.micros())
        };
        assert_eq!(
            price(INPUT, &[], "2025-03-01T00:00:00.000Z"),
            Some(3_000_000)
        );
        assert_eq!(
            price(INPUT, &[], "2025-07-01T00:00:00.000Z"),
            Some(2_500_000)
        );
        assert_eq!(
            price(INPUT, &[], "2026-02-01T00:00:00.000Z"),
            Some(2_500_000)
        );
        assert_eq!(
            price(OUTPUT, &[], "2026-02-01T00:00:00.000Z"),
            Some(15_000_000)
        );
        // A key that the person does not price keeps the shipped rows.
        let fast = [condition("speed", "fast")];
        assert_eq!(price(INPUT, &fast, Y26), Some(6_000_000));
        let unit = text("web_search_requests");
        let per_use = |when| {
            merged
                .use_row(&unit, at(when))
                .map(|row| row.per_million.micros())
        };
        assert_eq!(per_use("2025-03-01T00:00:00.000Z"), Some(10_000_000_000));
        assert_eq!(per_use(Y26), Some(5_000_000_000));
        assert_eq!(
            merged.neutral,
            [
                condition("service_tier", "standard"),
                condition("speed", "standard")
            ]
        );
        assert_eq!(merged.as_of, own.as_of);
        // An own table older than the shipped one carries the shipped date.
        let older = PriceTableFields {
            as_of: at("2025-02-01T00:00:00.000Z"),
            ..own.clone()
        };
        let merged_older = PriceTable::new(older).unwrap().laid_over(&shipped).unwrap();
        assert_eq!(merged_older.as_of, shipped.as_of);
        // A shipped row from the very time of the person's first row gives way to it.
        let mut shipped_then = shipped.into_fields();
        shipped_then
            .tokens
            .push(row(INPUT, "2025-06-01T00:00:00.000Z", 9_000_000));
        let shipped_then = PriceTable::new(shipped_then).unwrap();
        let merged = PriceTable::new(own)
            .unwrap()
            .laid_over(&shipped_then)
            .unwrap();
        let input = merged.row(
            &model(SONNET),
            INPUT,
            at("2025-06-01T00:00:00.000Z"),
            &[],
            0,
        );
        assert_eq!(
            input.unwrap().map(|row| row.per_million.micros()),
            Some(2_500_000)
        );
    }

    #[test]
    fn a_key_has_one_price_from_one_time() {
        let twice = vec![row(INPUT, Y25, 3_000_000), row(INPUT, Y25, 2_000_000)];
        assert_eq!(table(twice), Err(CostError::TwoPrices));
        let apart = vec![
            row(write(300_000), Y25, 1),
            row(write(3_600_000), Y25, 2),
            under(row(write(300_000), Y25, 3), &[("speed", "fast")]),
            above(row(write(300_000), Y25, 4), 100_000),
        ];
        assert!(table(apart).is_ok());
        let unordered = under(
            row(INPUT, Y25, 1),
            &[("speed", "fast"), ("inference_geo", "us")],
        );
        assert_eq!(table(vec![unordered]), Err(CostError::Conditions));
        let named_twice = under(row(INPUT, Y25, 1), &[("speed", "fast"), ("speed", "slow")]);
        assert_eq!(table(vec![named_twice]), Err(CostError::Conditions));
        let far = above(row(INPUT, Y25, 1), MAX_EXACT + 1);
        assert_eq!(table(vec![far]), Err(CostError::TooLarge));
        let farthest = above(row(INPUT, Y25, 1), MAX_EXACT);
        assert!(table(vec![farthest]).is_ok());
        let fields = |neutral: Vec<Condition>, uses: Vec<UseRow>| PriceTableFields {
            as_of: at(Y25),
            neutral,
            tokens: vec![],
            uses,
        };
        let search = || use_row("web_search_requests", Y25, 1);
        let uses_twice = fields(vec![], vec![search(), search()]);
        assert_eq!(PriceTable::new(uses_twice), Err(CostError::TwoPrices));
        let standard = || condition("speed", "standard");
        let neutral_twice = fields(vec![standard(), standard()], vec![]);
        assert_eq!(PriceTable::new(neutral_twice), Err(CostError::Conditions));
        let two_settings = fields(vec![condition("speed", "slow"), standard()], vec![]);
        assert!(PriceTable::new(two_settings).is_ok());
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn reading_a_price_table_keeps_its_rules(fields in any_price_table_fields()) {
            let read = serde_json::from_str::<PriceTable>(&serde_json::to_string(&fields).unwrap());
            match PriceTable::new(fields) {
                Ok(table) => prop_assert_eq!(read.unwrap(), table),
                Err(_) => prop_assert!(read.is_err()),
            }
        }

        #[test]
        fn the_cost_of_a_run_is_within_half_a_micro_dollar_a_request_of_its_exact_cost(
            run in proptest::collection::vec(token_counts(), 1..8),
            price in 0..100_000_000_u64,
        ) {
            let classes = run.iter().flat_map(TokenCounts::by_class).map(|(class, _)| class);
            let classes: BTreeSet<_> = classes.collect();
            let rows = classes.iter().enumerate().map(|(i, class)| {
                row(*class, Y25, price + i as u64)
            });
            let prices = table(rows.collect()).unwrap();
            let mut exact: u128 = 0;
            let mut sum = Money::ZERO;
            for request in &run {
                for (class, count) in request.by_class() {
                    let row = prices.row(&model(SONNET), class, at(Y26), &[], 0).unwrap();
                    exact += u128::from(count) * u128::from(row.unwrap().per_million.micros());
                }
                let cost = prices.cost(&model(SONNET), at(Y26), request, &Billing::NONE);
                sum = sum.checked_add(cost.unwrap()).unwrap();
            }
            // Each request's cost is within half a micro-dollar of its exact cost, so a run of n
            // requests is within n halves, and no closer bound holds.
            let summed = u128::from(sum.micros()) * 1_000_000;
            let bound = run.len() as u128 * 500_000;
            prop_assert!(summed.abs_diff(exact) <= bound);
        }

        #[test]
        fn the_chosen_row_is_at_least_as_specific_as_every_row_that_fits(
            keys in proptest::collection::btree_set(
                (0..8_u8, prop_oneof![Just(None), Just(Some(100_u64)), Just(Some(200_u64))]),
                0..8,
            ),
            request in 0..8_u8,
            prompt in 0..300_u128,
        ) {
            // Three conditions, sorted by name; a set of them is a mask of three bits.
            let all = [("inference_geo", "us"), ("service_tier", "batch"), ("speed", "fast")];
            let pick = |mask: u8| -> Vec<(&str, &str)> {
                (0..3).filter(|bit| mask & (1 << bit) != 0).map(|bit| all[bit]).collect()
            };
            let rows: Vec<TokenRow> = keys
                .iter()
                .enumerate()
                .map(|(i, (mask, threshold))| {
                    let priced = under(row(INPUT, Y25, i as u64), &pick(*mask));
                    TokenRow { prompt_above: *threshold, ..priced }
                })
                .collect();
            let prices = table(rows).unwrap();
            let conditions: Vec<Condition> =
                pick(request).iter().map(|(n, s)| condition(n, s)).collect();
            let fitting: Vec<&TokenRow> = prices
                .tokens
                .iter()
                .filter(|row| row.conditions.iter().all(|c| conditions.contains(c)))
                .filter(|row| row.prompt_above.is_none_or(|above| prompt > u128::from(above)))
                .collect();
            let specific = |row: &TokenRow, other: &TokenRow| {
                other.conditions.iter().all(|c| row.conditions.contains(c))
                    && row.prompt_above >= other.prompt_above
            };
            let covering = fitting
                .iter()
                .find(|row| fitting.iter().all(|other| specific(row, other)));
            match prices.row(&model(SONNET), INPUT, at(Y26), &conditions, prompt) {
                Ok(None) => prop_assert!(fitting.is_empty()),
                Ok(Some(chosen)) => {
                    prop_assert!(fitting.contains(&chosen));
                    prop_assert!(fitting.iter().all(|other| specific(chosen, other)));
                }
                Err(error) => {
                    prop_assert_eq!(error, CostError::TwoPrices);
                    prop_assert!(!fitting.is_empty() && covering.is_none());
                }
            }
            if covering.is_some() {
                prop_assert!(prices.row(&model(SONNET), INPUT, at(Y26), &conditions, prompt).is_ok());
            }
        }
    }
}
