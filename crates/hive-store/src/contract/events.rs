//! Appending events, reading them, the counts, and the record of a difference.

use core::fmt;
use core::num::{NonZeroU64, NonZeroUsize};
use std::collections::BTreeSet;

use hive_core::event::{KindName, NotAnEvent, ReadEvent, Stated};
use hive_core::id::{ProjectId, RunId, SessionId};
use hive_core::name::RunName;
use serde_json::value::RawValue;
use uuid::Uuid;

use super::blobs::Blobs;
use super::position::{Position, Stale, StoreId};

/// A store: one writer, the blobs, and readers made from it.
///
/// What a store does is stated on [`Writer`], [`Reader`] and [`Blobs`], and the suite of the
/// feature `suite` (`hive_store::contract::suite`) holds every implementation to it.
pub trait Store: Writer + Blobs {
    /// The readers of this store.
    type Reader: Reader + 'static;

    /// A reader of the store. It sees every append that the store committed before each of its
    /// calls began.
    ///
    /// Outside a group, a call that writes commits before it returns. A group is one that only a
    /// store's own writer opens, outside this contract, as a writer thread of the store gathers
    /// the calls that wait into one, and a caller of the contract never sees one. Inside a group,
    /// a store may commit appends together after they returned, and until then only the writer
    /// sees them; where that commit fails, none of them took effect in the store as it stands
    /// ([`StoreError`]). The store in memory opens no group, and commits each append as it
    /// returns.
    fn reader(&self) -> Self::Reader;
}

/// The one writer of a store, which the daemon gives to a thread of its own; every append goes
/// through it, one batch at a time.
///
/// A store has one writer for as long as that writer lives: a second opening of the same store,
/// while the first writer is alive, idle or inside a group, is refused at once and changes
/// nothing.
///
/// After an error by which the storage rolled a group back, nothing of the group is kept in the
/// store as it stands ([`StoreError`]), and the writer refuses the rest of it until the group ends; the writer is usable for the next group.
/// Where a failed call leaves the group open, only that call is undone and the group goes on.
pub trait Writer: Send + 'static {
    /// The store written to.
    fn store(&self) -> StoreId;

    /// Appends a batch of texts, and says for each, in its order, what became of it.
    ///
    /// Each text is read as an event, with what it states of its envelope, by the one reading of
    /// `hive-core` (`ReadEvent::from_text_stated`), white space around it left out. A text that is
    /// no JSON, or JSON that is no event, is refused and counted, its text is not kept, and the
    /// rest of the batch is appended. An event that this build cannot read in full is kept as it
    /// came, as an unread event. The store keeps every event as the text that came, byte for byte.
    /// The texts are taken as they came: the check at the door `stored` is the ingest's, before
    /// the append.
    ///
    /// One event per id: an event whose id the store does not hold is new and takes the next
    /// position. One whose id it holds is compared with the held event by
    /// [`held_first`](super::held_first): where it comes first it replaces the held event, takes
    /// the next position and leaves the old one, and otherwise it is kept out. Either way, where
    /// two events of one id differ in more than their source and their time
    /// ([`differs`](super::differs)), the difference is counted and recorded ([`Difference`]).
    /// So appending a text twice is appending it once, and the event an id holds depends neither
    /// on the order in which its events came nor on what this build reads of them.
    ///
    /// An id whose event a compaction removed stays known to the store: a later text of that id is
    /// kept out, as a repeat is, whatever its body, with no difference recorded, and is counted
    /// with the kept out, since the summary of the compaction stands for it.
    ///
    /// Every event is taken: `append` refuses nothing for a run's name, and which events the store
    /// holds does not depend on the order in which the texts came. Every start of a run that this
    /// build reads claims its name where no run of its project holds it, as [`Writer::claim`]
    /// would, whether its text is new, replaces the held text or is kept out. So the names that a
    /// run holds do not depend on the order in which two texts of its start came, which a claim by
    /// the held text alone, or by a text that takes a position alone, would make them do. Where
    /// another run of the project holds the name, the event is kept all the same, the name stays
    /// with the run that holds it, and the store counts the start ([`Counts::contested`]). A
    /// start that this build cannot read claims nothing, since the store cannot read its name.
    ///
    /// A name that a start stated is never given to another run in this store. A store that is
    /// made again from the events that this one holds has the names that those events state. A
    /// name that only a kept-out or a replaced text stated, or that was claimed with no start, is
    /// not among them.
    ///
    /// A batch is appended whole or not at all, though each of its events that is new or replaces
    /// another is a change of its own, at a position of its own: where the store fails, nothing of
    /// the batch is appended in the store as it stands, and the error says so ([`StoreError`]).
    /// An error means the store cannot be written; a refused text is no error. The store in memory
    /// never fails in the middle of a batch, so the suite cannot show this: a store that can fail
    /// there holds it with tests of its own.
    fn append(&mut self, batch: Vec<String>) -> Result<Vec<Appended>, StoreError>;

    /// Claims a name of a project for a run, and says whether the run holds it now or which
    /// other run does.
    ///
    /// A run's name is never given to another run of its project, an ended run's included: a name
    /// stays with the run that first held it, for good. A run may hold more than one name, and a
    /// claim of a name that the run already holds says that it holds it. The daemon claims a name
    /// before it writes the start of the run, so a claim with no start yet is a name that waits
    /// for its run. This is the one rule of a kind that a store holds, and it is the store's
    /// because only the home names runs, the store is its one writer, and a check outside the
    /// store could come apart from the claim: two runs named at once would each pass a check made
    /// before the other was written.
    ///
    /// Where the store fails, nothing is claimed in the store as it stands, and the error says so
    /// ([`StoreError`]).
    fn claim(
        &mut self,
        project: ProjectId,
        name: &RunName,
        run: RunId,
    ) -> Result<Claim, StoreError>;
}

