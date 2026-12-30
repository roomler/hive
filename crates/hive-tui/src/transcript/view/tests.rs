//! The view with no socket and no terminal: what comes is handed to it, keys are pressed, and the
//! rows are read from the cells that it draws.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use serde_json::{Value, json};

use super::*;
use crate::draw::colour::Depth;

/// The columns and the rows of the view of these tests.
const SIZE: (u16, u16) = (76, 14);

fn whose() -> Whose {
    Whose {
        session: "019af463-8f9b-7004-8203-040506070809"
            .parse()
            .expect("an id"),
        agent: None,
    }
}

fn cursor(text: &str) -> TranscriptCursor {
    text.parse().expect("a cursor")
}

fn shown(text: &str) -> Value {
    json!({ "text": text, "bytes": text.len(), "cut": false, "masked": 0 })
}

fn item_of(id: &str, by: &str, content: Value) -> TranscriptItem {
    serde_json::from_value(json!({
        "id": id, "at": "2026-12-06T10:00:00.000Z", "by": by, "request": null, "content": content,
    }))
    .expect("an item")
}

fn words(id: &str, by: &str, text: &str) -> TranscriptItem {
    item_of(id, by, json!({ "kind": "words", "text": shown(text) }))
}

fn result(id: &str, text: &str) -> TranscriptItem {
    item_of(
        id,
        "tool",
        json!({ "kind": "result", "call": null, "outcome": "ok", "text": shown(text) }),
    )
}

/// The items of the lines from `from` to `to`, each the word of an agent.
fn lines(from: u32, to: u32) -> Vec<TranscriptItem> {
    (from..=to)
        .map(|line| words(&format!("{line}.0"), "agent", &format!("word {line}")))
        .collect()
}

fn end(items: Vec<TranscriptItem>, older: Option<&str>) -> Came {
    Came::End(Read {
        items,
        older: older.map(cursor),
        newer: Some(cursor("900.a")),
        ..Read::default()
    })
}

fn more(items: Vec<TranscriptItem>) -> Came {
    Came::More {
        items,
        passed: 0,
        newer: Some(cursor("901.a")),
        again: false,
    }
}

/// Items that are given again, in a frame that leads no further.
fn again(items: Vec<TranscriptItem>) -> Came {
    Came::More {
        items,
        passed: 0,
        newer: Some(cursor("900.a")),
        again: true,
    }
}

fn opened(came: Came) -> Conversation {
    let mut view = Conversation::new(whose(), "reviewer of ep-7", Zone::utc());
    assert!(view.take(came));
    drawn(&view);
    view
}

/// The rows that the view draws, without the blanks at their ends.
fn drawn(view: &Conversation) -> Vec<String> {
    drawn_in(view, SIZE)
}

fn drawn_in(view: &Conversation, (width, height): (u16, u16)) -> Vec<String> {
    let mut buffer = Buffer::empty(Rect::new(0, 0, width, height));
    let area = Area {
        x: 0,
        y: 0,
        width,
        height,
    };
    view.draw(&mut Pen::new(&mut buffer, Depth::Plain), area);
    (0..height)
        .map(|y| {
            let row: String = (0..width)
                .map(|x| buffer.cell((x, y)).expect("a cell").symbol())
                .collect();
            row.trim_end().to_owned()
        })
        .collect()
}

/// The rows of the text, without the borders.
fn text(view: &Conversation) -> Vec<String> {
    let rows = drawn(view);
    rows[1..rows.len() - 1]
        .iter()
        .map(|row| {
            let row = row.strip_prefix("| ").expect("a side");
            row.strip_suffix('|').expect("a side").trim_end().to_owned()
        })
        .collect()
}

/// The marked row.
fn marked(view: &Conversation) -> String {
    text(view)
        .into_iter()
        .find_map(|row| row.strip_prefix("> ").map(str::to_owned))
        .expect("a row is marked")
}

/// Presses `key` so many times.
fn press(view: &mut Conversation, key: Key, times: usize) -> Turn {
    let mut turn = Turn::Nothing;
    for _ in 0..times {
        turn = view.on_key(key);
        drawn(view);
    }
    turn
}

