//! Which lost events of the log the person accepted, which still wait for their word, and the two routes of
//! that word (`docs/concepts/storage.md`).
//!
//! A damaged row stays in the log for ever, so whatever waits while an event is lost ([`super::lost`]) would
//! wait for ever. The person ends that for the rows that they looked at: `log.loss_accepted` names each by its
//! change, its id and the mark of what was left of it.
//!
//! - [`AcceptedLosses`] is a projection of the log beside the others of the daemon (`hub.rs`), so the start learns
//!   the rows from its one read of the log. No row of it leaves again, since the log takes no such event back,
//!   and every copy of the projections fills the same set.
//! - [`Losses`] holds them against the damaged rows of the store ([`DamagedRows::lost`]). A row is accepted
//!   where its mark is one of these ([`Named`]): one that lost more since, one that is damaged later and one of another
//!   store has another mark. An accepting event that does not read is no event for the projection, so it covers nothing,
//!   and its own row is one more that waits.
//! - **An index of the store that does not agree with the log** may be the last that names a lost event, so no start
//!   makes it anew by itself ([`DamagedRows::unlike`]). It is listed and accepted as a row is, by its name and its mark.
//!   Once it is accepted it holds nothing up, whether or not it could be made anew: the reads go through the table.
//! - **An index that only lacks entries** is in no list, since the start held the row of each event that it lacks and nothing
//!   can be lost with it. It counts for as long as something else keeps it from being made anew. Where the making was tried and
//!   failed, it counts no more ([`Lacks::stays`](hive_store::sqlite::damaged::Lacks::stays)), so one word ends every question.
//! - **A row of which an index alone says the kind** counts and is listed while an index differs, also where the kind is one of
//!   the work: from the making on nobody could say what it was. Its mark is made of the row, so the word still covers it then.
//! - **What was accepted is then made anew** ([`Losses::covers`]): the command starts one job of the writer for it
//!   once its event is in the log ([`MakesAnew`]), and a start does the same where such an index is still there.
//! - **What is listed is what can be accepted**: the lost rows that count and that nobody accepted, as far as
//!   the list of the store goes ([`hive_store::sqlite::damaged::MOST`]). What stands beyond it, and an event
//!   of which nothing says where it stood, waits for ever: a backup is the way back. One
//!   that a damaged index hides is not lost, so no list names it, and it waits until the index is made anew: by a start
//!   where nothing else waits, and by the job of the word that covers what does.
//! - **The word is about the events and not about what they did.** The answer of the person to an item may be among
//!   the lost ones, and the item is open again by the log. A rule would take the recommendation at once, also where
//!   they had said no. So what was raised before the word waits for the person alone
//!   ([`AcceptedLosses::is_the_persons_alone`]). Before says the order of the log and no time: the clock of the machine may
//!   have been set back between the two, as after the loss of power that damaged the disk. For that the projection keeps
//!   where each item was raised, and nothing else of it.
//! - **The command names the hash of the list** ([`Listed::shown`]). Its job makes the list anew, on the writer
//!   of the store, and refuses where the hash is another one, with nothing written.
//!
//! Whose the command is, is asked before any of this, with the setting steer and without it
//! (`inbox/sender.rs`), and the route takes no credential of a page. It turns nothing on: what the setting
//! steer says of a turn that does not read stays (`steered.rs`).

use core::num::NonZeroU64;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hive_api::contract::door::{Reached, no_body, read_body};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::query::NoQuery;
use hive_api::contract::resource::Resource;
use hive_api::contract::routes::Route;
use hive_api::contract::unknown_events::{
    AcceptUnknownRequest, UnknownEvent, UnknownEvents, UnknownIndex,
};
use hive_api::contract::views::One;
use hive_api::server::{Asking, json, problem};
use hive_core::actor::Actor;
use hive_core::cost::{Count, MAX_EXACT};
use hive_core::event::log::{LossAccepted, LossMark, LostRow, UnlikeIndex};
use hive_core::event::{Data, EventId, ReadEvent};
use hive_core::needs::NeedsYouId;
use hive_store::contract::{Appended, Projection, Reads, StoreError, Stored};
use hive_store::sqlite::damaged::{DamagedRow, DamagedRows, Unknown};
use hive_store::sqlite::indexes::{Accepted, Disagrees};
use uuid::Uuid;

