//! The search of what passed unchecked. While the vault of the home gives no values, an event is written
//! with no more than the values that were known last taken out of it (`through.rs`), and an event
//! `secret.passed` says from where on. Once the sanitizer is open again the daemon reads the log from there
//! to its end and holds each event against the values of now. For each secret whose value it finds it writes
//! an event `secret.passed`, which names the secret and the first event that holds the value, and the event
//! `secret.searched` ends the search. The log only grows, so what was found stays where it is, and the
//! secret is to be rotated.
//!
//! It looks for the values that have a handle. What the patterns find needs no vault, so it was taken out of
//! each event as that was written. It finds whole values alone: a name that was cut short before it was
//! written can hold the start of one, which nothing finds any more.
//!
//! # The stretch
//!
//! The projection [`Unsearched`] holds each event `secret.passed` that no event `secret.searched` names yet.
//! It is made of the log at a start, as every projection is, so a daemon that was stopped or killed before
//! the end of a search begins it again, and one that ended is never made twice. A build that wrote these
//! events and searched nothing left them open, so the first daemon that searches takes them up as well.
//!
//! The text that brought the event stands before it, and where a job wrote several texts at once, more than
//! one can. So a stretch begins [`BEFORE`] events before its event, and never before the end of the last search,
//! up to which everything was searched.
//!
//! One search covers every stretch that is open: it begins with the first, and ends each whose event it
//! meets on its way.
//!
//! # A step
//!
//! A step reads at most [`PAGE`] events and searches none after the first [`STEP_BYTES`] of them, with no
//! lock of the hub held and on a reader of its own, so neither a hook nor a page waits for it. Each step goes
//! by the values that the vault guards then. Those are no fewer than the ones that it guarded as the text
//! passed, since a value that was rotated or removed is still found. So a vault that changes meanwhile takes
//! nothing back of what was searched. One that takes a new value is not searched for it from the start: that
//! value was no secret of Hive when the text passed, and a vault that changes often would keep the search
//! from its end.
//!
//! The end is a job of the writer (`hub/search.rs`). It reads what the log took since the last step, and only
//! where that is within [`END_BYTES`] and one page does it write what was found and the events that end the
//! search, in one batch. So nothing is told twice. A job that began while the sanitizer was closed stands
//! either before that batch, and is read by it, or after it, and then brings an event of its own (`Says::passed`).
//!
//! The daemon may hear that such a batch was not kept though the log holds it, as where the sync after it failed.
//! So the log alone says that a search ended: a pass that meets the end of a search on its way lets go of all
//! that it found before, which that search told.

use core::num::{NonZeroU64, NonZeroUsize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use hive_core::cost::Count;
use hive_core::event::secret::{OpenDoor, Searched, Unchecked};
use hive_core::event::{Data, EventId, ReadEvent};
use hive_core::handle::{Handle, SecretRef};
use hive_core::id::{AgentId, RunId, SessionId, TurnId, WorkspaceId};
use hive_rules::sanitizer::{Finder, Masked, MaskedEvent, event, mask};
use hive_store::contract::{
    Entry, Position, Projection, ReadError, Reader, Reads, Scope, StoreError, Stored,
};

#[cfg(test)]
mod tests;

/// The most events that a step reads.
pub const PAGE: NonZeroUsize = NonZeroUsize::new(256).unwrap();

/// The bytes of the texts after which a step searches no further event.
pub const STEP_BYTES: usize = 256 * 1024;

/// The same for the job of the writer that ends the search, behind which the hooks wait.
pub const END_BYTES: usize = 64 * 1024;

/// How many events before the one that tells of it a stretch begins. A job that appends without the ingest
/// wrote that event behind all of its texts, before the door wrote it in front of them.
pub const BEFORE: usize = 64;

/// How many secrets a line for the person names.
const SAID: usize = 8;

/// A stretch of the log that passed unchecked and was not searched.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stretch {
    /// The event `secret.passed` that tells of it.
    passed: EventId,
    /// The place behind which it begins, or `None` for the start of the log.
    from: Option<Position>,
}