/// What became of the claim of a run's name ([`Writer::claim`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Claim {
    /// The run holds the name: it held it already, or it holds it from this claim.
    Held,
    /// Another run of the project holds the name, and keeps it.
    Taken {
        /// The run that holds the name.
        held_by: RunId,
    },
}

/// What became of one text of a batch.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Appended {
    /// The store did not hold the id: the event is new, at this position.
    New(Position),
    /// The event came first by the rule of the held event and replaced the event the id held. It
    /// is at this position, and the old one is left.
    Replaced {
        /// The new position.
        position: Position,
        /// Whether the two differ in more than their source and their time.
        differs: bool,
    },
    /// The id holds an event that comes first, or this very text, or a compaction removed its
    /// event, so this one is kept out. It is no change, and takes no position.
    Kept {
        /// Whether the two differ in more than their source and their time.
        differs: bool,
    },
    /// The text was refused and counted, and is not kept.
    Refused(Refusal),
}

/// Why a text was refused.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum Refusal {
    /// The text is not JSON.
    NotJson,
    /// The text is JSON and no event: no object, or no UUID as its id.
    NotAnEvent(NotAnEvent),
}

/// The readers of a store. A reader sees a store as it stood when each of its calls began.
pub trait Reader: Send {
    /// The store read.
    fn store(&self) -> StoreId;

