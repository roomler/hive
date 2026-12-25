//! The panel of the standing rules: when it takes a yes, what it sends, and what it does as the rules
//! change under it.

use serde_json::json;

use hive_api::contract::query::ProjectSet;
use hive_core::time::{Duration, Timestamp};

use super::super::tests::{answer, with};
use super::*;
use crate::cockpit::{Cockpit, Effect, Input, Reading, SETTLE_MS, Undone};
use crate::draw::layout::most_width_of;
use crate::draw::{Screen as _, TextScreen};
use crate::load::{self, Stale};
use crate::page::sample::{AT, Table};

/// The width at which the tests read the panel.
const WIDTH: u16 = 76;

/// The body of the answer of the route that holds `item`.
fn body(item: &Value) -> Result<Vec<u8>, Asked> {
    Ok(
        json!({"at": "2026-12-23T12:00:00.000Z", "cursor": "m1.ab.9", "item": item})
            .to_string()
            .into_bytes(),
    )
}

/// Another state of the rules than [`answer`].
fn other() -> Value {
    with(|item| item["rules"][0]["says"]["does"]["patterns"] = json!(["cargo publish*"]))
}

/// The panel over `item`.
fn over(item: &Value) -> Rules {
    let mut panel = Rules::new();
    assert_eq!(panel.reads().as_deref(), Some(DECLARED));
    assert_eq!(panel.reads(), None, "it is read once");
    assert!(panel.read(body(item)));
    panel
}

/// Draws a frame of `rows` rows at `width`, and gives its lines and whether the keys rest after it.
fn frame(panel: &Rules, width: u16, rows: usize) -> (Vec<String>, bool) {
    let mut lines = panel.lines(width);
    lines.truncate(rows);
    let shown = lines.len();
    let sight = Sight { width, rows, shown };
    (lines, panel.drawn(sight))
}

/// Reads the panel to its end, a page at a time, and gives how many frames that took.
fn reads(panel: &mut Rules, width: u16, rows: usize) -> usize {
    for frames in 1..500 {
        frame(panel, width, rows);
        if panel.whole() {
            return frames;
        }
        panel.on_key(Key::Space);
    }
    panic!("the panel has no end")
}

/// What a yes sends.
fn yes(panel: &mut Rules) -> Option<Ask> {
    assert!(matches!(panel.on_key(Key::Char('y')), PanelStep::Settle));
    match panel.on_key(Key::Enter) {
        PanelStep::Send(ask) => Some(ask),
        _ => None,
    }
}

/// What the panel says at the width at which the tests read it, its rows joined to one line.
fn text(panel: &Rules) -> String {
    panel.lines(WIDTH).join(" ")
}

/// Whether the question stands.
fn asks(panel: &Rules) -> bool {
    text(panel).starts_with(QUESTION)
}

#[test]
fn a_yes_waits_until_every_row_was_in_sight_and_sends_the_hash_of_what_was_read() {
    for (width, rows) in [(WIDTH, 12), (WIDTH, 30)] {
        let mut panel = over(&answer());
        for key in [Key::Char('y'), Key::Enter, Key::End, Key::Char('y')] {
            assert!(matches!(panel.on_key(key), PanelStep::Stay));
            assert!(!asks(&panel), "{key:?} at the start");
            frame(&panel, width, rows);
        }
        // The end was in sight, and what stands before it flew past.
        panel.on_key(Key::Home);
        assert!(reads(&mut panel, width, rows) > 1);
        let sent = yes(&mut panel).expect("it sends");
        assert_eq!((sent.method, sent.target.as_str()), ("POST", CONFIRM));
        let shown = super::super::shown(&answer())
            .expect("it reads")
            .command
            .expect("a yes");
        assert_eq!(
            serde_json::from_slice::<Value>(&sent.body).expect("JSON"),
            serde_json::to_value(shown).expect("JSON")
        );
        assert!(!panel.moves(), "what is under way stands whole");
    }
}

