//! The detectors of block B20, held to the golden logs of the kit and to their own cases.
//!
//! - `by_hand`: runs of sessions that the person started by hand, written event by event: a
//!   session resumed into the run that it continues, and many runs due to a pass at once.
//! - `cases`: the case table, and the golden logs of the cases.
//! - `replay`: each detector fires on its two cases and stays silent on its counter-example, and
//!   the findings on the sample ep-7 are those of the list in `docs/examples/content-production.md`
//!   that the log can show, each difference named.
//! - `order`: the findings of a log do not depend on the order of the events of one instant, nor
//!   on the batches in which the projections follow the store.
//! - `rules`: the names of the detectors, the rules of a finding, the facts that a detector is
//!   given, the marker of a pass, the ratings.
//! - `world`: the logs, their projections as the daemon folds them, and the facts of a run.
//!
//! A case is a scenario of the kit, `fixtures/detect/<case>.yaml`, played on the bench. Its log is
//! held as the golden file `fixtures/detect/<case>/events.jsonl`, and its findings in words as the
//! snapshot `fixtures/detect/<case>/findings.txt`. The findings on a sample of the kit are held
//! beside them, as `fixtures/detect/<sample>/findings.txt`.

mod by_hand;
mod cases;
mod order;
mod replay;
mod rules;
mod world;