    /// The entries of the scope after a position, at most `limit` of them, in the order of their
    /// positions: each an event of the scope or the notice that an id left the scope
    /// ([`Entry`]). Every id comes at most once, at the position of its last change, so the order
    /// of a read is what the API promises its clients. With no position, the read starts at the
    /// beginning.
    ///
    /// An event whose id held a position at or before `after` is given with
    /// [`Stored::again`] set: it replaces an event that the reader may have taken, and a reader
    /// that keeps anything of that event takes the new one in its place. A read from the
    /// beginning never sets it.
    ///
    /// A read of a run or of a session after a position also gives a notice ([`Entry::Left`])
    /// for each id whose event is not of the scope now and that held an event of the scope at a
    /// position at or before `after`: an event of the id was replaced by one that states another
    /// run or session, so a reader of the scope may hold an event that the scope no longer has. A
    /// reader that keeps what it read drops what it keeps of that id. The notice counts against
    /// `limit` as an event does, and stands at the position of the id's last change. A read
    /// from the beginning gives no notice, and a read of every event never does. A notice may
    /// come for an id that the reader never took, where the id left the scope before the reader
    /// passed it: that is the safe side, as it is for an event that comes again.
    ///
    /// So a follower of a scope, which reads page after page, each after the `until` of the one
    /// before, takes every event in place of what it holds of the id and drops the id of every
    /// notice, and ends with what a new reader of the scope gets, whatever the order in which the
    /// events came and wherever the pages were cut.
    ///
    /// A position this store does not know gives [`ReadError::Stale`], and the reader starts again
    /// with no position: a position of another store, one later than any change of this store,
    /// one whose check is not the one that this store gives for its change (a copy of the store
    /// that went its own way, [`Stale::Diverged`]), or one that this store gave before a
    /// compaction whose span holds its change ([`Stale::Pruned`]).
    ///
    /// After any number of compactions made before the read, a read from the beginning, in pages
    /// of any size, reaches the end and gives each held event once, in the order of its position,
    /// and no compacted event.
    fn read(
        &self,
        scope: &Scope,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError>;

    /// The ids of the events of a scope at changes up to `until`, each with the session that its
    /// text states ([`Stated::session`]), in the order of their changes: what a read of the scope
    /// from the beginning gives of those events, without their texts, for a caller that keeps no
    /// more of them, as the fold keeps the keys of the events of a group. By default it reads the
    /// scope in pages of `page`; a store that can give the ids alone gives the same without
    /// reading a text.
    ///
    /// Where the default reads more than one page, each page sees the store as it stood when its
    /// read began, so the answer is several views of the store and not one, as a read of a scope
    /// page by page is: an event replaced between two pages may be left out or given twice. A
    /// store whose `more` names no `until` past the position the read started after is refused
    /// with an error, and never read again.
    fn ids_of(
        &self,
        scope: &Scope,
        until: u64,
        page: NonZeroUsize,
    ) -> Result<Vec<(Uuid, Option<SessionId>)>, StoreError> {
        let mut ids = Vec::new();
        let mut at: Option<Position> = None;
        loop {
            let read = self
                .read(scope, at.as_ref(), page)
                .map_err(|error| match error {
                    ReadError::Stale(stale) => StoreError::new(format!(
                        "a read of the ids of {scope:?} from the beginning was stale: {stale}"
                    )),
                    ReadError::Store(error) => error,
                })?;
            for event in read.entries.iter().filter_map(Entry::event) {
                if event.position.change().get() > until {
                    return Ok(ids);
                }
                ids.push((event.event.id(), event.stated.session));
            }
            if !read.more {
                return Ok(ids);
            }
            match read.until {
                Some(next) if at != Some(next) => at = Some(next),
                _ => {
                    return Err(StoreError::new(format!(
                        "a read of the ids of {scope:?} after {at:?} holds more and ends at {:?}, where it started: the store reads no further",
                        read.until
                    )));
                }
            }
        }
    }

    /// The events of one kind that a read of every event after a position gives, in its order and at
    /// its positions: those whose text states the kind ([`Stated::kind`]), the events that this
    /// build cannot read included. By default it reads every event ([`Scope::All`]) and leaves out
    /// the others; a store that finds the kind of an event without its text gives the same and
    /// decodes no text of another kind.
    ///
    /// A page holds at most `limit` events and may hold fewer, or none, while more follow: `more`
    /// says whether the store holds a change after `until` that this call did not look at, and
    /// `until` is the position up to which it looked, from which the next page starts. An event came
    /// again ([`Stored::again`]) by the start of its own page, as in a read of every event. A
    /// position that the store does not know is stale as for [`Reader::read`].
    ///
    /// It reads what the store holds, for a caller that starts at the beginning. It is not for
    /// following: where an event of the kind is replaced by one of its id that states another
    /// kind, a read after a position gives no notice of it, and a follower of every event sees
    /// the new one.
    ///
    /// An event whose text is lost stays unread at its place in every read. A store that finds the
    /// kind without the text gives it with the events of the kind that it still states. It gives one
    /// of which it knows no kind with those of every kind, as it may be of any, once a read of every
    /// event met it.
    fn of_kind(
        &self,
        kind: &KindName,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        let mut page = self.read(&Scope::All, after, limit)?;
        page.entries.retain(|entry| {
            entry
                .event()
                .is_some_and(|event| event.stated.kind.as_ref() == Some(kind))
        });
        Ok(page)
    }

    /// What a reader that follows some kinds and families takes of a read of every event after a
    /// position, in its order and at its positions:
    ///
    /// - the events whose text states one of them ([`Stated::kind`], [`KindOrFamily::admits`]), the
    ///   events that this build cannot read included;
    /// - each event of another kind that came again ([`Stored::again`]) and whose id has a record of a
    ///   difference ([`Reader::difference`]): the reader may hold an earlier event of the id, which
    ///   may have stated one of the kinds, and tells the two apart by the kind that the event states
    ///   now. A read from the beginning gives none of these.
    ///
    /// By default it reads every event ([`Scope::All`]) and leaves out the others; a store that finds
    /// the events of a kind without the others gives the same and reads no other event. A page is one
    /// as [`Reader::of_kind`] states it: it holds at most `limit` events and may hold fewer, or none,
    /// while more follow, and an event came again by the start of its own page.
    fn of_kinds(
        &self,
        kinds: &[KindOrFamily],
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        let mut page = self.read(&Scope::All, after, limit)?;
        let mut kept = Vec::with_capacity(page.entries.len());
        for entry in page.entries {
            let Some(event) = entry.event() else {
                continue;
            };
            let stated = event.stated.kind.as_ref();
            if stated.is_some_and(|kind| kinds.iter().any(|named| named.admits(kind)))
                || (event.again && self.difference(event.stated.id)?.is_some())
            {
                kept.push(entry);
            }
        }
        page.entries = kept;
        Ok(page)
    }

    /// The earlier places of an id: for each change of the id below `before` that is no longer its
    /// last, in the order of the changes, the run and the session that the text of that change
    /// stated ([`Stated::run`], [`Stated::session`]). The change that the id holds now gives none,
    /// and an id that the store never held gives none.
    ///
    /// They are the places from which a read of a run or of a session gives the notice that an id
    /// left it ([`Entry::Left`]). A caller that keeps something of an event by the run or the
    /// session that it stated finds by them where an event that comes again elsewhere stood
    /// before, as the fold of the daemon finds the group that held it, and keeps no key of the
    /// event for that.
    ///
    /// By default it gives an error that says that the store does not give the earlier places of
    /// an id, so that a store that keeps no such places answers no caller wrongly. A store that
    /// keeps them gives them.
    fn earlier(&self, id: Uuid, before: u64) -> Result<Vec<Earlier>, StoreError> {
        let _ = (id, before);
        Err(StoreError::new(NotGiven {
            store: self.store(),
        }))
    }

    /// The event an id holds, or `None` where the store holds no event of that id. It is given
    /// with [`Stored::again`] unset.
    fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError>;

    /// What the store holds, and what it refused.
    fn counts(&self) -> Result<Counts, StoreError>;

    /// The record of a difference between the events of an id, or `None` where they never
    /// differed.
    fn difference(&self, id: Uuid) -> Result<Option<Difference>, StoreError>;

    /// The run of a project that holds a name, or `None` where no run of the project ever held it.
    ///
    /// A name is held by a claim ([`Writer::claim`]) or by a start of a run that this build read
    /// under a name that no run held, whether the store holds the text of that start, replaced it
    /// or kept it out ([`Writer::append`]). So a run holds the name of each text of its start that
    /// this build read and that no other run held, in whatever order the texts came. For a name
    /// that two starts contest, it is the run that held it first, so, like the record of a
    /// difference, it may depend on the order in which the events came. Which event an id holds
    /// never does.
    fn run_named(&self, project: ProjectId, name: &RunName) -> Result<Option<RunId>, StoreError>;
}

/// An earlier place of an id ([`Reader::earlier`]): a change of the id that is no longer its last,
/// and the run and the session that the text of that change stated.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Earlier {
    /// The change.
    pub change: NonZeroU64,
    /// The run that its text stated ([`Stated::run`]).
    pub run: Option<RunId>,
    /// The session that its text stated ([`Stated::session`]).
    pub session: Option<SessionId>,
}

