//! The live stream without a socket and without time: which frame comes next on one stream
//! (`contract/live.rs`, The stream).
//!
//! A [`Stream`] holds where it stands in the log, its narrowing, and the items of the one page of
//! its backlog that it read and has not sent: no other queue of frames and no other copy of events.
//! A call of [`Stream::next`] reads the log through the store's reader from where the stream
//! stands only where it has sent all that it read, so the stream reads at the pace at which its
//! client takes frames, which is the back-pressure that the contract asks for. The daemon drives it
//! on a connection, with the comment after a silence, the cut-off of a client that takes nothing,
//! and the wake when the log grows (`hive::daemon::live`).
//!
//! The backlog is read as the list of the events reads it (`events.list`), a page of
//! [`events::READ_PAGE`] items at a time after where the stream stands, so that an item says that
//! it comes again, and a narrowed read gives a `left`, as the list after the same cursor says it:
//! of an id that held a place at or before the cursor of the page. A backlog read one item at a
//! time, each after the item before, would say so of an id that moved past the cursor while the
//! stream read, which the list does not. As the log grows, each item is read alone after the item
//! before, which the client has.
//!
//! Each call is given `newest`, the newest position of the log that the views by which the stream
//! narrows reflect, and the stream reads up to it and no further (`events.rs`, The bound): it
//! judges no event by views that have not taken it, so a narrowing loses no event of a run that
//! the views do not know yet, and gives no event of another project's new run. Its `caught_up`
//! names that position, and as the views take more, it reads on from there.
//!
//! The frames, in their order:
//!
//! 1. one `retry`;
//! 2. the items of the narrowing after the cursor where the stream starts (`start_after`), or a
//!    `reset` in their place where the cursor is unknown, after which the stream stands after the
//!    newest event;
//! 3. one `caught_up` with the newest cursor of the log that the views reflect at that moment and
//!    the expanded set of its projects;
//! 4. each item of the narrowing as the log grows.
//!
//! Every frame that moves the stream carries the cursor of its position as its `id`: an item, a
//! `reset` and a `caught_up`, so that a client that connects again after any of them misses
//! nothing and is given nothing again but an event that was replaced since.

use std::collections::VecDeque;
use std::num::NonZeroUsize;

use hive_store::contract::{Position, ReadError, Reader, StoreError, StoreId};

use super::events::{self, UnknownCursor, cursor_of};
use super::read::{Lend, Views};
use crate::contract::error::Problem;
use crate::contract::live::{
    CaughtUp, EventItem, Frame, Narrowing, Reset, ResetReason, start_after,
};
use crate::contract::query::LiveQuery;

/// Where a stream is in the order of its frames.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// It has sent nothing: the `retry` comes next.
    Retry,
    /// It sends what the log held when it started: the backlog, or a `reset`.
    Backlog,
    /// It has sent its `caught_up`, and sends each item as it comes.
    Live,
}

/// What a stream does next.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Next {
    /// Sends this frame.
    Frame(Frame),
    /// Has nothing to send until the log grows.
    Wait,
}

/// One stream.
#[derive(Clone, Debug)]
pub struct Stream {
    store: StoreId,
    narrowing: Narrowing,
    /// Where it stands: after this position, or at the beginning.
    after: Option<Position>,
    /// Whether the cursor where it started is unknown, so that its backlog is a `reset`.
    unknown: bool,
    /// Whether the backlog is read still: until the read reaches the end of the log, or a `reset`
    /// took its place.
    reading: bool,
    /// The items of the page of the backlog that it read and has not sent, in their order.
    read: VecDeque<EventItem>,
    phase: Phase,
}

