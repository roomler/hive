//! The events of the log as the API gives them: a page after a cursor (`GET /v1/events`), one event
//! by its id (`GET /v1/events/{event}`), and the one reading of the log that the live stream shares
//! ([`read`]).
//!
//! # A read
//!
//! A read takes the entries of the store after a position, in the order of the log, and makes each
//! an item through `EventItem::of`, with the flag `again` that the store gives. It admits each
//! event by `Narrowing::admits`, with the project of its run and the project tree as they stood at
//! its position (`Views::project_of`, `Views::projects_at`).
//!
//! - A narrowing to one run alone or to one session alone reads that scope of the store, and each
//!   notice of the store that an id left the scope (`Entry::Left`) is an item of the state `left`.
//! - Any other narrowing reads every event, and the `left` is the server's own, as the note of B04
//!   on #14 says: for an event that comes again (`Stored::again`), that the narrowing does not
//!   admit now, and whose earlier text the narrowing admitted, judged by the record of the
//!   difference of the id (`Reader::difference`) and by the project tree at the earlier position.
//!   Where the store cannot say what the earlier text stated, the server gives the `left`: the safe
//!   side that the contract allows. The store keeps no record of a difference where the texts of an
//!   id never differed in their tree or their kind, so the earlier text was judged alike by those,
//!   and only the project tree at its position, which the server does not have, is left to judge:
//!   the server gives the `left` there too.
//! - A read from the beginning gives no `left`, and a read that is not narrowed never gives one.
//!
//! # The bound
//!
//! A read gives nothing after `newest`, the newest position that the views it judges by reflect:
//! the views know the run of an event and its project only once they took the start of the run, so
//! an event past them would be judged as one of no project, and a narrowing would drop it or give
//! it wrongly. The list reads to the cursor of the state that it judges by, and the stream to the
//! newest position that it was given (`stream.rs`). Where the read reaches `newest`, it ends there:
//! its `until` is `newest` and it says no more, so that a reader that goes on after it misses
//! nothing that the views took since. A read that starts at `newest` or after it, or one whose
//! views reflect no event yet, gives nothing and stays where it started, once the store has said
//! that it knows where that is.
//!
//! The views judge the events of a page of the store as one judgement, lent for it alone
//! ([`read_lent`]): a daemon lends them under the lock of its hub, so that a stream reads the log
//! with no lock held, and takes the lock only for what the views say of the events that it read.
//!
//! A read that passes more entries than one read of the store gives ([`READ_PAGE`]) reads the store
//! again after the last entry that it passed, so the store's flag `again`, and the server's `left`
//! with it, is judged from that entry on: an event whose id held a place between the cursor of the
//! read and that entry comes with `again`, on the safe side that the store's contract names. A read
//! from the beginning gives no `again` at all, as the contract says, however many reads of the
//! store it takes.
//!
//! A cursor is the text of a position of the store, or the server's own cursor of an empty log,
//! `<store>.0`, which names the beginning. A cursor of another store, or one ahead of the log, is
//! unknown: `410 cursor_unknown` on the list, and a `reset` on the stream.

use std::num::NonZeroUsize;

use hive_store::contract::{
    Entry, Page, Position, ReadError, Reader, Scope, StoreError, StoreId, Stored,
};

use super::State;
use super::lists;
use super::read::{Lend, Views};
use crate::contract::cursor::{AnyUuid, Cursor};
use crate::contract::error::{ErrorCode, Problem};
use crate::contract::live::{EventItem, EventPage, Narrowing};
use crate::contract::query::EventsQuery;
use crate::contract::views::One;

/// The most entries that one call reads from the store: a list asks for at most its limit, and a
/// stream for the next admitted event, skipping what its narrowing does not admit a page at a time.
pub const READ_PAGE: usize = 256;

/// What one read of the log after a position gives.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Read {
    /// The items admitted, in the order of the log, at most the limit of the read.
    pub items: Vec<EventItem>,
    /// Where the next read starts: the position of the last item, or further where the read passed
    /// events that it did not admit, up to `newest` (the module doc, The bound). `None` only where
    /// a read from the beginning read nothing.
    pub until: Option<Position>,
    /// Whether the store holds more after `until`, up to `newest`.
    pub more: bool,
}

/// A cursor that names no place of this store.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct UnknownCursor;

