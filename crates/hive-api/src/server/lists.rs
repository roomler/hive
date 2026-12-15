//! The lists of the API: the project filter on every list, the other filters of each query, and
//! paging.
//!
//! - **The project filter.** A list whose query names projects keeps an item whose project lies in
//!   their subtrees, expanded by the project tree as it stands now (`ProjectSet::expand`), and the
//!   page names the expanded set in `narrowed`. A project that names nothing is
//!   `400 bad_parameter`. A list of accounts and of nodes keeps every item and marks the share of
//!   the chosen projects: `narrowed_today` from the cost lines of those projects, and
//!   `narrowed_sessions` from their live sessions.
//! - **Paging.** A list of runs, agents, sessions and placements is paged by a place in its order,
//!   a time and an id ([`Place`]), which a token names as `p.<milliseconds>.<id>` and never as a
//!   row, so the next page starts after that place whether its row is still there or not. A token
//!   that this server did not make is `400 bad_parameter`.
//! - **The order** of each list is that of the golden views and of the mock of the test kit: runs,
//!   sessions and placements newest first, agents by their starts, projects in the order of the
//!   tree, accounts in the person's order, nodes with the home first.

use std::collections::BTreeSet;

use hive_core::id::ProjectId;
use hive_core::time::Timestamp;
use uuid::Uuid;

use crate::contract::cursor::PageToken;
use crate::contract::error::{ErrorCode, Problem};
use crate::contract::query::{BadParameter, Paging, ProjectSet};

/// A place in the order of a list: a time, then an id. An agent that has not started has no time,
/// and stands after every time in a list that runs oldest first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Place {
    /// The time by which the list is ordered, or `None` for an item without one.
    pub at: Option<Timestamp>,
    /// The id that orders items of one time.
    pub id: Uuid,
}

impl Place {
    /// The place of an item at `at` with the id whose bytes are `id`.
    pub fn of(at: Option<Timestamp>, id: &[u8; 16]) -> Self {
        Self {
            at,
            id: Uuid::from_bytes(*id),
        }
    }

    /// The key of the order: the time in milliseconds, and no time after every time.
    fn key(self) -> (i64, Uuid) {
        (self.at.map_or(i64::MAX, Timestamp::unix_millis), self.id)
    }
}

/// Which way a list runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order {
    /// The latest place first.
    NewestFirst,
    /// The earliest place first.
    OldestFirst,
}

impl Order {
    /// Whether `place` comes after `named` in this order.
    fn after(self, place: Place, named: Place) -> bool {
        match self {
            Self::NewestFirst => place.key() < named.key(),
            Self::OldestFirst => place.key() > named.key(),
        }
    }
}

/// The expanded set of a query's projects, or the refusal of a project that names nothing.
pub fn expanded(
    set: Option<&ProjectSet>,
    tree: &[hive_core::spine::Project],
) -> Result<Option<BTreeSet<ProjectId>>, Problem> {
    set.map(|set| {
        set.expand(tree)
            .map_err(|unknown| ProjectSet::unknown(unknown).problem())
    })
    .transpose()
}

/// Whether a project is in the expanded set, or the request named none.
pub fn within(set: Option<&BTreeSet<ProjectId>>, project: ProjectId) -> bool {
    set.is_none_or(|set| set.contains(&project))
}

/// One page of a list in `order`: the items after the place that the token of `paging` names, at
/// most its limit, and the token of the place of the last one where more follow. The items come in
/// `order` already.
pub fn page<T>(
    items: Vec<T>,
    paging: &Paging,
    order: Order,
    place: impl Fn(&T) -> Place,
) -> Result<(Vec<T>, Option<PageToken>), Problem> {
    let mut items: Vec<T> = match &paging.next {
        None => items,
        Some(token) => {
            let named = named_place(token).ok_or_else(|| {
                BadParameter::new(
                    "next",
                    "the token names no place of a list: hand back the next of a page as it came, or start from the first page",
                )
                .problem()
            })?;
            items
                .into_iter()
                .filter(|item| order.after(place(item), named))
                .collect()
        }
    };
    let limit = usize::try_from(paging.limit).unwrap_or(usize::MAX);
    let more = items.len() > limit;
    items.truncate(limit);
    let next = match items.last() {
        Some(last) if more => Some(
            PageToken::try_from(token_of(place(last)))
                .map_err(|_| Problem::new(ErrorCode::Internal, "A page token was not made."))?,
        ),
        _ => None,
    };
    Ok((items, next))
}

/// The text of the token of a place: `p.<milliseconds>.<id>`.
pub fn token_of(place: Place) -> String {
    let (key, id) = place.key();
    format!("p.{key}.{id}")
}

/// The place that a token of this server names, or `None` for a text that no page of it made.
pub fn named_place(token: &PageToken) -> Option<Place> {
    let (millis, id) = token.as_str().strip_prefix("p.")?.split_once('.')?;
    let key: i64 = millis.parse().ok()?;
    let at = if key == i64::MAX {
        None
    } else {
        Some(Timestamp::from_unix_millis(key).ok()?)
    };
    let place = Place {
        at,
        id: id.parse().ok()?,
    };
    (token_of(place) == token.as_str()).then_some(place)
}

#[cfg(test)]
mod tests {
    use hive_core::spine::{Project, ProjectFields};

    use super::*;

    fn at(millis: i64) -> Timestamp {
        Timestamp::from_unix_millis(millis).expect("a time")
    }

    fn id(n: u8) -> Uuid {
        Uuid::from_bytes([n; 16])
    }