impl Stream {
    /// The stream of a request of `GET /v1/events/live`: its narrowing from `query`, and its start
    /// after the header `Last-Event-ID`, or the cursor `after` of the query, or the newest event of
    /// the log, `newest` (`start_after`). A header that is no cursor is the refusal of
    /// `start_after`.
    pub fn open(
        headers: &[(&str, &str)],
        query: &LiveQuery,
        store: StoreId,
        newest: Option<&Position>,
    ) -> Result<Self, Problem> {
        let start = start_after(headers, query.after.as_ref()).map_err(|why| why.problem())?;
        let (after, unknown) = match start
            .as_ref()
            .map(|cursor| events::position_of(cursor, store))
        {
            None => (newest.copied(), false),
            Some(Ok(after)) => (after, false),
            Some(Err(UnknownCursor)) => (newest.copied(), true),
        };
        Ok(Self {
            store,
            narrowing: Narrowing::of_live(query),
            after,
            unknown,
            reading: true,
            read: VecDeque::new(),
            phase: Phase::Retry,
        })
    }

    /// The next thing the stream does, reading the log through `reader` from where it stands up to
    /// `newest`, the newest position that `views` reflect, and no further (the module doc).
    pub fn next(
        &mut self,
        reader: &dyn Reader,
        views: &dyn Views,
        newest: Option<&Position>,
    ) -> Result<Next, StoreError> {
        self.next_lent(reader, &|judge| judge(views), newest)
    }

    /// The next thing the stream does, as [`Stream::next`] gives it, with the views lent by `lend`
    /// for each judgement alone (`events::read_lent`): the log is read on `reader` while no views
    /// are lent, so that a daemon that lends them under the lock of its hub reads its log with no
    /// lock held.
    pub fn next_lent(
        &mut self,
        reader: &dyn Reader,
        lend: &Lend<'_>,
        newest: Option<&Position>,
    ) -> Result<Next, StoreError> {
        match self.phase {
            Phase::Retry => {
                self.phase = Phase::Backlog;
                Ok(Next::Frame(Frame::Retry))
            }
            Phase::Backlog => {
                if let Some(item) = self.read.pop_front() {
                    return Ok(Next::Frame(Frame::Event(item)));
                }
                if self.reading && !self.unknown {
                    match self.read_page(reader, lend, newest) {
                        Ok(Some(frame)) => return Ok(Next::Frame(frame)),
                        Ok(None) => self.reading = false,
                        // A position that the store does not know: ahead of the log, or of a copy
                        // that went its own way.
                        Err(ReadError::Stale(_)) => self.unknown = true,
                        Err(ReadError::Store(why)) => return Err(why),
                    }
                }
                if self.unknown {
                    self.unknown = false;
                    self.reading = false;
                    self.after = newest.copied();
                    return Ok(Next::Frame(Frame::Reset(Reset {
                        reason: ResetReason::CursorUnknown,
                        cursor: cursor_of(self.after.as_ref(), self.store),
                    })));
                }
                self.phase = Phase::Live;
                let mut narrowed = None;
                if let Some(set) = self.narrowing.projects.as_ref() {
                    lend(&mut |views| {
                        narrowed = Some(
                            set.expand(views.projects())
                                .unwrap_or_default()
                                .into_iter()
                                .collect(),
                        );
                    });
                }
                Ok(Next::Frame(Frame::CaughtUp(CaughtUp {
                    cursor: cursor_of(self.after.as_ref(), self.store),
                    narrowed,
                })))
            }
            Phase::Live => {
                if self.after.as_ref() == newest {
                    return Ok(Next::Wait);
                }
                match self.read_one(reader, lend, newest) {
                    Ok(Some(frame)) => Ok(Next::Frame(frame)),
                    Ok(None) => Ok(Next::Wait),
                    Err(ReadError::Stale(stale)) => Err(StoreError::new(stale)),
                    Err(ReadError::Store(why)) => Err(why),
                }
            }
        }
    }

    /// Where it is in the order of its frames.
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// The first item of the next page of the backlog after where the stream stands, up to
    /// `newest`, read as the list reads a page (the module doc), which moves the stream to the end
    /// of the page and keeps the rest of its items to send. `None` where the log holds no item
    /// after it up to `newest`, the stream then standing at `newest`.
    fn read_page(
        &mut self,
        reader: &dyn Reader,
        lend: &Lend<'_>,
        newest: Option<&Position>,
    ) -> Result<Option<Frame>, ReadError> {
        let page = NonZeroUsize::new(events::READ_PAGE).unwrap_or(NonZeroUsize::MIN);
        loop {
            let read = events::read_lent(
                reader,
                lend,
                &self.narrowing,
                self.after.as_ref(),
                newest,
                page,
            )?;
            self.after = read.until.or(self.after);
            self.read.extend(read.items);
            if let Some(item) = self.read.pop_front() {
                return Ok(Some(Frame::Event(item)));
            }
            if !read.more {
                return Ok(None);
            }
        }
    }

