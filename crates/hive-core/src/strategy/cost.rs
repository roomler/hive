//! Generators of money, tokens, billing and prices.

use proptest::prelude::*;

use crate::cost::{MAX_EXACT, Money};

/// Any amount of money.
pub fn money() -> impl Strategy<Value = Money> {
    (0..=MAX_EXACT).prop_map(|micros| Money::from_micros(micros).unwrap())
}
