//! Cost: money, tokens by class, what a request was billed under, and the dated price table that
//! turns them into money.
//!
//! Cost has two currencies (`docs/concepts/cost.md`). API-equivalent money is computed: the tokens
//! of each class and the uses that are no tokens, times a list price from a dated table. It is
//! always an estimate, because the work may run on a subscription that bills nothing per token.
//! The other currency, the share of an account's limit, is observed and never computed.
//!
//! A cost is the cost of one request, because the vendor prices each request on its own: the
//! length of its prompt and the conditions it ran under can change the price of every token in
//! it. The cost of a run is the sum of the costs of its requests.
//!
//! No stored number is a float. Money is a whole number of micro-dollars: API-equivalent money is
//! in US dollars by definition, because that is what the vendors price in, so no currency is
//! stored beside it. A price is a whole number of micro-dollars per million tokens or per million
//! uses, so a count times a price is exact in millionths of a micro-dollar. The cost of a request
//! is summed exactly and rounded to a whole micro-dollar once, by the one rule of
//! [`Money::from_millionths`].
//!
//! Every amount and every count is below 2^53, so that a JSON reader holds it exactly, as a
//! duration is. For money that is about nine thousand million dollars. An amount is a [`Money`]
//! and a count is a [`Count`], and each type states its bounds once.
//!
//! The amounts, counts, classes and billing here are leaf types: small and closed, with no id of
//! what they belong to and no time of their own, so that an event carries them as facts.

use core::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::id::ExternalId;

mod billing;
mod price;
mod tokens;

pub use billing::{Billing, BillingFields, Condition, UseCount};
pub use price::{PriceTable, PriceTableFields, TokenRow, UseRow};
pub use tokens::{CacheLifetime, CacheWrite, TokenClass, TokenCountFields, TokenCounts};

/// The largest amount and the largest count: 2^53 - 1.
pub const MAX_EXACT: u64 = (1 << 53) - 1;

/// An amount of API-equivalent money, a whole number of micro-dollars from 0 to [`MAX_EXACT`]. A
/// leaf type.
///
/// Serialised as the number: `229000000` is 229 dollars.
#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Debug,
    Default,
    Serialize,
    Deserialize,
    JsonSchema,
)]
#[serde(try_from = "u64", into = "u64")]
#[schemars(schema_with = "money_schema")]
pub struct Money(u64);

impl Money {
    /// Nothing. A known cost of nothing, which is not an unknown cost.
    pub const ZERO: Self = Self(0);

    /// An amount of `micros` micro-dollars, or [`CostError::TooLarge`] past [`MAX_EXACT`].
    pub fn from_micros(micros: u64) -> Result<Self, CostError> {
        if micros <= MAX_EXACT {
            Ok(Self(micros))
        } else {
            Err(CostError::TooLarge)
        }
    }

    /// The amount of `millionths` of a micro-dollar, rounded to the nearest whole micro-dollar,
    /// a half up.
    ///
    /// This is the one rule by which Hive rounds money. The cost of a request is summed exactly in
    /// millionths of a micro-dollar over its classes of tokens and its uses, and rounded here once.
    /// An amount past [`MAX_EXACT`], up to the largest `u128`, is [`CostError::TooLarge`] and never
    /// a smaller number.
    pub fn from_millionths(millionths: u128) -> Result<Self, CostError> {
        let micros = millionths.checked_add(500_000).ok_or(CostError::TooLarge)? / 1_000_000;
        Self::from_micros(u64::try_from(micros).map_err(|_| CostError::TooLarge)?)
    }