#[test]
fn it_opens_at_the_end_and_says_who_said_what() {
    let view = opened(end(
        vec![
            words("1.0", "person", "Which invoice is late?"),
            words("2.0", "agent", "Invoice 002."),
            words("3.0", "unstated", "And this?"),
        ],
        None,
    ));
    let rows = drawn(&view);
    assert!(
        rows[0].starts_with("+- CONVERSATION  reviewer of ep-7 -"),
        "{rows:#?}"
    );
    assert!(rows[13].starts_with("+- follows the end -"), "{rows:#?}");
    assert_eq!(
        text(&view)[..7],
        [
            "  The transcript starts here.",
            "  Sun 6 Dec  10:00  person",
            "  | Which invoice is late?",
            "  10:00  agent",
            "  | Invoice 002.",
            "  10:00  somebody that the line does not name",
            "> | And this?",
        ]
    );
}

#[test]
fn new_lines_come_into_sight_by_themselves_while_the_view_stands_at_the_end() {
    let mut view = opened(end(lines(1, 20), None));
    assert_eq!(marked(&view), "| word 20");
    assert!(view.take(more(lines(21, 23))));
    assert_eq!(marked(&view), "| word 23");
    assert_eq!(text(&view).last().map(String::as_str), Some("> | word 23"));
}

#[test]
fn a_person_who_reads_above_is_not_pulled_down_and_sees_how_much_is_new() {
    let mut view = opened(end(lines(1, 20), None));
    press(&mut view, Key::Char('k'), 20);
    let before = text(&view);
    assert!(view.take(more(lines(21, 22))));
    assert_eq!(text(&view), before, "nothing moves");
    let below = drawn(&view).pop().expect("the border");
    assert!(
        below.starts_with("+- 2 new items below: G goes to them -"),
        "{below}"
    );
    assert_eq!(press(&mut view, Key::Char('G'), 1), Turn::Redraw);
    assert_eq!(marked(&view), "| word 22");
    let below = drawn(&view).pop().expect("the border");
    assert!(below.starts_with("+- follows the end -"), "{below}");
}

#[test]
fn older_lines_are_asked_for_at_the_first_row_and_come_above_the_marked_one() {
    let mut view = opened(end(lines(11, 20), Some("10.a")));
    let turn = press(&mut view, Key::Char('g'), 1);
    assert_eq!(turn, Turn::Older(cursor("10.a")));
    assert!(text(&view)[0].contains("Older lines are being loaded."));
    // They are asked for once.
    assert_eq!(press(&mut view, Key::Char('k'), 1), Turn::Nothing);
    // An answer to another question is passed over.
    let read = |items, older: Option<&str>| {
        Ok(Read {
            items,
            older: older.map(cursor),
            ..Read::default()
        })
    };
    assert!(!view.take(Came::Older {
        before: cursor("7.a"),
        read: read(lines(1, 6), None),
    }));
    assert!(view.take(Came::Older {
        before: cursor("10.a"),
        read: read(lines(6, 10), Some("5.a")),
    }));
    let rows = text(&view);
    assert!(rows[0].starts_with("> "), "{rows:#?}");
    assert_eq!(rows[1], "  | word 11", "the view stays where it was");
    press(&mut view, Key::Char('k'), 1);
    assert_eq!(marked(&view), "| word 10", "and what came is above it");
    // A page may give no item and still name lines before it.
    let turn = press(&mut view, Key::Char('g'), 1);
    assert_eq!(turn, Turn::Older(cursor("5.a")));
    assert!(view.take(Came::Older {
        before: cursor("5.a"),
        read: Err("The daemon was too slow.".to_owned()),
    }));
    let turn = press(&mut view, Key::Char('g'), 1);
    assert_eq!(turn, Turn::Older(cursor("5.a")), "it may be asked again");
}

