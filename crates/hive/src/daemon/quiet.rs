//! The end of a quiet transcript: a session that no hook watches and no launch holds ends `lost`
//! once the importer has found its transcript quiet for [`QUIET_FOR_MS`].
//!
//! The watch of the harnesses (`watch.rs`) ends a session whose harness is gone only where a hook
//! named the process of that harness. A session that the importer of transcripts alone knows, as
//! one that ran before Hive was installed or one whose hooks were not set up, has no such hook, and
//! its node, the daemon's own, counts as online for as long as the daemon answers: nothing ended
//! it, and its run stayed open. The importer is what sees such a session, so its looks decide.
//!
//! # The looks
//!
//! After each tick of the importer, its part (`import.rs`) tells the hub what the tick found
//! ([`Look`]): the harness's ids of the sessions in whose transcript, or the transcript of a worker
//! of theirs, the tick read on, or whose transcript the importer knew for the first time since the
//! daemon started, and whether the tick looked at every transcript: where the keeper refused none
//! of its parts, the importer said nothing that went wrong at the tick, and the list of folders and
//! each listed folder that is there read (`import.rs`, The looks). The hub keeps, for each session,
//! the end of the last look that found it grown ([`Quiet::take`]), and for each harness the start
//! of its last whole look. A session is quiet where that start is [`QUIET_FOR_MS`] or more after
//! that end: the whole looks of an hour read nothing new of it. The times are those of the clock of
//! the daemon (`hive_core::clock`), so a test moves them by hand.
//!
//! - **An import that reads old lines.** An importer that is still reading a long transcript reads
//!   on in it at each tick, a bounded part of it, so a session whose import stands in the middle of
//!   its file is never quiet. The end is written only once the import has read the whole file and
//!   nothing more came for an hour: no later line of the file is left to take it back.
//! - **A restart.** The daemon keeps the looks in memory. Its first look after a start finds every
//!   transcript that the importer knows, from the progress that the log holds, for the first time,
//!   so the hour of each starts again at the start: a session that was quiet before a restart ends
//!   an hour after it at the earliest, and none ends because the daemon restarted. A session that
//!   grew while no daemon ran is read at that first look, and its hour starts there too.
//! - **A look that is not whole.** A tick whose part the keeper refused, as at a stop, ended before
//!   it read every transcript, and one whose list of folders did not read, or that found a listed
//!   folder refused or unreadable, did not look at the transcripts under it: so it says nothing of
//!   those it did not reach, and it moves no session towards its end. An importer that stopped
//!   looking, or whose folders stay unreadable, ends nothing.
//!
//! # The end
//!
//! On the tick of the ends (`listen.rs`) the hub ends `lost` each quiet session that the tree holds
//! the start of and no end of, that the watch of the harnesses does not hold and that Hive did not
//! launch ([`Hub::lose_quiet`](super::hub::Hub::lose_quiet)), through `Ingest::lost`, in a job of
//! the writer that reads the tree and the watch again as they stand then, at most
//! [`QUIET_ENDS_MOST`] of them at one tick: where more are quiet, as at the first tick after an
//! upgrade on a home of many imported sessions, the next ticks end the rest, so that no job holds
//! the writer, and the hooks that wait for it, for long. The end is at the last time that the
//! session showed life (`Tree::lost_at`), not at the time of the tick, so its time and the close of
//! its run after it are right however late the end comes.
//!
//! A session that a hook names with the process of its harness, or whose process a record of a live
//! process of the harness names (`watch.rs`, The records), is watched from then on, and the watch
//! alone ends it. A session that Hive launched ends by what its launch sees. A line of the
//! transcript that comes after the end, at a later time, takes the end back, as any act of the
//! session does (`docs/concepts/session.md`), and the session is quiet again an hour after the look
//! that read it. A session whose end the tree holds is forgotten, and a look that finds it grown
//! again takes it up again.
//!
//! A session that a person started by hand and left waiting for hours, whose process neither a hook
//! nor a record names, ends so too, and its next prompt takes the end back: the importer cannot
//! tell a harness that waits from one that is gone, and an hour of no line is where Hive presumes it
//! gone.

use std::collections::{BTreeMap, BTreeSet};

use hive_claude::sessions::Read;
use hive_core::time::Timestamp;

/// How long the transcripts of a session stay quiet before the session ends `lost`: an hour, in
/// milliseconds, between the end of the last look that found them grown and the start of a whole
/// look.
pub const QUIET_FOR_MS: u64 = 60 * 60 * 1000;

/// The most quiet sessions that one tick of the ends ends (`Hub::lose_quiet`): each end is a batch
/// of the writer and a catch-up of its tree, and the hooks wait behind the job. At one tick of the
/// ends a minute, a home with 200 sessions quiet at once ends them within 13 minutes.
pub const QUIET_ENDS_MOST: usize = 16;

/// What one tick of the importer found, as its part tells the hub.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Look {
    /// The harness of the importer, by the name under which the adapters know it.
    pub harness: String,
    /// The harness's ids of the sessions in whose transcripts the tick read on, or whose
    /// transcripts the importer knew for the first time since the daemon started.
    pub grown: BTreeSet<String>,
    /// When the tick began, on the clock of the daemon.
    pub began: Timestamp,
    /// When it ended.
    pub ended: Timestamp,
    /// Whether it looked at every transcript (`import.rs`, The looks): the keeper refused none of
    /// its parts, the importer said nothing that went wrong, and the list and each listed folder
    /// that is there read.
    pub whole: bool,
    /// The records of the live processes of the harness that the part read after the tick, in the
    /// profiles whose transcripts it follows (`watch.rs`, The records).
    pub records: Read,
}

/// What the looks of the importer found, as the hub keeps it in memory.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Quiet {
    /// The end of the last look that found the transcripts of each session grown, by its harness
    /// and the harness's id of the session.
    grew: BTreeMap<(String, String), Timestamp>,
    /// The start of the last whole look of each harness.
    looked: BTreeMap<String, Timestamp>,
}

impl Quiet {
    /// Takes a look in.
    pub fn take(&mut self, look: Look) {
        for session in look.grown {
            let at = self
                .grew
                .entry((look.harness.clone(), session))
                .or_insert(look.ended);
            *at = (*at).max(look.ended);
        }
        if look.whole {
            let at = self.looked.entry(look.harness).or_insert(look.began);
            *at = (*at).max(look.began);
        }
    }

    /// The sessions whose transcripts are quiet, each by its harness and the harness's id of it:
    /// the last whole look of its harness began [`QUIET_FOR_MS`] or more after the end of the last
    /// look that found them grown.
    pub fn due(&self) -> Vec<(String, String)> {
        self.grew
            .iter()
            .filter(|((harness, _), grew)| {
                self.looked
                    .get(harness)
                    .and_then(|looked| looked.since(**grew))
                    .is_some_and(|quiet| u64::from(quiet) >= QUIET_FOR_MS)
            })
            .map(|(key, _)| key.clone())
            .collect()
    }

    /// Forgets a session, whose end the tree holds: a look that finds it grown takes it up again.
    pub fn forget(&mut self, harness: &str, session: &str) {
        self.grew.remove(&(harness.to_owned(), session.to_owned()));
    }

    /// How many sessions it holds.
    pub fn len(&self) -> usize {
        self.grew.len()
    }

    /// Whether it holds no session.
    pub fn is_empty(&self) -> bool {
        self.grew.is_empty()
    }
}

#[cfg(test)]
mod tests;