use super::lost::is_of_the_work;
use crate::daemon::inbox::serve::{At, read};
use crate::daemon::inbox::{Around, event};
use crate::daemon::parts::Serve;
use crate::daemon::served::{Command, Decided, Deciding, Reply, Serving};

/// The answer to a command whose id came before with another path or body.
const CONFLICT: &str = "This id of a command came before with another path or body.";

/// The answer to a yes to another list than the one that stands.
const OTHER_LIST: &str = "The list of the events that are not known is another one by now: one more is lost, one of them lost more, or they were accepted meanwhile. Nothing is recorded: read the list again.";

/// The rows that the person accepted, by the log. Every clone, and so every copy of the projections, holds the
/// same set.
#[derive(Clone, Debug, Default)]
pub struct AcceptedLosses(Arc<Mutex<Said>>);

/// The marks of the rows and of the indexes that the words of the person name. The mark of a row says its store, its change
/// and what is left of it, its id among that, and the one of an index its store and its name. The id that a word names
/// beside the mark is not held against a row: where the row lost its own, an index may have said it, and one that is made
/// anew after the word says it no more.
pub(super) type Named = BTreeSet<LossMark>;

/// Takes in what a word names.
fn names(named: &mut Named, word: &LossAccepted) {
    named.extend(word.rows.iter().map(|row| row.shown.clone()));
    let indexes = word.indexes.iter().flatten();
    named.extend(indexes.map(|index| index.shown.clone()));
}

/// What the words of the person said.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Said {
    named: Named,
    /// The change of the last one.
    last: Option<NonZeroU64>,
    /// The items by the events that raised them, each at its change.
    raises: BTreeMap<Uuid, (NeedsYouId, NonZeroU64)>,
    /// The same by the items.
    raised: BTreeSet<(NeedsYouId, NonZeroU64)>,
}

impl Said {
    /// Takes in what an event says, in the place of what the earlier one of its id said of an item.
    fn takes(&mut self, stored: &Stored) {
        let id = stored.stated.id;
        if let Some(before) = self.raises.remove(&id) {
            self.raised.remove(&before);
        }
        let ReadEvent::Read(event) = &stored.event else {
            return;
        };
        let change = stored.position.change();
        match &event.data {
            Data::LogLossAccepted(accepted) => {
                names(&mut self.named, accepted);
                self.last = self.last.max(Some(change));
            }
            Data::NeedsYouRaised(item) => {
                self.raises.insert(id, (item.id, change));
                self.raised.insert((item.id, change));
            }
            _ => {}
        }
    }

    /// Whether an item was raised before the last word of the person. One whose raise the log does not hold counts as
    /// raised before it, which is the safe side: only its place in the log says that it came after.
    fn is_before(&self, item: NeedsYouId) -> bool {
        let first = self.raised.range((item, NonZeroU64::MIN)..).next();
        let first = first.filter(|(of, _)| *of == item);
        (self.last).is_some_and(|last| first.is_none_or(|(_, raised)| *raised < last))
    }
}

impl AcceptedLosses {
    fn said(&self) -> MutexGuard<'_, Said> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether an item was raised before the person accepted lost events, by the order of the log. Their own answer to
    /// it may be one of these: it stands open again then, and no standing rule answers it, whatever becomes of the
    /// lost events (`crate::daemon::inbox::Standing`). So it says after every start.
    pub fn is_the_persons_alone(&self, item: NeedsYouId) -> bool {
        self.said().is_before(item)
    }
}

impl PartialEq for AcceptedLosses {
    fn eq(&self, other: &Self) -> bool {
        // One after the other, since both may be the same set.
        let said = self.said().clone();
        said == *other.said()
    }
}

impl Projection for AcceptedLosses {
    fn name(&self) -> &'static str {
        "accepted-losses"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(&["log.loss_accepted", "needs_you.raised"])
    }

    fn apply(&mut self, stored: &Stored) {
        self.said().takes(stored);
    }

    /// What such a word covers stays covered, so one that comes again adds what it names. An item was raised where the
    /// log holds that now.
    fn replace(&mut self, stored: &Stored) -> bool {
        self.apply(stored);
        true
    }

    /// All of it stays: what the log holds is read into it again, and it never loses such an event.
    fn reset(&mut self) {}
}