/// The person reads how far a rule answers below a folder with the list of the folders, before the panel takes
/// a yes: the rows of the sentence rest on the screen as every other row does.
#[test]
fn the_reach_of_a_rule_below_a_folder_is_read_before_the_question() {
    const BELOW: &str = "Where a rule answers in a listed folder, it covers everything below it, but not a folder that is listed with another project. It covers a project down there that Hive has not read yet as well: once the project file there goes, the rule answers in it. Hive reads a project when a session first starts in it.";
    let mut panel = over(&answer());
    let said = text(&panel);
    let at = said.find(BELOW).expect("the sentence");
    assert!(said.find("THE PROJECTS").expect("the list") < at);
    assert!(at < said.find("Its folder:").expect("a folder"));
    assert!(at < said.find("WHAT A YES DOES").expect("the last lines"));
    let (mut seen, mut whole) = (String::new(), false);
    for _ in 0..200 {
        let (rows, _) = frame(&panel, WIDTH, 12);
        seen.push_str(&rows.join(" "));
        seen.push(' ');
        whole |= seen.contains("it covers everything below it");
        panel.on_key(Key::Char('y'));
        if asks(&panel) {
            break;
        }
        panel.on_key(Key::Space);
    }
    assert!(
        asks(&panel) && whole,
        "the question stands after it: {seen}"
    );
}

#[test]
fn another_width_is_read_anew() {
    let mut same = 0;
    for width in (50..WIDTH).chain([WIDTH + 1]) {
        let mut panel = over(&answer());
        reads(&mut panel, WIDTH, 12);
        // Also where the rows are as many as before: a text breaks at other places in them.
        same += usize::from(panel.rows(width).len() == panel.rows(WIDTH).len());
        frame(&panel, width, 12);
        panel.on_key(Key::Char('y'));
        assert!(
            !asks(&panel),
            "read at {WIDTH} columns and asked at {width}"
        );
    }
    assert!(same > 0, "no other width gives as many rows");
}

#[test]
fn any_key_but_enter_takes_the_question_back_also_one_that_came_too_soon() {
    for key in [Key::Char('y'), Key::Char('n'), Key::Space, Key::Other] {
        let mut panel = over(&answer());
        reads(&mut panel, WIDTH, 12);
        panel.on_key(Key::Char('y'));
        assert!(asks(&panel) && !panel.moves());
        assert!(matches!(panel.on_key(key), PanelStep::Settle), "{key:?}");
        assert!(!asks(&panel));

        panel.on_key(Key::Char('y'));
        assert!(!panel.passed(Key::Enter) && asks(&panel));
        assert!(panel.passed(key) && !asks(&panel), "{key:?} too soon");
        assert!(!matches!(panel.on_key(Key::Enter), PanelStep::Send(_)));
    }
}

#[test]
fn what_cannot_be_confirmed_is_read_and_takes_no_yes() {
    let mut item = answer();
    item["declared"] = json!(format!("sha256:{}", "1".repeat(64)));
    let mut panel = over(&item);
    reads(&mut panel, WIDTH, 12);
    panel.on_key(Key::Char('y'));
    assert!(!asks(&panel));
    assert!(text(&panel).starts_with(&super::super::Unsent::Hash.sentence()));
}

#[test]
fn rules_that_change_under_the_person_stand_until_they_open_the_new_ones() {
    let mut panel = over(&answer());
    reads(&mut panel, WIDTH, 12);
    panel.on_key(Key::Char('y'));
    let before = panel.rows(WIDTH);
    assert!(panel.read(body(&other())), "the question went");
    assert!(!asks(&panel));
    assert_eq!(panel.rows(WIDTH), before);
    assert!(text(&panel).starts_with(CHANGED));
    panel.on_key(Key::Char('y'));
    assert!(!asks(&panel));
    assert!(matches!(panel.on_key(Key::Char('r')), PanelStep::Settle));
    assert_ne!(panel.rows(WIDTH), before);
    panel.on_key(Key::Char('y'));
    assert!(!asks(&panel), "the new ones are read first");
    reads(&mut panel, WIDTH, 12);
    assert!(yes(&mut panel).is_some());

    // The same answer again changes nothing, and nor does a look that fails.
    let mut panel = over(&answer());
    reads(&mut panel, WIDTH, 12);
    panel.on_key(Key::Char('y'));
    assert!(!panel.read(body(&answer())) && !panel.read(Err(Asked::NoDaemon)));
    assert!(matches!(panel.on_key(Key::Enter), PanelStep::Send(_)));
}

