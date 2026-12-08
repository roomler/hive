//! The part of the check that follows a narrowed read of events, as a client that keeps events by
//! id (the module doc of `live.rs`, "A narrowed read").
//!
//! - **The promise.** For every narrowing case of `events.list` and for every cut of the log, a
//!   follower holds what a reader of the log up to the cut kept, reads after the cut to the end by
//!   list pages at each of [`LIMITS`] and by the backlog of the stream, takes every item in place
//!   of what it keeps of its id and drops the id of every `left`, and ends with what a new reader
//!   of the narrowing gets. What the follower held at the cut is what the check makes of the seed
//!   log by itself: each id at its last text up to the cut, where the narrowing admitted that text
//!   as it stood there.
//! - **The bounds.** No `left` in a read from the beginning or in one that is not narrowed. The id
//!   of a `left` is not in what a new reader of the narrowing gets; it comes with `again` in the
//!   read after the same cursor that is not narrowed; and its cursor is the cursor of the id's last
//!   change. No id comes twice in one read, as an event or as a `left`. A read after a cut to the
//!   end gives a `left` for every id that the rule asks one for, by the seed log.
//!
//! A cut is the cursor of an item of the whole log. On a still log, as the log of the check is,
//! these are all the positions that a client names, since a client names only a cursor that a
//! server gave it. A live follower also holds cursors of positions that were replaced since: the
//! cursor of an item whose id a later text took. No read of the whole log gives such a cursor, so
//! the check asks none, and the scenario runner holds a server to them on a log that grows.

use std::collections::{BTreeMap, BTreeSet};

use hive_api::contract::live::{EventItem, EventPage, Frame};

use super::narrowing::{self, Asked};
use super::{Check, Whole, backlog_cursors, cursors_of, stated};

/// The limits of the pages that a follower reads after a cut by: pages of one item, which cut the
/// read at every item, and one page of the whole read. A limit between them cuts the read at fewer
/// places than the first and asks as many requests, so it holds nothing more of the promise.
pub const LIMITS: &[u32] = &[1, 1000];

/// What a follower keeps: by id, the cursor of the item that it took, or, for a text that a reader
/// of the log up to a cut kept and whose position no item of the whole log has, its line.
type Kept = BTreeMap<String, String>;

/// What the check knows of the whole log by id and by cursor.
struct Index {
    /// The id of the text at each position of the seed log, from 1, by its place less one.
    ids: Vec<Option<String>>,
    /// The position of each cursor of the whole log.
    position: BTreeMap<String, usize>,
    /// The cursor of each position that the whole log gives.
    cursor: BTreeMap<usize, String>,
    /// The cursor of the last change of each id.
    last: BTreeMap<String, String>,
}

impl Index {
    fn of(whole: &Whole) -> Self {
        let ids: Vec<Option<String>> = whole
            .seed
            .texts
            .iter()
            .map(|text| stated(text).map(|stated| stated.id.to_string()))
            .collect();
        let mut index = Self {
            ids,
            position: BTreeMap::new(),
            cursor: BTreeMap::new(),
            last: BTreeMap::new(),
        };
        for (item, position) in whole.items.iter().zip(&whole.positions) {
            let cursor = item.cursor().as_str().to_owned();
            index.position.insert(cursor.clone(), *position);
            index.cursor.insert(*position, cursor.clone());
            if let Some(Some(id)) = index.ids.get(position - 1) {
                index.last.insert(id.clone(), cursor);
            }
        }
        index
    }

    /// What a reader of the log up to the position `cut` kept: each id at its last text up to the
    /// cut, where the narrowing admitted that text as it stood there.
    fn held(&self, whole: &Whole, asked: &Asked, cut: usize) -> Kept {
        let mut last: BTreeMap<&String, usize> = BTreeMap::new();
        for (at, id) in self.ids.iter().enumerate().take(cut) {
            if let Some(id) = id {
                last.insert(id, at + 1);
            }
        }
        last.into_iter()
            .filter(|(_, position)| narrowing::admitted(whole, asked, *position))
            .map(|(id, position)| {
                let label = self
                    .cursor
                    .get(&position)
                    .cloned()
                    .unwrap_or_else(|| format!("line {position} of the seed log"));
                (id.clone(), label)
            })
            .collect()
    }

