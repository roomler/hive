//! The figures of the first screen as words: money, spans of time, shares, countdowns, the windows
//! of a limit and burn rates, and the words of the states of a run and of a card.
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
//! - a countdown: the span from now to a time, or nothing where the time has passed;
//! - a window of a limit: `5h`, `wk`, or the name that the harness reported;
//! - the end of a window: `out in 2h10m` where a rate uses it up before its reset, [`FULL`] where
//!   it is used up, and never a time to run out that has passed; `reset at 12:00` where its reset
//!   time has passed;
//! - a burn rate: a share of its window an hour, cut, `12%/h`, and `<1%/h` above nothing and
//!   under one percent, as a span writes `<1m`, so that `0%/h` says only a share that did not
//!   grow; `-` where the readings give none.
//!
//! The words of the states of a run and of a card ([`run_state`], [`card_state`]) stand here too,
//! with a word of their own where a state has no word of the API ([`NO_SESSION`]), and so does the
//! mark of a limit by its share ([`limit_mark`]), past [`WARN_ABOVE`] or [`ALARM_ABOVE`], so
//! that each has one home that the command line (B15) and the web UI (B17) take it from. The
//! states are made from the views of the API by [`RunState::of`] and [`CardState::of`]. The
//! cockpit gives each its ink where it draws it.
//!
//! A span is cut to the minute, so a figure of time changes once a minute at most, and the
//! cockpit wakes once a minute when nothing else happens ([`crate::cockpit`]).

use std::num::NonZeroU32;

use hive_api::contract::views::{CostSum, SanitizerState, SecretsToRotate};
use hive_core::account::{LimitWindow, Share};
use hive_core::spine::{AgentOutcome, RunOutcome};
use hive_core::time::{Duration, Timestamp};

use super::zone::Zone;
use super::{CardState, RunState};

/// A share above which a limit is marked as needing a look soon, in parts of a million.
pub const WARN_ABOVE: u32 = 750_000;

/// A share above which a limit is marked as needing the person now, in parts of a million.
pub const ALARM_ABOVE: u32 = 950_000;

/// What a window of a limit reads as where it is used up: its share is whole, or the time at
/// which a rate uses it up has come.
pub const FULL: &str = "full";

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

/// What RUNS says in the place of its rows where it shows no run and empty ones were left out.
pub const NO_RUN_SHOWN: &str = "No run to show.";

/// What the title of RUNS says after how many empty runs were left out, in which nothing was asked:
/// the command that lists them.
pub const EMPTY_LEFT_OUT: &str = "empty left out: hive runs --empty";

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

/// What the installation says of its sanitizer, at `now`, a text for each thing: that it is closed, for how
/// long, what that costs and what the person does, before the reason, so that a cut loses the end of the
/// reason alone, which `hive doctor` says whole. A state that this build does not show, as one of a later
/// revision, is said as one, and not taken for an open sanitizer. The secrets to rotate have words of their
/// own ([`rotate`]).
pub fn sanitizer(state: &SanitizerState, now: Timestamp) -> Vec<String> {
    let said = match &state.closed {
        None if state.rotate.is_some() => return Vec::new(),
        Some(closed) => format!(
            "Sanitizer closed {}, no body stored: make the vault answer (hive doctor). Why: {}",
            since(closed.since, now),
            closed.why
        ),
        None => {
            "The daemon says something of the sanitizer that this build does not show: a newer hive shows it."
                .to_owned()
        }
    };
    vec![said]
}

/// The words of the secrets that a person has to rotate, or `None` where there is none: the first of them as
/// `named` writes them, how many more there are, what the person runs and when, and that the line goes then.
/// What the person runs stands before the rest, so that a cut loses that alone.
///
/// The daemon says it until the log holds that each was rotated. An item of the inbox says how a model came to
/// read one, and closes with any answer. So this line says what ends it, which no answer does.
pub fn rotate(secrets: &SecretsToRotate, named: &[String]) -> Option<String> {
    let given = usize::try_from(secrets.count).unwrap_or(usize::MAX);
    let count = given.max(secrets.first.len());
    let more = count.saturating_sub(named.len());
    let which = match (named, more) {
        ([], 0) => return None,
        ([], 1) => "1 secret".to_owned(),
        ([], _) => format!("{more} secrets"),
        ([one], 0) => one.clone(),
        ([before @ .., last], 0) => format!("{} and {last}", before.join(", ")),
        (all, _) => format!("{} and {more} more", all.join(", ")),
    };
    let goes = if count == 1 { "it is" } else { "they are" };
    Some(format!(
        "Rotate {which}: hive secrets rotated <handle>, once the source has a new value. This line goes when {goes} rotated."
    ))
}