    /// The next item of the narrowing after where the stream stands, up to `newest`, which moves
    /// the stream to it, or `None` where the log holds none up to `newest`, the stream then
    /// standing at `newest`.
    fn read_one(
        &mut self,
        reader: &dyn Reader,
        lend: &Lend<'_>,
        newest: Option<&Position>,
    ) -> Result<Option<Frame>, ReadError> {
        let read = events::read_lent(
            reader,
            lend,
            &self.narrowing,
            self.after.as_ref(),
            newest,
            NonZeroUsize::MIN,
        )?;
        self.after = read.until.or(self.after);
        Ok(read.items.into_iter().next().map(Frame::Event))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use hive_store::contract::{MemoryStore, Scope, Store, Writer};
    use proptest::prelude::*;

    use super::*;
    use crate::contract::cursor::{AnyUuid, Cursor};
    use crate::contract::error::ErrorCode;
    use crate::contract::live::{EventItem, LAST_EVENT_ID};
    use crate::server::read::fixture::{Fixed, run_id, store_id, store_of, text};

    fn query(after: Option<&Cursor>) -> LiveQuery {
        LiveQuery {
            project: None,
            installation: true,
            run: None,
            agent: None,
            session: None,
            kind: None,
            after: after.cloned(),
        }
    }

    fn newest(store: &MemoryStore) -> Option<Position> {
        store
            .reader()
            .read(&Scope::All, None, NonZeroUsize::MAX)
            .expect("a read")
            .until
    }

    /// Every frame up to the first wait.
    fn frames(stream: &mut Stream, store: &MemoryStore, views: &Fixed) -> Vec<Frame> {
        let reader = store.reader();
        let newest = newest(store);
        let mut frames = Vec::new();
        loop {
            match stream
                .next(&reader, views, newest.as_ref())
                .expect("the store reads")
            {
                Next::Frame(frame) => frames.push(frame),
                Next::Wait => return frames,
            }
        }
    }

    fn cursor(position: &Position) -> Cursor {
        cursor_of(Some(position), store_id())
    }

    /// The positions of the texts of a store, in their order.
    fn positions(store: &MemoryStore) -> Vec<Position> {
        store
            .reader()
            .read(&Scope::All, None, NonZeroUsize::MAX)
            .expect("a read")
            .entries
            .iter()
            .map(hive_store::contract::Entry::position)
            .collect()
    }

    fn event_at(frame: &Frame) -> Option<Cursor> {
        match frame {
            Frame::Event(item) => Some(item.cursor().clone()),
            _ => None,
        }
    }

    #[test]
    fn the_frames_come_in_the_order_of_the_contract() {
        let fixed = Fixed::new();
        let mut store = store_of(&[
            text(0, 1, Some(0), "later.mark"),
            text(1, 1, Some(1), "later.mark"),
            text(2, 1, Some(2), "later.mark"),
        ]);
        let at = positions(&store);
        let mut stream = Stream::open(&[], &query(Some(&cursor(&at[0]))), store_id(), at.last())
            .expect("a stream");
        assert_eq!(stream.phase(), Phase::Retry);
        let first = frames(&mut stream, &store, &fixed);
        assert_eq!(first[0], Frame::Retry, "the retry comes first");
        assert_eq!(
            first[1..3].iter().map(event_at).collect::<Vec<_>>(),
            [Some(cursor(&at[1])), Some(cursor(&at[2]))],
            "then the backlog after the cursor, in the order of the log"
        );
        assert_eq!(
            first[3],
            Frame::CaughtUp(CaughtUp {
                cursor: cursor(&at[2]),
                narrowed: None,
            }),
            "then the caught_up with the newest cursor"
        );
        assert_eq!(first.len(), 4);
        assert_eq!(stream.phase(), Phase::Live);
        store
            .append(vec![text(3, 1, Some(0), "later.note")])
            .expect("the store takes a text");
        let at = positions(&store);
        let live = frames(&mut stream, &store, &fixed);
        assert_eq!(
            live.iter().map(event_at).collect::<Vec<_>>(),
            [Some(cursor(&at[3]))],
            "then each item as the log grows"
        );
        let mut from_now =
            Stream::open(&[], &query(None), store_id(), at.last()).expect("a stream");
        assert_eq!(
            frames(&mut from_now, &store, &fixed),
            [
                Frame::Retry,
                Frame::CaughtUp(CaughtUp {
                    cursor: cursor(&at[3]),
                    narrowed: None,
                })
            ],
            "with no cursor, the stream starts after the newest event"
        );
        let header = cursor(&at[2]);
        let mut again = Stream::open(
            &[(LAST_EVENT_ID, header.as_str())],
            &query(Some(&cursor(&at[0]))),
            store_id(),
            at.last(),
        )
        .expect("a stream");
        assert_eq!(
            frames(&mut again, &store, &fixed)[1..2]
                .iter()
                .map(event_at)
                .collect::<Vec<_>>(),
            [Some(cursor(&at[3]))],
            "the header of a reconnect comes before the cursor of the query"
        );
        let mut narrowed_query = query(None);
        narrowed_query.project = Some(crate::contract::query::ProjectSet(
            [fixed.project(0)].into_iter().collect(),
        ));
        let mut narrowed =
            Stream::open(&[], &narrowed_query, store_id(), at.last()).expect("a stream");
        assert_eq!(
            frames(&mut narrowed, &store, &fixed)[1],
            Frame::CaughtUp(CaughtUp {
                cursor: cursor(&at[3]),
                narrowed: Some(vec![fixed.project(0), fixed.project(1)]),
            }),
            "a caught_up names the expanded set"
        );
        let refused = Stream::open(
            &[(LAST_EVENT_ID, "not a cursor")],
            &query(None),
            store_id(),
            None,
        )
        .expect_err("a header that is no cursor");
        assert_eq!(refused.error, ErrorCode::CursorMalformed);
    }

    /// A stream reads the log up to the newest position that it is given and no further, however
    /// far the log goes: its backlog and its `caught_up` stop there, and it reads on from there
    /// once it is given a newer one (the module doc).
    #[test]
    fn a_stream_reads_up_to_the_newest_position_that_it_is_given() {
        let fixed = Fixed::new();
        let store = store_of(&[
            text(0, 1, Some(0), "later.mark"),
            text(1, 1, Some(1), "later.mark"),
            text(2, 1, Some(2), "later.mark"),
            text(3, 1, Some(0), "later.note"),
        ]);
        let at = positions(&store);
        let reader = store.reader();
        let up_to = |stream: &mut Stream, newest: &Position| -> Vec<Frame> {
            let mut frames = Vec::new();
            while let Next::Frame(frame) = stream
                .next(&reader, &fixed, Some(newest))
                .expect("the store reads")
            {
                frames.push(frame);
            }
            frames
        };
        // The project 0 holds the runs 0 and 2, and its subtree the project 1 of the run 0.
        for (narrowed, backlog) in [(false, vec![0, 1]), (true, vec![0])] {
            let mut asked = query(Some(&cursor_of(None, store_id())));
            if narrowed {
                asked.project = Some(crate::contract::query::ProjectSet(
                    [fixed.project(0)].into_iter().collect(),
                ));
            }
            let mut stream = Stream::open(&[], &asked, store_id(), Some(&at[1])).expect("a stream");
            let first = up_to(&mut stream, &at[1]);
            assert_eq!(
                first.iter().filter_map(event_at).collect::<Vec<_>>(),
                backlog.iter().map(|n| cursor(&at[*n])).collect::<Vec<_>>(),
                "narrowed {narrowed}: the backlog up to the newest position given"
            );
            assert!(
                matches!(first.last(), Some(Frame::CaughtUp(up)) if up.cursor == cursor(&at[1])),
                "narrowed {narrowed}: the caught_up names it: {first:?}"
            );
            assert_eq!(
                up_to(&mut stream, &at[1]),
                [],
                "narrowed {narrowed}: nothing past it"
            );
            assert_eq!(
                up_to(&mut stream, &at[3])
                    .iter()
                    .filter_map(event_at)
                    .collect::<Vec<_>>(),
                [cursor(&at[2]), cursor(&at[3])],
                "narrowed {narrowed}: the rest once a newer one is given"
            );
        }
    }

    /// A reader of a test that says whether it was read while the views were lent.
    struct Watched<'w> {
        reader: hive_store::contract::MemoryReader,
        lent: &'w AtomicBool,
        reads: &'w AtomicUsize,
        reads_while_lent: &'w AtomicUsize,
    }

