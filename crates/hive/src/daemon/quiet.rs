//! The end of a quiet transcript: a session that no hook watches and no launch holds ends `lost`
//! once the importer has read its transcript to its end and both its last event and the last growth
//! of its transcript that a look saw lie [`QUIET_FOR_MS`] or more before the clock of the daemon.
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
//! of theirs, the tick read on; those whose transcripts the importer held a progress of before the
//! tick, knew for the first time since the daemon started, and did not read on in; and whether the
//! tick looked at every transcript: where the keeper refused none of its parts, the importer said
//! nothing that went wrong at the tick, and the list of folders and each listed folder that is
//! there read (`import.rs`, The looks). The importer reads on in every transcript that grew at each
//! tick, up to its cap of parts of one file, so a whole look that did not read on in a transcript
//! found it read to its end. The hub keeps, for each session, the last look that read on in it
//! ([`Quiet::take`]), and for each harness its last whole look. A session is read whole where a
//! whole look of its harness came after the last look that read on in its transcripts, or, where
//! none read on in them since the daemon started, where the look that first found them, or one
//! after it, was whole. A look that read on in its transcripts saw them grow where an earlier look
//! since the daemon started read or found them: the first look that reads them reads what grew
//! while no daemon followed them, after a restart or in a folder put on the list while the daemon
//! runs.
//!
//! A session read whole is quiet ([`Quiet::due`]) where the later of its last event, the last time
//! that it showed life as the tree of the projections holds it (`Tree::lost_at`), and the end of
//! the last look that saw its transcripts grow lies [`QUIET_FOR_MS`] or more before the clock of
//! the daemon (`hive_core::clock`), which a test moves by hand. So the hour runs from the session's
//! last event, or from the last growth of its transcripts that the daemon saw, and never from the
//! start of the daemon. A transcript that grows only with lines from which the adapter writes no
//! event, as attachments and lines of the system and of the queue, is never quiet while it grows.
//! Where the clock of a harness runs ahead of the daemon's, so that the last event of its session
//! lies within the hour before the clock or after it for longer, the session is quiet too once the
//! whole looks of an hour read nothing new of it: the start of the last whole look lies the hour or
//! more after the end of the last look that read on in it, or that first found it.
//!
//! Where the clock of a harness runs s minutes behind the daemon's, the last events of its sessions
//! lie s minutes further back than they happened. While the daemon runs, that moves no end: the
//! look that reads a line ends after the line on the clock of the daemon, and the hour runs from
//! that look. It moves the end of a session whose last line the daemon read before its start, or at
//! the first look that read its transcripts: such a session is quiet 60 minus s minutes after its
//! last line, and, where s is an hour or more, at the first whole look that finds it read to its
//! end, however recent its last line. Its next line takes that end back, and the look that reads it saw its
//! transcript grow, so it does not end again while it goes on.
//!
//! - **An import that reads old lines.** An importer that is still reading a long transcript reads
//!   on in it at each tick, a bounded part of it, so a session whose import stands in the middle of
//!   its file is never read whole, and never quiet. The end is written only once the import has
//!   read the whole file: no later line of the file is left to take it back.
//! - **A restart.** The daemon keeps the looks in memory. Its first look after a start finds every
//!   transcript whose progress the log holds for the first time, and one that it does not read on
//!   in is read whole where that look is whole: a session whose last event lies an hour or more in
//!   the past ends at that first look, and does not wait an hour after the start. A session that
//!   grew while no daemon ran is read at that first look, which saw no growth, and is read whole at
//!   the next whole look, where its last event alone says whether it is quiet. A folder put on the
//!   list while the daemon runs is so too: the look that first reads its transcripts saw no growth.
//! - **A transcript that waits.** Lines that name a folder which gives no answer are read once it does
//!   (`hub/waiting.rs`), and the look that leaves them is whole for every other session. One of which
//!   such lines stand unread is never read whole ([`Look::left`]), however long that lasts.
//! - **A look that is not whole.** A tick whose part the keeper refused, as at a stop, ended before
//!   it read every transcript, and one whose list of folders did not read, or that found a listed
//!   folder refused or unreadable, did not look at the transcripts under it: so it says nothing of
//!   those it did not reach, and it reads no session whole. An importer that stopped looking, or
//!   whose folders stay unreadable, ends nothing. A folder or a file under a listed folder that is
//!   refused or does not read is said once by the importer, and the looks after it count as whole
//!   while it stays so: the worst that comes of it is a session whose transcript does not read
//!   ended at its last event, which a later line that reads takes back.
//!
//! # The end
//!
//! On the tick of the ends (`listen.rs`) the hub ends `lost` each quiet session that the tree holds
//! the start of and no end of, in which no harness that the watch knows may still wait
//! (`Watched::may_wait`) and that Hive did not launch
//! ([`Hub::lose_quiet`](super::hub::Hub::lose_quiet)), through `Ingest::lost`, in a job of the writer that reads the tree and the watch again as they stand then. The hub gives the job,
//! with each session, the last time that it showed life as the projections of the hub hold it, and
//! the job does not end one whose last sign of life the tree of the writer holds later, as a line
//! that a part of the importer wrote since the hub looked, whether the session was quiet by its
//! last event or by the looks, and whatever end the job is given. The end is at the last time that
//! the session showed life (`Tree::lost_at`), not at the time of the tick, so its time and the
//! close of its run after it are right however late the end comes.
//!
//! The job ends sessions for as long as its budget of time, [`QUIET_ENDS_BUDGET_MS`], allows on the
//! clock of the daemon ([`Spent`]), and [`QUIET_ENDS_MOST`] at most: where more are quiet, as at
//! the first tick after an upgrade or a restart on a home of many imported sessions, the next ticks
//! end the rest, so that no job holds the writer, and the hooks that wait for it, for longer than
//! the budget and one end. Measured on a store on SQLite in a build for tests on a machine that
//! other builds shared, one end costs the writer about 0.07 to 0.08 ms with the catch-up of its
//! tree, and the hub's catch-up after the job about 0.02 ms; the commit of the group and its sync
//! cost about 2 to 3 ms whatever the count. A job of 250 ends held the writer for 19.8 to 21 ms
//! with its commit, and the hub for 4.3 to 4.6 ms after it; one of 400 held them for 33 to 36 ms
//! and for 7.3 to 8.2 ms. So the budget of 20 ms ends about 250 sessions at a tick, and a backlog
//! of 700 clears in three ticks, a minute apart, or 2 s apart once a tick folds the groups of the
//! sessions that the one before it ended (`hub/fold.rs`, The tick), where the count of 16 at a tick
//! that came before took about 45, while a hook that comes behind the job waits for it 20 ms at
//! most, and for its commit and the hub's catch-up after it about 8 ms more, within the budget of
//! its own answer, 50 ms (`served.rs`, The pace). The step of the inbox after the ends, which reads
//! the items of the sessions that the job ended, lies outside the budget too, and was not measured.
//!
//! A session that a hook names with the process of its harness, or whose process a record of a live
//! process of the harness names (`watch.rs`, The records), is watched from then on, and the watch
//! alone ends it. A session that Hive launched ends by what its launch sees. A line of the
//! transcript that comes after the end, at a later time, takes the end back, as any act of the
//! session does (`docs/concepts/session.md`), and the session is quiet again once a whole look
//! finds it read to its end and that line, and the look that read it, lie an hour before the
//! clock. A session whose end the tree holds is forgotten, and a look that finds it grown again
//! takes it up again.
//!
//! A session that a person started by hand and left waiting for hours, whose process neither a hook
//! nor a record names, ends so too, and its next prompt takes the end back: the importer cannot
//! tell a harness that waits from one that is gone, and an hour of no line is where Hive presumes it
//! gone.
//!
//! A session that nothing sees, whose transcripts the importer does not follow, ends a day after
//! its last event (`unseen.rs`), after the quiet sessions and within the same budget.

