//! A finding in words: one sentence from its detector and its numbers, as `hive detect` prints it.
//!
//! The words are made from the record, never stored, so a finding recorded without a statement
//! reads the same in every build that knows its detector. A detector that this build does not know
//! reads as its name alone, as the route of the findings says of its sentence
//! (`FindingView::statement` of `hive-api`).
//!
//! A number is written from its whole value, with no float on the way: money to the cent, a share
//! to a tenth of a per cent, each rounded half up, and a span of time to its whole units.

use super::{Found, Measure};

/// One sentence of a finding: the words of its detector, found among [`all`] by its name, or the
/// name of the detector alone for a detector that this build does not know, such as one of a
/// later build, whose numbers this build cannot say.
///
/// [`all`]: crate::detectors::all
pub fn statement(found: &Found) -> String {
    crate::detectors::all()
        .into_iter()
        .find(|detector| detector.name() == found.detector)
        .map_or_else(
            || found.detector.to_owned(),
            |detector| detector.statement(found),
        )
}

/// A finding as its detector's name, what it is about by the name that a harness gave it where it
/// has one, and its numbers, each by its name with a space for each `_`:
/// `unpriced (mystery-model): requests 4, sessions 1`, `retries: retried 4, failed 1, sessions 2`.
/// Two findings of one detector about two models or two tools read apart. A finding with no
/// number is its name and its subject alone.
pub fn plain(found: &Found) -> String {
    let named = match &found.subject {
        Some(subject) => format!("{} ({})", found.detector, subject.as_str()),
        None => found.detector.to_owned(),
    };
    let numbers: Vec<String> = found
        .numbers
        .iter()
        .map(|number| {
            format!(
                "{} {}",
                number.name.replace('_', " "),
                measure(number.value)
            )
        })
        .collect();
    if numbers.is_empty() {
        return named;
    }
    format!("{named}: {}", numbers.join(", "))
}

/// A measure in words: `$70.42`, `1h 31m`, `81,303 tokens`, `664`, `30.8 %`.
///
/// Money is in dollars and cents, a half cent up. A span of time is in its two largest units, each
/// whole: `1h 31m`, `5m 11s`, `45s`, and below a second `250ms`. A share is in per cent to a
/// tenth, a half up.
pub fn measure(value: Measure) -> String {
    match value {
        Measure::Money(money) => {
            let cents = (money.micros() + 5_000) / 10_000;
            format!("${}.{:02}", grouped(cents / 100), cents % 100)
        }
        Measure::Duration(span) => duration(span.as_millis()),
        Measure::Tokens(tokens) => format!("{} tokens", grouped(tokens)),
        Measure::Count(count) => grouped(count),
        Measure::Share(ppm) => {
            let tenths = (u64::from(ppm) + 500) / 1_000;
            format!("{}.{} %", tenths / 10, tenths % 10)
        }
    }
}

/// A span of milliseconds in its two largest whole units.
fn duration(millis: u64) -> String {
    let seconds = millis / 1_000;
    let (hours, minutes) = (seconds / 3_600, seconds / 60 % 60);
    if hours > 0 {
        format!("{hours}h {minutes}m")
    } else if minutes > 0 {
        format!("{minutes}m {}s", seconds % 60)
    } else if seconds > 0 {
        format!("{seconds}s")
    } else {
        format!("{millis}ms")
    }
}

/// A whole number with a comma between each group of three digits: `81,303`.
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut text = String::with_capacity(digits.len() + digits.len() / 3);
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

#[cfg(test)]
mod tests {
    use hive_core::cost::Money;
    use hive_core::finding::Topic;
    use hive_core::time::Duration;

    use super::*;
    use crate::findings::Number;

    fn money(micros: u64) -> String {
        measure(Measure::Money(
            Money::from_micros(micros).expect("an amount"),
        ))
    }

    fn span(millis: u64) -> String {
        measure(Measure::Duration(
            Duration::from_millis(millis).expect("a span"),
        ))
    }