/// The hash of the rules is the same where a folder falls to another project than was read. The yes names the folders as
/// they were read, and is taken back where they change under it.
#[test]
fn a_change_of_where_a_folder_falls_takes_the_question_back() {
    let mut item = taken_out();
    let from = json!({"project": "019af463-8f9b-700a-8203-04050607080a", "path": "gone"});
    let to = json!({"project": item["projects"][1]["says"]["project"], "path": "clients/acme"});
    item["falls"] = json!([{"folder": "/srv/gone", "from": from, "to": null}]);
    let mut later = item.clone();
    later["falls"][0]["to"] = to;
    let sends = |item: &Value| {
        super::super::shown(item)
            .expect("an answer")
            .command
            .expect("a command")
    };
    let (read, now) = (sends(&item), sends(&later));
    assert_eq!(read.rules, now.rules);
    assert!(
        read.falls.is_some() && read.falls != now.falls,
        "it says what was read"
    );
    let mut panel = over(&item);
    reads(&mut panel, WIDTH, 40);
    panel.on_key(Key::Char('y'));
    assert!(asks(&panel));
    assert!(panel.read(body(&later)), "the question went");
    assert!(!asks(&panel) && !panel.takes());
    assert!(text(&panel).starts_with(CHANGED));
}

/// What the person sends is the same where a file from elsewhere claims a project no more, and what they read is not.
#[test]
fn a_claim_that_goes_takes_the_question_back() {
    let mut claimed = answer();
    claimed["projects"][0]["claimed_by"] = json!("/srv/work/elsewhere/.hive/project.toml");
    let mut panel = over(&claimed);
    reads(&mut panel, WIDTH, 40);
    panel.on_key(Key::Char('y'));
    assert!(asks(&panel));
    assert!(panel.read(body(&answer())), "the question went");
    assert!(!asks(&panel) && !panel.takes());
}

#[test]
fn a_conflict_opens_the_rules_as_they_stand_now_and_sends_nothing() {
    let mut panel = over(&answer());
    reads(&mut panel, WIDTH, 12);
    yes(&mut panel).expect("it sends");
    // What came while the yes was under way is no longer what stands.
    panel.read(body(&other()));
    panel.conflicts("No.");
    assert!(panel.newer.is_none());
    assert_eq!(panel.reads().as_deref(), Some(DECLARED));
    let now = format!("{CONFLICT} {NOW}");
    // No rules are said to be those of now before they were read, nor where they could not be.
    assert!(text(&panel).starts_with(CONFLICT) && !text(&panel).contains(NOW));
    panel.read(Err(Asked::NoDaemon));
    assert!(text(&panel).starts_with(CONFLICT) && !text(&panel).contains(NOW));
    panel.read(body(&other()));
    let said = text(&panel);
    assert!(
        said.starts_with(&now) && said.contains("| cargo publish*"),
        "{said}"
    );
    panel.on_key(Key::Char('y'));
    assert!(!asks(&panel));
    // They changed once more.
    panel.read(body(&answer()));
    let said = text(&panel);
    assert!(said.contains(CHANGED) && !said.contains(NOW), "{said}");
}

/// The daemon refuses a sender that is a session and rules that nobody can confirm by now with one code.
#[test]
fn a_refusal_says_which_of_the_two_it_is_by_the_rules_as_they_stand_now() {
    let why = "The processes of a session confirm nothing";
    let mut unread = answer();
    unread["refused"] = json!({"kind": "unread", "files": ["/srv/hive/inbox.toml"]});
    unread["declared"] = Value::Null;
    let own = format!("Nothing was confirmed. {why}.");
    for (status, now, says) in [
        (422, body(&answer()), format!("{own} {PERSON}")),
        (422, body(&unread), NO_MORE.to_owned()),
        // They were not read, so neither is said.
        (422, Err(Asked::NoDaemon), own.clone()),
        // Another refusal is no matter of who sends.
        (404, body(&answer()), own.clone()),
    ] {
        let mut panel = over(&answer());
        reads(&mut panel, WIDTH, 12);
        yes(&mut panel).expect("it sends");
        assert!(panel.refused(status, why), "it stays");
        assert_eq!(panel.reads().as_deref(), Some(DECLARED));
        assert!(text(&panel).starts_with(&own));
        panel.read(now);
        let said = text(&panel);
        assert!(said.starts_with(&says), "{says}: {said}");
        assert_eq!(said.contains(PERSON), says.contains(PERSON), "{said}");
        panel.on_key(Key::Char('y'));
        assert!(!asks(&panel), "nothing of it was read yet");
    }
}