use std::collections::{BTreeMap, BTreeSet};

use hive_claude::sessions::Read;
use hive_core::time::Timestamp;

/// How long a session stays quiet before it ends `lost`: an hour, in milliseconds, from the
/// later of its last event and the last growth of its transcripts that a look saw to the clock of
/// the daemon, or, where the clock of its harness runs ahead, between the end of the last look
/// that read on in its transcripts and the start of a whole look.
pub const QUIET_FOR_MS: u64 = 60 * 60 * 1000;

/// The budget of time of one job of the ends of quiet sessions (`Hub::lose_quiet`), in
/// milliseconds on the clock of the daemon ([`Spent`]): a hook that comes behind the job waits
/// for it no longer, but for one end, within the budget of its own answer, 50 ms (`served.rs`,
/// The pace). At about 0.08 ms an end, measured as the module doc says, it ends about 250
/// sessions at a tick.
pub const QUIET_ENDS_BUDGET_MS: u64 = 20;

/// The most quiet sessions that one job ends, whatever the clock says: a cap for safety, where
/// the clock of the daemon does not move within the job. It is far past what the budget lets one
/// job end at the cost measured, about 250.
pub const QUIET_ENDS_MOST: usize = 1000;

/// What one tick of the importer found, as its part tells the hub.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Look {
    /// The harness of the importer, by the name under which the adapters know it.
    pub harness: String,
    /// The harness's ids of the sessions in whose transcripts the tick read on.
    pub grown: BTreeSet<String>,
    /// The harness's ids of the sessions whose transcripts the importer held a progress of before
    /// the tick and knew for the first time since the daemon started, and in which the tick read
    /// no line: at a whole look, read to their end. The first tick after a start finds so every
    /// session whose transcripts did not grow while no daemon ran.
    pub found: BTreeSet<String>,
    /// The harness's ids of the sessions of which a transcript, or the rest of one, stands unread since the folder of a session
    /// in it gives no answer (`hub/waiting.rs`). The look may be whole all the same.
    pub left: BTreeSet<String>,
    /// When the tick began, on the clock of the daemon.
    pub began: Timestamp,
    /// When it ended.
    pub ended: Timestamp,
    /// Whether it looked at every transcript (`import.rs`, The looks): the keeper refused none of
    /// its parts, the importer said nothing that went wrong, and the list and each listed folder
    /// that is there read.
    pub whole: bool,
    /// Whether it ended at a part that the keeper refused, and so before the transcripts behind that one. It is not whole then.
    pub is_cut: bool,
    /// The records of the live processes of the harness that the part read after the tick, in the
    /// profiles whose transcripts it follows (`watch.rs`, The records).
    pub records: Read,
}