/// The stretches that no event `secret.searched` ended (the module doc).
#[derive(Clone, Default, Debug)]
pub struct Unsearched {
    /// In the order of the log.
    open: Vec<Stretch>,
    /// The places of the last events, [`BEFORE`] at the most, and none before the end of the last search.
    before: VecDeque<Position>,
    /// The end of the last search. What stands before it was searched, so no later stretch begins there.
    ended: Option<Position>,
}

/// Two are the same that hold the same stretches. Where one begins is a place of the log as it was then: an
/// event before it that came again since stands at the end of the log, so a new reading of the log begins it
/// earlier.
impl PartialEq for Unsearched {
    fn eq(&self, other: &Self) -> bool {
        let passed =
            |one: &Self| -> Vec<EventId> { one.open.iter().map(|one| one.passed).collect() };
        passed(self) == passed(other)
    }
}

impl Unsearched {
    /// The first of the stretches, with which a search begins.
    pub fn first(&self) -> Option<Stretch> {
        self.open.first().copied()
    }
}

/// The event that tells of a stretch, where `event` is one: a text passed the door of what Hive stores, and
/// nothing was looked for.
fn begins(event: &ReadEvent) -> Option<EventId> {
    match event {
        ReadEvent::Read(event) => match &event.data {
            Data::SecretPassed(Unchecked {
                door: OpenDoor::Stored {},
                secret: None,
                ..
            }) => Some(event.id),
            _ => None,
        },
        _ => None,
    }
}

/// The event whose stretch `event` ends, where it ends one.
fn ends(event: &ReadEvent) -> Option<EventId> {
    match event {
        ReadEvent::Read(event) => match &event.data {
            Data::SecretSearched(searched) => Some(searched.passed),
            _ => None,
        },
        _ => None,
    }
}

impl Projection for Unsearched {
    fn name(&self) -> &'static str {
        "unsearched"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, stored: &Stored) {
        if let Some(passed) = begins(&stored.event)
            && self.open.iter().all(|open| open.passed != passed)
        {
            let from = self.before.front().copied();
            self.open.push(Stretch {
                passed,
                from: from.filter(|_| self.before.len() == BEFORE).or(self.ended),
            });
        }
        if let Some(passed) = ends(&stored.event) {
            self.open.retain(|open| open.passed != passed);
            self.before.clear();
            self.ended = Some(stored.position);
            return;
        }
        if self.before.len() == BEFORE {
            self.before.pop_front();
        }
        self.before.push_back(stored.position);
    }

    /// An event that comes again changes no stretch: Hive draws the ids of the two kinds itself, and the store
    /// takes a text that it holds once. Another event that comes again stands at the end of the log now.
    fn replace(&mut self, stored: &Stored) -> bool {
        self.apply(stored);
        true
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Where an event of the sanitizer stands: at the installation by default, or at a session.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct At {
    /// The run.
    pub run: Option<RunId>,
    /// The agent of the session.
    pub agent: Option<AgentId>,
    /// The session.
    pub session: Option<SessionId>,
    /// The turn.
    pub turn: Option<TurnId>,
}

/// The session that an event tells of, and its turn where it names one.
type Told = (SessionId, Option<TurnId>);

/// A secret whose value stands in what passed.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Found {
    secret: Handle,
    /// The first event that holds the value, or `None` where its id is of a form that a later build wrote.
    first: Option<EventId>,
    /// The sessions of whose events one holds it, or that began in a folder which does. Each has its place in the
    /// order in which the search met them, and the turn of its first such event.
    told: BTreeMap<SessionId, (usize, Option<TurnId>)>,
    /// The folders that hold it. The event of a folder names no session, and each session that begins in it names
    /// the folder.
    folders: BTreeSet<WorkspaceId>,
    /// The change of the last event that holds it.
    last: NonZeroU64,
    /// How many events hold it.
    events: usize,
}

impl Found {
    /// Notes that an event of the session of `told` holds it, or that the session began in such a folder.
    fn stands(&mut self, (session, turn): Told) {
        let next = self.told.len();
        self.told.entry(session).or_insert((next, turn));
    }

