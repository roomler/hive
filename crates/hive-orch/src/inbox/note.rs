//! The words of the inbox: the line of an item, which says what its wait costs.
//!
//! `Reviewer asks whether to keep the retry. 3 agents blocked. Cache cold in 9 min. Late answer
//! costs about $4.` The figures come from [`super::rank::Pressure`], and each part is left out
//! where it is none: no blocked agents, no cache at risk, nothing it costs.
//!
//! - **Who asks**: the role or the name of the agent that asked, and the question in the words it
//!   was asked, with its first letter small and its last mark dropped, so that it reads after
//!   `asks`. An item that Hive raised has no one who asks: its question stands alone.
//! - **The cache**: the minutes until the first blocked cache goes cold, rounded up, so that a
//!   cache that goes cold in 8 min 1 s reads `9 min`, and one that goes cold in less than a minute
//!   reads `1 min`.
//! - **The cost**: about the nearest whole dollar from one dollar, and about the nearest cent
//!   below. A cost under half a cent rounds to no cent, so the line says it costs `under a cent`.
//!   Where a cache at risk has no price, the line says the cost is at least that, or that Hive
//!   cannot price it where nothing at risk has a price.

use hive_core::cost::Money;
use hive_core::time::{Duration, Timestamp};

use super::rank::Pressure;

/// The figures of the line of one item.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Line {
    /// Who asks, by role or name, or `None` where Hive raised it.
    pub who: Option<String>,
    /// What it asks, as the question's words.
    pub asks: String,
    /// How many agents it blocks.
    pub blocked: usize,
    /// How long until the first blocked cache goes cold, within the horizon.
    pub cold_in: Option<Duration>,
    /// What a late answer costs, where anything.
    pub late_costs: Option<Money>,
    /// Whether a cache at risk has no price.
    pub unpriced: bool,
}

impl Line {
    /// The figures of an item's line from its pressure at `now`.
    pub fn of(who: Option<String>, asks: String, pressure: &Pressure, now: Timestamp) -> Self {
        Self {
            who,
            asks,
            blocked: pressure.blocked.len(),
            cold_in: pressure.cold_first.and_then(|cold_at| cold_at.since(now)),
            late_costs: (pressure.late_costs.micros() > 0).then_some(pressure.late_costs),
            unpriced: pressure.unpriced,
        }
    }
}

/// The line, in the words of the needs-you page.
pub fn line(line: &Line) -> String {
    let mut parts = Vec::new();
    let asks = line.asks.trim();
    parts.push(match &line.who {
        Some(who) => format!("{} asks {}.", capital(who.trim()), after_asks(asks)),
        None => format!("{}.", capital(without_mark(asks))),
    });
    match line.blocked {
        0 => {}
        1 => parts.push("1 agent blocked.".to_owned()),
        many => parts.push(format!("{many} agents blocked.")),
    }
    if let Some(cold_in) = line.cold_in {
        // A cache that is cold already is at risk no more, so the minutes are at least one.
        let minutes = cold_in.as_millis().div_ceil(60_000);
        parts.push(format!("Cache cold in {minutes} min."));
    }
    match (line.late_costs, line.unpriced) {
        (Some(cost), false) => parts.push(format!("Late answer costs {}.", about(cost))),
        (Some(cost), true) => {
            parts.push(format!("Late answer costs at least {}.", about(cost)));
        }
        (None, true) => parts.push("Late answer costs what Hive cannot price.".to_owned()),
        (None, false) => {}
    }
    parts.join(" ")
}

/// Money in the words of the line, after `costs`: about the nearest whole dollar from one dollar,
/// about the nearest cent below, and `under a cent` where that rounds to no cent.
fn about(money: Money) -> String {
    let micros = money.micros();
    if micros >= 1_000_000 {
        format!("about ${}", (micros + 500_000) / 1_000_000)
    } else {
        match (micros + 5_000) / 10_000 {
            0 => "under a cent".to_owned(),
            100.. => "about $1".to_owned(),
            cents => format!("about $0.{cents:02}"),
        }
    }
}

/// The question as it reads after `asks`: its first letter small, unless the first word is all
/// capitals, and its last mark dropped.
fn after_asks(asks: &str) -> String {
    let asks = without_mark(asks);
    let first_word = asks.split_whitespace().next().unwrap_or("");
    let shouts = first_word.chars().filter(|c| c.is_alphabetic()).count() > 1
        && first_word
            .chars()
            .filter(|c| c.is_alphabetic())
            .all(char::is_uppercase);
    let mut chars = asks.chars();
    match chars.next() {
        Some(first) if !shouts => first.to_lowercase().chain(chars).collect(),
        _ => asks.to_owned(),
    }
}

/// The words with the first letter a capital.
fn capital(words: &str) -> String {
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The words without the mark that ends them.
fn without_mark(words: &str) -> &str {
    words.trim_end_matches(['?', '.', '!']).trim_end()
}
