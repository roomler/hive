//! The step of the fold at the scale of the measure lane, in a build for release.

use std::time::Duration;

use super::super::{STEP, STEP_MS};
use super::a_day_folded_in_steps;

/// T144 and T176: the first day of the week at scale 4, played through the hooks and the writer
/// of the store, folds a day later in steps of at most [`STEP`] groups, each of which holds the
/// hub for at most the bar of 50 ms in a build for release. A build for the tests holds the
/// steps alone.
#[test]
#[ignore = "every night: a step of the fold at scale 4 holds the hub under T144's bar, timed by the nightly lane"]
fn a_step_of_the_fold_holds_the_hub_under_the_bar_at_scale_4() {
    let (counts, holds) = a_day_folded_in_steps(4);
    assert!(
        counts.len() > 1,
        "the day folds in more than one step: {counts:?}"
    );
    assert!(
        counts.iter().all(|n| *n <= STEP),
        "a step folds at most {STEP}: {counts:?}"
    );
    let longest = holds.iter().max().copied().unwrap_or_default();
    println!("the longest hold of a step at scale 4: {longest:?}");
    if !cfg!(debug_assertions) {
        let bar = Duration::from_millis(u64::try_from(STEP_MS).unwrap_or(u64::MAX));
        assert!(
            longest <= bar,
            "a step held the hub {longest:?}, over {bar:?}: {holds:?}"
        );
    }
}