/// The position that a cursor names in the store `store`: `None` for the beginning, as the server's
/// own cursor of an empty log names it. Whether the store knows the position is the store's to say
/// when it is read after it.
pub fn position_of(cursor: &Cursor, store: StoreId) -> Result<Option<Position>, UnknownCursor> {
    if cursor.as_str() == format!("{store}.0") {
        return Ok(None);
    }
    let position: Position = cursor.as_str().parse().map_err(|_| UnknownCursor)?;
    if position.store() == store {
        Ok(Some(position))
    } else {
        Err(UnknownCursor)
    }
}

/// The cursor of a position, or of the beginning of the store `store`.
pub fn cursor_of(position: Option<&Position>, store: StoreId) -> Cursor {
    let text = position.map_or_else(|| format!("{store}.0"), ToString::to_string);
    Cursor::try_from(text).unwrap_or_else(|_| unreachable!("a position or a store makes a cursor"))
}

/// Reads at most `limit` items of the narrowing after `after` and up to `newest`, the newest
/// position that `views` reflect, or `None` where they reflect no event, as the module doc says.
pub fn read(
    reader: &dyn Reader,
    views: &dyn Views,
    narrowing: &Narrowing,
    after: Option<&Position>,
    newest: Option<&Position>,
    limit: NonZeroUsize,
) -> Result<Read, ReadError> {
    read_lent(
        reader,
        &|judge| judge(views),
        narrowing,
        after,
        newest,
        limit,
    )
}

/// Reads as [`read`] does, with the views lent by `lend` for each judgement alone: once for the
/// events of each page of the store that the read passes, and never while it reads the store.
pub fn read_lent(
    reader: &dyn Reader,
    lend: &Lend<'_>,
    narrowing: &Narrowing,
    after: Option<&Position>,
    newest: Option<&Position>,
    limit: NonZeroUsize,
) -> Result<Read, ReadError> {
    let store = reader.store();
    if let Some(scope) = scope_of(narrowing) {
        let page = within(reader.read(&scope, after, limit)?, after, newest);
        let items = page
            .entries
            .iter()
            .map(|entry| match entry {
                Entry::Event(stored) => item_of(stored, store, stored.again),
                Entry::Left { id, position } => Ok(EventItem::left(
                    cursor_of(Some(position), store),
                    AnyUuid(*id),
                )),
            })
            .collect::<Result<_, _>>()?;
        return Ok(Read {
            items,
            until: page.until,
            more: page.more,
        });
    }
    let narrowed = *narrowing != Narrowing::default();
    let page_most = NonZeroUsize::new(READ_PAGE).unwrap_or(NonZeroUsize::MIN);
    let mut items = Vec::new();
    let mut from = after.copied();
    loop {
        let page = within(
            reader.read(&Scope::All, from.as_ref(), page_most)?,
            from.as_ref(),
            newest,
        );
        // What the views say of the events of the page, judged in one lend, outside the read.
        let mut admitted = Vec::with_capacity(page.entries.len());
        lend(&mut |views| {
            admitted = page
                .entries
                .iter()
                .map(|entry| {
                    entry
                        .event()
                        .is_some_and(|stored| admits(views, narrowing, stored))
                })
                .collect();
        });
        let mut entries = page.entries.iter().zip(admitted).peekable();
        while let Some((entry, admitted)) = entries.next() {
            let Entry::Event(stored) = entry else {
                continue;
            };
            let item = if admitted {
                Some(item_of(stored, store, after.is_some() && stored.again)?)
            } else if narrowed
                && after.is_some()
                && stored.again
                && was_admitted(reader, narrowing, stored)?
            {
                Some(EventItem::left(
                    cursor_of(Some(&stored.position), store),
                    AnyUuid(stored.stated.id),
                ))
            } else {
                None
            };
            if let Some(item) = item {
                items.push(item);
                if items.len() >= limit.get() {
                    return Ok(Read {
                        items,
                        until: Some(stored.position),
                        more: entries.peek().is_some() || page.more,
                    });
                }
            }
        }
        if !page.more {
            return Ok(Read {
                items,
                until: page.until,
                more: false,
            });
        }
        from = page.until;
    }
}

