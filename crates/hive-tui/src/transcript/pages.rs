//! The pages of a conversation, joined to one piece of it.
//!
//! A page may end before it holds as many items as were asked for, at the bound of its text, and may
//! hold none at all, where its lines are the harness's own. So a piece goes on with the page before
//! for as long as one is named, and never takes a short page for the start of the conversation. Where
//! no page before it is named, the piece starts at the first line of the file, or the daemon says why
//! it does not give the lines before it ([`Piece::held_back`]).

use hive_api::contract::cursor::TranscriptCursor;
use hive_api::contract::query::TranscriptQuery;
use hive_api::contract::transcripts::{TranscriptItem, TranscriptPage};
use hive_core::id::{AgentId, SessionId};

/// Whose conversation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Whose {
    /// The session.
    pub session: SessionId,
    /// Its in-session worker, or `None` for the session's own.
    pub agent: Option<AgentId>,
}

/// A piece of a conversation, as the pages of the daemon gave it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Piece {
    /// Why there is no conversation to read, as the daemon says it.
    pub unread: Option<String>,
    /// Why the lines before `older` could not be read, as the daemon says it. They stand there, and may
    /// be asked for again.
    pub stopped: Option<String>,
    /// Why lines before the first one are held back, as the daemon says it.
    pub held_back: Option<String>,
    /// The items, oldest first, each id once.
    pub items: Vec<TranscriptItem>,
    /// The cursor before the first line, or `None` where the daemon gives no line before it.
    pub older: Option<TranscriptCursor>,
    /// The records of the harness's own among the lines.
    pub passed: u64,
    /// The bytes of a last line that is not whole.
    pub unfinished: u64,
    /// The cursor after the last whole line.
    pub newer: Option<TranscriptCursor>,
}

/// The parameters of a page of the conversation of `whose`, of `limit` items before `before`.
pub fn params(
    whose: Whose,
    limit: u32,
    before: Option<&TranscriptCursor>,
) -> Vec<(&'static str, String)> {
    let mut params = vec![("limit", limit.to_string())];
    if let Some(agent) = whose.agent {
        params.push(("agent", agent.to_string()));
    }
    if let Some(before) = before {
        params.push(("before", before.as_str().to_owned()));
    }
    params
}

/// The piece of `wanted` items that ends before `before`, or at the end of the conversation. `get`
/// reads a page of so many items before a cursor.
///
/// # Errors
///
/// What `get` gives for a page that does not read.
pub fn read<E>(
    wanted: u32,
    before: Option<TranscriptCursor>,
    mut get: impl FnMut(u32, Option<&TranscriptCursor>) -> Result<TranscriptPage, E>,
) -> Result<Piece, E> {
    let wanted = usize::try_from(wanted).unwrap_or(usize::MAX);
    let mut piece = Piece::default();
    // The items of the pages, the newest page first.
    let mut read: Vec<Vec<TranscriptItem>> = Vec::new();
    let mut place = before;
    let mut count = 0;
    loop {
        let left = u32::try_from(wanted.saturating_sub(count)).unwrap_or(u32::MAX);
        let page = get(left.min(TranscriptQuery::MOST), place.as_ref())?;
        if let Some(unread) = &page.unread
            && !read.is_empty()
        {
            // What was read stands, and is not taken for all that there is.
            piece.stopped = Some(unread.says.clone());
            break;
        }
        if read.is_empty() {
            piece.unread = page.unread.map(|unread| unread.says);
            piece.newer = page.newer;
            piece.unfinished = page.unfinished.get();
        }
        piece.passed += u64::from(page.passed);
        let mut items = page.items;
        items.retain(|item| !takes_its_place(&mut read, item));
        count += items.len();
        read.push(items);
        piece.older = page.older;
        // The page of the first line that is given says it.
        piece.held_back = page.held_back.map(|held_back| held_back.says);
        if piece.older.is_none() || count >= wanted {
            break;
        }
        place.clone_from(&piece.older);
    }
    piece.items = read.into_iter().rev().flatten().collect();
    Ok(piece)
}

