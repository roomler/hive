//! The person's ratings of findings, and which detectors are on by default.
//!
//! The person rates a finding right or wrong with `hive detect rate`. A rating is a line of the
//! file [`FILE`] in the home, which only that command writes. A detector is on by default where
//! the person rated it right [`RIGHT_OF`] times in five at least, over [`LEAST_RATED`] ratings at
//! least: that is the budget for wrong findings. [`ON_BY_DEFAULT`] is the list that the person's
//! ratings gave, written into the code by a change of this block, so that every installation
//! starts from it. The ratings of a home then decide for that home, once they are enough
//! ([`shown`]). Every detector runs and records at the end of each run, on or off: on decides only
//! what the cards and `hive detect` show without `--all`.
//!
//! A finding counts once, as its last rating: rating a finding again replaces the earlier rating
//! ([`tally`]), so a rating corrected from right to wrong counts as wrong alone, and a finding
//! rated right five times is one rating.

use std::collections::BTreeMap;

use hive_core::name::RuleName;

/// The file of ratings in the home.
pub const FILE: &str = "ratings.jsonl";

/// The ratings of a detector at least before it can be on by default.
pub const LEAST_RATED: u32 = 5;

/// The ratings right in five at least of a detector that is on by default.
pub const RIGHT_OF: u32 = 4;

/// The detectors on by default, by name. Empty until the person has rated.
pub const ON_BY_DEFAULT: &[&str] = &[];

/// A rating.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    /// The finding is right, and worth saying.
    Right,
    /// The finding is wrong, or not worth saying.
    Wrong,
}

/// One rating, as a line of the file holds it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Rating {
    /// The finding, by the id of its event or, for a finding that was not recorded, by its key.
    pub finding: String,
    /// The detector that found it, by the name of its rule. A line of the file whose detector is no
    /// name of a rule does not read, so no other text of the file reaches a terminal.
    pub detector: RuleName,
    /// The run it was found in, by its id.
    pub run: String,
    /// The rating.
    pub verdict: Verdict,
}

/// The ratings of each detector, right and wrong, by its name: of each finding, by its id, the last
/// rating alone, in the order given, which is the order of the lines of the file. Rating a finding
/// again replaces the earlier rating.
pub fn tally(ratings: &[Rating]) -> BTreeMap<String, (u32, u32)> {
    let mut last: BTreeMap<&str, &Rating> = BTreeMap::new();
    for rating in ratings {
        last.insert(rating.finding.as_str(), rating);
    }
    let mut tally: BTreeMap<String, (u32, u32)> = BTreeMap::new();
    for rating in last.into_values() {
        let counts = tally
            .entry(rating.detector.as_str().to_owned())
            .or_default();
        match rating.verdict {
            Verdict::Right => counts.0 += 1,
            Verdict::Wrong => counts.1 += 1,
        }
    }
    tally
}

/// Whether ratings put a detector on: [`LEAST_RATED`] at least, and right in [`RIGHT_OF`] of five
/// at least.
pub fn on(right: u32, wrong: u32) -> bool {
    let rated = right.saturating_add(wrong);
    rated >= LEAST_RATED && u64::from(right) * 5 >= u64::from(rated) * u64::from(RIGHT_OF)
}

/// Whether a detector is on by default.
pub fn on_by_default(detector: &str) -> bool {
    ON_BY_DEFAULT.contains(&detector)
}

/// Whether the findings of a detector are shown without `--all`, on the cards and by
/// `hive detect`: as the ratings of the home put it, on or off, where they are [`LEAST_RATED`] at
/// least, and otherwise as [`ON_BY_DEFAULT`] says. Every detector records whether it is shown or
/// not.
pub fn shown(detector: &str, tally: &BTreeMap<String, (u32, u32)>) -> bool {
    match tally.get(detector) {
        Some(&(right, wrong)) if right.saturating_add(wrong) >= LEAST_RATED => on(right, wrong),
        _ => on_by_default(detector),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A rating of a finding, by a number of its id, of `retries`.
    fn rating(finding: u8, verdict: Verdict) -> Rating {
        Rating {
            finding: format!("019af463-8f9b-7002-8203-0405060708{finding:02}"),
            detector: "retries".parse().expect("a name of a rule"),
            run: String::new(),
            verdict,
        }
    }

    /// The ratings of one finding count once, as its last rating: five ratings of one finding
    /// are one rating, below the five that decide, and a rating corrected from right to wrong
    /// counts as wrong alone.
    #[test]
    fn a_finding_rated_again_counts_once_as_its_last_rating() {
        let five: Vec<Rating> = (0..LEAST_RATED)
            .map(|_| rating(9, Verdict::Right))
            .collect();
        assert_eq!(tally(&five).get("retries"), Some(&(1, 0)));
        assert!(
            !shown("retries", &tally(&five)),
            "one finding rated five times is one rating, below the five that decide"
        );

        let corrected = [rating(9, Verdict::Right), rating(9, Verdict::Wrong)];
        assert_eq!(tally(&corrected).get("retries"), Some(&(0, 1)));

        let mut five_findings: Vec<Rating> = (0..5).map(|n| rating(n, Verdict::Right)).collect();
        assert!(
            shown("retries", &tally(&five_findings)),
            "five findings rated right"
        );
        five_findings.extend((0..2).map(|n| rating(n, Verdict::Wrong)));
        assert_eq!(
            tally(&five_findings).get("retries"),
            Some(&(3, 2)),
            "two of the five rated again, wrong"
        );
        assert!(!shown("retries", &tally(&five_findings)));
    }
}