/// A page of the store after `after`, cut at `newest` (the module doc, The bound): the entries
/// after `newest` left out, and where the store held any or looked past it, `until` at `newest`
/// with nothing more. Where nothing lies between `after` and `newest`, the page is empty and its
/// `until` is `after`.
fn within(mut page: Page, after: Option<&Position>, newest: Option<&Position>) -> Page {
    let ahead = newest.filter(|newest| after.is_none_or(|after| newest.after(after) == Some(true)));
    let Some(newest) = ahead else {
        return Page {
            entries: Vec::new(),
            until: after.copied(),
            more: false,
        };
    };
    let reached = |position: &Position| position.after(newest) == Some(false);
    let kept = page
        .entries
        .iter()
        .take_while(|entry| reached(&entry.position()))
        .count();
    let passed = kept < page.entries.len() || page.until.is_some_and(|until| !reached(&until));
    page.entries.truncate(kept);
    if passed || page.until.as_ref() == Some(newest) {
        page.until = Some(*newest);
        page.more = false;
    }
    page
}

/// The scope of the store that a narrowing to one run alone or to one session alone reads, with
/// the store's own notices of the ids that left it.
fn scope_of(narrowing: &Narrowing) -> Option<Scope> {
    // Without projects, the flag of the installation narrows nothing.
    if narrowing.projects.is_some() || narrowing.agent.is_some() || narrowing.kind.is_some() {
        return None;
    }
    match (narrowing.run, narrowing.session) {
        (Some(run), None) => Some(Scope::Run(run)),
        (None, Some(session)) => Some(Scope::Session(session)),
        _ => None,
    }
}

/// Whether the narrowing admits a stored event, by what its text states and by the project of its
/// run and the project tree as they stand at its position.
fn admits(views: &dyn Views, narrowing: &Narrowing, stored: &Stored) -> bool {
    narrowing.admits(&stored.stated, views.projects_at(&stored.position), |run| {
        views.project_of(run)
    })
}

/// Whether an earlier text of the id of an event that the narrowing does not admit now was
/// admitted, or may have been where the server cannot judge it (the module doc, A read).
fn was_admitted(
    reader: &dyn Reader,
    narrowing: &Narrowing,
    stored: &Stored,
) -> Result<bool, StoreError> {
    if reader.difference(stored.stated.id)?.is_some() {
        return Ok(true);
    }
    // The texts never differed in their tree or their kind: only the project tree may have judged
    // the earlier text otherwise.
    let but_projects = Narrowing {
        projects: None,
        ..narrowing.clone()
    };
    Ok(but_projects.admits(&stored.stated, &[], |_| None))
}

/// The item of a stored event at its position.
fn item_of(stored: &Stored, store: StoreId, again: bool) -> Result<EventItem, ReadError> {
    EventItem::of(
        cursor_of(Some(&stored.position), store),
        stored.text.clone(),
        again,
    )
    .map(|(item, _)| item)
    .map_err(|why| ReadError::Store(StoreError::new(why)))
}

/// The refusal of a cursor that names no place of the store, with the cursor from which a client
/// starts again.
fn unknown(cursor: &Cursor) -> Problem {
    Problem {
        cursor: Some(cursor.clone()),
        ..Problem::new(
            ErrorCode::CursorUnknown,
            "The cursor is of another store or of a position that this store does not have: start again from the cursor of this answer.",
        )
    }
}

fn unread(why: &StoreError) -> Problem {
    Problem::new(
        ErrorCode::Internal,
        format!("The log could not be read: {why}."),
    )
}

/// `GET /v1/events`: a page of the narrowing after the cursor of the query, read up to the cursor
/// of the state (the module doc, The bound).
pub fn list(query: &EventsQuery, state: &State<'_>) -> Result<EventPage, Problem> {
    Listing::of(query, state)?.page(state.reader, &|judge| judge(state.views))
}

/// `GET /v1/events` with its query checked by the views of a state, and its page still to read
/// ([`Listing::page`]): a daemon reads it on a reader of its own with no lock held, and lends its
/// views under its lock for each judgement alone, as a stream reads (`Stream::next_lent`). The page
/// is read up to the cursor of that state, and judged by the views as they stand when it is read.
#[derive(Debug)]
pub struct Listing {
    narrowing: Narrowing,
    narrowed: Option<Vec<hive_core::id::ProjectId>>,
    after: Option<Position>,
    newest: Option<Position>,
    limit: NonZeroUsize,
    cursor: Cursor,
    at: hive_core::time::Timestamp,
    store: StoreId,
}