/// Starts the job of the writer that makes the indexes anew which `word` lets go, once the event `id` of that word is in
/// the log. Where the job does not begin, the next start of the daemon does the same.
#[derive(Clone)]
pub struct MakesAnew(Arc<StartsIt>);

/// See [`MakesAnew`].
type StartsIt = dyn Fn(EventId, LossAccepted) + Send + Sync;

impl MakesAnew {
    pub fn new(starts: impl Fn(EventId, LossAccepted) + Send + Sync + 'static) -> Self {
        Self(Arc::new(starts))
    }

    /// Queues the job of the `word` that the event `id` holds.
    pub fn begins(&self, id: EventId, word: LossAccepted) {
        (self.0)(id, word);
    }
}

impl fmt::Debug for MakesAnew {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("MakesAnew")
    }
}

/// The damaged rows of the store beside those that the person accepted.
#[derive(Clone, Debug, Default)]
pub struct Losses {
    damaged: DamagedRows,
    accepted: AcceptedLosses,
    makes_anew: Option<MakesAnew>,
}

/// What the store says of the lost events at one moment.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub(super) struct Found {
    /// How many there are, apart.
    pub unknown: Unknown,
    /// The rows of these that the store lists, each with its mark.
    pub lost: Vec<(DamagedRow, LossMark)>,
    /// The indexes that no start makes anew by itself.
    pub unlike: Vec<(Disagrees, UnlikeIndex)>,
    /// The changes of the rows whose kind nothing says any more once the indexes that differ are made anew. There are none
    /// where none differs.
    pub kinds_that_go: BTreeSet<NonZeroU64>,
}

impl Found {
    /// Whether nothing waits for the event of a lost row: something says that it told of the work of an agent, and goes
    /// on saying it.
    fn is_of_no_concern(&self, row: &DamagedRow) -> bool {
        row.stated.kind.as_ref().is_some_and(is_of_the_work)
            && !self.kinds_that_go.contains(&row.change)
    }
}

impl Losses {
    pub fn new(damaged: DamagedRows, accepted: AcceptedLosses) -> Self {
        Self {
            damaged,
            accepted,
            makes_anew: None,
        }
    }

    /// The same, where `starts` begins the job that a word leads to.
    pub fn making_anew(self, starts: MakesAnew) -> Self {
        Self {
            makes_anew: Some(starts),
            ..self
        }
    }

    /// What the numbers of [`Self::listed`] are made of: where these are what they were, so are those.
    pub fn counted(&self) -> [u64; 5] {
        let (all, unknown) = (self.damaged.count(), self.damaged.unknown());
        let unlike = number(self.damaged.disagree().len());
        let accepted = number(self.accepted.said().named.len());
        let stays = u64::from(self.damaged.left_the_indexes());
        [all, unknown, unlike, accepted, stays]
    }

    /// How many damaged rows of the log are read as the events that came.
    pub fn known(&self) -> u64 {
        (self.damaged.count()).saturating_sub(self.damaged.unknown())
    }

    fn found(&self) -> Found {
        // The lists first, so that a row that comes between them and the numbers counts.
        let (lost, unlike) = (self.damaged.lost(), self.damaged.unlike());
        Found {
            unknown: self.damaged.unknown_apart(),
            lost,
            unlike,
            kinds_that_go: match self.damaged.indexes().is_empty() {
                true => BTreeSet::new(),
                false => self.damaged.kinds_that_go(),
            },
        }
    }

    /// The lost events as they stand now.
    pub fn listed(&self) -> Listed {
        Listed::of(self.found(), &self.accepted.said().named)
    }

    /// What holds no index back any more: the rows and the indexes that the person accepted, by the log and by `word`,
    /// which it may hold since a moment, and the rows for which nothing waits ([`is_of_the_work`]). It is nothing where that
    /// is not all that keeps an index from being made anew, or where nothing did.
    pub fn lets_go(&self, word: Option<&LossAccepted>) -> Option<Accepted> {
        let mut named = self.accepted.said().named.clone();
        if let Some(word) = word {
            names(&mut named, word);
        }
        lets_go(self.found(), &named)
    }