/// What the looks found of one session.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Held {
    /// The end of the last look that read on in its transcripts, or, where none did, of the look
    /// that first found them.
    grew: Timestamp,
    /// The end of the last look that saw its transcripts grow: that read on in them where an
    /// earlier look since the daemon started read or found them. What the first look that reads
    /// them reads grew while no daemon followed them, and it holds no session back. Where it is
    /// later than the last event of the session, the hour of its quiet runs from it.
    seen: Option<Timestamp>,
    /// The count of the first look that, whole, finds its transcripts read to their end: the one
    /// after the last look that read on in them, or the look that first found them where none did.
    whole_from: u64,
}

/// The last whole look of a harness.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Whole {
    /// The latest start of a whole look of the harness.
    began: Timestamp,
    /// The count of the last whole look of the harness among the looks.
    count: u64,
}

/// What the hour of a quiet session ran from ([`Due`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Since {
    /// Its last event, and the last growth of its transcripts that a look saw, lie the hour or more
    /// before the clock of the daemon.
    LastEvent,
    /// The whole looks of an hour read nothing new of it, as where the clock of its harness runs
    /// ahead of the daemon's.
    Looks,
}

/// A quiet session, by its harness and the harness's id of it, and what its hour ran from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Due {
    /// The harness, by the name under which the adapters know it.
    pub harness: String,
    /// The harness's id of the session.
    pub session: String,
    /// What its hour ran from.
    pub since: Since,
}