    /// The amount of a decimal number of dollars written as text, such as the figure a harness
    /// reports as its own cost of a request: `229`, `0.0123` or `1.2e-7`.
    ///
    /// The text is one or more digits, then a point and one or more digits where there is a
    /// fraction, then `e` or `E` and an exponent of one to four digits with an optional sign where
    /// there is one. No other sign, no space and no other character. It is rounded to a
    /// micro-dollar by the one rule of [`Money::from_millionths`], and never passes through a
    /// float, so one text gives one amount on every machine. Digits past the twelfth place of a
    /// dollar are dropped before the rounding, which changes nothing, because a half up depends
    /// only on the first digit past the micro-dollar.
    pub fn from_dollars(text: &str) -> Result<Self, CostError> {
        let (number, exponent) = match text.split_once(['e', 'E']) {
            Some((number, exponent)) => (number, read_exponent(exponent)?),
            None => (text, 0),
        };
        let (whole, fraction) = match number.split_once('.') {
            Some((_, "")) => return Err(CostError::NotDecimal),
            Some((whole, fraction)) => (whole, fraction),
            None => (number, ""),
        };
        let digits = || whole.bytes().chain(fraction.bytes());
        if whole.is_empty() || !digits().all(|b| b.is_ascii_digit()) {
            return Err(CostError::NotDecimal);
        }
        // The digits times ten to the power `shift` are the amount in millionths of a
        // micro-dollar, which are 10^-12 dollars.
        let count = |text: &str| i64::try_from(text.len()).map_err(|_| CostError::NotDecimal);
        let shift = i64::from(exponent) + 12 - count(fraction)?;
        let kept = usize::try_from(count(whole)? + count(fraction)? + shift.min(0)).unwrap_or(0);
        let mut millionths: u128 = 0;
        for digit in digits().take(kept) {
            millionths = millionths
                .checked_mul(10)
                .and_then(|n| n.checked_add(u128::from(digit - b'0')))
                .ok_or(CostError::TooLarge)?;
        }
        if millionths > 0 {
            let up = u32::try_from(shift.max(0)).map_err(|_| CostError::TooLarge)?;
            millionths = 10_u128
                .checked_pow(up)
                .and_then(|power| millionths.checked_mul(power))
                .ok_or(CostError::TooLarge)?;
        }
        Self::from_millionths(millionths)
    }

    /// The amount in micro-dollars.
    pub const fn micros(self) -> u64 {
        self.0
    }

    /// The sum of two amounts.
    pub fn checked_add(self, other: Self) -> Result<Self, CostError> {
        Self::from_micros(self.0.checked_add(other.0).ok_or(CostError::TooLarge)?)
    }
}

/// The exponent of a decimal number: an optional sign and one to four digits.
fn read_exponent(text: &str) -> Result<i32, CostError> {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(digits) => (true, digits),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    if !(1..=4).contains(&digits.len()) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(CostError::NotDecimal);
    }
    let exponent: i32 = digits.parse().map_err(|_| CostError::NotDecimal)?;
    Ok(if negative { -exponent } else { exponent })
}

impl TryFrom<u64> for Money {
    type Error = CostError;

    fn try_from(micros: u64) -> Result<Self, CostError> {
        Self::from_micros(micros)
    }
}

impl From<Money> for u64 {
    fn from(money: Money) -> Self {
        money.0
    }
}

/// A count of something, such as tokens, uses of a unit or bytes: a whole number from `LEAST` to
/// [`MAX_EXACT`], so that a JSON reader holds it exactly. A leaf type.
///
/// `Count` counts from 0. `Count<1>` counts what is there only where there is some of it, such as
/// the tokens written to the cache with one lifetime or the uses of one unit, so that a list of
/// them never holds an entry of none. Serialised as the number: `2048`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
#[serde(try_from = "u64", into = "u64")]
pub struct Count<const LEAST: u64 = 0>(u64);

impl<const LEAST: u64> Count<LEAST> {
    /// The count of `n`, or [`CostError::TooSmall`] below `LEAST` and [`CostError::TooLarge`] past
    /// [`MAX_EXACT`].
    pub const fn new(n: u64) -> Result<Self, CostError> {
        if n < LEAST {
            Err(CostError::TooSmall)
        } else if n > MAX_EXACT {
            Err(CostError::TooLarge)
        } else {
            Ok(Self(n))
        }
    }

    /// The count as a number.
    pub const fn get(self) -> u64 {
        self.0
    }

    /// The sum of two counts, or [`CostError::TooLarge`] past [`MAX_EXACT`], as for
    /// [`Money::checked_add`]: it is the sum of the two numbers or the error, and never wraps. A
    /// sum of two counts from `LEAST` is from `LEAST` as well.
    pub fn checked_add(self, other: Self) -> Result<Self, CostError> {
        Self::new(self.0.checked_add(other.0).ok_or(CostError::TooLarge)?)
    }
}

impl Count {
    /// A count of none, from which a sum of counts starts.
    pub const ZERO: Self = Self(0);
}

impl Count<1> {
    /// One of what is counted, from which a count of what is there starts.
    pub const ONE: Self = Self(1);
}

impl Default for Count {
    fn default() -> Self {
        Self::ZERO
    }
}

impl<const LEAST: u64> TryFrom<u64> for Count<LEAST> {
    type Error = CostError;

    fn try_from(n: u64) -> Result<Self, CostError> {
        Self::new(n)
    }
}

