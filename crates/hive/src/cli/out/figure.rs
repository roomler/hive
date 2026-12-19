//! The figures of the command line as words: money, a span of time, a share, a countdown, a
//! window of a limit and its end, a burn rate, the states of a run and of a card, and the mark of a
//! limit.
//!
//! **One home.** A figure reads the same on the three surfaces, so its words have one home in Rust,
//! `hive_tui::page::words`, the module of the terminal cockpit (B16), and the web UI writes them by
//! the rules of its module doc (B17). This module is the one door of the command line to it and
//! holds no rule of its own: it gives the words of that module as they are. A test of the command
//! line (`no_figure_is_written_outside_the_one_home`) reads the sources under `crates/hive/src/cli/`
//! and fails where another source reaches that module past this door, writes a figure by hand (a
//! division of micros, of millis into minutes, or of parts of a million, or a share of a mark),
//! holds a word of that module as a literal of its own, or makes the state of a run or of a card
//! from the views in place of `RunState::of` and `CardState::of`. A source of another block that
//! held a figure by hand when the join took it stands in a list of the test with what it waits on.
//!
//! - money: dollars and whole cents, cut, `$18.40`; with unpriced requests ` +n unpriced`, so an
//!   unknown cost is never shown as nothing (B10's D13);
//! - a span: `<1m`, `47m`, `3h12m`, `30h05m`;
//! - a share: a whole percent, cut, `46%`;
//! - a countdown: the span from the time of the answer to a time, or none where it has passed;
//! - a window: `5h`, `wk`, or the name that the harness reported;
//! - the end of a window: `out in 20m`, `full` where it is used up and never a time to run out
//!   that has passed, and `reset at 07:50` where its reset time has passed;
//! - a burn rate: a share an hour, `12%/h`, `<1%/h` above nothing and under one percent, or `-`
//!   where there is none (B10's D16);
//! - the state of a run, `needs you (2)`, and with its times in a zone `quiet since 14:02, closes
//!   15:02` and `closed 15:02` for a run started by hand, and of a card, `WAITING 12m`, in the
//!   cockpit's words, of the states that `hive_tui::page::RunState::of` and `CardState::of` make
//!   from the views;
//! - the mark of a limit by its share, past 75 % and past 95 %.

pub use hive_tui::page::words::{
    FULL, LimitMark, burn, card_state, countdown, limit_mark, money, percent, reset_at, run_state,
    run_state_in, runs_out, since, span, window,
};

#[cfg(test)]
mod tests {
    use hive_core::account::{LimitWindow, Share};
    use hive_core::spine::RunOutcome;
    use hive_core::time::Timestamp;
    use hive_tui::page::zone::Zone;
    use hive_tui::page::{CardState, RunState};

    use super::*;
    use crate::cli::out::{own_sources, sources_of};

    /// What a figure written by hand looks like: a sum read in micro-dollars, a share read in
    /// parts of a million, a span read in milliseconds, the numbers that divide them, and the shares
    /// of the marks of a limit.
    const BY_HAND: &[&str] = &[
        ".micros()",
        ".parts()",
        ".as_millis()",
        "1_000_000",
        "1000000",
        "10_000",
        "60_000",
        "60000",
        "3_600_000",
        "750_000",
        "950_000",
    ];

    /// The sources of another block that hold a figure by hand when the join takes them, each with
    /// what it waits on. The test passes over their figures by hand, and holds them to every other
    /// rule; it fails once such a source holds none, so that its line goes.
    const WAITING: &[(&str, &str)] = &[
        (
            "router/report.rs",
            "B19 writes money rounded half up with commas (dollars, saving), where the home cuts it \
             (money): the report takes its words from the home, or the home gains the word it lacks",
        ),
        (
            "router/view.rs",
            "the daemon makes the items of router.sessions here (B19), and adds money in \
             micro-dollars, a sum and no figure: it waits for B19 to move it to the daemon",
        ),
    ];

    /// What a source holds that makes the state of a run or of a card from the views by hand: the
    /// rule of `RunState::of` and of `CardState::of` in the home, which no source of the command
    /// line copies. A source may read a state, for its mark, and makes none.
    const MADE: &[&str] = &[
        "RunState::Running",
        "RunState::Ended(",
        "CardState::Ended(",
        "CardState::NoSession",
    ];

    /// The words of the one home that are no word of the API and no heading of a look, each as a
    /// literal of a source would hold it, with a word of the home that holds it: a source that
    /// holds one has copied it.
    fn copies() -> Vec<(&'static str, String)> {
        let earlier = Timestamp::from_unix_millis(0).expect("a time");
        let later = Timestamp::from_unix_millis(3_600_000).expect("a time");
        vec![
            ("\"needs you (", run_state(RunState::NeedsYou(2))),
            (
                "\"given up\"",
                run_state(RunState::Ended(RunOutcome::GivenUp)),
            ),
            (
                "\"not started\"",
                run_state(RunState::Ended(RunOutcome::NotStarted)),
            ),
            (
                "\"WAITING ",
                card_state(&CardState::Waiting("12m".to_owned())),
            ),
            ("\"no session\"", card_state(&CardState::NoSession)),
            ("\"5h\"", window(&LimitWindow::FiveHour {})),
            ("\"wk\"", window(&LimitWindow::Weekly {})),
            ("/h\"", burn(Some(Share::ZERO))),
            ("\"<1%", burn(Some(Share::per_million(1).expect("a share")))),
            ("\"full\"", FULL.to_owned()),
            (
                "\"out in ",
                runs_out(Share::WHOLE, Some(later), earlier).unwrap_or_default(),
            ),
            ("\"reset at ", reset_at(&Zone::utc(), earlier)),
        ]
    }

    #[test]
    fn no_figure_is_written_outside_the_one_home() {
        let copies = copies();
        for (literal, word) in &copies {
            assert!(
                word.contains(literal.trim_matches('"')),
                "{literal} is a word of the home: {word:?}"
            );
        }
        let mut found = Vec::new();
        let waiting: Vec<&str> = WAITING.iter().map(|(source, _)| *source).collect();
        for (name, text) in own_sources().into_iter().chain(sources_of(&waiting)) {
            if name == "out/figure.rs" {
                continue;
            }
            if text.contains("page::words") {
                found.push(format!("{name}: page::words, past the door"));
            }
            let by_hand: Vec<&str> = BY_HAND
                .iter()
                .copied()
                .filter(|figure| text.contains(figure))
                .collect();
            match WAITING.iter().find(|(waiting, _)| *waiting == name) {
                Some(_) if by_hand.is_empty() => found.push(format!(
                    "{name}: holds no figure by hand now, so its line of WAITING goes"
                )),
                Some(_) => {}
                None => found.extend(by_hand.iter().map(|figure| format!("{name}: {figure}"))),
            }
            for (literal, _) in &copies {
                if text.contains(literal) {
                    found.push(format!("{name}: {literal}, a word of the home"));
                }
            }
            for made in MADE {
                if text.contains(made) {
                    found.push(format!("{name}: {made}, a state made past the home"));
                }
            }
        }
        assert_eq!(
            found,
            Vec::<String>::new(),
            "a figure is written by the door of out/figure.rs, and by nothing else"
        );
    }
}