/// The words of the events of the log that are not known, as where a disk lost what they said: how many they are, what may be
/// among them and the command that names them, and then what holds until each is known. Two rows of
/// [`crate::draw::NARROWEST`] columns hold them whole below a million events, and one row holds the command.
///
/// The web UI says the same. A person who is asked nothing reads here why nothing starts, so the words
/// promise no question: Hive asks about a worker only where the router holds workers.
pub fn lost(events: NonZeroU32) -> String {
    let (count, them) = match events.get() {
        1 => ("1 log event".to_owned(), "it"),
        events => (format!("{events} log events"), "them"),
    };
    format!(
        "{count} not known, maybe your stop or a limit: hive db check names {them}. Meanwhile Hive starts nothing on its own, and a launch needs your yes."
    )
}

/// A window of a limit: `5h`, `wk`, or the name that the harness reported.
pub fn window(window: &LimitWindow) -> String {
    match window {
        LimitWindow::FiveHour {} => "5h".to_owned(),
        LimitWindow::Weekly {} => "wk".to_owned(),
        LimitWindow::Reported { name } => name.as_str().to_owned(),
    }
}

/// When a window runs out, beside its share: `out in 2h10m` where a rate uses it up at a time to
/// come, [`FULL`] where that time has come, or where no rate gives one and the share is whole, and
/// `None` where neither says so. A time to run out that has passed reads [`FULL`], and never as a
/// time gone by.
pub fn runs_out(used_now: Share, used_up_at: Option<Timestamp>, now: Timestamp) -> Option<String> {
    match used_up_at {
        Some(at) => Some(
            countdown(now, at)
                .filter(|_| at > now)
                .map_or_else(|| FULL.to_owned(), |left| format!("out in {left}")),
        ),
        None if used_now == Share::WHOLE => Some(FULL.to_owned()),
        None => None,
    }
}

/// The reset of a window whose reset time has passed: `reset at 12:00`, the time of day of `at`
/// in the zone of the installation.
pub fn reset_at(zone: &Zone, at: Timestamp) -> String {
    format!("reset at {}", zone.clock(at))
}

/// A burn rate, a share of its window an hour, cut: `12%/h`, `<1%/h` above nothing and under one
/// percent, `0%/h` where the share did not grow, or `-` where the readings give none.
pub fn burn(rate: Option<Share>) -> String {
    match rate {
        None => "-".to_owned(),
        Some(share) if share > Share::ZERO && share.parts() < 10_000 => "<1%/h".to_owned(),
        Some(share) => format!("{}/h", percent(share)),
    }
}

/// How a limit is marked by its share used ([`limit_mark`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LimitMark {
    /// Past [`WARN_ABOVE`]: it needs a look soon.
    Warn,
    /// Past [`ALARM_ABOVE`]: it needs the person now.
    Alarm,
}

/// The mark of a limit that is used this much: [`LimitMark::Alarm`] above [`ALARM_ABOVE`],
/// [`LimitMark::Warn`] above [`WARN_ABOVE`], and none at or under it. A share at a threshold is
/// not above it.
pub fn limit_mark(used: Share) -> Option<LimitMark> {
    if used.parts() > ALARM_ABOVE {
        Some(LimitMark::Alarm)
    } else if used.parts() > WARN_ABOVE {
        Some(LimitMark::Warn)
    } else {
        None
    }
}