/// Puts `item` where the one of its id stands in `held`, or says that none does.
fn takes_its_place(held: &mut [Vec<TranscriptItem>], item: &TranscriptItem) -> bool {
    let mut held = held.iter_mut().flatten();
    match held.find(|one| one.id == item.id) {
        Some(one) => {
            one.clone_from(item);
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cursor(text: &str) -> TranscriptCursor {
        text.parse().expect("a cursor")
    }

    fn item(id: &str, by: &str) -> TranscriptItem {
        serde_json::from_value(serde_json::json!({
            "id": id, "at": null, "by": by, "request": null,
            "content": { "kind": "thinking", "text": null },
        }))
        .expect("an item")
    }

    /// A page of the lines `ids`, which names `older`.
    fn page(ids: &[&str], older: Option<&str>) -> TranscriptPage {
        serde_json::from_value(serde_json::json!({
            "at": "2026-12-06T10:00:00.000Z",
            "session": "019af463-8f9b-7004-8203-040506070809", "agent": null,
            "items": ids.iter().map(|id| item(id, "agent")).collect::<Vec<_>>(),
            "passed": 1, "older": older, "held_back": null, "newer": "9.a", "unfinished": 0, "unread": null,
        }))
        .expect("a page")
    }

    fn ids(piece: &Piece) -> Vec<&str> {
        piece.items.iter().map(|item| item.id.as_str()).collect()
    }

    #[test]
    fn a_piece_goes_on_past_a_short_and_an_empty_page() {
        let mut asked = Vec::new();
        let piece = read(3, None, |limit, before| {
            asked.push((limit, before.map(|before| before.as_str().to_owned())));
            Ok::<_, ()>(match asked.len() {
                1 => page(&["8.0"], Some("8.a")),
                2 => page(&[], Some("6.a")),
                _ => page(&["4.0", "5.0"], Some("4.a")),
            })
        })
        .expect("the pages read");
        assert_eq!(ids(&piece), ["4.0", "5.0", "8.0"]);
        assert_eq!(
            asked,
            [
                (3, None),
                (2, Some("8.a".to_owned())),
                (2, Some("6.a".to_owned()))
            ]
        );
        assert_eq!(piece.passed, 3);
        assert_eq!(piece.older, Some(cursor("4.a")), "more stands before it");
        assert_eq!(piece.newer, Some(cursor("9.a")));
    }

    #[test]
    fn a_piece_whose_older_pages_cannot_be_read_any_more_says_so_and_names_them() {
        let mut pages = 0;
        let piece = read(9, None, |_, _| {
            pages += 1;
            if pages == 1 {
                return Ok::<_, ()>(page(&["8.0"], Some("8.a")));
            }
            let mut page = page(&[], None);
            let unread = serde_json::json!({ "why": "locked", "says": "Locked." });
            page.unread = serde_json::from_value(unread).expect("a reason");
            Ok(page)
        })
        .expect("the pages read");
        assert_eq!(ids(&piece), ["8.0"]);
        assert_eq!((piece.older, piece.unread), (Some(cursor("8.a")), None));
        assert_eq!(piece.stopped.as_deref(), Some("Locked."));
    }

    #[test]
    fn a_piece_says_why_the_lines_before_it_are_held_back() {
        let mut pages = 0;
        let piece = read(9, None, |_, _| {
            pages += 1;
            let mut page = page(&["8.0"], (pages == 1).then_some("8.a"));
            if pages == 2 {
                let held_back = serde_json::json!({ "why": "refused", "says": "Held back." });
                page.held_back = serde_json::from_value(held_back).expect("a reason");
            }
            Ok::<_, ()>(page)
        })
        .expect("the pages read");
        assert_eq!(piece.held_back.as_deref(), Some("Held back."));
        assert_eq!((piece.older, piece.unread), (None, None));
    }

    #[test]
    fn an_item_that_a_later_page_gives_again_takes_its_place() {
        let mut pages = 0;
        let piece = read(9, None, |_, _| {
            pages += 1;
            Ok::<_, ()>(if pages == 1 {
                page(&["2.0", "3.0"], Some("2.a"))
            } else {
                let mut page = page(&["1.0"], None);
                page.items.push(item("2.0", "harness"));
                page
            })
        })
        .expect("the pages read");
        assert_eq!(ids(&piece), ["1.0", "2.0", "3.0"]);
        assert_eq!(piece.items[1], item("2.0", "harness"));
    }
}