    /// The first of its sessions, in the order in which the search met them, for which `at` gives a place.
    fn first_at(&self, at: impl Fn(Told) -> Option<At>) -> Option<At> {
        let mut told: Vec<_> = self.told.iter().collect();
        told.sort_unstable_by_key(|(_, (place, _))| *place);
        (told.into_iter()).find_map(|(session, (_, turn))| at((*session, *turn)))
    }
}

/// How far a search came.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pass {
    /// The place up to which the log was searched, or `None` at its start.
    at: Option<Position>,
    /// The change of the last event that was searched.
    last: Option<NonZeroU64>,
    found: Vec<Found>,
    /// The events whose stretches end with it, each with the change of the text that brought it. The first is
    /// the one that it began with, which counts whatever was found.
    ends: Vec<(EventId, Option<NonZeroU64>)>,
}

impl Pass {
    /// The search at the start of `stretch`.
    pub fn begin(stretch: Stretch) -> Self {
        Self {
            at: stretch.from,
            last: None,
            found: Vec::new(),
            ends: vec![(stretch.passed, None)],
        }
    }

    /// One step (the module doc), which searches no further event after the first `most` bytes. It says whether
    /// the log held nothing more behind it. Where the store does not know the place that the last step reached,
    /// as after a compaction, the search begins again with the next step, at the start of the log.
    ///
    /// # Errors
    ///
    /// Why the store did not read. The pass is as it was, so the next step goes on from there.
    pub fn step(
        &mut self,
        reader: &dyn Reader,
        values: &dyn Finder,
        most: usize,
    ) -> Result<bool, StoreError> {
        let page = match reader.read(&Scope::All, self.at.as_ref(), PAGE) {
            Ok(page) => page,
            Err(ReadError::Store(error)) => return Err(error),
            Err(ReadError::Stale(_)) => {
                self.ends.truncate(1);
                (self.at, self.last, self.found) = (None, None, Vec::new());
                return Ok(false);
            }
        };
        let mut bytes = 0;
        for stored in page.entries.iter().filter_map(Entry::event) {
            if bytes >= most {
                return Ok(false);
            }
            bytes += stored.text.get().len();
            self.search(stored, values);
            self.at = Some(stored.position);
        }
        self.at = page.until.or(self.at);
        Ok(!page.more)
    }

    fn search(&mut self, stored: &Stored, values: &dyn Finder) {
        let change = stored.position.change();
        if let Some(passed) = begins(&stored.event)
            && self.ends.iter().all(|(one, _)| *one != passed)
        {
            self.ends.push((passed, self.last.or(Some(change))));
        }
        if let Some(passed) = ends(&stored.event) {
            self.ends.retain(|(one, _)| *one != passed);
            self.found.clear();
        }
        self.last = Some(change);
        let told = told_of(&stored.event);
        if let (Some(told), Some(folder)) = (told, begun_in(&stored.event)) {
            let of_the_folder = |found: &&mut Found| found.folders.contains(&folder);
            for found in self.found.iter_mut().filter(of_the_folder) {
                found.stands(told);
            }
        }
        let secrets = secrets_of(stored.text.get(), values);
        if secrets.is_empty() {
            return;
        }
        let first = stored.event.id().to_string().parse().ok();
        for secret in secrets {
            let known = self.found.iter().position(|found| found.secret == secret);
            let at = known.unwrap_or_else(|| {
                self.found.push(Found {
                    secret,
                    first,
                    told: BTreeMap::new(),
                    folders: BTreeSet::new(),
                    last: change,
                    events: 0,
                });
                self.found.len() - 1
            });
            let found = &mut self.found[at];
            found.last = change;
            found.events += 1;
            found.folders.extend(folder_of(&stored.event));
            if let Some(told) = told {
                found.stands(told);
            }
        }
    }

    /// Whether no stretch is left that it ends, since the log holds the end of each. It then has nothing to tell.
    pub fn is_over(&self) -> bool {
        self.ends.is_empty()
    }

    /// Whether it found the value of a secret.
    pub fn finds(&self) -> bool {
        !self.found.is_empty()
    }

