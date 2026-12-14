//! Generators of money, tokens, billing and prices.

use proptest::prelude::*;

use crate::cost::{
    BillingFields, CacheLifetime, CacheWrite, Condition, Count, MAX_EXACT, Money, PriceTableFields,
    TokenClass, TokenCountFields, TokenCounts, TokenRow, UseCount, UseRow,
};
use crate::id::ExternalId;
use crate::time::{Duration, Timestamp};

use super::timestamp;

/// Any amount of money.
pub fn money() -> impl Strategy<Value = Money> {
    (0..=MAX_EXACT).prop_map(|micros| Money::from_micros(micros).unwrap())
}

/// The lifetimes the cache is written with: five minutes, an hour, and one a provider may add.
pub(super) fn lifetime() -> impl Strategy<Value = CacheLifetime> {
    prop_oneof![Just(300_000_u64), Just(3_600_000), 1..86_400_000_u64]
        .prop_map(|millis| CacheLifetime::new(Duration::from_millis(millis).unwrap()).unwrap())
}

/// Any class of tokens.
pub fn token_class() -> impl Strategy<Value = TokenClass> {
    prop_oneof![
        Just(TokenClass::Input {}),
        Just(TokenClass::Output {}),
        Just(TokenClass::CacheRead {}),
        lifetime().prop_map(|lifetime| TokenClass::CacheWrite { lifetime }),
    ]
}

/// The count of `n`, which the caller draws within its bounds: from `LEAST` to 2^53 - 1. It panics
/// on a number outside them.
pub fn count<const LEAST: u64>(n: u64) -> Count<LEAST> {
    Count::new(n).expect("a count within its bounds")
}

/// Any count from `LEAST`: mostly small, and now and then the largest.
pub fn any_count<const LEAST: u64>() -> impl Strategy<Value = Count<LEAST>> {
    prop_oneof![8 => LEAST..1_000_000_u64, 1 => Just(MAX_EXACT)].prop_map(count)
}

/// The fields of a count of tokens, which may break its rules: writes out of order and twice for
/// one lifetime. A count keeps its own bounds by its type.
pub fn any_token_count_fields() -> impl Strategy<Value = TokenCountFields> {
    let write =
        (lifetime(), any_count()).prop_map(|(lifetime, tokens)| CacheWrite { lifetime, tokens });
    let writes = proptest::collection::vec(write, 0..4);
    (any_count(), any_count(), any_count(), writes).prop_map(
        |(input, output, cache_read, cache_write)| TokenCountFields {
            input,
            output,
            cache_read,
            cache_write,
        },
    )
}

/// Any count of tokens that keeps its rules, each count below a thousand million.
pub fn token_counts() -> impl Strategy<Value = TokenCounts> {
    let n = || 0..1_000_000_000_u64;
    let writes = proptest::collection::btree_map(lifetime(), 1..1_000_000_000_u64, 0..3);
    (n(), n(), n(), writes).prop_map(|(input, output, cache_read, writes)| {
        let cache_write = writes
            .into_iter()
            .map(|(lifetime, tokens)| CacheWrite {
                lifetime,
                tokens: count(tokens),
            })
            .collect();
        let fields = TokenCountFields {
            input: count(input),
            output: count(output),
            cache_read: count(cache_read),
            cache_write,
        };
        TokenCounts::new(fields).unwrap()
    })
}

/// A word of a billing, from a few, so that two of them are often the same.
fn billing_word() -> impl Strategy<Value = ExternalId> {
    prop::sample::select(vec!["speed", "service_tier", "inference_geo", "fast", "us"])
        .prop_map(|word| ExternalId::try_from(word.to_owned()).unwrap())
}

/// Any condition, from a few names and settings.
fn condition() -> impl Strategy<Value = Condition> {
    (billing_word(), billing_word()).prop_map(|(name, setting)| Condition { name, setting })
}

/// The fields of a billing, which may break its rules: conditions or uses out of order or twice.
/// A count of a use is drawn now and then as 0 or past the largest, which its type refuses, and
/// such a draw is dropped.
pub fn any_billing_fields() -> impl Strategy<Value = BillingFields> {
    let n = prop_oneof![1 => Just(0), 8 => 1..1000_u64, 1 => Just(MAX_EXACT + 1)];
    let conditions = proptest::collection::vec(condition(), 0..3);
    let uses = proptest::collection::vec((billing_word(), n), 0..3);
    (conditions, uses).prop_filter_map("a count outside its bounds", |(conditions, uses)| {
        let uses = uses
            .into_iter()
            .map(|(unit, n)| Count::new(n).ok().map(|count| UseCount { unit, count }))
            .collect::<Option<Vec<_>>>()?;
        Some(BillingFields { conditions, uses })
    })
}

/// The fields of a price table, which may price one key twice from one time, name a condition
/// twice or out of order, or set a threshold past the largest.
pub fn any_price_table_fields() -> impl Strategy<Value = PriceTableFields> {
    let model = prop::sample::select(vec!["opus", "sonnet"]);
    let from = || {
        prop::sample::select(vec![0_i64, 1_000, 2_000])
            .prop_map(|millis| Timestamp::from_unix_millis(millis).unwrap())
    };
    let price = || (0..100_000_000_u64).prop_map(|micros| Money::from_micros(micros).unwrap());
    let above = proptest::option::of(prop_oneof![
        8 => Just(100_000_u64),
        1 => Just(MAX_EXACT + 1),
    ]);
    let conditions = proptest::collection::vec(condition(), 0..2);
    let token_row = (model, token_class(), conditions, above, from(), price()).prop_map(
        |(model, class, conditions, prompt_above, from, per_million)| TokenRow {
            model: model.to_owned().try_into().unwrap(),
            class,
            conditions,
            prompt_above,
            from,
            per_million,
        },
    );
    let use_row = (billing_word(), from(), price()).prop_map(|(unit, from, per_million)| UseRow {
        unit,
        from,
        per_million,
    });
    let neutral = proptest::collection::vec(condition(), 0..3);
    let rows = (
        proptest::collection::vec(token_row, 0..8),
        proptest::collection::vec(use_row, 0..3),
    );
    (timestamp(), neutral, rows).prop_map(|(as_of, neutral, (tokens, uses))| PriceTableFields {
        as_of,
        neutral,
        tokens,
        uses,
    })
}