/// What a run's state reads as where no zone is at hand: `running`, `needs you`,
/// `needs you (3)`, `quiet`, or how it ended. [`run_state_in`] gives the times as well.
pub fn run_state(state: RunState) -> String {
    match state {
        RunState::Running => "running".to_owned(),
        RunState::NeedsYou(1) => "needs you".to_owned(),
        RunState::NeedsYou(n) => format!("needs you ({n})"),
        RunState::Quiet { .. } => "quiet".to_owned(),
        RunState::Closed(_) => "closed".to_owned(),
        RunState::Ended(outcome) => match outcome {
            RunOutcome::Met => "met",
            RunOutcome::GivenUp => "given up",
            RunOutcome::Failed => "failed",
            RunOutcome::Stopped => "stopped",
            RunOutcome::Closed => "closed",
            RunOutcome::NotStarted => "not started",
        }
        .to_owned(),
    }
}

/// What a run's state reads as, with its times in `zone`: a run started by hand whose sessions
/// all ended reads `quiet since 14:02, closes 15:02`, and once it closed `closed 15:02`. Every
/// other state reads as [`run_state`] has it.
pub fn run_state_in(zone: &Zone, state: RunState) -> String {
    match state {
        RunState::Quiet { since, closes_at } => format!(
            "quiet since {}, closes {}",
            zone.clock(since),
            zone.clock(closes_at)
        ),
        RunState::Closed(at) => format!("closed {}", zone.clock(at)),
        _ => run_state(state),
    }
}