    impl Reader for Watched<'_> {
        fn store(&self) -> StoreId {
            self.reader.store()
        }

        fn read(
            &self,
            scope: &Scope,
            after: Option<&Position>,
            limit: NonZeroUsize,
        ) -> Result<hive_store::contract::Page, ReadError> {
            self.reads.fetch_add(1, Ordering::SeqCst);
            if self.lent.load(Ordering::SeqCst) {
                self.reads_while_lent.fetch_add(1, Ordering::SeqCst);
            }
            self.reader.read(scope, after, limit)
        }

        fn get(&self, id: uuid::Uuid) -> Result<Option<hive_store::contract::Stored>, StoreError> {
            self.reader.get(id)
        }

        fn counts(&self) -> Result<hive_store::contract::Counts, StoreError> {
            self.reader.counts()
        }

        fn difference(
            &self,
            id: uuid::Uuid,
        ) -> Result<Option<hive_store::contract::Difference>, StoreError> {
            self.reader.difference(id)
        }

        fn run_named(
            &self,
            project: hive_core::id::ProjectId,
            name: &hive_core::name::RunName,
        ) -> Result<Option<hive_core::id::RunId>, StoreError> {
            self.reader.run_named(project, name)
        }
    }

    /// A stream reads the log only while no views are lent, and judges by the views only within a
    /// lend: a daemon that lends them under the lock of its hub reads its log with no lock held.
    /// Lent views give the frames that the views given whole give.
    #[test]
    fn a_stream_reads_the_log_while_no_views_are_lent() {
        let fixed = Fixed::new();
        let store = store_of(&[
            text(0, 1, Some(0), "later.mark"),
            text(1, 1, Some(1), "later.mark"),
            text(2, 1, Some(2), "later.mark"),
            text(3, 1, Some(0), "later.note"),
        ]);
        let at = positions(&store);
        let mut narrowed_query = query(Some(&cursor(&at[0])));
        narrowed_query.project = Some(crate::contract::query::ProjectSet(
            [fixed.project(0)].into_iter().collect(),
        ));
        let (lent, reads, reads_while_lent, lends) = (
            AtomicBool::new(false),
            AtomicUsize::new(0),
            AtomicUsize::new(0),
            AtomicUsize::new(0),
        );
        let watched = Watched {
            reader: store.reader(),
            lent: &lent,
            reads: &reads,
            reads_while_lent: &reads_while_lent,
        };
        let lend = |judge: &mut dyn FnMut(&dyn Views)| {
            lends.fetch_add(1, Ordering::SeqCst);
            lent.store(true, Ordering::SeqCst);
            judge(&fixed);
            lent.store(false, Ordering::SeqCst);
        };
        let mut stream =
            Stream::open(&[], &narrowed_query, store_id(), at.last()).expect("a stream");
        let mut frames_lent = Vec::new();
        while let Next::Frame(frame) = stream
            .next_lent(&watched, &lend, at.last())
            .expect("the store reads")
        {
            frames_lent.push(frame);
        }
        let mut whole =
            Stream::open(&[], &narrowed_query, store_id(), at.last()).expect("a stream");
        assert_eq!(
            frames_lent,
            frames(&mut whole, &store, &fixed),
            "the frames"
        );
        assert!(
            frames_lent.iter().any(|frame| event_at(frame).is_some()),
            "the narrowing admits an event of the log"
        );
        assert!(
            reads.load(Ordering::SeqCst) > 0 && lends.load(Ordering::SeqCst) > 0,
            "the stream read the log and judged by the views"
        );
        assert_eq!(
            reads_while_lent.load(Ordering::SeqCst),
            0,
            "no read of the log while the views were lent"
        );
    }

    /// The backlog says that an item comes again as the list of the events after the same cursor
    /// says it: an id that moved past the cursor while the stream read the backlog does not come
    /// again, since it held no place at or before the cursor.
    #[test]
    fn the_backlog_says_again_as_the_list_after_its_cursor_says_it() {
        let fixed = Fixed::new();
        let store = store_of(&[
            text(0, 1, Some(0), "later.mark"),
            text(1, 1, Some(0), "later.mark"),
            text(2, 1, Some(0), "later.mark"),
            text(1, 2, Some(0), "later.mark"),
        ]);
        let at = positions(&store);
        let mut stream = Stream::open(&[], &query(Some(&cursor(&at[0]))), store_id(), at.last())
            .expect("a stream");
        let again_of = |items: Vec<&EventItem>| -> Vec<(Cursor, bool)> {
            items
                .into_iter()
                .map(|item| (item.cursor().clone(), item.again()))
                .collect()
        };
        let frames = frames(&mut stream, &store, &fixed);
        let backlog = again_of(
            frames
                .iter()
                .filter_map(|frame| match frame {
                    Frame::Event(item) => Some(item),
                    _ => None,
                })
                .collect(),
        );
        let listed = events::read(
            &store.reader(),
            &fixed,
            &Narrowing::default(),
            Some(&at[0]),
            at.last(),
            NonZeroUsize::new(1000).expect("a limit"),
        )
        .expect("the store reads");
        assert_eq!(
            backlog,
            again_of(listed.items.iter().collect()),
            "as the list"
        );
        assert_eq!(
            backlog.iter().map(|(_, again)| *again).collect::<Vec<_>>(),
            [false, false],
            "the id that moved past the cursor does not come again"
        );
    }

    #[test]
    fn an_unknown_cursor_gives_a_reset_and_the_stream_goes_on_after_the_newest_event() {
        let fixed = Fixed::new();
        let mut store = store_of(&[
            text(0, 1, Some(0), "later.mark"),
            text(1, 1, Some(1), "later.mark"),
        ]);
        let at = positions(&store);
        let other = StoreId::from_uuid(uuid::Uuid::from_bytes([0x11; 16]));
        let ahead: Position = format!("{}.9.{:08x}", store_id(), at[1].check())
            .parse()
            .expect("a position");
        for unknown in [
            Cursor::try_from(format!("{other}.0")).expect("a cursor"),
            cursor(&ahead),
        ] {
            let mut stream = Stream::open(
                &[(LAST_EVENT_ID, unknown.as_str())],
                &query(None),
                store_id(),
                at.last(),
            )
            .expect("a stream");
            assert_eq!(
                frames(&mut stream, &store, &fixed),
                [
                    Frame::Retry,
                    Frame::Reset(Reset {
                        reason: ResetReason::CursorUnknown,
                        cursor: cursor(&at[1]),
                    }),
                    Frame::CaughtUp(CaughtUp {
                        cursor: cursor(&at[1]),
                        narrowed: None,
                    }),
                ],
                "{unknown:?}: a reset in place of the backlog, with the newest cursor"
            );
            store
                .append(vec![text(
                    10 + u32::try_from(at.len()).unwrap_or(0),
                    1,
                    None,
                    "later.mark",
                )])
                .expect("the store takes a text");
            let grown = positions(&store);
            assert_eq!(
                frames(&mut stream, &store, &fixed)
                    .iter()
                    .map(event_at)
                    .collect::<Vec<_>>(),
                [grown.last().map(cursor)],
                "the stream goes on after the newest event"
            );
            store = store_of(&[
                text(0, 1, Some(0), "later.mark"),
                text(1, 1, Some(1), "later.mark"),
            ]);
        }
    }

    /// What a client keeps of an id: the cursor and what the item says, without its flag.
    fn kept(item: &EventItem) -> serde_json::Value {
        let mut value = serde_json::to_value(item).expect("an item writes");
        if let Some(fields) = value.as_object_mut() {
            fields.remove("again");
        }
        value
    }

    proptest! {
        #![proptest_config(hive_core::strategy::config())]

        /// A client that drops its connection after any frame and connects again with the id of
        /// the last frame that had one, while the log grows and ids come again elsewhere, ends with
        /// what a new reader of its narrowing gets, and is given no item twice at one cursor.
        #[test]
        fn a_reconnect_with_the_id_of_any_frame_misses_nothing_and_repeats_nothing(
            burst in prop::collection::vec(
                (0..6_u32, prop::option::of(0..3_u32), any::<bool>(), 0..4_usize),
                1..20,
            ),
            narrowed in any::<bool>(),
        ) {
            let fixed = Fixed::new();
            let mut versions: BTreeMap<u32, u32> = BTreeMap::new();
            let mut store = MemoryStore::new(store_id());
            let mut live_query = query(Some(&cursor_of(None, store_id())));
            if narrowed {
                live_query.run = Some(run_id(0));
            }
            let mut last_id: Option<Cursor> = None;
            let mut keeps: BTreeMap<AnyUuid, serde_json::Value> = BTreeMap::new();
            let mut stream = Stream::open(&[], &live_query, store_id(), None).expect("a stream");
            for (id, run, mark, take) in burst {
                let version = versions.entry(id).or_insert(0);
                *version += 1;
                store
                    .append(vec![text(id, *version, run, if mark { "later.mark" } else { "later.note" })])
                    .expect("the store takes a text");
                // The client takes `take` frames, and drops its connection after the last.
                let reader = store.reader();
                let newest = newest(&store);
                for _ in 0..take {
                    let Next::Frame(frame) = stream
                        .next(&reader, &fixed, newest.as_ref())
                        .expect("the store reads")
                    else {
                        break;
                    };
                    match &frame {
                        Frame::Event(item) => {
                            let id = item.id().expect("an id");
                            last_id = Some(item.cursor().clone());
                            if let EventItem::Left { .. } = item {
                                keeps.remove(&id);
                            } else {
                                prop_assert_ne!(keeps.get(&id), Some(&kept(item)), "an item given twice");
                                keeps.insert(id, kept(item));
                            }
                        }
                        Frame::Reset(reset) => last_id = Some(reset.cursor.clone()),
                        Frame::CaughtUp(caught_up) => last_id = Some(caught_up.cursor.clone()),
                        Frame::Retry | Frame::Alive => {}
                    }
                }
                let header: Vec<(&str, &str)> = last_id
                    .iter()
                    .map(|id| (LAST_EVENT_ID, id.as_str()))
                    .collect();
                stream = Stream::open(&header, &live_query, store_id(), newest.as_ref())
                    .expect("a stream");
            }
            let reader = store.reader();
            let newest = newest(&store);
            while let Next::Frame(frame) = stream
                .next(&reader, &fixed, newest.as_ref())
                .expect("the store reads")
            {
                prop_assert!(!matches!(frame, Frame::Reset(_)), "no cursor of the stream is unknown");
                if let Frame::Event(item) = frame {
                    let id = item.id().expect("an id");
                    if let EventItem::Left { .. } = item {
                        keeps.remove(&id);
                    } else {
                        prop_assert_ne!(keeps.get(&id), Some(&kept(&item)), "an item given twice");
                        keeps.insert(id, kept(&item));
                    }
                }
            }
            let fresh = events::read(
                &reader,
                &fixed,
                &Narrowing::of_live(&live_query),
                None,
                newest.as_ref(),
                NonZeroUsize::MAX,
            )
            .expect("a read");
            let fresh: BTreeMap<AnyUuid, serde_json::Value> = fresh
                .items
                .iter()
                .map(|item| (item.id().expect("an id"), kept(item)))
                .collect();
            prop_assert_eq!(keeps, fresh);
        }
    }
}