    #[test]
    fn a_measure_reads_in_its_unit_rounded_half_up_and_never_through_a_float() {
        assert_eq!(money(70_420_000), "$70.42");
        assert_eq!(money(70_424_999), "$70.42");
        assert_eq!(money(70_425_000), "$70.43", "a half cent up");
        assert_eq!(money(0), "$0.00");
        assert_eq!(money(4_999), "$0.00");
        assert_eq!(money(5_000), "$0.01");
        assert_eq!(money(1_234_567_890_000), "$1,234,567.89");
        // The largest amount that money holds, which a float of 64 bits does not hold exactly.
        assert_eq!(money(9_007_199_254_740_991), "$9,007,199,254.74");

        assert_eq!(span(5_460_000), "1h 31m");
        assert_eq!(span(311_000), "5m 11s");
        assert_eq!(span(45_999), "45s");
        assert_eq!(span(250), "250ms");
        assert_eq!(span(0), "0ms");

        assert_eq!(measure(Measure::Tokens(81_303)), "81,303 tokens");
        assert_eq!(measure(Measure::Count(664)), "664");
        assert_eq!(measure(Measure::Count(1_000)), "1,000");
        assert_eq!(measure(Measure::Count(999)), "999");
        assert_eq!(measure(Measure::Share(307_500)), "30.8 %");
        assert_eq!(measure(Measure::Share(307_499)), "30.7 %");
        assert_eq!(measure(Measure::Share(1_000_000)), "100.0 %");
        assert_eq!(measure(Measure::Share(0)), "0.0 %");
    }

    /// A detector that this build does not know.
    struct Unknown;

    impl crate::detectors::Detector for Unknown {
        fn name(&self) -> &'static str {
            "not-a-detector-of-this-build"
        }
        fn about(&self) -> Topic {
            Topic::Reliability
        }
        fn detect(&self, _: &crate::detectors::Facts<'_>) -> Vec<Found> {
            Vec::new()
        }
    }

    /// The sentence of a detector that this build does not know is its name alone, as the route of
    /// the findings says (`FindingView::statement`), whatever numbers its record holds: a later
    /// build may give them words that this one does not have.
    #[test]
    fn a_finding_of_a_detector_this_build_does_not_know_reads_as_its_name_alone() {
        let numbers = vec![
            Number::new("retried", Measure::Count(4)),
            Number::new("cache_read_share", Measure::Share(500_000)),
        ];
        let found = Found::new(&Unknown, numbers, []);
        assert_eq!(statement(&found), "not-a-detector-of-this-build");
        assert_eq!(
            plain(&found),
            "not-a-detector-of-this-build: retried 4, cache read share 50.0 %",
            "its numbers in plain words"
        );
        let bare = Found::new(&Unknown, Vec::new(), []);
        assert_eq!(statement(&bare), "not-a-detector-of-this-build");
        assert_eq!(plain(&bare), "not-a-detector-of-this-build");
    }

    /// The words of a finding name what it is about where it has a subject, so that two findings
    /// of one detector about two models read apart; a finding with no subject reads as before.
    #[test]
    fn the_words_of_a_finding_name_its_subject() {
        use hive_core::id::ExternalId;
        let numbers = || {
            vec![
                Number::new("requests", Measure::Count(4)),
                Number::new("sessions", Measure::Count(1)),
            ]
        };
        let about = |model: &str| Found {
            subject: Some(ExternalId::from_reported(model).expect("a spelling of a model")),
            ..Found::new(&crate::detectors::cost::Unpriced, numbers(), [])
        };
        assert_eq!(
            statement(&about("mystery-model")),
            "unpriced (mystery-model): requests 4, sessions 1"
        );
        assert_ne!(
            statement(&about("mystery-model")),
            statement(&about("model-without-a-price")),
            "two models, two sentences"
        );
        let whole = Found::new(&crate::detectors::cost::Unpriced, numbers(), []);
        assert_eq!(statement(&whole), "unpriced: requests 4, sessions 1");
        let bare = Found {
            numbers: Vec::new(),
            ..about("mystery-model")
        };
        assert_eq!(plain(&bare), "unpriced (mystery-model)");
    }
}
