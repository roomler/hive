//! The numbers behind a decision: what it costs to go on in the same session, and what the rotation
//! costs (`docs/concepts/rotation.md`: Hive shows both).
//!
//! Each number is that of the requests that differ between the two. Going on takes one request that
//! reads the context from a warm cache, or writes it again on a cold one. A rotation takes the
//! first request of the next session, which writes what every session starts with and the handoff
//! or the pack, and before it, where the agent is asked for a handoff, one more turn of the old
//! session. The words of the next prompt and the answer to it cost the same either way, and stand
//! in neither.
//!
//! The tokens of a text that no model read yet are an estimate ([`tokens_of`]), and so is the
//! length of a handoff that is not written yet ([`HANDOFF`]). The numbers are to be shown, and no
//! decision reads them: the sizes decide ([`super::decide`]).

use hive_core::cost::{
    Billing, BillingFields, CacheLifetime, CacheWrite, Condition, CostError, Count, Money,
    PriceTable, TokenCountFields, TokenCounts,
};
use hive_core::placement::DialSetting;
use hive_core::time::Timestamp;

use super::decide::Way;

/// The tokens that a handoff is taken for before it is written.
pub const HANDOFF: u64 = 3_000;

/// The tokens that a text is taken for: one for each four bytes, rounded up.
pub fn tokens_of(text: &str) -> u64 {
    u64::try_from(text.len().div_ceil(4)).unwrap_or(u64::MAX)
}

/// The sizes, in tokens.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sizes {
    /// The context of the session.
    pub context: u64,
    /// What a session of this agent starts with before its brief: its tools and its instructions.
    /// The first request of the session tells it.
    pub start: u64,
    /// The handoff or the pack.
    pub carried: u64,
}

/// The prices that a request is held against.
#[derive(Clone, Copy, Debug)]
pub struct Prices<'a> {
    /// The table.
    pub table: &'a PriceTable,
    /// When.
    pub at: Timestamp,
    /// The model.
    pub model: &'a DialSetting,
    /// The conditions of its requests that a price depends on.
    pub conditions: &'a [Condition],
    /// The lifetime that its requests write to the cache with.
    pub lifetime: CacheLifetime,
}

/// What some requests take.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Cost {
    /// Their tokens, by class.
    pub tokens: TokenCounts,
    /// What they cost, or why the table does not say.
    pub money: Result<Money, CostError>,
}

/// The two numbers of a decision.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Numbers {
    /// To go on in the same session.
    pub resume: Cost,
    /// To go on by the way decided. The same as [`Numbers::resume`] where that is a resume.
    pub rotation: Cost,
}

/// The two numbers of a way: for a session whose cache is `warm` or not and whose requests cost
/// `now`, and a next generation whose requests cost `next`. An error where a size is past what a
/// count holds.
pub fn numbers(
    way: Way,
    warm: bool,
    sizes: Sizes,
    now: &Prices<'_>,
    next: &Prices<'_>,
) -> Result<Numbers, CostError> {
    let resume = request(now, warm, sizes.context, 0)?;
    let fresh = |carried: u64| request(next, false, sizes.start.saturating_add(carried), 0);
    let rotation = match way {
        Way::Resume => resume.clone(),
        Way::Ask => {
            let asked = request(now, warm, sizes.context, sizes.carried)?;
            both(asked, fresh(sizes.carried)?)?
        }
        Way::Latest | Way::Pack => fresh(sizes.carried)?,
    };
    Ok(Numbers { resume, rotation })
}

/// One request that reads `context` from the cache where that is warm and writes it otherwise, and
/// answers with `output`.
fn request(prices: &Prices<'_>, warm: bool, context: u64, output: u64) -> Result<Cost, CostError> {
    let mut fields = TokenCountFields {
        output: Count::new(output)?,
        ..TokenCountFields::default()
    };
    if warm {
        fields.cache_read = Count::new(context)?;
    } else if context > 0 {
        fields.cache_write = vec![CacheWrite {
            lifetime: prices.lifetime,
            tokens: Count::new(context)?,
        }];
    }
    let tokens = TokenCounts::new(fields)?;
    let billing = Billing::new(BillingFields {
        conditions: prices.conditions.to_vec(),
        uses: Vec::new(),
    })?;
    let money = prices
        .table
        .cost(prices.model, prices.at, &tokens, &billing);
    Ok(Cost { tokens, money })
}

/// Two requests together. Each is priced as one, and the money is the sum.
fn both(first: Cost, second: Cost) -> Result<Cost, CostError> {
    Ok(Cost {
        tokens: first.tokens.checked_add(&second.tokens)?,
        money: first
            .money
            .and_then(|first| first.checked_add(second.money?)),
    })
}

#[cfg(test)]
mod tests;
