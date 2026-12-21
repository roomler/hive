//! The step of the fold at the scale of the measure lane, in a build for release.

use std::time::Duration;

use super::super::{STEP, STEP_MS};
use super::{Timed, a_day_folded_in_steps, a_day_posted_between_ticks};

/// The first day of the week at scale 4, played through the hooks and the writer
/// of the store, folds a day later in steps of at most [`STEP`] groups, each of which holds the
/// hub for at most the bar of 50 ms in a build for release. A build for the tests holds the
/// steps alone.
#[test]
#[ignore = "every night: a step of the fold at scale 4 holds the hub under the budget of a hook, timed by the nightly lane"]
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

/// The first day of the week at scale 4, posted as the soak posts it with a tick of the ends after
/// the hooks of each step of the week, so that the ticks come back to back while they fold: each
/// call of the hub that a tick makes holds it for at most the bar of 50 ms in a build for release,
/// the begin and the end of the tick, the close and its catch up, and each step of the fold. The
/// longest job of the writer of each kind that a tick hands, the search of a round, the rows of a
/// step and the close, is printed. A build for the tests holds the ticks alone.
#[test]
#[ignore = "every night: the ticks of the ends that come back to back at scale 4 hold the hub under the budget of a hook, timed by the nightly lane"]
fn ticks_back_to_back_hold_the_hub_under_the_bar_at_scale_4() {
    let played = a_day_posted_between_ticks(4, 1, |_| 0);
    let back_to_back = (played.ticks.iter())
        .filter(|ticked| ticked.folded() > 0)
        .count();
    assert!(
        back_to_back > played.ticks.len() / 2,
        "most ticks fold and come back to back: {back_to_back} of {}",
        played.ticks.len()
    );
    let hub = Timed::longest(&played.timed.hub);
    let writer = Timed::longest(&played.timed.writer);
    println!(
        "{} ticks at scale 4, {back_to_back} back to back: the longest hold of the hub by each call {hub:?}, the longest job of the writer by each kind {writer:?}",
        played.ticks.len()
    );
    if !cfg!(debug_assertions) {
        let bar = Duration::from_millis(u64::try_from(STEP_MS).unwrap_or(u64::MAX));
        for (what, longest) in &hub {
            assert!(
                *longest <= bar,
                "{what} held the hub {longest:?}, over {bar:?}"
            );
        }
    }
}