/// A person who left a yes that is under way, and gave another one, reads of each what became of it.
#[test]
fn the_end_of_a_yes_that_was_left_is_not_taken_for_that_of_the_next() {
    let mut drives = Drives::new();
    let sent = [(); 2].map(|()| {
        let number = reading(&drives.key(Key::Char('r'))).expect("it reads");
        drives.on(|_| Input::Read(number, body(&answer())));
        drives.reads();
        drives.key(Key::Char('y'));
        let effects = drives.key(Key::Enter);
        let mut asks = effects.into_iter().filter_map(|effect| match effect {
            Effect::Ask(ask) => Some(ask.what),
            _ => None,
        });
        let what = asks.next().expect("it is sent");
        if what == WHAT {
            drives.key(Key::Esc);
        }
        what
    });
    let conflict = Err(Undone::Conflict("It changed.".to_owned()));
    let [first, second] = sent;
    drives.on(|_| Input::Answered {
        what: first,
        answer: conflict,
    });
    let stands = drives.screen.last();
    assert!(
        stands.contains("The confirmation is on its way."),
        "{stands}"
    );
    drives.on(|_| Input::Answered {
        what: second,
        answer: Ok(()),
    });
    assert!(
        !drives
            .screen
            .last()
            .contains("the standing rules that your files")
    );
    // What the person has to see to stands first, and a key goes on to the other.
    drives.key(Key::Char('v'));
    let stands = drives.screen.last();
    assert!(
        stands.contains("The standing rules are confirmed."),
        "{stands}"
    );
}

#[test]
fn a_daemon_without_the_route_is_said_to_be_one() {
    for (status, says) in [
        (501, NOT_YET),
        (404, NOT_YET),
        (500, "The rules were not read"),
    ] {
        let mut panel = Rules::new();
        let title = "No".to_owned();
        panel.read(Err(Asked::Refused { status, title }));
        assert!(text(&panel).starts_with(says), "{status}");
    }
    let mut panel = Rules::new();
    panel.read(Ok(b"no answer".to_vec()));
    assert!(text(&panel).starts_with("The answer of the daemon does not read."));
}

/// The rows of the first rule with these patterns, and the texts that its rows give back.
fn patterns(given: &[&str], width: u16) -> (Vec<String>, Vec<String>) {
    let item = with(|item| item["rules"][0]["says"]["does"]["patterns"] = json!(given));
    let rows = over(&item).rows(width);
    assert!(rows.iter().all(|row| most_width_of(row) <= width));
    let mut texts: Vec<String> = Vec::new();
    for row in &rows {
        if let Some(text) = row.strip_prefix(BAR) {
            texts.push(text.to_owned());
        } else if let Some(more) = row.strip_prefix(ON) {
            texts.last_mut().expect("a row before it").push_str(more);
        }
    }
    (rows, texts)
}

/// At each width the first text fills its row whole, so that the second could be the rest of it.
#[test]
fn a_long_text_of_a_file_is_told_from_two_that_stand_under_each_other() {
    for width in [40, 41, 77].into_iter().chain(80..=200) {
        let room = usize::from(width) - 2;
        let full = "x".repeat(room);
        let full = full.as_str();
        let words = "cargo publish --registry invented ".repeat(12);
        for (first, second) in [
            (full, "*"),
            (words[..=room].trim_end(), "make *"),
            (full, ": *"),
            (full, "| *"),
        ] {
            let (two, texts) = patterns(&[first, second], width);
            let at = texts.iter().position(|text| text == first);
            assert_eq!(texts[at.expect("the first pattern") + 1], second);
            let whole = format!("{first}{second}");
            let (one, texts) = patterns(&[&whole], width);
            assert!(texts.contains(&whole), "{width}: {whole}");
            assert_ne!(one, two, "{width}: {whole}");
        }
    }
}

/// The keys of a keyboard that repeats one that is held down come some 30 ms apart.
#[test]
fn a_key_that_is_held_down_reads_nothing_to_its_end() {
    for key in [Key::Space, Key::Char('j'), Key::PageDown] {
        let mut drives = Drives::new();
        let number = reading(&drives.key(Key::Char('r'))).expect("it reads");
        drives.on(|_| Input::Read(number, body(&answer())));
        let first = drives.screen.last().to_owned();
        drives.key(key);
        assert_ne!(drives.screen.last(), first, "one press goes on");
        for _ in 0..400 {
            drives.after(30, |now| Input::Key(key, now));
        }
        let stands = drives.screen.last().to_owned();
        assert!(!stands.contains("y  confirm them all"), "{key:?}: {stands}");
        drives.key(Key::Char('y'));
        assert!(!drives.screen.last().contains("enter  confirm them"));
        drives.key(key);
        assert_ne!(drives.screen.last(), stands, "after a rest it goes on");
    }
}