impl Listing {
    /// The list that `query` asks for, checked by the views of `state`: a set of projects that the
    /// tree does not hold, or a cursor that names no place of the store, is refused here.
    pub fn of(query: &EventsQuery, state: &State<'_>) -> Result<Self, Problem> {
        let set = lists::expanded(query.project.as_ref(), state.views.projects())?;
        let after = match &query.after {
            None => None,
            Some(cursor) => {
                position_of(cursor, state.store).map_err(|UnknownCursor| unknown(state.cursor))?
            }
        };
        Ok(Self {
            narrowing: Narrowing::of_list(query),
            narrowed: set.map(|set| set.into_iter().collect()),
            after,
            newest: position_of(state.cursor, state.store).ok().flatten(),
            limit: usize::try_from(query.limit)
                .ok()
                .and_then(NonZeroUsize::new)
                .unwrap_or(NonZeroUsize::MIN),
            cursor: state.cursor.clone(),
            at: state.at,
            store: state.store,
        })
    }

    /// Reads the page on `reader` with the views lent by `lend` ([`read_lent`]).
    pub fn page(&self, reader: &dyn Reader, lend: &Lend<'_>) -> Result<EventPage, Problem> {
        let read = read_lent(
            reader,
            lend,
            &self.narrowing,
            self.after.as_ref(),
            self.newest.as_ref(),
            self.limit,
        )
        .map_err(|why| match why {
            ReadError::Stale(_) => unknown(&self.cursor),
            ReadError::Store(why) => unread(&why),
        })?;
        Ok(EventPage {
            cursor: self.cursor.clone(),
            at: self.at,
            narrowed: self.narrowed.clone(),
            next: read
                .more
                .then(|| cursor_of(read.until.as_ref(), self.store)),
            items: read.items,
        })
    }

    /// The answer of the page, read as [`Listing::page`] reads it: `200` with the page, or the
    /// refusal.
    pub fn answer(&self, reader: &dyn Reader, lend: &Lend<'_>) -> super::Answer {
        match self.page(reader, lend) {
            Ok(page) => super::ok(&page),
            Err(refusal) => super::problem(&refusal, &[]),
        }
    }
}