/// What the looks of the importer found, as the hub keeps it in memory.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Quiet {
    /// What the looks found of each session, by its harness and the harness's id of it.
    held: BTreeMap<(String, String), Held>,
    /// The last whole look of each harness.
    whole: BTreeMap<String, Whole>,
    /// The looks taken so far, of every harness.
    looks: u64,
    /// The sessions, by their harness and the harness's id of them, that a look read on in or
    /// found since the daemon started, kept after their end: a look that reads on in one of them
    /// saw it grow, as where a line takes its end back. It holds one entry for each session that
    /// the importer followed since the start, as the importer holds the progress of each of their
    /// transcripts.
    followed: BTreeSet<(String, String)>,
    /// The sessions of which the last look of their harness left a transcript unread ([`Look::left`]).
    left: BTreeSet<(String, String)>,
}

impl Quiet {
    /// Takes a look in.
    pub fn take(&mut self, look: Look) {
        self.looks = self.looks.saturating_add(1);
        let count = self.looks;
        self.left.retain(|(harness, _)| *harness != look.harness);
        let left = look.left.into_iter();
        self.left
            .extend(left.map(|session| (look.harness.clone(), session)));
        for session in look.grown {
            let key = (look.harness.clone(), session);
            // The first look that reads a session sees no growth.
            let first = self.followed.insert(key.clone());
            let held = self.held.entry(key).or_insert(Held {
                grew: look.ended,
                seen: None,
                whole_from: count,
            });
            held.grew = held.grew.max(look.ended);
            if !first {
                held.seen = Some(held.seen.map_or(look.ended, |seen| seen.max(look.ended)));
            }
            held.whole_from = count.saturating_add(1);
        }
        for session in look.found {
            let key = (look.harness.clone(), session);
            self.followed.insert(key.clone());
            self.held.entry(key).or_insert(Held {
                grew: look.ended,
                seen: None,
                whole_from: count,
            });
        }
        if look.whole {
            let whole = self.whole.entry(look.harness).or_insert(Whole {
                began: look.began,
                count,
            });
            whole.began = whole.began.max(look.began);
            whole.count = count;
        }
    }

    /// The quiet sessions (the module doc): each read whole, a whole look of its harness after the
    /// last look that read on in its transcripts, and either the later of its last event, as `last`
    /// gives it by its harness and the harness's id of it, and the end of the last look that saw
    /// its transcripts grow lies [`QUIET_FOR_MS`] or more before `now`, the clock of the daemon, or
    /// the last whole look of its harness began that long or longer after the end of the last look
    /// that read on in it.
    pub fn due(&self, now: Timestamp, last: impl Fn(&str, &str) -> Option<Timestamp>) -> Vec<Due> {
        let an_hour = |since: Option<hive_core::time::Duration>| {
            since.is_some_and(|quiet| u64::from(quiet) >= QUIET_FOR_MS)
        };
        self.held
            .iter()
            .filter_map(|((harness, session), held)| {
                let whole = self.whole.get(harness)?;
                let is_left = self.left.contains(&(harness.clone(), session.clone()));
                if is_left || whole.count < held.whole_from {
                    // Not read whole: a line of it waits, or no whole look came after the last that read on in it.
                    return None;
                }
                // The hour runs from the later of its last event and the last growth seen.
                let from = last(harness, session)
                    .map(|last| held.seen.map_or(last, |seen| last.max(seen)));
                let since = if an_hour(whole.began.since(held.grew)) {
                    Since::Looks
                } else if an_hour(from.and_then(|from| now.since(from))) {
                    Since::LastEvent
                } else {
                    return None;
                };
                Some(Due {
                    harness: harness.clone(),
                    session: session.clone(),
                    since,
                })
            })
            .collect()
    }