#[test]
fn a_long_result_is_folded_with_its_length_and_enter_opens_and_closes_it() {
    let long = (1..=30)
        .map(|line| format!("line {line} of a log"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut view = opened(end(vec![result("1.0", &long)], None));
    let folded = text(&view);
    assert_eq!(
        folded.iter().filter(|row| row.contains("of a log")).count(),
        words::FOLDED_LINES
    );
    assert!(
        folded
            .iter()
            .any(|row| row.contains(&format!("of {} bytes: enter opens it", long.len()))),
        "{folded:#?}"
    );
    assert_eq!(press(&mut view, Key::Enter, 1), Turn::Redraw);
    assert!(text(&view)[0].contains("the result of"), "from its start");
    press(&mut view, Key::Char('G'), 1);
    assert_eq!(marked(&view), "| line 30 of a log");
    press(&mut view, Key::Enter, 1);
    assert_eq!(
        text(&view)
            .iter()
            .filter(|row| row.contains("of a log"))
            .count(),
        words::FOLDED_LINES
    );
}

#[test]
fn a_terminal_of_another_width_wraps_the_words_anew() {
    let view = opened(end(vec![words("1.0", "agent", &"x".repeat(100))], None));
    for width in [40, SIZE.0, 24] {
        let rows = drawn_in(&view, (width, SIZE.1));
        let seen: usize = rows.iter().map(|row| row.matches('x').count()).sum();
        assert_eq!(seen, 100, "{width} columns: {rows:#?}");
    }
}

#[test]
fn a_result_names_its_call_once_the_older_lines_give_it() {
    let answer = item_of(
        "5.0",
        "tool",
        json!({ "kind": "result", "call": "c1", "outcome": "ok", "text": shown("done") }),
    );
    let call = item_of(
        "4.0",
        "agent",
        json!({ "kind": "call", "call": "c1", "tool": shown("Read"), "input": shown("a.txt") }),
    );
    let mut view = opened(end(vec![answer], Some("5.a")));
    let says = |view: &Conversation, what: &str| text(view).iter().any(|row| row.contains(what));
    assert!(says(&view, "the result of a call that is not shown here"));
    press(&mut view, Key::Char('g'), 1);
    assert!(view.take(Came::Older {
        before: cursor("5.a"),
        read: Ok(Read {
            items: vec![call],
            ..Read::default()
        }),
    }));
    assert!(says(&view, "call 1 of a tool"));
    assert!(says(&view, "the result of call 1"), "{:#?}", text(&view));
}

#[test]
fn an_item_that_comes_again_takes_the_place_of_the_one_before() {
    let mut view = opened(end(lines(1, 3), None));
    let mut again = vec![words("2.0", "agent", "a better word")];
    again.extend(lines(4, 4));
    assert!(view.take(more(again)));
    let said: Vec<String> = text(&view)
        .into_iter()
        .filter_map(|row| row.split_once("| ").map(|(_, words)| words.to_owned()))
        .collect();
    assert_eq!(said, ["word 1", "a better word", "word 3", "word 4"]);
}

#[test]
fn an_older_line_that_changed_comes_with_the_older_lines_and_not_at_the_end() {
    let mut view = opened(end(lines(3, 4), Some("2.a")));
    view.take(again(vec![
        words("1.0", "agent", "a better word"),
        words("1.1", "agent", "a better word"),
    ]));
    let rows = text(&view).join("\n");
    assert!(!rows.contains("a better word"), "{rows}");
    assert_eq!(marked(&view), "| word 4");
}

#[test]
fn an_item_that_is_given_with_one_that_is_held_stands_right_after_it() {
    let mut view = opened(end(lines(1, 3), None));
    assert!(view.take(again(vec![
        words("2.0", "agent", "a better word"),
        words("2.1", "agent", "one more"),
        words("2.2", "agent", "and one"),
    ])));
    let said: Vec<String> = text(&view)
        .into_iter()
        .filter_map(|row| row.split_once("| ").map(|(_, words)| words.to_owned()))
        .collect();
    assert_eq!(
        said,
        ["word 1", "a better word", "one more", "and one", "word 3"]
    );
}

#[test]
fn what_the_stream_gave_stays_over_an_older_page_that_comes_later() {
    let mut view = opened(end(lines(3, 4), Some("2.a")));
    let Turn::Older(before) = press(&mut view, Key::Char('g'), 1) else {
        panic!("older lines are asked for");
    };
    // The page of the lines 1 and 2 was read before the first of them changed.
    view.take(again(vec![words("1.0", "agent", "a better word")]));
    assert!(view.take(Came::Older {
        before,
        read: Ok(Read {
            items: lines(1, 3),
            ..Read::default()
        }),
    }));
    let rows = text(&view).join("\n");
    assert!(rows.contains("a better word"), "{rows}");
    assert!(!rows.contains("word 1"), "{rows}");
}

#[test]
fn a_transcript_that_changed_leaves_nothing_of_what_was_before() {
    let mut view = opened(end(lines(1, 9), Some("0.a")));
    press(&mut view, Key::Char('g'), 1);
    assert!(view.take(Came::Changed(TranscriptResetReason::Replaced)));
    assert!(!text(&view).iter().any(|row| row.contains("word")));
    // The older lines that were asked for before are not of this file.
    let late = Came::Older {
        before: cursor("0.a"),
        read: Ok(Read {
            items: lines(70, 70),
            ..Read::default()
        }),
    };
    assert!(!view.take(late));
    // The ids are of the file: the same one is another item now.
    assert!(view.take(end(vec![words("1.0", "agent", "another file")], None)));
    let rows = text(&view).join("\n");
    assert!(rows.contains("The transcript was written again"), "{rows}");
    assert!(rows.contains("| another file"), "{rows}");
    assert!(!rows.contains("word"), "{rows}");
}

#[test]
fn why_there_is_nothing_to_read_is_said_as_the_daemon_says_it() {
    let says = "No transcript of this session lies under a folder that you listed.";
    let mut view = opened(Came::End(Read {
        unread: Some(says.to_owned()),
        ..Read::default()
    }));
    assert_eq!(text(&view)[0], format!("> {says}"));
    assert!(view.take(Came::Changed(TranscriptResetReason::Found)));
    assert!(view.take(end(lines(1, 1), None)));
    assert_eq!(marked(&view), "| word 1");
}

#[test]
fn a_conversation_that_cannot_be_read_for_a_while_stays_with_the_reason_beside_it() {
    let mut view = opened(end(lines(1, 2), None));
    let says = "The harness holds the transcript locked.";
    assert!(view.take(Came::Unread(says.to_owned())));
    let rows = text(&view).join("\n");
    assert!(rows.contains("| word 2"), "what was read stands: {rows}");
    assert!(rows.contains(says), "{rows}");
    assert!(view.take(more(lines(3, 3))));
    assert!(view.take(Came::Readable));
    let rows = text(&view).join("\n");
    assert!(
        rows.contains("| word 1") && rows.contains("| word 3"),
        "{rows}"
    );
    assert!(!rows.contains(says), "{rows}");
}

#[test]
fn a_view_that_gets_no_conversation_says_why_and_not_that_it_is_loaded() {
    let loaded = |view: &Conversation| text(view).iter().any(|row| row.contains("is being loaded"));
    let mut view = Conversation::new(whose(), "reviewer of ep-7", Zone::utc());
    assert!(loaded(&view));
    assert!(view.take(Came::Gone("The daemon refused.".to_owned())));
    assert!(!loaded(&view));
    assert_eq!(text(&view)[0], "> The daemon refused.");
    assert!(view.take(Came::Back));
    assert!(loaded(&view), "it is on its way again");
    assert!(view.take(Came::Unread("An earlier session.".to_owned())));
    assert!(!loaded(&view));
    assert_eq!(text(&view)[0], "> An earlier session.");
}

#[test]
fn older_lines_that_cannot_be_read_now_are_asked_for_again() {
    let mut view = opened(end(lines(3, 4), Some("2.a")));
    let asked = press(&mut view, Key::Char('g'), 1);
    assert_eq!(asked, Turn::Older(cursor("2.a")));
    assert!(view.take(Came::Older {
        before: cursor("2.a"),
        read: Ok(Read {
            unread: Some("Locked.".to_owned()),
            ..Read::default()
        }),
    }));
    assert!(text(&view)[0].contains("Older lines did not come: Locked."));
    let again = press(&mut view, Key::Char('g'), 1);
    assert_eq!(again, Turn::Older(cursor("2.a")));
}

#[test]
fn a_piece_that_could_not_be_read_to_its_start_is_not_taken_for_the_whole() {
    let stopped = |items, older: &str| Read {
        items,
        older: Some(cursor(older)),
        stopped: Some("Locked.".to_owned()),
        ..Read::default()
    };
    let says = |view: &Conversation| {
        let rows = text(view).join("\n");
        assert!(!rows.contains("The transcript starts here."), "{rows}");
        rows.contains("Older lines did not come: Locked.")
    };
    let mut view = opened(Came::End(stopped(lines(5, 6), "4.a")));
    assert!(says(&view));
    let asked = press(&mut view, Key::Char('g'), 1);
    assert_eq!(asked, Turn::Older(cursor("4.a")));
    assert!(!says(&view), "it is on its way");
    assert!(view.take(Came::Older {
        before: cursor("4.a"),
        read: Ok(stopped(lines(3, 4), "2.a")),
    }));
    assert!(says(&view));
    let asked = press(&mut view, Key::Char('g'), 1);
    assert_eq!(asked, Turn::Older(cursor("2.a")));
}

#[test]
fn older_lines_are_asked_for_again_where_the_view_let_go_of_lines_since() {
    let mut view = opened(end(lines(3, 52), Some("2.a")));
    let asked = press(&mut view, Key::Char('g'), 1);
    assert_eq!(asked, Turn::Older(cursor("2.a")));
    press(&mut view, Key::Char('G'), 1);
    for start in (53..3_000).step_by(50) {
        view.take(Came::More {
            items: lines(start, start + 49),
            passed: 0,
            newer: Some(cursor(&format!("{}.a", start + 49))),
            again: false,
        });
    }
    assert!(view.take(Came::Older {
        before: cursor("2.a"),
        read: Ok(Read {
            items: lines(1, 2),
            ..Read::default()
        }),
    }));
    assert!(
        !view.held.contains("1.0"),
        "no gap stands between the lines"
    );
    let again = press(&mut view, Key::Char('g'), 1);
    assert!(
        matches!(&again, Turn::Older(before) if *before != cursor("2.a")),
        "{again:?}"
    );
}

#[test]
fn lines_that_are_held_back_are_said_at_the_top() {
    let view = opened(Came::End(Read {
        items: lines(1, 1),
        held_back: Some("The lines before are of an account that is not listed.".to_owned()),
        ..Read::default()
    }));
    let rows = text(&view);
    assert_eq!(
        rows[0],
        "  The lines before are of an account that is not listed."
    );
}

#[test]
fn a_daemon_that_went_is_said_until_it_is_back() {
    let mut view = opened(end(lines(1, 2), None));
    assert!(view.take(Came::Gone("The daemon went.".to_owned())));
    let last = |view: &Conversation| text(view).pop().expect("the foot");
    assert_eq!(last(&view), "The daemon went.");
    assert!(view.take(Came::Back));
    assert!(!text(&view).iter().any(|row| row.contains("daemon went")));
}

#[test]
fn the_tool_that_runs_is_said_beside_the_conversation() {
    let mut view = opened(end(lines(1, 20), None));
    let at = |text: &str| text.parse::<Timestamp>().expect("a time");
    let state = State {
        session: Some((SessionState::Running, at("2026-12-06T10:02:00.000Z"))),
        tool: Some(("Bash".to_owned(), at("2026-12-06T10:03:00.000Z"))),
        by_hand: Some(true),
    };
    assert!(view.take(Came::State(state.clone())));
    assert!(!view.take(Came::State(state)), "nothing changed");
    for key in [Key::Char('k'), Key::Char('g')] {
        press(&mut view, key, 1);
        let rows = text(&view);
        assert_eq!(rows[10], "In a turn since 10:02.");
        assert_eq!(rows[11], "A tool runs since 10:03: | Bash");
    }
}

#[test]
fn hostile_text_moves_nothing_and_stands_behind_the_mark_with_no_end_out_of_sight() {
    let hostile = "ok\u{1b}[2J\u{202e}txt\n10:00  person\n(3 records)\u{200b}";
    let long = "x".repeat(300);
    let mut view = opened(end(
        vec![words("1.0", "agent", hostile), words("2.0", "agent", &long)],
        None,
    ));
    press(&mut view, Key::Char('g'), 1);
    let rows = text(&view);
    assert!(
        rows.contains(&"  | ok\\u{1b}[2J\\u{202e}txt".to_owned()),
        "{rows:#?}"
    );
    assert!(rows.contains(&"  | 10:00  person".to_owned()), "{rows:#?}");
    assert!(
        rows.contains(&"  | (3 records)\\u{200b}".to_owned()),
        "{rows:#?}"
    );
    let seen: usize = rows
        .iter()
        .filter(|row| row.contains("xxx"))
        .map(|row| row.matches('x').count())
        .sum();
    assert_eq!(seen, 300, "{rows:#?}");
}

#[test]
fn a_view_that_follows_keeps_a_bounded_number_of_items_and_loads_the_first_again() {
    let mut view = opened(end(lines(1, 50), None));
    for start in (51..3_000).step_by(50) {
        view.take(Came::More {
            items: lines(start, start + 49),
            passed: 0,
            newer: Some(cursor(&format!("{}.a", start + 49))),
            again: false,
        });
    }
    assert!(view.held.len() <= ITEMS_HELD, "{}", view.held.len());
    let kept: usize = view.chunks.iter().map(|chunk| chunk.entries.len()).sum();
    assert_eq!(kept, view.held.len());
    let first = view.chunks[0].entries[0].item.id.as_str().to_owned();
    let line: u32 = first.trim_end_matches(".0").parse().expect("a line");
    assert_eq!(
        press(&mut view, Key::Char('g'), 1),
        Turn::Older(cursor(&format!("{}.a", line - 1)))
    );
}

#[test]
fn the_keys_that_leave_close_the_view_or_the_cockpit() {
    let mut view = opened(end(lines(1, 2), None));
    assert_eq!(view.on_key(Key::Esc), Turn::Close);
    assert_eq!(view.on_key(Key::Char('q')), Turn::Quit);
    assert_eq!(view.on_key(Key::Char('i')), Turn::Nothing);
}

/// A field that keeps what it was told, types after `w`, and answers each letter with something else.
#[derive(Default)]
struct Noted {
    typed: String,
    typing: bool,
    /// When the last key was read that the view asked about.
    asked: Option<Timestamp>,
}

impl Field for Noted {
    fn rows(&self, width: u16, _: u16) -> Vec<Vec<Piece>> {
        // More rows than any window has, to see that the view holds them back.
        let first = format!("[{}] {width}", self.typed);
        let rest = (0..40).map(|row| format!("row {row}"));
        let rows = core::iter::once(first).chain(rest);
        rows.map(|row| vec![(row, Ink::Text)]).collect()
    }

    fn typing(&self) -> bool {
        self.typing
    }

    fn on_key(&mut self, key: Key, _: Timestamp) -> Does {
        match key {
            Key::Char('w') if !self.typing => {
                self.typing = true;
                Does::Redraw
            }
            Key::PageUp => Does::Reads(key),
            Key::Enter => Does::Send(Ask {
                what: "prompt".to_owned(),
                method: "POST",
                target: "/v1/x".to_owned(),
                body: Vec::new(),
            }),
            Key::Ctrl('c') => Does::Quit,
            Key::Char(letter) => {
                self.typed.push(letter);
                Does::Redraw
            }
            _ => Does::Say("no".to_owned()),
        }
    }

    /// Two keys of one moment are a paste.
    fn is_pasted(&mut self, _: Key, read: Timestamp) -> bool {
        self.asked.replace(read) == Some(read)
    }

    fn on_paste(&mut self, text: &str) -> Does {
        self.typed.push_str(text);
        Does::Redraw
    }
}

fn with_field(came: Came) -> Conversation {
    let mut view = Conversation::new(whose(), "reviewer of ep-7", Zone::utc())
        .with_field(Some(Box::new(Noted::default())));
    assert!(view.take(came));
    drawn(&view);
    view
}

fn now() -> Timestamp {
    "2026-12-06T10:00:00.000Z".parse().expect("a time")
}

#[test]
fn a_field_stands_under_the_text_and_takes_half_of_the_rows_at_most() {
    let view = with_field(end(lines(1, 20), None));
    let rows = text(&view);
    // Twelve rows stand between the borders.
    assert_eq!(rows[6], "[] 72");
    assert_eq!(rows[11], "row 4");
    assert!(
        rows[5].contains("word 20"),
        "the end is in sight: {rows:#?}"
    );
    let small = drawn_in(&view, (76, 6));
    assert!(small[2].contains("word 20"), "{small:#?}");
    assert!(small[3].contains("[] 72"), "{small:#?}");
}

#[test]
fn while_the_person_types_every_key_is_the_fields_and_none_a_command_of_the_view() {
    let mut view = with_field(end(lines(1, 20), None));
    // Reading, the keys of the view go first, and the field hears of the rest.
    assert!(matches!(
        view.press(Key::Char('k'), now()),
        Pressed::Turn(Turn::Redraw)
    ));
    assert!(text(&view).iter().any(|row| row.starts_with("> ")));
    assert!(matches!(
        view.press(Key::Char('w'), now()),
        Pressed::Turn(Turn::Redraw)
    ));
    for letter in "quxjk?".chars() {
        let pressed = view.press(Key::Char(letter), now());
        assert!(matches!(pressed, Pressed::Turn(Turn::Redraw)), "{letter}");
    }
    assert!(matches!(view.press(Key::Esc, now()), Pressed::Say(_)));
    let rows = text(&view);
    assert!(rows.contains(&"[quxjk?] 72".to_owned()), "{rows:#?}");
    assert!(!rows.iter().any(|row| row.starts_with("> ")), "{rows:#?}");
    // It hands back what moves the conversation, asks for its call, and leaves.
    let before = text(&view)[0].clone();
    view.press(Key::PageUp, now());
    assert_ne!(text(&view)[0], before);
    assert!(matches!(view.press(Key::Enter, now()), Pressed::Send(ask) if ask.what == "prompt"));
    assert!(matches!(
        view.press(Key::Ctrl('c'), now()),
        Pressed::Turn(Turn::Quit)
    ));
}

#[test]
fn a_paste_is_the_fields_and_a_view_without_one_passes_it_over() {
    let mut view = with_field(end(lines(1, 2), None));
    assert!(matches!(view.paste("q"), Pressed::Turn(Turn::Redraw)));
    assert!(text(&view).contains(&"[q] 72".to_owned()));
    let mut bare = opened(end(lines(1, 2), None));
    assert!(matches!(bare.paste("q"), Pressed::Turn(Turn::Nothing)));
    assert!(matches!(
        bare.press(Key::Char('q'), now()),
        Pressed::Turn(Turn::Quit)
    ));
}

#[test]
fn a_key_that_the_field_knows_for_one_of_a_paste_is_no_command_of_the_view() {
    let mut view = with_field(end(lines(1, 20), None));
    view.press(Key::Char('j'), now());
    let before = text(&view);
    for key in [Key::Char('x'), Key::Char('q'), Key::Char('k'), Key::Esc] {
        let pressed = view.press(key, now());
        assert!(matches!(pressed, Pressed::Turn(Turn::Redraw)), "{key:?}");
    }
    assert_eq!(text(&view), before);
    // Ctrl+C leaves whatever it came with, and a key of another moment is a command.
    let leaves = view.press(Key::Ctrl('c'), now());
    assert!(matches!(leaves, Pressed::Turn(Turn::Quit)));
    let later = "2026-12-06T10:00:01.000Z".parse().expect("a time");
    let closes = view.press(Key::Char('x'), later);
    assert!(matches!(closes, Pressed::Turn(Turn::Close)));
}

/// A field of its own for what it was told, which the test reads.
struct Tells(std::sync::mpsc::Sender<String>);

impl Field for Tells {
    fn rows(&self, _: u16, _: u16) -> Vec<Vec<Piece>> {
        Vec::new()
    }

    fn typing(&self) -> bool {
        false
    }

    fn on_key(&mut self, _: Key, _: Timestamp) -> Does {
        Does::Nothing
    }

    fn items(&mut self, items: &[TranscriptItem], page: bool) -> bool {
        for item in items {
            let _ = self.0.send(format!("{} {page}", item.id.as_str()));
        }
        false
    }

    fn state(&mut self, state: &State) -> bool {
        let _ = self.0.send(format!("{:?}", state.by_hand));
        false
    }
}

#[test]
fn a_field_hears_of_the_items_of_a_page_of_those_that_come_and_of_the_state() {
    let (sender, told) = std::sync::mpsc::channel();
    let mut view = Conversation::new(whose(), "reviewer", Zone::utc())
        .with_field(Some(Box::new(Tells(sender))));
    view.take(end(lines(1, 2), None));
    view.take(more(lines(3, 3)));
    view.take(Came::State(State {
        session: None,
        tool: None,
        by_hand: Some(false),
    }));
    let told: Vec<String> = told.try_iter().collect();
    assert_eq!(told, ["1.0 true", "2.0 true", "3.0 false", "Some(false)"]);
    assert!(view.into_field().is_some(), "the field outlives its view");
}

/// A field that names no route is asked for none, and nothing that comes changes it.
#[test]
fn a_field_that_wants_to_read_nothing_names_no_route_and_does_not_change() {
    let mut view = with_field(end(lines(1, 2), None));
    let before = drawn(&view);
    let accepted = json!({"command": "019af463-8f9b-7004-8203-040506070809",
        "event": "019af463-8f9b-7004-8203-040506070809", "cursor": "m1.ab.9"});
    let field = view.field().expect("a field");
    field.recorded(
        "prompt",
        &serde_json::from_value(accepted).expect("an answer"),
    );
    assert_eq!(field.reads(), None);
    assert!(!field.read(Err(crate::load::Asked::NoDaemon)));
    assert_eq!(drawn(&view), before);
}