/// What a card's state reads as: the state of its current session, `WAITING 12m` where it waits
/// for the person, [`NO_SESSION`], or how it ended.
pub fn card_state(state: &CardState) -> String {
    match state {
        CardState::Starting => "starting".to_owned(),
        CardState::Running => "running".to_owned(),
        CardState::Idle => "idle".to_owned(),
        CardState::Waiting(since) => format!("WAITING {since}"),
        CardState::Compacting => "compacting".to_owned(),
        CardState::Lost => "lost".to_owned(),
        CardState::NoSession => NO_SESSION.to_owned(),
        CardState::Ended(AgentOutcome::Done) => "done".to_owned(),
        CardState::Ended(AgentOutcome::Stopped) => "stopped".to_owned(),
        CardState::Ended(AgentOutcome::Closed) => "closed".to_owned(),
        CardState::Other => "other".to_owned(),
    }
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

    fn share(parts: u32) -> Share {
        Share::per_million(parts).expect("a share within the whole")
    }

    #[test]
    fn a_window_is_named_by_its_kind_or_by_the_name_that_the_harness_reported() {
        assert_eq!(window(&LimitWindow::FiveHour {}), "5h");
        assert_eq!(window(&LimitWindow::Weekly {}), "wk");
        let name = hive_core::id::ExternalId::from_reported("seven_day").expect("a name");
        assert_eq!(window(&LimitWindow::Reported { name }), "seven_day");
    }

    #[test]
    fn a_burn_rate_is_a_whole_percent_an_hour_and_a_dash_where_there_is_none() {
        assert_eq!(burn(Some(share(129_999))), "12%/h", "cut, never rounded up");
        assert_eq!(burn(Some(Share::ZERO)), "0%/h", "a share that did not grow");
        for parts in [1, 5_952, 9_999] {
            assert_eq!(
                burn(Some(share(parts))),
                "<1%/h",
                "a rate above nothing is never shown as nothing: {parts} parts"
            );
        }
        assert_eq!(burn(Some(share(10_000))), "1%/h");
        assert_eq!(burn(Some(Share::WHOLE)), "100%/h");
        assert_eq!(
            burn(None),
            "-",
            "a rate that the readings do not give is never shown as nothing"
        );
    }

    #[test]
    fn every_state_of_a_run_and_of_a_card_has_its_word() {
        for (state, word) in [
            (RunState::Running, "running"),
            (RunState::NeedsYou(1), "needs you"),
            (RunState::NeedsYou(3), "needs you (3)"),
            (RunState::Ended(RunOutcome::Met), "met"),
            (RunState::Ended(RunOutcome::GivenUp), "given up"),
            (RunState::Ended(RunOutcome::Failed), "failed"),
            (RunState::Ended(RunOutcome::Stopped), "stopped"),
            (RunState::Ended(RunOutcome::Closed), "closed"),
            (RunState::Ended(RunOutcome::NotStarted), "not started"),
        ] {
            assert_eq!(run_state(state), word, "{state:?}");
            assert_eq!(run_state_in(&Zone::utc(), state), word, "{state:?}");
        }
        // A run started by hand that went quiet, and one that closed: with their times in a zone,
        // and in short where no zone is at hand.
        let at = |text: &str| text.parse::<Timestamp>().expect("a time of the test");
        let quiet = RunState::Quiet {
            since: at("2030-01-04T09:32:00.000Z"),
            closes_at: at("2030-01-04T10:32:00.000Z"),
        };
        let closed = RunState::Closed(at("2030-01-04T08:30:00.000Z"));
        let vienna = Zone::named("Europe/Vienna").expect("a zone of the database");
        for (state, short, in_utc, in_vienna) in [
            (
                quiet,
                "quiet",
                "quiet since 09:32, closes 10:32",
                "quiet since 10:32, closes 11:32",
            ),
            (closed, "closed", "closed 08:30", "closed 09:30"),
        ] {
            assert_eq!(run_state(state), short, "{state:?}");
            assert_eq!(run_state_in(&Zone::utc(), state), in_utc, "{state:?}");
            assert_eq!(run_state_in(&vienna, state), in_vienna, "{state:?}");
        }
        for (state, word) in [
            (CardState::Starting, "starting"),
            (CardState::Running, "running"),
            (CardState::Idle, "idle"),
            (CardState::Waiting("12m".to_owned()), "WAITING 12m"),
            (CardState::Compacting, "compacting"),
            (CardState::Lost, "lost"),
            (CardState::NoSession, NO_SESSION),
            (CardState::Ended(AgentOutcome::Done), "done"),
            (CardState::Ended(AgentOutcome::Stopped), "stopped"),
            (CardState::Ended(AgentOutcome::Closed), "closed"),
            (CardState::Other, "other"),
        ] {
            assert_eq!(card_state(&state), word, "{state:?}");
        }
    }

    #[test]
    fn a_limit_is_marked_for_a_look_before_it_is_marked_for_the_person() {
        assert!(share(WARN_ABOVE) < share(ALARM_ABOVE));
        assert!(
            share(ALARM_ABOVE) < Share::WHOLE,
            "a used-up window is past both"
        );
        for (parts, mark) in [
            (0, None),
            (WARN_ABOVE, None),
            (WARN_ABOVE + 1, Some(LimitMark::Warn)),
            (ALARM_ABOVE, Some(LimitMark::Warn)),
            (ALARM_ABOVE + 1, Some(LimitMark::Alarm)),
            (Share::WHOLE.parts(), Some(LimitMark::Alarm)),
        ] {
            assert_eq!(
                limit_mark(share(parts)),
                mark,
                "{parts} parts: a share at a threshold is not above it"
            );
        }
    }

    fn at(text: &str) -> Timestamp {
        text.parse().expect("a time of the test")
    }

    #[test]
    fn a_window_runs_out_at_a_time_to_come_and_reads_full_once_it_has_come() {
        let now = at("2030-01-04T10:00:00.000Z");
        let half = share(500_000);
        assert_eq!(
            runs_out(half, Some(at("2030-01-04T12:10:30.000Z")), now).as_deref(),
            Some("out in 2h10m")
        );
        assert_eq!(
            runs_out(half, Some(at("2030-01-04T10:00:30.000Z")), now).as_deref(),
            Some("out in <1m")
        );
        for gone in ["2030-01-04T10:00:00.000Z", "2030-01-04T09:00:00.000Z"] {
            assert_eq!(
                runs_out(half, Some(at(gone)), now).as_deref(),
                Some(FULL),
                "a time to run out that has come reads full, never a time gone by: {gone}"
            );
        }
        assert_eq!(
            runs_out(Share::WHOLE, None, now).as_deref(),
            Some(FULL),
            "a whole share with no rate"
        );
        assert_eq!(runs_out(half, None, now), None, "no rate, and room left");
    }

    #[test]
    fn a_reset_reads_at_the_time_of_day_in_the_zone_of_the_installation() {
        let reset = at("2030-01-04T11:00:00.000Z");
        assert_eq!(reset_at(&Zone::utc(), reset), "reset at 11:00");
        let vienna = Zone::named("Europe/Vienna").expect("a zone of the database");
        assert_eq!(reset_at(&vienna, reset), "reset at 12:00");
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
