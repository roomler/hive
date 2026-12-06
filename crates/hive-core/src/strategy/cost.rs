//! Generators of money, tokens, billing and prices.

use proptest::prelude::*;

use crate::cost::{
    CacheLifetime, CacheWrite, MAX_EXACT, Money, TokenClass, TokenCountFields, TokenCounts,
};
use crate::time::Duration;

/// Any amount of money.
pub fn money() -> impl Strategy<Value = Money> {
    (0..=MAX_EXACT).prop_map(|micros| Money::from_micros(micros).unwrap())
}

/// The lifetimes the cache is written with: five minutes, an hour, and one a provider may add.
fn lifetime() -> impl Strategy<Value = CacheLifetime> {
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

/// The fields of a count of tokens, which may break its rules: writes out of order, twice for one
/// lifetime, of zero tokens, and counts past the largest.
pub fn any_token_count_fields() -> impl Strategy<Value = TokenCountFields> {
    let count = || prop_oneof![8 => 0..1_000_000_u64, 1 => Just(MAX_EXACT + 1)];
    let write =
        (lifetime(), 0..1000_u64).prop_map(|(lifetime, tokens)| CacheWrite { lifetime, tokens });
    let writes = proptest::collection::vec(write, 0..4);
    (count(), count(), count(), writes).prop_map(|(input, output, cache_read, cache_write)| {
        TokenCountFields {
            input,
            output,
            cache_read,
            cache_write,
        }
    })
}

/// Any count of tokens that keeps its rules, each count below a thousand million.
pub fn token_counts() -> impl Strategy<Value = TokenCounts> {
    let count = || 0..1_000_000_000_u64;
    let writes = proptest::collection::btree_map(lifetime(), 1..1_000_000_000_u64, 0..3);
    (count(), count(), count(), writes).prop_map(|(input, output, cache_read, writes)| {
        let cache_write = writes
            .into_iter()
            .map(|(lifetime, tokens)| CacheWrite { lifetime, tokens })
            .collect();
        let fields = TokenCountFields {
            input,
            output,
            cache_read,
            cache_write,
        };
        TokenCounts::new(fields).unwrap()
    })
}