impl<const LEAST: u64> From<Count<LEAST>> for u64 {
    fn from(count: Count<LEAST>) -> Self {
        count.0
    }
}

/// The schema of a count: a whole number from `LEAST` to [`MAX_EXACT`]. A count from 0 is named
/// `Count`, and one from 1 `CountFrom1`, so that each has its own entry.
impl<const LEAST: u64> JsonSchema for Count<LEAST> {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        if LEAST == 0 {
            "Count".into()
        } else {
            format!("CountFrom{LEAST}").into()
        }
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let mut schema = crate::schema::whole(LEAST, MAX_EXACT);
        let least = if LEAST == 0 {
            "from 0, so that it can count none".to_owned()
        } else {
            format!("from {LEAST}, so that a list of such counts never holds an entry of none")
        };
        let description = format!(
            "A count of something, such as tokens, uses of a unit or bytes: a whole number {least}, to the greatest that a JSON reader holds exactly."
        );
        schema.insert("description".to_owned(), description.into());
        schema
    }
}

/// The schema of an amount: a whole number of micro-dollars up to [`MAX_EXACT`].
fn money_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    crate::schema::whole(0, MAX_EXACT)
}

/// Why an amount, a count, a billing or a price cannot be made, or a cost cannot be computed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CostError {
    /// An amount or a count past [`MAX_EXACT`].
    TooLarge,
    /// A count below the least it may be, such as a write to the cache of no tokens.
    TooSmall,
    /// A text that is not a decimal number of dollars.
    NotDecimal,
    /// A cache lifetime of no time.
    NoLifetime,
    /// Cache writes that are not one entry per lifetime, the shortest first.
    CacheWrites,
    /// Conditions that are not sorted with each name once, or a table's neutral conditions that
    /// are not sorted with each pair once.
    Conditions,
    /// Uses that are not sorted with each unit once.
    Uses,
    /// Two rows of a price table for one key from one time, or two rows that fit a request where
    /// neither is the more specific: neither names every condition of the other with a threshold
    /// at least the other's. The table has no row for that combination, so its cost is unknown.
    TwoPrices,
    /// Tokens of a class that the table has no row for at that time. That is an unknown cost, and
    /// not a cost of nothing.
    NoPrice(TokenClass),
    /// A condition of a request that the row which prices it does not name, and that the table
    /// does not list as changing no price. That is an unknown cost.
    UnknownCondition(Condition),
    /// Uses of a unit that the table has no row for at that time. That is an unknown cost.
    NoUsePrice(ExternalId),
    /// A request whose billing says that its uses are not reported: the source that wrote it could
    /// not see them, so what it lists is not all that the request used. That is an unknown cost,
    /// whatever the table prices and whatever uses the billing lists.
    UsesUnreported,
}

impl fmt::Display for CostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => f.write_str("an amount or a count is below 2^53"),
            Self::TooSmall => f.write_str("a count of what is there is 1 or more"),
            Self::NotDecimal => f.write_str("an amount of dollars is a decimal number"),
            Self::NoLifetime => f.write_str("a cache lifetime is longer than no time"),
            Self::CacheWrites => {
                f.write_str("cache writes are listed once per lifetime, the shortest first")
            }
            Self::Conditions => f.write_str("conditions are sorted by name, each name once"),
            Self::Uses => f.write_str("uses are sorted by unit, each unit once"),
            Self::TwoPrices => f.write_str("one price fits a request, and one row holds one key"),
            Self::NoPrice(class) => write!(f, "no price is known for {class:?}"),
            Self::UnknownCondition(condition) => write!(
                f,
                "no price is known under {}={}",
                condition.name, condition.setting
            ),
            Self::NoUsePrice(unit) => write!(f, "no price is known for a use of {unit}"),
            Self::UsesUnreported => {
                f.write_str("no cost is known for a request whose uses are not reported")
            }
        }
    }
}