    fn paging(limit: u32, next: Option<&str>) -> Paging {
        Paging {
            limit,
            next: next.map(|text| text.parse().expect("a page token")),
        }
    }

    fn project(n: u8, parent: Option<u8>) -> Project {
        let id = |n: u8| -> ProjectId {
            format!("019af463-8f9b-7001-8203-0405060708{n:02x}")
                .parse()
                .expect("a project id")
        };
        Project::new(ProjectFields {
            id: id(n),
            name: format!("project-{n}").parse().expect("a name"),
            parent: parent.map(id),
            sealed: false,
        })
        .expect("a project")
    }

    /// Every list narrows by the set that this expands, and names it in `narrowed`
    /// (`tests/server` holds each route to it): a project stands for its subtree at any depth, a
    /// project beside it is left out, and one that names nothing is refused.
    #[test]
    fn every_list_narrowed_to_a_project_keeps_its_subtree_and_names_it() {
        let tree = [
            project(1, None),
            project(2, Some(1)),
            project(3, Some(2)),
            project(4, None),
        ];
        let named = |ids: &[u8]| -> ProjectSet {
            ProjectSet(ids.iter().map(|n| tree[usize::from(*n) - 1].id).collect())
        };
        let set = expanded(Some(&named(&[1])), &tree).expect("a set of the tree");
        assert_eq!(
            set,
            Some([tree[0].id, tree[1].id, tree[2].id].into_iter().collect()),
            "a parent stands for its subtree at any depth"
        );
        let set = expanded(Some(&named(&[2, 4])), &tree).expect("a set of the tree");
        assert_eq!(
            set,
            Some([tree[1].id, tree[2].id, tree[3].id].into_iter().collect())
        );
        assert!(within(set.as_ref(), tree[2].id));
        assert!(!within(set.as_ref(), tree[0].id), "a parent is no child");
        assert!(within(None, tree[0].id), "no set keeps every project");
        assert_eq!(expanded(None, &tree), Ok(None));
        let refused = expanded(Some(&named(&[3])), &tree[..2]).expect_err("an unknown project");
        assert_eq!(
            (refused.error, refused.parameter.as_deref()),
            (ErrorCode::BadParameter, Some("project"))
        );
    }

    #[test]
    fn a_page_after_a_place_whose_row_left_starts_after_that_place() {
        for order in [Order::NewestFirst, Order::OldestFirst] {
            let mut rows: Vec<Place> = (1..=6)
                .map(|n| Place {
                    at: Some(at(1000 * i64::from(n / 2))),
                    id: id(n),
                })
                .collect();
            if order == Order::NewestFirst {
                rows.reverse();
            }
            let (first, next) =
                page(rows.clone(), &paging(2, None), order, |row| *row).expect("a first page");
            assert_eq!(first, rows[..2]);
            let next = next.expect("more follow");
            let left: Vec<Place> = rows.iter().copied().filter(|row| *row != rows[1]).collect();
            let (second, _) = page(left, &paging(2, Some(next.as_str())), order, |row| *row)
                .expect("a second page");
            assert_eq!(
                second,
                rows[2..4],
                "{order:?}: the next page starts after the place of the row that left"
            );
            let (rest, last) = page(
                rows.clone(),
                &paging(10, Some(next.as_str())),
                order,
                |row| *row,
            )
            .expect("the rest");
            assert_eq!((rest.as_slice(), last), (&rows[2..], None));
        }
        let unstarted = Place {
            at: None,
            id: id(9),
        };
        let rows = vec![
            Place {
                at: Some(at(5)),
                id: id(1),
            },
            unstarted,
        ];
        let (first, next) =
            page(rows, &paging(1, None), Order::OldestFirst, |row| *row).expect("a page");
        assert_eq!(first.len(), 1);
        let token = next.expect("more follow");
        let (rest, _) = page(
            vec![unstarted],
            &paging(1, Some(token.as_str())),
            Order::OldestFirst,
            |row| *row,
        )
        .expect("a page");
        assert_eq!(rest, [unstarted], "an item without a time comes last");
        let token = PageToken::try_from(token_of(unstarted)).expect("a token");
        assert_eq!(named_place(&token), Some(unstarted));
    }

    #[test]
    fn a_token_that_no_page_made_is_a_bad_parameter_on_every_paged_list() {
        let made = token_of(Place {
            at: Some(at(1_700_000_000_000)),
            id: id(3),
        });
        for text in [
            "p.1.x",
            "x",
            "p.",
            "p.1",
            "q.1.03030303-0303-0303-0303-030303030303",
            "p.01.03030303-0303-0303-0303-030303030303",
            "p.+1.03030303-0303-0303-0303-030303030303",
            "p.1.03030303030303030303030303030303",
            "p.1.03030303-0303-0303-0303-03030303030A",
            &made.replace("p.", "p.-"),
            &format!("{made}.1"),
        ] {
            // A text that is no page token at all is refused by the reader of the query before.
            if text.parse::<PageToken>().is_err() {
                continue;
            }
            for order in [Order::NewestFirst, Order::OldestFirst] {
                let refused = page(vec![id(1)], &paging(5, Some(text)), order, |row| Place {
                    at: None,
                    id: *row,
                })
                .expect_err(text);
                assert_eq!(
                    (refused.error, refused.parameter.as_deref()),
                    (ErrorCode::BadParameter, Some("next")),
                    "{text}"
                );
            }
        }
        let token = PageToken::try_from(made.clone()).expect("a token");
        assert_eq!(named_place(&token).map(token_of), Some(made));
    }
}