/// How many rows were in sight.
fn met(panel: &Rules) -> usize {
    let read = panel.read.borrow();
    read.seen.iter().filter(|row| **row != Row::Unseen).count()
}

/// A row that the frame had no room for, or that the count of those left out covers, was not in sight.
#[test]
fn the_rows_that_a_frame_showed_count_and_no_other() {
    let panel = over(&answer());
    let head = panel.head(WIDTH).len();
    let count = panel.lines(WIDTH).len();
    panel.drawn(Sight {
        width: WIDTH,
        rows: 12,
        shown: 9,
    });
    assert_eq!(met(&panel), 9 - head);
    assert!(count > 12);
}

#[test]
fn a_yes_waits_for_the_last_row_too() {
    let mut panel = over(&answer());
    let count = panel.rows(WIDTH).len();
    for steps in 0.. {
        frame(&panel, WIDTH, 12);
        if met(&panel) == count {
            break;
        }
        assert!(steps < count, "the rows have an end");
        assert!(!panel.whole());
        assert!(matches!(panel.on_key(Key::Char('y')), PanelStep::Stay));
        panel.on_key(Key::Char('j'));
    }
    assert!(matches!(panel.on_key(Key::Char('y')), PanelStep::Settle));

    // One frame that has room for all but the last row, and rests.
    let mut panel = over(&answer());
    let room = panel.head(WIDTH).len() + count - 1;
    assert!(frame(&panel, WIDTH, room).1);
    assert_eq!(met(&panel), count - 1);
    assert!(matches!(panel.on_key(Key::Char('y')), PanelStep::Stay));
}

/// The room is known from the frame that said that the rules are being read.
#[test]
fn a_list_that_fits_on_one_frame_names_the_key_that_asks_at_its_first() {
    let mut panel = Rules::new();
    assert!(panel.reads().is_some());
    frame(&panel, WIDTH, 500);
    assert!(panel.read(body(&answer())));
    let (lines, rests) = frame(&panel, WIDTH, 500);
    assert!(rests);
    assert_eq!(lines[0], "y  confirm them all    esc  leave");
    assert!(matches!(panel.on_key(Key::Char('y')), PanelStep::Settle));
}

/// The rules, where a project went that was confirmed with two folders.
fn taken_out() -> Value {
    let mut fell = answer();
    let mut was = fell["projects"][0]["says"].clone();
    was["project"] = json!("019af463-8f9b-700a-8203-04050607080a");
    was["path"] = json!("gone");
    was["parent"] = Value::Null;
    was["others"] = json!([]);
    was["folders"] = (["/srv/gone", "/srv/till"].iter())
        .map(|at| json!({"node": null, "folder": at, "stands": true, "repository": null}))
        .collect();
    fell["gone_projects"] = json!([{"was": was, "claimed_by": null, "not_loaded": null}]);
    fell
}

const COUNT: &str = "By a yes what you confirmed of 2 folders ends, as you read. In at least one of them a rule may then answer for you what was kept from it until now.";

/// The person reads of each folder which project it leaves and whose rules answer in it then, before the panel
/// takes a yes.
#[test]
fn where_each_folder_goes_is_read_before_the_question() {
    let mut item = taken_out();
    let from = json!({"project": "019af463-8f9b-700a-8203-04050607080a", "path": "gone"});
    let to = json!({"project": item["projects"][1]["says"]["project"], "path": "clients/acme"});
    item["falls"] = json!([
        {"folder": "/srv/gone", "from": from, "to": to},
        {"folder": "/srv/till", "from": from, "to": null},
    ]);
    let mut panel = over(&item);
    assert!(matches!(panel.on_key(Key::Char('y')), PanelStep::Stay));
    // Every row of it rested on the screen before the panel takes the key.
    reads(&mut panel, WIDTH, 12);
    let whole = panel.rows(WIDTH).join(" ");
    for said in [
        "It GIVES these folders to another project, whose rules answer in them from then on, also in one that is gone now once it is made again: | /srv/gone They were confirmed with this project, which they leave: | gone The rules of this project answer in them from then on: | clients/acme",
        "It takes these folders out of what was confirmed, and as things stand now no rule answers in them after that: | /srv/till They were confirmed with this project, which they leave: | gone",
    ] {
        assert!(whole.contains(said), "{said}\nis not in\n{whole}");
    }
    assert!(matches!(panel.on_key(Key::Char('y')), PanelStep::Settle));
    assert!(text(&panel).contains(COUNT));
}