    /// What the end of the search writes: an event for each secret that was found, and one for each stretch,
    /// which counts the secrets that stand in it.
    ///
    /// The inbox asks the person to rotate a secret where the event stands at a session. So it stands at the first
    /// session of whose events one holds the value, or that began in a folder which does, and of which `stands`
    /// gives the run and the agent. It gives none of one that folded: an event of such a session would bring back
    /// all that it holds. Where it gives none of any, the event stands at the installation, which names the secret
    /// all the same.
    pub fn told(&self, stands: impl Fn(SessionId) -> Option<(RunId, AgentId)>) -> Vec<(Data, At)> {
        let at = |(session, turn): Told| {
            let (run, agent) = stands(session)?;
            Some(At {
                run: Some(run),
                agent: Some(agent),
                session: Some(session),
                turn,
            })
        };
        let found = self.found.iter().map(|found| {
            let data = Unchecked {
                door: OpenDoor::Stored {},
                secret: Some(SecretRef::Handle {
                    handle: found.secret.clone(),
                }),
                event: found.first,
            };
            let at = found.first_at(at).unwrap_or_default();
            (Data::SecretPassed(data), at)
        });
        let ended = self.ends.iter().map(|(passed, from)| {
            let within = self.found.iter().filter(|found| Some(found.last) >= *from);
            let searched = Searched {
                passed: *passed,
                found: Count::new(within.count() as u64).unwrap_or_default(),
            };
            (Data::SecretSearched(searched), At::default())
        });
        found.chain(ended).collect()
    }

    /// What the person is told of it, in words that hold no value.
    pub fn says(&self) -> String {
        if self.found.is_empty() {
            return "what was written while the sanitizer was closed was searched, and no value of the vault stands whole in it".to_owned();
        }
        let mut secrets: Vec<String> = (self.found.iter().take(SAID))
            .map(|found| {
                let named = found.secret.as_str();
                let first = (found.first).map_or_else(|| "unknown".to_owned(), |id| id.to_string());
                match found.events {
                    1 => format!("{named} in the event {first}"),
                    events => format!("{named} in {events} events, the first of them {first}"),
                }
            })
            .collect();
        if let more @ 1.. = self.found.len().saturating_sub(SAID) {
            secrets.push(format!("and {more} more"));
        }
        format!(
            "what was written while the sanitizer was closed was searched, and holds the values of secrets, which are to be rotated: {}",
            secrets.join("; ")
        )
    }
}

/// The session that `event` tells of: that of its envelope, or the one in which a worker was reported.
fn told_of(event: &ReadEvent) -> Option<Told> {
    let ReadEvent::Read(event) = event else {
        return None;
    };
    match event.session {
        Some(session) => Some((session, event.turn)),
        None => event.data.key_session().map(|session| (session, None)),
    }
}

/// The folder that `event` records.
fn folder_of(event: &ReadEvent) -> Option<WorkspaceId> {
    match event {
        ReadEvent::Read(event) => match &event.data {
            Data::WorkspaceRecorded(recorded) => Some(recorded.workspace),
            _ => None,
        },
        _ => None,
    }
}

/// The folder in which the session began whose start `event` is.
fn begun_in(event: &ReadEvent) -> Option<WorkspaceId> {
    match event {
        ReadEvent::Read(event) => match &event.data {
            Data::SessionStarted(started) => Some(started.workspace),
            _ => None,
        },
        _ => None,
    }
}

/// The secrets whose values stand in the text of an event, each once.
fn secrets_of(text: &str, values: &dyn Finder) -> Vec<Handle> {
    let secrets: Vec<SecretRef> = match mask(text.as_bytes(), values) {
        Masked::Clean => return Vec::new(),
        Masked::Rewritten(masked) => masked
            .places()
            .iter()
            .flat_map(|place| place.secrets.clone())
            .collect(),
        // It was not read to its end as a whole, so it is read string by string as well.
        Masked::Held(held) => {
            let mut found = held.found().to_vec();
            if let MaskedEvent::Masked(event) | MaskedEvent::Stays(event, _) = event(text, values) {
                found.extend(event.places.into_iter().flat_map(|place| place.secrets));
            }
            found
        }
    };
    let mut handles = Vec::new();
    for secret in secrets {
        if let SecretRef::Handle { handle } = secret
            && !handles.contains(&handle)
        {
            handles.push(handle);
        }
    }
    handles
}