/// `GET /v1/events/{event}`: the event that an id holds, never with `again`.
pub fn one(id: AnyUuid, state: &State<'_>) -> Result<One<EventItem>, Problem> {
    let stored = state
        .reader
        .get(id.0)
        .map_err(|why| unread(&why))?
        .ok_or_else(|| Problem::new(ErrorCode::NotFound, "No event has this id."))?;
    let item = item_of(&stored, state.store, false).map_err(|why| match why {
        ReadError::Stale(_) => unknown(state.cursor),
        ReadError::Store(why) => unread(&why),
    })?;
    Ok(One {
        cursor: state.cursor.clone(),
        at: state.at,
        item,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use hive_store::contract::{MemoryStore, Store, Writer};
    use proptest::prelude::*;

    use super::*;
    use crate::contract::query::ProjectSet;
    use crate::server::read::fixture::{Fixed, run_id, session_id, store_id, store_of, text};

    fn limit(n: usize) -> NonZeroUsize {
        NonZeroUsize::new(n).expect("a limit")
    }

    /// The newest position of a store, as views that took all of it reflect it.
    fn newest_of(store: &MemoryStore) -> Option<Position> {
        store
            .reader()
            .read(&Scope::All, None, NonZeroUsize::MAX)
            .expect("a read")
            .until
    }

    /// A read gives what the log held at the newest position that its views reflect, whatever
    /// came after it, and ends there; one that starts there or after it, or whose views reflect no
    /// event, gives nothing and stays where it started (the module doc, The bound).
    #[test]
    fn a_read_gives_nothing_past_the_newest_position_that_its_views_reflect() {
        let fixed = Fixed::new();
        let texts = [
            text(0, 1, Some(0), "later.mark"),
            text(1, 1, Some(1), "later.mark"),
            text(2, 1, Some(2), "later.mark"),
            text(3, 1, Some(0), "later.note"),
        ];
        let store = store_of(&texts);
        let at: Vec<Position> = store
            .reader()
            .read(&Scope::All, None, NonZeroUsize::MAX)
            .expect("a read")
            .entries
            .iter()
            .map(Entry::position)
            .collect();
        let then = store_of(&texts[..2]);
        let reached = newest_of(&then).expect("the log held two events");
        let reader = store.reader();
        for narrowing in narrowings(&fixed) {
            let bounded =
                read(&reader, &fixed, &narrowing, None, Some(&reached), limit(10)).expect("a read");
            let whole = read(
                &then.reader(),
                &fixed,
                &narrowing,
                None,
                Some(&reached),
                limit(10),
            )
            .expect("a read");
            assert_eq!(
                (
                    bounded.items.iter().map(kept).collect::<Vec<_>>(),
                    bounded.more
                ),
                (whole.items.iter().map(kept).collect::<Vec<_>>(), false),
                "{narrowing:?}: what the log held at the newest position of the views"
            );
            assert_eq!(bounded.until, Some(reached), "{narrowing:?}: it ends there");
            let after = read(
                &reader,
                &fixed,
                &narrowing,
                Some(&reached),
                Some(&reached),
                limit(10),
            )
            .expect("a read");
            assert_eq!(
                (after.items.len(), after.until, after.more),
                (0, Some(reached), false),
                "{narrowing:?}: nothing after the newest position"
            );
        }
        let first = read(
            &reader,
            &fixed,
            &Narrowing::default(),
            None,
            Some(&reached),
            limit(1),
        )
        .expect("a read");
        assert_eq!(
            (first.items.len(), first.until, first.more),
            (1, at.first().copied(), true),
            "a read that stops at its limit before the newest position says that more comes"
        );
        let unseen = read(
            &reader,
            &fixed,
            &Narrowing::default(),
            None,
            None,
            limit(10),
        )
        .expect("a read");
        assert_eq!(
            (unseen.items.len(), unseen.until, unseen.more),
            (0, None, false),
            "views that reflect no event read nothing"
        );
        let last = at.last().copied();
        let past = read(
            &reader,
            &fixed,
            &Narrowing::default(),
            last.as_ref(),
            Some(&reached),
            limit(10),
        )
        .expect("a read");
        assert_eq!(
            (past.items.len(), past.until, past.more),
            (0, last, false),
            "a read after the newest position stays where it started"
        );
    }

    /// The narrowings that a test reads by: none, a run alone, a session alone, a kind, projects
    /// with and without the installation, and a run beside a kind.
    fn narrowings(fixed: &Fixed) -> Vec<Narrowing> {
        let projects = |n: &[usize]| -> Option<ProjectSet> {
            Some(ProjectSet(n.iter().map(|n| fixed.project(*n)).collect()))
        };
        let kind = Some(
            ["later.mark".parse().expect("a kind")]
                .into_iter()
                .collect(),
        );
        vec![
            Narrowing::default(),
            Narrowing {
                run: Some(run_id(0)),
                ..Narrowing::default()
            },
            Narrowing {
                session: Some(session_id(1)),
                ..Narrowing::default()
            },
            Narrowing {
                kind: kind.clone(),
                installation: true,
                ..Narrowing::default()
            },
            Narrowing {
                projects: projects(&[0]),
                installation: true,
                ..Narrowing::default()
            },
            Narrowing {
                projects: projects(&[1, 2]),
                installation: false,
                ..Narrowing::default()
            },
            Narrowing {
                run: Some(run_id(1)),
                kind,
                ..Narrowing::default()
            },
        ]
    }

    /// What a reader keeps of each id after it took an item: its cursor and what it says, without
    /// the flag `again`, which says how the item came and not what the log holds.
    fn kept(item: &EventItem) -> serde_json::Value {
        let mut value = serde_json::to_value(item).expect("an item writes");
        if let Some(fields) = value.as_object_mut() {
            fields.remove("again");
        }
        value
    }

    /// Follows a narrowing in pages of `size` after `after`, and gives where it ended.
    fn follow(
        store: &MemoryStore,
        fixed: &Fixed,
        narrowing: &Narrowing,
        mut after: Option<Position>,
        size: usize,
        keeps: &mut BTreeMap<AnyUuid, serde_json::Value>,
    ) -> Option<Position> {
        let reader = store.reader();
        let newest = newest_of(store);
        loop {
            let read = read(
                &reader,
                fixed,
                narrowing,
                after.as_ref(),
                newest.as_ref(),
                limit(size),
            )
            .expect("the store reads");
            assert!(read.items.len() <= size, "a read keeps to its limit");
            for item in &read.items {
                let id = item.id().expect("an item of this build has an id");
                match item {
                    EventItem::Left { .. } => {
                        assert!(after.is_some(), "a read from the beginning gives no left");
                        keeps.remove(&id);
                    }
                    _ => {
                        keeps.insert(id, kept(item));
                    }
                }
            }
            after = read.until.or(after);
            if !read.more {
                return after;
            }
        }
    }

    /// One text of a burst: the number of its id among a few, so that ids come again, and its run,
    /// or none, and its kind, each of which may move an id out of a narrowing.
    fn burst() -> impl Strategy<Value = Vec<(u32, Option<u32>, bool)>> {
        prop::collection::vec((0..6_u32, prop::option::of(0..3_u32), any::<bool>()), 1..24)
    }

    /// The texts of a burst: each id written in a version above its last, so that each later text
    /// of an id takes the place of the one before.
    fn texts_of(burst: &[(u32, Option<u32>, bool)]) -> Vec<String> {
        let mut versions: BTreeMap<u32, u32> = BTreeMap::new();
        burst
            .iter()
            .map(|(id, run, mark)| {
                let version = versions.entry(*id).or_insert(0);
                *version += 1;
                text(
                    *id,
                    *version,
                    *run,
                    if *mark { "later.mark" } else { "later.note" },
                )
            })
            .collect()
    }

    proptest! {
        #![proptest_config(hive_core::strategy::config())]

        /// A follower of a narrowing, which reads page after page, takes each item in place of what
        /// it keeps of its id and drops the id of each `left`, ends with what a new reader of the
        /// same narrowing gets: wherever the pages were cut, after a part of the log, and with ids
        /// that come again in another run, session or kind.
        #[test]
        fn a_follower_of_any_narrowing_ends_with_what_a_new_reader_gets(
            burst in burst(),
            cut in 0..24_usize,
            size in 1..5_usize,
        ) {
            let texts = texts_of(&burst);
            let cut = cut.min(texts.len());
            let fixed = Fixed::new();
            for narrowing in narrowings(&fixed) {
                let mut store = store_of(&texts[..cut]);
                let mut keeps = BTreeMap::new();
                let until = follow(&store, &fixed, &narrowing, None, size, &mut keeps);
                for text in &texts[cut..] {
                    store.append(vec![text.clone()]).expect("the store takes a text");
                }
                follow(&store, &fixed, &narrowing, until, size, &mut keeps);
                let mut fresh = BTreeMap::new();
                follow(&store, &fixed, &narrowing, None, texts.len() + 1, &mut fresh);
                prop_assert_eq!(&keeps, &fresh, "{:?}", narrowing);
            }
        }
    }

    /// The id of the text of number `n` of a test.
    fn id_of(n: u32) -> AnyUuid {
        let text = text(n, 1, None, "later.mark");
        let value: serde_json::Value = serde_json::from_str(&text).expect("a text");
        AnyUuid(
            value["id"]
                .as_str()
                .expect("an id")
                .parse()
                .expect("a uuid"),
        )
    }

    #[test]
    fn a_read_from_the_beginning_gives_no_left_and_an_unnarrowed_read_never_does() {
        let fixed = Fixed::new();
        // The id 1 moves from run 0, in project 1, to run 1, in project 2: it leaves every
        // narrowing to run 0, its session and project 0.
        let mut store = store_of(&[
            text(0, 1, Some(0), "later.mark"),
            text(1, 1, Some(0), "later.mark"),
        ]);
        let middle = store
            .reader()
            .read(&Scope::All, None, limit(10))
            .expect("a read")
            .until;
        store
            .append(vec![
                text(1, 2, Some(1), "later.mark"),
                text(2, 1, Some(2), "later.mark"),
            ])
            .expect("the store takes the texts");
        let reader = store.reader();
        let newest = newest_of(&store);
        let lefts = |narrowing: &Narrowing, after: Option<&Position>| -> Vec<AnyUuid> {
            read(
                &reader,
                &fixed,
                narrowing,
                after,
                newest.as_ref(),
                limit(10),
            )
            .expect("a read")
            .items
            .iter()
            .filter(|item| matches!(item, EventItem::Left { .. }))
            .filter_map(EventItem::id)
            .collect()
        };
        let all = narrowings(&fixed);
        for narrowing in &all {
            assert_eq!(
                lefts(narrowing, None),
                [],
                "{narrowing:?}: from the beginning"
            );
        }
        assert_eq!(
            lefts(&Narrowing::default(), middle.as_ref()),
            [],
            "unnarrowed"
        );
        for narrowing in [&all[1], &all[4]] {
            assert_eq!(
                lefts(narrowing, middle.as_ref()),
                [id_of(1)],
                "{narrowing:?}: after the cursor, the id that moved out left"
            );
        }
        let to_session_zero = Narrowing {
            session: Some(session_id(0)),
            ..Narrowing::default()
        };
        assert_eq!(lefts(&to_session_zero, middle.as_ref()), [id_of(1)]);
        let to_project_two = Narrowing {
            projects: Some(ProjectSet([fixed.project(2)].into_iter().collect())),
            ..Narrowing::default()
        };
        let moved_in = read(
            &reader,
            &fixed,
            &to_project_two,
            middle.as_ref(),
            newest.as_ref(),
            limit(10),
        )
        .expect("a read");
        assert_eq!(
            moved_in
                .items
                .iter()
                .map(|item| (item.id(), item.again()))
                .collect::<Vec<_>>(),
            [(Some(id_of(1)), true)],
            "the id that moved in comes again, and no left"
        );
        // A read from the beginning that takes more than one read of the store says no `again`,
        // though the store says it of an id changed after the first of them.
        let mut long = store_of(
            &(0..u32::try_from(READ_PAGE + 1).unwrap_or(u32::MAX))
                .map(|n| text(n, 1, Some(n % 3), "later.mark"))
                .collect::<Vec<_>>(),
        );
        long.append(vec![text(0, 2, Some(0), "later.mark")])
            .expect("the store takes the text");
        let long_newest = newest_of(&long);
        for narrowing in &all {
            let from_start = read(
                &long.reader(),
                &fixed,
                narrowing,
                None,
                long_newest.as_ref(),
                limit(READ_PAGE * 2),
            )
            .expect("a read");
            assert!(
                from_start.items.iter().all(|item| !item.again()),
                "{narrowing:?}: a read from the beginning says no again"
            );
        }
    }

    #[test]
    fn a_cursor_of_another_store_or_ahead_of_the_log_is_unknown() {
        let fixed = Fixed::new();
        let store = store_of(&[text(0, 1, Some(0), "later.mark")]);
        let reader = store.reader();
        let newest = reader
            .read(&Scope::All, None, limit(1))
            .expect("a read")
            .until
            .expect("a position");
        let other = StoreId::from_uuid(uuid::Uuid::from_bytes([0x11; 16]));
        let cursor = |text: String| Cursor::try_from(text).expect("a cursor");
        assert_eq!(
            position_of(&cursor(format!("{}.0", store_id())), store_id()),
            Ok(None),
            "the cursor of an empty log names the beginning"
        );
        assert_eq!(
            position_of(&cursor(newest.to_string()), store_id()),
            Ok(Some(newest))
        );
        for unknown in [
            format!("{other}.0"),
            newest
                .to_string()
                .replace(&store_id().to_string(), &other.to_string()),
            "m1-0000000000000000.3".to_owned(),
            format!("{}.00", store_id()),
        ] {
            assert_eq!(
                position_of(&cursor(unknown.clone()), store_id()),
                Err(UnknownCursor),
                "{unknown}"
            );
        }
        let ahead: Position = format!("{}.9.{:08x}", store_id(), newest.check())
            .parse()
            .expect("a position");
        let read = read(
            &reader,
            &fixed,
            &Narrowing::default(),
            Some(&ahead),
            Some(&newest),
            limit(5),
        );
        assert!(
            matches!(read, Err(ReadError::Stale(_))),
            "a position ahead of the log is one that the store does not know: {read:?}"
        );
        let state_cursor = cursor_of(Some(&newest), store_id());
        let facts = crate::server::InstallationFacts {
            node: crate::server::read::fixture::id(1),
            person: crate::server::read::fixture::id(2),
            zone: "UTC".to_owned(),
        };
        let state = State {
            installation: &facts,
            views: &fixed,
            reader: &reader,
            store: store_id(),
            cursor: &state_cursor,
            at: hive_core::time::Timestamp::MIN,
        };
        for after in [cursor(ahead.to_string()), cursor(format!("{other}.0"))] {
            let query = EventsQuery {
                project: None,
                installation: true,
                run: None,
                agent: None,
                session: None,
                kind: None,
                after: Some(after.clone()),
                limit: 10,
            };
            let refused = list(&query, &state).expect_err("an unknown cursor");
            assert_eq!(
                (refused.error, refused.cursor.as_ref()),
                (ErrorCode::CursorUnknown, Some(&state_cursor)),
                "{after:?}: 410 with the newest cursor"
            );
        }
    }
}