    /// Why an index that the person accepted, by the log and by `word`, is not made anew: what else waits for them, since Hive
    /// makes each index that differs anew at once or none. It is nothing where they accepted none, or where nothing waits.
    pub fn waits_for_more(&self, word: Option<&LossAccepted>) -> Option<String> {
        let mut named = self.accepted.said().named.clone();
        if let Some(word) = word {
            names(&mut named, word);
        }
        waits_for_more(self.found(), &named)
    }
}

/// See [`Losses::waits_for_more`].
pub(super) fn waits_for_more(found: Found, named: &Named) -> Option<String> {
    let accepted = (found.unlike.iter()).filter(|(_, index)| named.contains(&index.shown));
    let accepted: Vec<String> = accepted.map(|(of, _)| of.index().to_string()).collect();
    if accepted.is_empty() || lets_go(found.clone(), named).is_some() {
        return None;
    }
    let accepted = accepted.join(" and ");
    if found.unknown.missing > 0 || found.unknown.rows > number(found.lost.len()) {
        return Some(format!(
            "hive daemon: not made anew: {accepted}, which the person accepted. The log lacks an event that no list names, so nobody can accept that one, and Hive makes no index anew meanwhile. Every event that the log holds is served all the same, and a backup is the way back"
        ));
    }
    let listed = Listed::of(found, named);
    let rows = match listed.rows.len() {
        0 => None,
        1 => Some("1 lost event".to_owned()),
        rows => Some(format!("{rows} lost events")),
    };
    let waits: Vec<String> = rows.into_iter().chain(listed.indexes()).collect();
    Some(format!(
        "hive daemon: not made anew: {accepted}, which the person accepted. Hive makes all of them anew at once or none, and their word is still to come for {}. hive db accept takes it, and Hive makes them anew together then",
        waits.join(" and ")
    ))
}

/// See [`Losses::lets_go`].
pub(super) fn lets_go(found: Found, named: &Named) -> Option<Accepted> {
    let events = found.lost.iter().filter_map(|(row, shown)| {
        (found.is_of_no_concern(row) || named.contains(shown)).then_some(row.change)
    });
    let events: BTreeSet<NonZeroU64> = events.collect();
    let Found {
        unknown, unlike, ..
    } = found;
    let holds = unlike.len();
    let indexes = unlike.into_iter();
    let indexes = indexes.filter(|(_, index)| named.contains(&index.shown));
    let indexes: BTreeSet<Disagrees> = indexes.map(|(differs, _)| differs).collect();
    let is_all =
        unknown.missing == 0 && unknown.rows <= number(events.len()) && indexes.len() == holds;
    let accepted = Accepted { events, indexes };
    (is_all && accepted != Accepted::default()).then_some(accepted)
}

/// A lost row as a word of the person names it. One of which nothing says the id has one of its place, which no event has.
fn named_as(row: &DamagedRow, shown: LossMark) -> Option<LostRow> {
    Some(LostRow {
        change: Count::new(row.change.get()).ok()?,
        id: row.stated.id.to_string().parse().ok(),
        shown,
    })
}

/// The lost events of the log, parted by whether anything waits for them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Listed {
    /// How many wait for the word of the person.
    pub held: u64,
    /// How many the person accepted.
    pub accepted: u64,
    /// How many said no more than what an agent did ([`is_of_the_work`]), for which nothing waits.
    pub of_the_work: u64,
    /// How many rows a damaged index hides that are whole ([`Unknown::lacks`]).
    missed: u64,
    /// Those of the first that the person can accept, in the order of the log.
    rows: Vec<(DamagedRow, LostRow)>,
    /// The indexes that they can accept, each of which counts as one of the first.
    indexes: Vec<(Disagrees, UnlikeIndex)>,
}