/// The error of a store that does not give the earlier places of an id, which the default body of
/// [`Reader::earlier`] gives. The suite of the stores knows it by its type.
#[derive(Debug)]
pub(crate) struct NotGiven {
    store: StoreId,
}

impl fmt::Display for NotGiven {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the store {} does not give the earlier places of an id (Reader::earlier)",
            self.store
        )
    }
}

impl std::error::Error for NotGiven {}

/// A kind of events or a family of kinds, as a read of some kinds names them ([`Reader::of_kinds`]).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum KindOrFamily {
    /// The events of one kind, such as `timer.fired`.
    Kind(KindName),
    /// The events of every kind of a family, by the word before the dot, such as `timer`: those that
    /// this build does not know among them.
    Family(String),
}

impl KindOrFamily {
    /// Whether an event that states this kind is one of them.
    pub fn admits(&self, kind: &KindName) -> bool {
        match self {
            Self::Kind(named) => named == kind,
            Self::Family(family) => kind
                .as_str()
                .split_once('.')
                .is_some_and(|(of, _)| of == family),
        }
    }
}

/// Which events a read gives.
///
/// A read of a run or of a session is a feed to follow: an event can leave the scope, where an
/// event of its id that states another run or session replaces it, and a read after a position
/// gives a notice for it ([`Entry::Left`]). A follower takes each event of a page in place of
/// what it holds of its id, and drops what it holds of the id of each notice, as the doc of
/// [`Reader::read`] says.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Scope {
    /// Every event of the store.
    All,
    /// The events of one run, by the run that their text states ([`Stated::run`]), the events
    /// that this build cannot read included.
    Run(RunId),
    /// The events of one session, by the session that their text states
    /// ([`Stated::session`]), the events that this build cannot read included.
    Session(SessionId),
}