/// A terminal that does not show the whole question, the count with it, takes no yes.
#[test]
fn the_count_stands_on_the_screen_on_which_the_question_takes_a_yes() {
    let mut met = [0; 2];
    for height in 5..=24 {
        let mut drives = Drives::new();
        let first = reading(&drives.key(Key::Char('r'))).expect("it reads");
        drives.on(|_| Input::Read(first, body(&taken_out())));
        drives.reads();
        drives.key(Key::Char('y'));
        drives.screen = TextScreen::new(80, height);
        let shown = drives.cockpit.shown(crate::EXTENSIONS);
        let drawn = drives.screen.draw(&shown).expect("a frame");
        drives.cockpit.drawn(drives.now, drawn);
        let screen = drives.screen.last().to_owned();
        // What stands between the borders of the panel, and nothing of the page behind it.
        let inside = (screen.lines())
            .flat_map(|line| {
                let row: String = line.chars().skip(3).take(74).collect();
                row.split_whitespace()
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
            .join(" ");
        let whole = inside.contains(QUESTION) && inside.contains(COUNT);
        let effects = drives.key(Key::Enter);
        let sends = effects
            .iter()
            .any(|effect| matches!(effect, Effect::Ask(_)));
        assert!(whole || !sends, "{height} rows:\n{screen}");
        met[usize::from(sends)] += 1;
    }
    assert!(met.iter().all(|times| *times > 0), "{met:?}");
}

/// The question counts the folders that a yes takes out of what was confirmed, and says nothing of none.
#[test]
fn the_question_counts_the_folders_that_a_yes_takes_out() {
    for (item, counts) in [(taken_out(), true), (answer(), false)] {
        let mut panel = over(&item);
        reads(&mut panel, WIDTH, 12);
        assert!(matches!(panel.on_key(Key::Char('y')), PanelStep::Settle));
        let says = text(&panel).replace('\n', " ");
        assert!(
            says.starts_with("Confirm the standing rules as a whole"),
            "{says}"
        );
        assert_eq!(says.contains(COUNT), counts, "{says}");
    }
}

/// A row that came and left before the keys rested was not read, whichever way it left.
#[test]
fn a_row_that_leaves_before_it_rested_is_unread() {
    for away in [Key::Home, Key::End] {
        let mut panel = over(&answer());
        frame(&panel, WIDTH, 12);
        // One step brings one row, and the keys do not rest for it.
        panel.on_key(Key::Char('j'));
        assert!(!frame(&panel, WIDTH, 12).1);
        let count = |panel: &Rules| {
            let read = panel.read.borrow();
            read.seen.iter().filter(|row| **row == Row::Shown).count()
        };
        assert_eq!(count(&panel), 1);
        let new = (panel.read.borrow().seen.iter())
            .position(|row| *row == Row::Shown)
            .expect("the row");
        panel.on_key(away);
        frame(&panel, WIDTH, 12);
        assert_eq!(panel.read.borrow().seen[new], Row::Unseen, "{away:?}");
    }
}

#[test]
fn the_last_page_is_full_and_ends_with_the_last_row() {
    let mut panel = over(&answer());
    frame(&panel, WIDTH, 12);
    panel.on_key(Key::End);
    let lines = panel.lines(WIDTH);
    assert_eq!(lines.len(), 12);
    assert_eq!(lines.last(), panel.rows(WIDTH).last());
}

#[test]
fn another_width_takes_the_question_back() {
    let mut panel = over(&answer());
    reads(&mut panel, WIDTH, 12);
    panel.on_key(Key::Char('y'));
    frame(&panel, WIDTH + 20, 12);
    assert!(panel.moves() && !panel.asks.get());
    assert!(!matches!(panel.on_key(Key::Enter), PanelStep::Send(_)));
}

/// The rules are read again as the page changes, but not over an answer that is under way, which would then
/// be dropped, nor while a yes is.
#[test]
fn the_rules_are_read_again_with_the_page_and_one_answer_at_a_time() {
    let mut drives = Drives::new();
    let mut minutes = 0;
    let mut again = |drives: &mut Drives| {
        // Each page is of another minute, since one that is as it was is no change.
        minutes += 1;
        let mut page = loaded();
        let later = Duration::from_millis(minutes * 60_000).expect("a span");
        page.at = page.at.checked_add(later).expect("a time");
        reading(&drives.on(|_| Input::Loaded(Box::new(Ok(page)))))
    };
    let first = reading(&drives.key(Key::Char('r'))).expect("it reads");
    assert_eq!(again(&mut drives), None, "the first is under way");
    let once_more = reading(&drives.on(|_| Input::Read(first, body(&answer()))));
    assert!(drives.screen.last().contains("THE RULES"));
    let once_more = once_more.expect("the page changed under it");
    drives.on(|_| Input::Read(once_more, body(&answer())));
    let next = again(&mut drives).expect("the page changed");
    drives.on(|_| Input::Read(next, body(&answer())));
    drives.reads();
    drives.key(Key::Char('y'));
    drives.key(Key::Enter);
    assert_eq!(again(&mut drives), None, "the yes is under way");
}

/// A page that changes while an answer is under way does not drop it, and has the rules read once more after it.
#[test]
fn a_change_of_the_page_under_a_read_is_not_forgotten() {
    let mut drives = Drives::new();
    let first = reading(&drives.key(Key::Char('r'))).expect("it reads");
    let mut page = loaded();
    let later = Duration::from_millis(60_000).expect("a span");
    page.at = page.at.checked_add(later).expect("a time");
    assert_eq!(
        reading(&drives.on(|_| Input::Loaded(Box::new(Ok(page))))),
        None
    );
    let second = reading(&drives.on(|_| Input::Read(first, body(&answer()))));
    let second = second.expect("it reads once more");
    assert!(drives.screen.last().contains("THE RULES"));
    let third = reading(&drives.on(|_| Input::Read(second, body(&answer()))));
    assert_eq!(third, None, "and no more");
}

#[test]
fn the_keys_stand_apart_from_what_they_do() {
    let mut panel = over(&answer());
    assert!(
        panel
            .lines(WIDTH)
            .contains(&"j k  read on    esc  leave".to_owned())
    );
    reads(&mut panel, WIDTH, 12);
    assert_eq!(panel.lines(WIDTH)[0], "y  confirm them all    esc  leave");
    assert_eq!(hints(&["y  confirm", LEAVE], 12).len(), 2);
}

/// The answers of the sample.
fn loaded() -> load::Loaded {
    let mut table = Table::new();
    let (narrowing, stale) = (ProjectSet::default(), Stale::all());
    load::load(&mut table, &narrowing, &stale, None).expect("the sample loads")
}

/// A cockpit over the sample on a screen of 80 columns, with the time that it was given last.
struct Drives {
    cockpit: Cockpit,
    screen: TextScreen,
    now: Timestamp,
}

impl Drives {
    fn new() -> Self {
        let now: Timestamp = AT.parse().expect("a time");
        let (mut cockpit, _) = Cockpit::new(ProjectSet::default());
        cockpit.on(Input::Loaded(Box::new(Ok(loaded()))), now);
        let screen = TextScreen::new(80, 24);
        Self {
            cockpit,
            screen,
            now,
        }
    }

    /// What the cockpit does with `input`, once the keys have rested, and the frame after it.
    fn on(&mut self, input: impl FnOnce(Timestamp) -> Input) -> Vec<Effect> {
        self.after(SETTLE_MS, input)
    }

    /// The same, `millis` after what came before it.
    fn after(&mut self, millis: u64, input: impl FnOnce(Timestamp) -> Input) -> Vec<Effect> {
        let rest = Duration::from_millis(millis).expect("a span");
        self.now = self.now.checked_add(rest).expect("a time");
        let effects = self.cockpit.on(input(self.now), self.now);
        if effects.contains(&Effect::Draw) {
            let shown = self.cockpit.shown(crate::EXTENSIONS);
            let drawn = self.screen.draw(&shown).expect("a frame");
            self.cockpit.drawn(self.now, drawn);
        }
        effects
    }

    fn key(&mut self, key: Key) -> Vec<Effect> {
        self.on(|now| Input::Key(key, now))
    }

    /// Reads the rules a page at a time, to where the key that asks stands.
    fn reads(&mut self) {
        for _ in 0..500 {
            if self.screen.last().contains("y  confirm them all") {
                return;
            }
            self.key(Key::Space);
        }
        panic!("the rules have no end");
    }
}

/// The number of the read of the rules among `effects`.
fn reading(effects: &[Effect]) -> Option<Reading> {
    effects.iter().find_map(|effect| match effect {
        Effect::Read(number, target) if target == DECLARED => Some(*number),
        _ => None,
    })
}

#[test]
fn the_key_r_reads_the_rules_and_the_person_confirms_them_in_the_cockpit() {
    let mut drives = Drives::new();
    let number = reading(&drives.key(Key::Char('r'))).expect("no row is marked, and it reads");
    drives.on(|_| Input::Read(number, body(&answer())));
    crate::actions::tests::snapshot("rules.80.txt", drives.screen.last());

    let mut pages = 0;
    while !drives.screen.last().contains("y  confirm them all") {
        assert!(
            !drives
                .key(Key::Enter)
                .iter()
                .any(|one| matches!(one, Effect::Ask(_)))
        );
        drives.key(Key::Space);
        pages += 1;
        assert!(pages < 500, "the rules have an end");
        assert!(pages < 100, "{}", drives.screen.last());
    }
    drives.key(Key::Char('y'));
    assert!(drives.screen.last().contains("enter  confirm them"));
    let effects = drives.key(Key::Enter);
    let sent = effects.iter().find_map(|effect| match effect {
        Effect::Ask(ask) => Some(ask.clone()),
        _ => None,
    });
    let sent = sent.expect("it is sent");
    for (method, target, id) in [
        ("GET", DECLARED, "inbox.rules.declared"),
        (sent.method, sent.target.as_str(), "inbox.rules.confirm"),
    ] {
        let mut routes = hive_api::contract::routes::ROUTES.iter();
        let route = routes.find(|route| route.method.name() == method && route.path == target);
        assert_eq!(route.map(|route| route.id), Some(id));
    }

    let conflict = Err(Undone::Conflict("It changed.".to_owned()));
    let effects = drives.on(|_| Input::Answered {
        what: sent.what,
        answer: conflict,
    });
    let number = reading(&effects).expect("it reads them anew");
    drives.on(|_| Input::Read(number, body(&other())));
    assert!(drives.screen.last().contains("Nothing was confirmed"));
    drives.key(Key::Char('y'));
    let effects = drives.key(Key::Enter);
    assert!(!effects.iter().any(|one| matches!(one, Effect::Ask(_))));
}

/// Terminals do not agree on the width of a letter past ASCII, so the cockpit counts it as two columns, and
/// it takes no key for a panel with a row that may be cut.
#[test]
fn a_text_past_ascii_is_read_to_its_end_and_confirmed() {
    let texts = ["\u{436}", "\u{e9}", "\u{6f22}", "x\u{6f22}"]
        .map(|letters| [20, 36, 37, 40, 120].map(|many| letters.repeat(many)));
    let path = format!("/srv/caf\u{e9}/{}", "x".repeat(100));
    for text in texts.iter().flatten().chain([&path]) {
        for place in [
            "/rules/0/says/does/patterns/0",
            "/projects/2/says/folders/0/folder",
        ] {
            let item = with(|item| *item.pointer_mut(place).expect("a text") = json!(text));
            let mut drives = Drives::new();
            let number = reading(&drives.key(Key::Char('r'))).expect("it reads");
            drives.on(|_| Input::Read(number, body(&item)));
            let ends = (0..200).any(|_| {
                let ends = drives.screen.last().contains("y  confirm them all");
                if !ends {
                    drives.key(Key::Space);
                }
                ends
            });
            assert!(ends, "it has no end: {place}, {text}");
            drives.key(Key::Char('y'));
            let effects = drives.key(Key::Enter);
            let sent = effects.iter().any(|one| matches!(one, Effect::Ask(_)));
            assert!(sent, "it takes no yes: {place}, {text}");
        }
        let (_, whole) = patterns(&[text], WIDTH);
        assert!(whole.contains(text), "nothing is left out of {text}");
    }
}