impl Listed {
    /// What the store `found`, of which the person accepted what is `named`.
    pub(super) fn of(found: Found, accepted: &Named) -> Self {
        let (mut covered, mut of_the_work, mut rows) = (0, 0, Vec::new());
        for (row, shown) in &found.lost {
            if found.is_of_no_concern(row) {
                of_the_work += 1;
                continue;
            }
            if accepted.contains(shown) {
                covered += 1;
            } else if let Some(named) = named_as(row, shown.clone()) {
                rows.push((row.clone(), named));
            }
        }
        let Found {
            unknown, unlike, ..
        } = found;
        // What an index lacks that is listed or accepted is served from the table, so that index counts as one or as none.
        let apart: BTreeSet<_> = unlike.iter().map(|(differs, _)| differs.index()).collect();
        let hide = (unknown.lacks.iter())
            .filter(|(index, lacks)| !apart.contains(index) && !(lacks.stays && lacks.are_whole));
        let most = |lacks: &mut dyn Iterator<Item = u64>| lacks.max().unwrap_or(0);
        let lacks = most(&mut hide.clone().map(|(_, lacks)| lacks.events));
        let whole = hide.filter(|(_, lacks)| lacks.are_whole);
        let missed = most(&mut whole.map(|(_, lacks)| lacks.events));
        let indexes: Vec<_> = (unlike.into_iter())
            .filter(|(_, index)| !accepted.contains(&index.shown))
            .collect();
        let gone = unknown.rows.saturating_sub(covered + of_the_work);
        Self {
            held: gone + unknown.missing + lacks + number(indexes.len()),
            accepted: covered,
            of_the_work,
            missed,
            rows,
            indexes,
        }
    }

    /// The rows that wait, as a yes to them names them.
    #[cfg(test)]
    pub(super) fn named(&self) -> impl Iterator<Item = &LostRow> {
        self.rows.iter().map(|(_, named)| named)
    }

    /// The names of the indexes that wait.
    pub fn indexes(&self) -> Vec<String> {
        let names = self.indexes.iter();
        names
            .map(|(differs, _)| differs.index().to_string())
            .collect()
    }

    /// How many of those that wait nobody can accept, since the list does not name them.
    pub fn unlisted(&self) -> u64 {
        let listed = self.rows.len() + self.indexes.len();
        self.held.saturating_sub(number(listed))
    }

    /// How many of [`Self::unlisted`] a damaged index hides, of which nothing is lost: the start held the row of each
    /// against its columns and its check. What was found of an index since then is not among them.
    pub fn hidden(&self) -> u64 {
        self.missed.min(self.unlisted())
    }

    /// How many of [`Self::unlisted`] are lost, so that a backup alone brings them back: nothing says which they were, or the list
    /// ends before them.
    pub fn nameless(&self) -> u64 {
        self.unlisted().saturating_sub(self.hidden())
    }

    /// The hash of the list, which a yes to it names, or `None` where it is empty. The mark of a row says its
    /// change and its store as well, and that of an index its name, so the marks in their order are the whole list.
    pub fn shown(&self) -> Option<LossMark> {
        let mut bytes = b"hive-lost-list/\x01".to_vec();
        let rows = self.rows.iter().map(|(_, named)| &named.shown);
        let indexes = self.indexes.iter().map(|(_, named)| &named.shown);
        for shown in rows.chain(indexes) {
            bytes.extend_from_slice(shown.as_str().as_bytes());
        }
        let is_empty = self.rows.is_empty() && self.indexes.is_empty();
        (!is_empty).then(|| LossMark::of(&bytes))
    }

    /// The list as the API gives it.
    pub(super) fn view(&self) -> UnknownEvents {
        let rows = self.rows.iter().map(|(row, named)| UnknownEvent {
            change: named.change,
            id: named.id,
            why: row.why.to_string(),
            at: row.stated.at,
            kind: row.stated.kind.clone(),
            run: row.stated.run,
            session: row.stated.session,
        });
        let indexes = self.indexes.iter().map(|(differs, named)| UnknownIndex {
            index: named.index.into(),
            why: differs.to_string(),
        });
        UnknownEvents {
            held: count(self.held),
            accepted: count(self.accepted),
            unlisted: count(self.unlisted()),
            hidden: count(self.hidden()),
            rows: rows.collect(),
            indexes: indexes.collect(),
            shown: self.shown(),
        }
    }
}