impl Scope {
    /// Whether an event that states this of its envelope is in the scope.
    pub fn holds(&self, stated: &Stated) -> bool {
        match self {
            Self::All => true,
            Self::Run(run) => stated.run == Some(*run),
            Self::Session(session) => stated.session == Some(*session),
        }
    }
}

/// One page of a read.
#[derive(Clone, Debug)]
pub struct Page {
    /// The entries, in the order of their positions: each an event of the scope, or the notice
    /// that an id left the scope. A read of every event gives events alone.
    pub entries: Vec<Entry>,
    /// Where the next read starts: the position up to which the store looked, which may lie past
    /// the last event of the scope. `None` only where the store holds nothing.
    pub until: Option<Position>,
    /// Whether the store holds more of the scope after `until`.
    pub more: bool,
}

/// One entry of a page: an event of the scope, or the notice that an id left the scope. A page
/// is one list of both, in the order of positions, so a follower cannot take the one and overlook
/// the other.
#[derive(Clone, Debug)]
pub enum Entry {
    /// An event of the scope, boxed so that a notice stays small.
    Event(Box<Stored>),
    /// The id held an event of the scope at a position at or before the one that the read started
    /// after, and its event is not of the scope now. A follower of the scope drops what it holds
    /// of the id. It names nothing of the event, which is another scope's.
    Left {
        /// The id.
        id: Uuid,
        /// The position of the id's last change, which took its event out of the scope or came
        /// after the change that did.
        position: Position,
    },
}

impl Entry {
    /// Where the entry stands.
    pub fn position(&self) -> Position {
        match self {
            Self::Event(stored) => stored.position,
            Self::Left { position, .. } => *position,
        }
    }

    /// The id of the event, or the id that left.
    pub fn id(&self) -> Uuid {
        match self {
            Self::Event(stored) => stored.event.id(),
            Self::Left { id, .. } => *id,
        }
    }

    /// The event, where the entry is one.
    pub fn event(&self) -> Option<&Stored> {
        match self {
            Self::Event(stored) => Some(stored.as_ref()),
            Self::Left { .. } => None,
        }
    }
}

/// An event as a store holds it.
#[derive(Clone, Debug)]
pub struct Stored {
    /// Where it stands.
    pub position: Position,
    /// The event, read by this build, or kept unread.
    pub event: ReadEvent,
    /// What its text states of its envelope, as `hive-core` reads it, the version that the event
    /// was stored in among it.
    pub stated: Stated,
    /// The text that came, byte for byte. Where the store lost it, a text of the store stands in its
    /// place, which says why and what is still known of the event.
    pub text: Box<RawValue>,
    /// Whether its id held a position at or before the position that the read started after: the
    /// event replaces one that the reader may have taken, and comes again.
    ///
    /// It may be set for an event that the reader never took, where the earlier position of its id
    /// was left before the reader passed it. That is the safe side: a reader that takes such an
    /// event in place of one it never had loses nothing, where a reader that missed an event that
    /// came again would keep what the store no longer holds.
    pub again: bool,
}