impl std::error::Error for CostError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{config, money};
    use proptest::prelude::*;

    fn micros(micros: u64) -> Money {
        Money::from_micros(micros).unwrap()
    }

    #[test]
    fn money_is_a_whole_number_of_micro_dollars() {
        assert_eq!(
            serde_json::to_string(&micros(229_000_000)).unwrap(),
            "229000000"
        );
        assert_eq!(
            serde_json::from_str::<Money>("229000000").unwrap(),
            micros(229_000_000)
        );
        assert!(serde_json::from_str::<Money>("9007199254740991").is_ok());
        for text in [
            "9007199254740992",
            "1.5",
            "-1",
            "\"1\"",
            r#"{"currency":"USD","micros":1}"#,
        ] {
            assert!(serde_json::from_str::<Money>(text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_count_is_a_whole_number_from_its_least_to_the_largest_exact_one() {
        let read = |text: &str| serde_json::from_str::<Count>(text).map(Count::get);
        let some = |text: &str| serde_json::from_str::<Count<1>>(text).map(Count::get);
        assert_eq!(read("0").unwrap(), 0);
        assert_eq!(read("9007199254740991").unwrap(), MAX_EXACT);
        assert_eq!(some("1").unwrap(), 1);
        assert_eq!(some("9007199254740991").unwrap(), MAX_EXACT);
        let written = serde_json::to_string(&Count::<1>::new(2048).unwrap()).unwrap();
        assert_eq!(written, "2048");
        assert_eq!(serde_json::to_string(&Count::default()).unwrap(), "0");
        for text in [
            "9007199254740992",
            "18446744073709551615",
            "18446744073709551616",
            "-1",
            "1.0",
            "1e3",
            "\"1\"",
        ] {
            assert!(read(text).is_err(), "{text}");
            assert!(some(text).is_err(), "{text}");
        }
        assert!(some("0").is_err());
        assert_eq!(Count::<1>::new(0), Err(CostError::TooSmall));
        assert_eq!(Count::<0>::new(MAX_EXACT + 1), Err(CostError::TooLarge));
    }

    #[test]
    fn a_sum_of_money_is_checked() {
        assert_eq!(micros(1).checked_add(micros(2)), Ok(micros(3)));
        assert_eq!(
            micros(MAX_EXACT).checked_add(micros(1)),
            Err(CostError::TooLarge)
        );
        assert_eq!(Money::from_micros(MAX_EXACT + 1), Err(CostError::TooLarge));
    }

    /// The description of each count says what holds for it: a count from 0 can count none, and a
    /// list of counts from 1 never holds an entry of none.
    #[test]
    fn the_description_of_a_count_says_what_holds_for_its_least() {
        let described = |schema: schemars::Schema| {
            schema.as_value()["description"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        let mut generator = schemars::SchemaGenerator::default();
        let from_0 = described(Count::<0>::json_schema(&mut generator));
        let from_1 = described(Count::<1>::json_schema(&mut generator));
        assert!(
            from_0.contains("from 0, so that it can count none")
                && !from_0.contains("entry of none"),
            "the description of Count says {from_0:?}. A count from 0 counts none as well: say so in the JsonSchema of Count in src/cost/mod.rs, and say the rule of a list of counts from 1 only of CountFrom1"
        );
        assert!(
            from_1.contains("from 1, so that a list of such counts never holds an entry of none"),
            "the description of CountFrom1 says {from_1:?}. Say there that a list of counts from 1 never holds an entry of none"
        );
    }

    #[test]
    fn a_sum_of_counts_is_checked_at_its_edges() {
        let n = |n: u64| Count::<0>::new(n).unwrap();
        let some = |n: u64| Count::<1>::new(n).unwrap();
        assert_eq!(n(MAX_EXACT - 1).checked_add(n(1)), Ok(n(MAX_EXACT)));
        assert_eq!(n(MAX_EXACT).checked_add(n(0)), Ok(n(MAX_EXACT)));
        assert_eq!(n(MAX_EXACT).checked_add(n(1)), Err(CostError::TooLarge));
        let largest = n(MAX_EXACT).checked_add(n(MAX_EXACT));
        assert_eq!(largest, Err(CostError::TooLarge));
        assert_eq!(some(1).checked_add(some(1)), Ok(some(2)));
        assert_eq!(
            some(MAX_EXACT).checked_add(some(1)),
            Err(CostError::TooLarge)
        );
    }

    /// Whether a sum of two counts is the sum of their numbers, or the error exactly where that
    /// sum passes the largest count, the same in either order and unchanged by a count of none.
    fn holds_sum<const LEAST: u64>(a: Count<LEAST>, b: Count<LEAST>) -> Result<(), TestCaseError> {
        let exact = u128::from(a.get()) + u128::from(b.get());
        let sum = a.checked_add(b);
        if exact <= u128::from(MAX_EXACT) {
            prop_assert_eq!(sum.clone().map(Count::get), Ok(exact as u64));
        } else {
            prop_assert_eq!(sum.clone(), Err(CostError::TooLarge));
        }
        prop_assert_eq!(b.checked_add(a), sum);
        Ok(())
    }

    /// Any count from `LEAST`: small, about half the largest, so that two of them sum to either side
    /// of it, or near the largest.
    fn wide<const LEAST: u64>() -> impl Strategy<Value = Count<LEAST>> {
        let half = MAX_EXACT / 2;
        prop_oneof![
            LEAST..1_000_000_u64,
            half - 1_000..=half + 1_000,
            MAX_EXACT - 1_000..=MAX_EXACT,
        ]
        .prop_map(crate::strategy::count)
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn a_sum_of_counts_is_the_sum_of_the_numbers_or_the_error(
            a in wide::<0>(),
            b in wide::<0>(),
            c in wide::<1>(),
            d in wide::<1>(),
        ) {
            holds_sum(a, b)?;
            holds_sum(c, d)?;
            prop_assert_eq!(a.checked_add(Count::default()), Ok(a));
            prop_assert_eq!(Count::default().checked_add(a), Ok(a));
        }
    }

    #[test]
    fn money_is_rounded_once_to_the_nearest_micro_dollar_a_half_up() {
        assert_eq!(Money::from_millionths(499_999), Ok(Money::ZERO));
        assert_eq!(Money::from_millionths(500_000), Ok(micros(1)));
        // 1,234 tokens of cache read at $0.30 per million tokens: 370.2 micro-dollars.
        assert_eq!(Money::from_millionths(1_234 * 300_000), Ok(micros(370)));
        let largest = u128::from(MAX_EXACT) * 1_000_000;
        assert_eq!(
            Money::from_millionths(largest + 499_999),
            Ok(micros(MAX_EXACT))
        );
        assert_eq!(
            Money::from_millionths(largest + 500_000),
            Err(CostError::TooLarge)
        );
        // The edge of the one addition: past it, an amount is too large and never wraps to a
        // small one.
        for millionths in [u128::MAX - 500_000, u128::MAX - 499_999, u128::MAX] {
            assert_eq!(
                Money::from_millionths(millionths),
                Err(CostError::TooLarge),
                "{millionths}"
            );
        }
    }

    #[test]
    fn money_is_read_from_a_decimal_number_of_dollars_by_the_one_rule() {
        let dollars = |text| Money::from_dollars(text).map(Money::micros);
        for (text, expected) in [
            ("229", 229_000_000),
            ("229.000000", 229_000_000),
            ("0.0123", 12_300),
            ("0.0000004999", 0),
            ("0.0000005", 1),
            ("0.00000149", 1),
            ("0.0000015", 2),
            ("1.2e-7", 0),
            ("5e-7", 1),
            ("5E-7", 1),
            ("1.5e+2", 150_000_000),
            ("1e2", 100_000_000),
            ("0e9999", 0),
            ("1e-9999", 0),
            ("0.12345678901234567890123456789", 123_457),
            ("9007199254.740991", MAX_EXACT),
            ("9007199254.7409914999", MAX_EXACT),
        ] {
            assert_eq!(dollars(text), Ok(expected), "{text}");
        }
        for (text, error) in [
            ("9007199254.7409915", CostError::TooLarge),
            ("1e9999", CostError::TooLarge),
            (
                "123456789012345678901234567890123456789012345",
                CostError::TooLarge,
            ),
            ("", CostError::NotDecimal),
            ("-1", CostError::NotDecimal),
            ("+1", CostError::NotDecimal),
            ("1.", CostError::NotDecimal),
            (".5", CostError::NotDecimal),
            ("1e", CostError::NotDecimal),
            ("1e12345", CostError::NotDecimal),
            ("1e+-2", CostError::NotDecimal),
            ("1.2.3", CostError::NotDecimal),
            ("1,5", CostError::NotDecimal),
            (" 1", CostError::NotDecimal),
            ("NaN", CostError::NotDecimal),
            ("inf", CostError::NotDecimal),
            ("0x10", CostError::NotDecimal),
            ("١", CostError::NotDecimal),
        ] {
            assert_eq!(Money::from_dollars(text), Err(error), "{text}");
        }
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn money_survives_its_text(money in money()) {
            let json = serde_json::to_string(&money).unwrap();
            prop_assert_eq!(serde_json::from_str::<Money>(&json).unwrap(), money);
        }

        #[test]
        fn money_survives_its_decimal_dollars(money in money()) {
            let text = format!("{}.{:06}", money.micros() / 1_000_000, money.micros() % 1_000_000);
            prop_assert_eq!(Money::from_dollars(&text), Ok(money));
        }
    }
}