    /// Whether a look of the importer read on in the transcripts of a session, by its harness and
    /// the harness's id of it, or first found them, after `since` (`Held::grew`): whether its
    /// transcripts moved since then, as far as the importer sees them (`unseen.rs`). The first look
    /// after a start counts, as what it reads grew while no daemon ran. One of which a transcript stands
    /// unread may have moved at any time.
    pub fn moved_since(&self, harness: &str, session: &str, since: Timestamp) -> bool {
        let of = (harness.to_owned(), session.to_owned());
        let grew = self.held.get(&of).map(|held| held.grew);
        self.left.contains(&of) || grew.is_some_and(|grew| grew > since)
    }

    /// Whether a whole look of the importer of `harness` came since the start (`unseen.rs`, The
    /// first looks).
    pub fn had_a_whole_look(&self, harness: &str) -> bool {
        self.whole.contains_key(harness)
    }

    /// Forgets a session, whose end the tree holds: a look that finds it grown takes it up again,
    /// and saw it grow.
    pub fn forget(&mut self, harness: &str, session: &str) {
        self.held.remove(&(harness.to_owned(), session.to_owned()));
    }

    /// How many sessions it holds.
    pub fn len(&self) -> usize {
        self.held.len()
    }

    /// Whether it holds no session.
    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }
}

/// The time that one job of the writer has spent, on the clock of the daemon, against its budget:
/// the job of the ends of quiet sessions against [`QUIET_ENDS_BUDGET_MS`] (the module doc, The
/// end), and the job of the rows of a step of the fold against its own (`hub/fold.rs`,
/// `WRITE_MS`). Each counts its pieces of work, an end or the rows of a rest and its parts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Spent {
    /// When the job began.
    began: Timestamp,
    /// The pieces that it made.
    ends: usize,
    /// The longest of its pieces, in milliseconds.
    longest: u64,
    /// Its budget, in milliseconds.
    budget: u64,
    /// The most pieces that it makes, whatever the clock says.
    most: usize,
}

impl Spent {
    /// The time of a job of the ends of quiet sessions that began at `began`.
    pub fn began(began: Timestamp) -> Self {
        Self::within(began, QUIET_ENDS_BUDGET_MS, QUIET_ENDS_MOST)
    }

    /// The time of a job that began at `began`, with a budget of `budget` milliseconds and at most
    /// `most` pieces.
    pub fn within(began: Timestamp, budget: u64, most: usize) -> Self {
        Self {
            began,
            ends: 0,
            longest: 0,
            budget,
            most,
        }
    }

    /// Whether the job makes one more piece at `now`: its first always, so that a backlog moves on
    /// whatever a piece costs, and another where it has made fewer than its most,
    /// [`QUIET_ENDS_MOST`] for the ends, and the time since it began, with its longest piece so
    /// far, stays within its budget, [`QUIET_ENDS_BUDGET_MS`] for the ends. A clock set back within
    /// the job ends it.
    pub fn more(&self, now: Timestamp) -> bool {
        if self.ends == 0 {
            return true;
        }
        self.ends < self.most
            && now
                .since(self.began)
                .is_some_and(|spent| u64::from(spent).saturating_add(self.longest) <= self.budget)
    }

    /// Counts a piece, an end, that began at `before` and was made at `after`.
    pub fn ended(&mut self, before: Timestamp, after: Timestamp) {
        self.ends = self.ends.saturating_add(1);
        let took = after.since(before).map_or(0, u64::from);
        self.longest = self.longest.max(took);
    }

    /// The pieces, the ends, that the job made.
    pub fn ends(&self) -> usize {
        self.ends
    }
}

#[cfg(test)]
mod tests;