fn number(of: usize) -> u64 {
    u64::try_from(of).unwrap_or(u64::MAX)
}

/// A number of events as the API gives it.
fn count(of: u64) -> Count {
    let most = || Count::new(MAX_EXACT);
    (Count::new(of).or_else(|_| most())).unwrap_or_else(|_| unreachable!("the most is a count"))
}

/// The routes of the lost events.
pub struct UnknownEventsServe;

impl Serve for UnknownEventsServe {
    fn resources(&self) -> &'static [Resource] {
        &[Resource::UnknownEvents]
    }

    fn answer(&self, asking: Asking<'_>, serving: &Serving<'_>) -> Reply {
        let (query, body) = (asking.query, asking.body);
        let route = match asking.passed.reach() {
            Reached::Credential { route, .. } | Reached::Code { route, .. } => route,
            Reached::Refused {
                problem: refused,
                allow,
            } => return Reply::Whole(problem(&refused, &allow)),
        };
        answered(route, query, body, serving)
            .unwrap_or_else(|refused| Reply::Whole(problem(&refused, &[])))
    }
}

fn answered(
    route: &Route,
    query: &str,
    body: &[u8],
    serving: &Serving<'_>,
) -> Result<Reply, Problem> {
    read::<NoQuery>(route, query)?;
    let state = serving.state;
    if route.id == "unknown-events.list" {
        no_body(body)?;
        let one = One {
            cursor: state.cursor.clone(),
            at: state.at,
            item: serving.losses.listed().view(),
        };
        return Ok(Reply::Whole(json(200, &one)));
    }
    let AcceptUnknownRequest { shown } = read_body(body)?;
    let Some(actor @ Actor::Person { .. }) = serving.actor.cloned() else {
        return Err(Problem::new(
            ErrorCode::CommandRefused,
            "What is lost of the log is accepted by the person: the processes of a session accept nothing.",
        ));
    };
    let (node, at, losses) = (state.installation.node, state.at, serving.losses.clone());
    let inbox = &serving.inbox;
    let (sanitizer, entropy) = (Arc::clone(inbox.sanitizer), Arc::clone(inbox.entropy));
    let conflict = |why: &str| problem(&Problem::new(ErrorCode::CommandConflict, why), &[]);
    let other = conflict(OTHER_LIST);
    Ok(Reply::Command(Command::deciding(
        move |deciding| {
            let listed = losses.listed();
            if listed.shown().as_ref() != Some(&shown) {
                return Ok(Decided::Refused(other));
            }
            let around = Around {
                node,
                clock: &At(at),
                entropy: entropy.as_ref(),
                sanitizer: sanitizer.as_ref(),
            };
            recorded(deciding, &around, listed, actor, losses.makes_anew.as_ref())
        },
        conflict(CONFLICT),
    )))
}

/// Writes the event of the yes to `listed`, and has the job begin that comes of it. Behind this one in the queue of the
/// writer, it finds whether the event was kept.
fn recorded(
    deciding: &mut dyn Deciding,
    around: &Around<'_>,
    listed: Listed,
    actor: Actor,
    makes_anew: Option<&MakesAnew>,
) -> Result<Decided, StoreError> {
    let rows = listed.rows.into_iter().map(|(_, named)| named).collect();
    let indexes: Vec<_> = (listed.indexes.into_iter())
        .map(|(_, named)| named)
        .collect();
    let word = LossAccepted {
        rows,
        indexes: (!indexes.is_empty()).then_some(indexes),
    };
    let data = Data::LogLossAccepted(word.clone());
    let place = (None, None, None, None);
    let event = event(around, around.clock.now(), place, Some(actor), data);
    let event = event.map_err(StoreError::new)?;
    let text = serde_json::to_string(&event).map_err(StoreError::new)?;
    match deciding.writer().append(vec![text])?.first() {
        Some(Appended::New(at)) => {
            if let Some(makes_anew) = makes_anew {
                makes_anew.begins(event.id, word);
            }
            Ok(Decided::Recorded {
                event: event.id,
                at: *at,
            })
        }
        other => Err(StoreError::new(format!(
            "the event of a yes to lost events was not new: {other:?}"
        ))),
    }
}