    /// The ids that a read after the position `cut` to the end gives a `left` for, by the rule:
    /// the narrowing does not admit the id's last change, which lies after the cut, and admitted
    /// one of its texts at or before the cut.
    fn must_leave(&self, whole: &Whole, asked: &Asked, cut: usize) -> BTreeSet<String> {
        self.last
            .iter()
            .filter_map(|(id, cursor)| {
                let last = *self.position.get(cursor)?;
                let leaves = last > cut
                    && !narrowing::admitted(whole, asked, last)
                    && (1..=cut).any(|position| {
                        self.ids[position - 1].as_ref() == Some(id)
                            && narrowing::admitted(whole, asked, position)
                    });
                leaves.then(|| id.clone())
            })
            .collect()
    }
}

/// The id that a client keeps an item by, as text.
fn id_of(item: &EventItem) -> Option<String> {
    item.id().map(|id| id.0.to_string())
}

/// Takes the items of a read into what a follower keeps: each item in place of what it keeps of
/// its id, and the id of each `left` dropped.
fn take(kept: &mut Kept, items: &[EventItem]) {
    for item in items {
        let Some(id) = id_of(item) else {
            continue;
        };
        match item {
            EventItem::Left { .. } => {
                kept.remove(&id);
            }
            _ => {
                kept.insert(id, item.cursor().as_str().to_owned());
            }
        }
    }
}

/// How what a follower ends with differs from what a new reader gets, for a message.
fn differs(follower: &Kept, fresh: &Kept) -> String {
    let only = |a: &Kept, b: &Kept| -> Vec<String> {
        a.iter()
            .filter(|(id, label)| b.get(*id) != Some(label))
            .map(|(id, label)| format!("{id} at {label}"))
            .collect()
    };
    format!(
        "the follower keeps {:?} that the new reader does not, and lacks {:?}",
        only(follower, fresh),
        only(fresh, follower)
    )
}

/// One read that a follower took, for the bounds: where it was asked, the cursor that it started
/// after, its items, and whether it reads to the end of the log.
struct Read<'a> {
    place: &'a str,
    after: &'a str,
    items: &'a [EventItem],
    whole: bool,
}

/// One narrowing case of the follower, with what a new reader of it gets.
struct Case {
    place: String,
    query: String,
    param: &'static str,
    asked: Asked,
    narrowed: bool,
    fresh: Kept,
}

