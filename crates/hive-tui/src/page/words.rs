//! The figures of the first screen as words: money, spans of time, shares and countdowns.
//!
//! The rules are those of the first screen that the test kit makes from the views of the mock
//! server (`hive_testkit::mock_api`, `screen.rs`), and the web UI (B17) writes a figure by the same
//! rules, so that a figure reads alike on every surface:
//!
//! - money: dollars and whole cents, cut and not rounded, `$18.40`. A sum that holds unpriced
//!   items adds ` +n unpriced`;
//! - a span of time: `<1m` under a minute, `47m` under an hour, and `3h12m` from an hour on, with
//!   no larger unit, so `30h05m`;
//! - a share: a whole percent, cut, `46%`;
//! - a countdown: the span from now to a time, or nothing where the time has passed.
//!
//! The words of a state stand here too where a state has no word of the API, so that each has one
//! home that the command line (B15) and the web UI (B17) take it from: [`NO_SESSION`].
//!
//! A span is cut to the minute, so a figure of time changes once a minute at most, and the
//! cockpit wakes once a minute when nothing else happens ([`crate::cockpit`]).

use hive_api::contract::views::CostSum;
use hive_core::account::Share;
use hive_core::time::{Duration, Timestamp};

/// The state of an agent that has not ended and whose current session has ended: it waits for its
/// next session, or for its end. The API names no such state of an agent (`AgentView::current`
/// names a session in the state `ended`), so every surface writes it with this word, in the dim
/// ink, and keeps `other` for a state of a later revision of the API.
pub const NO_SESSION: &str = "no session";

/// What RUNS says where it has no row: the list of the runs that ended today, asked from the start
/// of the day (`ended_since`), holds none. The words of the panel of runs are those of the web
/// shell (B17), case for case.
pub const NO_RUN: &str = "No run is live, and none ended today.";

/// What RUNS says where it has no row and yet the page of the runs that ended today was cut, which
/// an API that keeps its contract never answers: runs that ended today stand behind it, so the
/// panel says only that no run is live, and its last row says that more ended today.
pub const NO_RUN_LIVE: &str = "No run is live.";

/// The last row of RUNS where the page of the runs that ended today was cut: more runs ended today
/// than it holds, older by their trigger than every run on it.
pub const MORE_ENDED: &str = "More runs ended today than are shown here.";

/// What a panel says where a list of the API has more than the page that was read.
pub const MORE_NOT_READ: &str = "more not read";

/// The picker of projects, where the list of projects has more than the page that was read.
pub const MORE_PROJECTS: &str = "More projects are not read.";

/// A sum of money as the screen writes it: `$18.40`, or `$0.51 +1 unpriced`.
pub fn money(sum: &CostSum) -> String {
    let micros = sum.money.micros();
    let dollars = format!("${}.{:02}", micros / 1_000_000, micros % 1_000_000 / 10_000);
    match sum.unpriced.get() {
        0 => dollars,
        n => format!("{dollars} +{n} unpriced"),
    }
}

/// A span of time, cut to the minute: `<1m`, `47m`, `3h12m`.
pub fn span(duration: Duration) -> String {
    let minutes = duration.as_millis() / 60_000;
    match minutes {
        0 => "<1m".to_owned(),
        1..=59 => format!("{minutes}m"),
        _ => format!("{}h{:02}m", minutes / 60, minutes % 60),
    }
}

/// A share of a million as a whole percent, cut: `46%`.
pub fn percent(share: Share) -> String {
    format!("{}%", share.parts() / 10_000)
}

/// The span from `now` to `at`, or `None` where `at` has passed.
pub fn countdown(now: Timestamp, at: Timestamp) -> Option<String> {
    at.since(now).map(span)
}

/// The span from `since` to `now`, or `<1m` where `since` lies after `now`.
pub fn since(since: Timestamp, now: Timestamp) -> String {
    now.since(since).map_or_else(|| "<1m".to_owned(), span)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hive_core::cost::{Count, Money};
    use proptest::prelude::*;

    fn sum(micros: u64, unpriced: u64) -> CostSum {
        CostSum {
            money: Money::from_micros(micros).expect("an amount within the bounds of money"),
            unpriced: Count::new(unpriced).expect("a count within its bounds"),
        }
    }

    #[test]
    fn money_is_cut_to_the_cent_and_names_unpriced_items() {
        assert_eq!(
            money(&sum(18_409_999, 0)),
            "$18.40",
            "cut, never rounded up"
        );
        assert_eq!(money(&sum(0, 0)), "$0.00");
        assert_eq!(
            money(&sum(9_999, 0)),
            "$0.00",
            "less than a cent is cut away"
        );
        assert_eq!(money(&sum(510_000, 1)), "$0.51 +1 unpriced");
        assert_eq!(
            money(&sum(0, 3)),
            "$0.00 +3 unpriced",
            "a sum of unknown cost is never shown as nothing"
        );
        assert_eq!(money(&sum(251_000_000, 0)), "$251.00");
    }

    proptest! {
        #![proptest_config(hive_core::strategy::config())]

        #[test]
        fn a_span_is_cut_to_the_minute(millis in 0u64..400 * 3_600_000) {
            let duration = Duration::from_millis(millis).expect("a duration within its bounds");
            let minute = Duration::from_millis(millis - millis % 60_000)
                .expect("a duration within its bounds");
            prop_assert_eq!(span(duration), span(minute));
            let minutes = millis / 60_000;
            let want = match minutes {
                0 => "<1m".to_owned(),
                1..=59 => format!("{minutes}m"),
                _ => format!("{}h{:02}m", minutes / 60, minutes % 60),
            };
            prop_assert_eq!(span(duration), want);
            let later = Duration::from_millis(millis + 60_000).expect("a duration within its bounds");
            prop_assert_ne!(span(later), span(duration), "a minute more is another figure");
        }
    }
}
