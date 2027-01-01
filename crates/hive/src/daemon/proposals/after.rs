//! What became of the sessions after each accepted change (`hive_analyse::proposals::watched`), kept as the log
//! grows, so that a proposal is answered with it at once.
//!
//! The thread that follows the starts of the sessions ([`super::instructed`]) reads the log for it, a page at a
//! time, and only where a change was accepted. Until it has read the whole log once, nothing is told: a part of
//! the sessions would show numbers that are none.

use std::sync::{Mutex, MutexGuard, PoisonError};

use hive_analyse::proposals::kept::Kept;
use hive_analyse::proposals::watched::{Aftermath, Compared, KINDS, Measure, Share, Watched};
use hive_api::contract::proposals::{AfterChange, AfterMeasure, MeasureView, ShareView};
use hive_core::cost::Count;
use hive_core::finding::ProposalVerdict;
use hive_core::time::Timestamp;
use hive_store::contract::{Entry, KindOrFamily, Position, Projection as _, ReadError, Reader};

use super::desk::{Desk, PAGE};

/// What was read of the log.
struct Read {
    watched: Watched,
    after: Option<Position>,
    /// Whether the whole log was read once.
    is_whole: bool,
}

/// The sessions after the accepted changes of a daemon.
#[derive(Default)]
pub(super) struct Afters(Mutex<Option<Read>>);

impl Afters {
    fn held(&self) -> MutexGuard<'_, Option<Read>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Reads the next page of the log, and says whether more waits. `first` is when the first change was
    /// accepted. Where the log changed under the position, all is read anew.
    pub(super) fn reads(&self, reader: &dyn Reader, first: Timestamp) -> Result<bool, ReadError> {
        let kinds: Vec<KindOrFamily> = KINDS
            .iter()
            .filter_map(|kind| Some(KindOrFamily::Kind((*kind).to_owned().try_into().ok()?)))
            .collect();
        // The one thread that reads is the one that writes here, so nobody moves the position meanwhile.
        let after = self.held().as_ref().and_then(|read| read.after);
        let page = match reader.of_kinds(&kinds, after.as_ref(), PAGE) {
            Err(ReadError::Stale(_)) if after.is_some() => {
                *self.held() = None;
                return Ok(true);
            }
            page => page?,
        };
        let mut held = self.held();
        let read = held.get_or_insert_with(|| Read {
            watched: Watched::of_changes_since(first),
            after: None,
            is_whole: false,
        });
        for event in page.entries.iter().filter_map(Entry::event) {
            read.watched.apply(event);
        }
        read.after = page.until.or(read.after.take());
        read.is_whole |= !page.more;
        Ok(page.more)
    }
}

impl Desk {
    /// What became of the sessions after a proposal was accepted, `None` where it was not, and where nobody
    /// can say.
    pub(super) fn after(&self, one: &Kept<'_>) -> Option<AfterChange> {
        let decision = one.decision?;
        if decision.verdict != ProposalVerdict::Accepted {
            return None;
        }
        let held = self.afters.held();
        let read = held.as_ref().filter(|read| read.is_whole)?;
        let Aftermath {
            before,
            after,
            unknown,
            compared,
        } = (read.watched).after(one.proposed.id, one.proposed.project, decision.at)?;
        Some(AfterChange {
            before: count(before),
            after: count(after),
            unknown: count(unknown),
            measures: compared.iter().map(view).collect(),
        })
    }
}

/// The measures that rose, `None` where none is known to have risen and not every one could be judged.
pub(super) fn rose(after: Option<&AfterChange>) -> Option<Vec<AfterMeasure>> {
    let measures = &after?.measures;
    let risen = measures.iter().filter(|one| one.rose == Some(true));
    let risen: Vec<AfterMeasure> = risen.map(|one| one.measure).collect();
    let judged = measures.iter().filter(|one| one.rose.is_some()).count();
    (!risen.is_empty() || judged == Measure::ALL.len()).then_some(risen)
}

fn view(one: &Compared) -> MeasureView {
    let share = |share: Share| ShareView {
        draws: count(share.draws),
        hits: count(share.hits),
        of: count(share.of),
    };
    MeasureView {
        measure: match one.measure {
            Measure::FailedCalls => AfterMeasure::FailedCalls,
            Measure::FailedRuns => AfterMeasure::FailedRuns,
            Measure::EscalatedRuns => AfterMeasure::EscalatedRuns,
        },
        before: share(one.before),
        after: share(one.after),
        rose: one.is_rise,
    }
}

fn count(n: u64) -> Count {
    // No log holds as many events as a count cannot hold.
    Count::new(n).unwrap_or_default()
}