/// What a store holds, and what it refused, since it was made.
///
/// `unread` and `contested` are of the build that reads the store: a store opened by a build that
/// reads other kinds than the build that read it last counts them again from the events it holds,
/// as this build reads them, and adds nothing to what that build counted. After such an opening,
/// `contested` counts the held starts under a name that another run holds. A name stays with the
/// run that holds it, though the build that reads the store now cannot read the start that
/// claimed it. The other counts are of the texts as they came, and such an opening does not change
/// them.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Counts {
    /// The ids it holds an event of.
    pub held: u64,
    /// Of those, the ones whose event this build cannot read.
    pub unread: u64,
    /// The events that replaced the event an id held.
    pub replaced: u64,
    /// The events kept out because the id held one that comes first, or the same text, or a
    /// compaction removed its event.
    pub kept_out: u64,
    /// The ids whose events differed.
    pub differing: u64,
    /// The texts refused.
    pub refused: u64,
    /// The texts read as the start of a run under a name that another run of its project held,
    /// kept all the same, for diagnosis.
    pub contested: u64,
}

/// The record of a difference between the events of one id. It is for diagnosis: it may depend on
/// the order in which the events came, and on what this build reads, since two texts of two
/// versions are compared in their actor and their data only where the build reads both
/// ([`differs`](super::differs)). The event an id holds depends on neither.
#[derive(Clone, Debug)]
pub struct Difference {
    /// The id.
    pub id: Uuid,
    /// How many of its events differed from the event it held when they came.
    pub count: u64,
    /// The parts that differed, over all of them.
    pub parts: BTreeSet<Part>,
    /// The text of the first event that differed.
    pub first: Box<RawValue>,
}

/// A part of an event in which two events of one id differ. Their source, their time and the
/// version that each was written in may differ, and are no part of a difference: two builds may
/// write one occurrence in two versions of its kind (`docs/concepts/event.md`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Part {
    /// The kind.
    Kind,
    /// The data of the kind.
    Data,
    /// The run, the agent, the session or the turn.
    Tree,
    /// The node.
    Node,
    /// The actor.
    Actor,
    /// A field of the envelope that this build does not know.
    Text,
}

/// Why a read gave no page.
#[derive(Debug)]
pub enum ReadError {
    /// The position is not one this store knows. The reader starts again with no position.
    Stale(Stale),
    /// The store cannot be read.
    Store(StoreError),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Stale(stale) => stale.fmt(f),
            Self::Store(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ReadError {
    /// The cause: the stale position, or the error of the store.
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Stale(stale) => Some(stale),
            Self::Store(error) => Some(error),
        }
    }
}

impl From<StoreError> for ReadError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

/// The store cannot do what it was asked: its storage failed, or it is closed. Nothing of the
/// call took effect in the store as it stands.
///
/// Where the storage failed while it made a call durable, the call may be found done, wholly and
/// never in part, once the store is opened again. So a caller that got an error appends the same
/// batch again, which appending twice makes appending once, claims again, which says
/// [`Held`](Claim::Held) where the first claim took effect, and puts the same body again, which
/// the store keeps once ([`Blobs`]).
#[derive(Debug)]
pub struct StoreError(Box<dyn std::error::Error + Send + Sync>);

impl StoreError {
    /// The error of a store's storage, kept as its cause.
    pub fn new(cause: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Self {
        Self(cause.into())
    }
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the store failed: {}", self.0)
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&*self.0)
    }
}

#[cfg(test)]
mod tests {
    use core::cell::Cell;
    use core::num::NonZeroU64;

    use super::*;
    use crate::contract::blobs::BlobError;

    /// A reader whose every page is empty, holds more, and ends at the same place.
    struct Stuck {
        until: Option<Position>,
        reads: Cell<u32>,
    }

    impl Reader for Stuck {
        fn store(&self) -> StoreId {
            StoreId::from_uuid(Uuid::nil())
        }

        fn read(
            &self,
            _scope: &Scope,
            _after: Option<&Position>,
            _limit: NonZeroUsize,
        ) -> Result<Page, ReadError> {
            self.reads.set(self.reads.get() + 1);
            if self.reads.get() > 3 {
                return Err(ReadError::Store(StoreError::new("read a fourth time")));
            }
            Ok(Page {
                entries: Vec::new(),
                until: self.until,
                more: true,
            })
        }

        fn get(&self, _id: Uuid) -> Result<Option<Stored>, StoreError> {
            Ok(None)
        }

        fn counts(&self) -> Result<Counts, StoreError> {
            Ok(Counts::default())
        }