impl Check {
    /// Every narrowing case of `events.list`, and the read that is not narrowed, followed across
    /// every cut of the log.
    pub(super) fn follow(&mut self, whole: &Whole) {
        let (cases, tree) = match narrowing::cases(whole)
            .and_then(|cases| Ok((cases, narrowing::last_views(whole)?.1)))
        {
            Ok(read) => read,
            Err(why) => {
                self.fail("the follower of a narrowed read", why);
                return;
            }
        };
        let index = Index::of(whole);
        let mut plain: BTreeMap<String, Option<BTreeMap<String, bool>>> = BTreeMap::new();
        let mut asked: Vec<(&'static str, narrowing::Pairs)> = vec![("", Vec::new())];
        asked.extend(
            cases
                .into_iter()
                .filter(|case| case.route == "events.list")
                .map(|case| (case.param, case.pairs)),
        );
        for (param, pairs) in asked {
            let query: Vec<String> = pairs
                .iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect();
            let query = query.join("&");
            let place = if query.is_empty() {
                "the follower of the read that is not narrowed".to_owned()
            } else {
                format!("the follower of events narrowed by {query}")
            };
            let Some(fresh) = self.fresh(whole, &place, &query) else {
                continue;
            };
            let case = Case {
                place,
                query,
                param,
                asked: narrowing::read("events.list", &pairs, &tree),
                narrowed: !pairs.is_empty(),
                fresh,
            };
            self.follow_case(whole, &index, &mut plain, &case);
        }
    }

    /// What a new reader of a narrowing gets, by id, from a read from the beginning, which gives
    /// no `left`.
    fn fresh(&mut self, whole: &Whole, place: &str, query: &str) -> Option<Kept> {
        let (page, _) = self.get::<EventPage>(place, &format!("/v1/events?limit=1000&{query}"))?;
        self.rising(place, whole, 0, cursors_of(&page.items));
        if page
            .items
            .iter()
            .any(|item| matches!(item, EventItem::Left { .. }))
        {
            self.fail(
                place,
                "a read from the beginning gives a left, where it gives none: no id held a place at or before its start (the module doc of live.rs, A narrowed read)",
            );
            return None;
        }
        let mut fresh = Kept::new();
        take(&mut fresh, &page.items);
        Some(fresh)
    }

    /// One case across every cut: by pages of each limit and by the backlog of the stream. It
    /// stops at its first failure, which names the cut, the read and the next step.
    fn follow_case(
        &mut self,
        whole: &Whole,
        index: &Index,
        plain: &mut BTreeMap<String, Option<BTreeMap<String, bool>>>,
        case: &Case,
    ) {
        let mut pages: BTreeMap<(String, u32), Option<EventPage>> = BTreeMap::new();
        let failed = self.failures.len();
        for (k, cut) in whole.positions.iter().enumerate() {
            let Some(after) = whole.cursor(k + 1) else {
                return;
            };
            let held = index.held(whole, &case.asked, *cut);
            let must = index.must_leave(whole, &case.asked, *cut);
            for limit in LIMITS {
                let place = format!(
                    "{}, after the cut at the item {} (line {cut} of the seed log), by pages of {limit}",
                    case.place,
                    k + 1
                );
                let mut kept = held.clone();
                let mut from = after.clone();
                let mut asked = BTreeSet::new();
                let mut ended = false;
                let mut last = *cut;
                for _ in 0..=whole.items.len() {
                    if !asked.insert(from.clone()) {
                        self.fail(
                            &place,
                            format!(
                                "the pages after {after} come back to {from}, after which the walk read already: next is the cursor of the last event that a page read, so each page starts after the one before it (the module doc of cursor.rs)"
                            ),
                        );
                        return;
                    }
                    let key = (from.clone(), *limit);
                    if !pages.contains_key(&key) {
                        let target =
                            format!("/v1/events?limit={limit}&after={from}&{}", case.query);
                        let page = self.get::<EventPage>(&place, &target).map(|(page, _)| page);
                        pages.insert(key.clone(), page);
                    }
                    let Some(Some(page)) = pages.get(&key) else {
                        return;
                    };
                    last = self.rising(&place, whole, last, cursors_of(&page.items));
                    let read = Read {
                        place: &place,
                        after: &from,
                        items: &page.items,
                        whole: from == after && page.next.is_none(),
                    };
                    let next = page.next.as_ref().map(|next| next.as_str().to_owned());
                    let items = page.items.clone();
                    self.bounds(whole, index, plain, case, &read, &must);
                    take(&mut kept, &items);
                    match next {
                        Some(next) => from = next,
                        None => {
                            ended = true;
                            break;
                        }
                    }
                }
                if !ended {
                    self.fail(
                        &place,
                        format!(
                            "the pages after {after} do not end within {} pages, where the whole log has {} items: next is given only while the log has more after the page",
                            whole.items.len() + 1,
                            whole.items.len()
                        ),
                    );
                    return;
                }
                self.promise(&place, case, &kept);
                if self.failures.len() > failed {
                    return;
                }
            }
            let place = format!(
                "{}, after the cut at the item {} (line {cut} of the seed log), by the backlog of the stream",
                case.place,
                k + 1
            );
            let target = format!("/v1/events/live?after={after}&{}", case.query);
            let Some(mut stream) = self.open(&place, &target, &[]) else {
                return;
            };
            let items: Vec<EventItem> = match stream.backlog(whole.items.len()) {
                Ok(frames) => {
                    self.rising(&place, whole, *cut, backlog_cursors(&frames));
                    frames
                        .into_iter()
                        .filter_map(|(frame, _)| match frame {
                            Frame::Event(item) => Some(item),
                            _ => None,
                        })
                        .collect()
                }
                Err(why) => {
                    self.fail(&place, why);
                    return;
                }
            };
            drop(stream);
            let read = Read {
                place: &place,
                after: &after,
                items: &items,
                whole: true,
            };
            self.bounds(whole, index, plain, case, &read, &must);
            let mut kept = held;
            take(&mut kept, &items);
            self.promise(&place, case, &kept);
            if self.failures.len() > failed {
                return;
            }
        }
    }

    /// The promise: the follower ends with what a new reader of the narrowing gets.
    fn promise(&mut self, place: &str, case: &Case, kept: &Kept) {
        if *kept != case.fresh {
            self.fail(
                place,
                format!(
                    "a follower that takes every item in place of what it keeps of its id and drops the id of every left does not end with what a new reader of the narrowing gets: {}. A narrowed read after a cursor gives a left for each id whose last change lies after the cursor, whose event it does not admit now, and that held an event that it admitted at or before the cursor (the module doc of live.rs, A narrowed read)",
                    differs(kept, &case.fresh)
                ),
            );
        }
    }

    /// The bounds of one read.
    fn bounds(
        &mut self,
        whole: &Whole,
        index: &Index,
        plain: &mut BTreeMap<String, Option<BTreeMap<String, bool>>>,
        case: &Case,
        read: &Read<'_>,
        must: &BTreeSet<String>,
    ) {
        let mut seen = BTreeSet::new();
        let mut left = BTreeSet::new();
        for item in read.items {
            let id = id_of(item).unwrap_or_default();
            if !seen.insert(id.clone()) {
                self.fail(
                    read.place,
                    format!(
                        "the read after {} gives the id {id} twice, where each id comes at most once, as an event or as a left, at its last change",
                        read.after
                    ),
                );
            }
            if matches!(item, EventItem::Left { .. }) {
                left.insert(id);
            }
        }
        if left.is_empty() {
            return self.must(read, must, &left);
        }
        self.lefts.insert(case.param);
        if !case.narrowed {
            self.fail(
                read.place,
                format!(
                    "the read after {} gives a left for {left:?}, where a read that is not narrowed never gives one",
                    read.after
                ),
            );
            return;
        }
        let again = self.plain(whole, plain, read.place, read.after);
        for item in read
            .items
            .iter()
            .filter(|item| matches!(item, EventItem::Left { .. }))
        {
            let id = id_of(item).unwrap_or_default();
            let cursor = item.cursor().as_str();
            let fault = if case.fresh.contains_key(&id) {
                Some("the narrowing admits its event now, and a left never comes for such an id")
            } else if index.last.get(&id).map(String::as_str) != Some(cursor) {
                Some(
                    "its cursor is not the cursor of the id's last change, where a left stands at that position",
                )
            } else if again
                .as_ref()
                .is_some_and(|again| again.get(&id) != Some(&true))
            {
                Some(
                    "the read after the same cursor that is not narrowed does not give the id with again, where a left comes only for an id that held a place at or before the cursor",
                )
            } else {
                None
            };
            if let Some(fault) = fault {
                self.fail(
                    read.place,
                    format!(
                        "the read after {} gives a left for {id} at {cursor}: {fault} (the module doc of live.rs, A narrowed read)",
                        read.after
                    ),
                );
            }
        }
        self.must(read, must, &left);
    }

    /// A read after a cut to the end gives a `left` for every id that the rule asks one for.
    fn must(&mut self, read: &Read<'_>, must: &BTreeSet<String>, left: &BTreeSet<String>) {
        if !read.whole {
            return;
        }
        let missing: Vec<&String> = must.difference(left).collect();
        if !missing.is_empty() {
            self.fail(
                read.place,
                format!(
                    "the read after {} gives no left for {missing:?}, whose last change lies after the cursor, whose event the narrowing does not admit now, and which held an event that it admitted at or before the cursor: a server gives a left wherever the rule asks for one (the module doc of live.rs, A narrowed read)",
                    read.after
                ),
            );
        }
    }

    /// The flag `again` of each id of the read after `after` that is not narrowed, asked once for
    /// each cursor.
    fn plain(
        &mut self,
        whole: &Whole,
        plain: &mut BTreeMap<String, Option<BTreeMap<String, bool>>>,
        place: &str,
        after: &str,
    ) -> Option<BTreeMap<String, bool>> {
        if let Some(known) = plain.get(after) {
            return known.clone();
        }
        let page = self
            .get::<EventPage>(place, &format!("/v1/events?limit=1000&after={after}"))
            .map(|(page, _)| page);
        if let Some(page) = &page {
            let from = whole.position_of(after).unwrap_or(0);
            self.rising(place, whole, from, cursors_of(&page.items));
        }
        let read = page.map(|page| {
            page.items
                .iter()
                .filter_map(|item| Some((id_of(item)?, item.again())))
                .collect::<BTreeMap<_, _>>()
        });
        plain.insert(after.to_owned(), read.clone());
        read
    }
}