        fn difference(&self, _id: Uuid) -> Result<Option<Difference>, StoreError> {
            Ok(None)
        }

        fn run_named(
            &self,
            _project: ProjectId,
            _name: &RunName,
        ) -> Result<Option<RunId>, StoreError> {
            Ok(None)
        }
    }

    /// The default of `ids_of` refuses a store that says it holds more and gives no place past
    /// the one it started after, where it would read the same page for ever.
    #[test]
    fn the_ids_of_a_store_that_reads_no_further_are_an_error() {
        let at = Position::new(StoreId::from_uuid(Uuid::nil()), NonZeroU64::MIN, 0);
        for (until, reads) in [(None, 1), (Some(at), 2)] {
            let stuck = Stuck {
                until,
                reads: Cell::new(0),
            };
            let got = stuck.ids_of(&Scope::All, u64::MAX, NonZeroUsize::MIN);
            assert!(
                got.as_ref()
                    .is_err_and(|error| error.to_string().contains("reads no further")),
                "a store that ends every page at {until:?} and holds more gave {got:?}: look at the default of Reader::ids_of in crates/hive-store/src/contract/events.rs"
            );
            assert_eq!(
                stuck.reads.get(),
                reads,
                "a store that ends every page at {until:?} is read until a page gives no new place, and no more"
            );
        }
    }

    /// A reader that gives the store's id and nothing more, for the default bodies of the trait.
    struct Bare(StoreId);

    impl Reader for Bare {
        fn store(&self) -> StoreId {
            self.0
        }

        fn read(
            &self,
            _: &Scope,
            _: Option<&Position>,
            _: NonZeroUsize,
        ) -> Result<Page, ReadError> {
            Err(ReadError::Store(StoreError::new(
                "a bare reader reads nothing",
            )))
        }

        fn get(&self, _: Uuid) -> Result<Option<Stored>, StoreError> {
            Err(StoreError::new("a bare reader reads nothing"))
        }

        fn counts(&self) -> Result<Counts, StoreError> {
            Err(StoreError::new("a bare reader reads nothing"))
        }

        fn difference(&self, _: Uuid) -> Result<Option<Difference>, StoreError> {
            Err(StoreError::new("a bare reader reads nothing"))
        }

        fn run_named(&self, _: ProjectId, _: &RunName) -> Result<Option<RunId>, StoreError> {
            Err(StoreError::new("a bare reader reads nothing"))
        }
    }

    /// A store that does not give the earlier places of an id says so, and names itself, with an
    /// error that the suite knows by its type, so that it answers no caller wrongly.
    #[test]
    fn a_store_that_keeps_no_earlier_places_says_so() {
        let store = StoreId::from_uuid(Uuid::from_u128(7));
        let error = Bare(store)
            .earlier(Uuid::nil(), u64::MAX)
            .expect_err("the default body of Reader::earlier gives no places");
        let cause = std::error::Error::source(&error);
        assert!(
            cause.is_some_and(|cause| cause.is::<NotGiven>()),
            "the default body of Reader::earlier gives the error NotGiven as its cause, which the suite knows: {error}"
        );
        assert_eq!(
            error.to_string(),
            format!(
                "the store failed: the store {store} does not give the earlier places of an id (Reader::earlier)"
            ),
            "the error of the default body names the store and what it does not give"
        );
    }

    /// An error that keeps a cause gives it as its source, so that a chain of errors reads on.
    #[test]
    fn an_error_gives_its_cause_as_its_source() {
        let store = || StoreError::new("the disk is full");
        let cause = |error: &dyn std::error::Error| error.source().map(ToString::to_string);
        let cases: [(&dyn std::error::Error, Option<String>); 5] = [
            (
                &ReadError::Stale(Stale::Diverged),
                Some(Stale::Diverged.to_string()),
            ),
            (
                &ReadError::Store(store()),
                Some("the store failed: the disk is full".to_owned()),
            ),
            (
                &BlobError::Store(store()),
                Some("the store failed: the disk is full".to_owned()),
            ),
            (&BlobError::Unknown, None),
            (&store(), Some("the disk is full".to_owned())),
        ];
        for (error, expected) in cases {
            assert_eq!(
                cause(error),
                expected,
                "{error}: an error of the store gives the error it keeps as its source(): look at its Error impl in crates/hive-store/src/contract/"
            );
        }
    }
}
