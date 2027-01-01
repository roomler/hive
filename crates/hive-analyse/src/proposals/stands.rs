//! Whether a file stands as before a change or as after it, by the lines of the change alone
//! ([`ChangeStands`], where the rule is written).
//!
//! The hash of a file tells one version from another, and not whether a later one still holds the
//! change. The lines of the diff do, wherever they stand by now and whatever else was edited. Where
//! they do not say it for sure, neither is said, so that a session is counted on no side by a guess.

use std::io::ErrorKind;
use std::path::Path;

use hive_core::event::session::{ChangeStands, InstructionHeld, TextHash};

use super::accept::Refusal;
use super::diff::{Diff, Hunk, Sign};
use super::own;
use crate::optimizer::LONGEST;

/// What a checkout, or the folder of the person's own file, holds at the path of a change. A link is not
/// followed, and a file that is longer than an instruction file is not read: nobody can say of either.
pub fn held(folder: &Path, diff: &Diff) -> InstructionHeld {
    let is_long = |file: std::fs::Metadata| file.len() > LONGEST as u64;
    if !folder.is_dir() || folder.join(&diff.path).metadata().is_ok_and(is_long) {
        return InstructionHeld::Unread {};
    }
    match own::held(folder, &diff.path) {
        Ok((_, text)) => InstructionHeld::Text {
            hash: TextHash::of(&text),
            stands: stands(diff, &text),
        },
        // Each diff changes lines of a file that is there before it and after it.
        Err(Refusal::NotRead(ErrorKind::NotFound)) => InstructionHeld::Absent {
            stands: ChangeStands::Neither,
        },
        Err(_) => InstructionHeld::Unread {},
    }
}

/// How a text stands to a change.
pub fn stands(diff: &Diff, text: &str) -> ChangeStands {
    let lines: Vec<&str> = text.lines().collect();
    let mut hunks = diff.hunks.iter().map(|hunk| of_one(hunk, &lines));
    match hunks.next() {
        Some(first) if hunks.all(|one| one == first) => first,
        _ => ChangeStands::Neither,
    }
}

/// How a text stands to one hunk of a change.
///
/// Where a change takes lines out at an end of the file, or puts some there, the shorter side is the start or the end
/// of the longer one, so it is found wherever that is, and says nothing there. That is so at an end alone, and where
/// it is a part of the longer one just once: elsewhere the text holds the same lines again and again, and nobody can
/// say which of them are meant.
fn of_one(hunk: &Hunk, text: &[&str]) -> ChangeStands {
    let side = |without: Sign| -> Vec<&str> {
        let lines = hunk.lines.iter().filter(|(sign, _)| *sign != without);
        lines.map(|(_, line)| bare(line)).collect()
    };
    let (old, new) = (side(Sign::Comes), side(Sign::Goes));
    let stays = |one: &&(Sign, String)| one.0 == Sign::Stays;
    let above = hunk.lines.iter().take_while(stays).count();
    if above == hunk.lines.len() {
        return ChangeStands::Neither;
    }
    let below = hunk.lines.iter().rev().take_while(stays).count();
    for around in (0..=above.max(below)).rev() {
        let within = |side: &'_ [&'_ str]| {
            let (start, end) = (above.saturating_sub(around), below.saturating_sub(around));
            start..side.len() - end
        };
        let (old, new) = (&old[within(&old)], &new[within(&new)]);
        let says_something = |side: &[&str]| side.iter().any(|line| !line.trim().is_empty());
        if !says_something(old) || !says_something(new) {
            break;
        }
        let is_part = |side: &[&str], of: &[&str]| {
            let at_an_end = below == 0 && of.starts_with(side) || above == 0 && of.ends_with(side);
            side.len() < of.len() && at_an_end && finds(of, side).len() == 1
        };
        let (olds, news) = (finds(text, old), finds(text, new));
        let is_found = |finds: &[(usize, usize)], is_part: bool, of: &[(usize, usize)]| {
            let mut finds = finds.iter();
            finds.any(|one| !is_part || !of.iter().any(|of| of.0 <= one.0 && one.1 <= of.1))
        };
        let is_old = is_found(&olds, is_part(old, new), &news);
        match (is_old, is_found(&news, is_part(new, old), &olds)) {
            (true, false) => return ChangeStands::Before,
            (false, true) => return ChangeStands::After,
            (true, true) => return ChangeStands::Neither,
            (false, false) => {}
        }
    }
    ChangeStands::Neither
}

/// A line without its end.
fn bare(line: &str) -> &str {
    let line = line.strip_suffix('\n').unwrap_or(line);
    line.strip_suffix('\r').unwrap_or(line)
}

/// Where the lines of a side stand one behind the other: the first line and the one after the last.
fn finds(text: &[&str], side: &[&str]) -> Vec<(usize, usize)> {
    let all = text.windows(side.len()).enumerate();
    let there = all.filter(|(_, lines)| *lines == side);
    there.map(|(at, _)| (at, at + side.len())).collect()
}

#[cfg(test)]
mod tests {
    use hive_core::strategy::config;
    use hive_testkit::runner::home::Home;
    use proptest::prelude::*;

    use super::ChangeStands::{After, Before, Neither};
    use super::*;
    use crate::proposals::diff::Replaced;

    fn replaced<'a>(start: usize, end: usize, with: &'a str) -> Replaced<'a> {
        Replaced {
            start,
            end,
            with: with.split_inclusive('\n').collect(),
        }
    }

    /// The diff of a text with one change, and the text after it.
    fn changed(text: &str, start: usize, end: usize, with: &str) -> (Diff, String) {
        let diff = Diff::of("AGENTS.md", text, &[replaced(start, end, with)]);
        let after = diff.apply(text).expect("it applies to its own text");
        (diff, after)
    }

    /// What a folder holds at the path of a change, by how it stands there.
    #[test]
    fn what_a_folder_holds_is_said_or_that_nobody_can_say_it() {
        let home = Home::new("held").expect("a folder");
        let (diff, after) = changed(TEXT, 2, 3, "- Read `src/items.rs` before you sort.\n");
        let file = home.folder().join(&diff.path);
        let text = |text: &str, stands| InstructionHeld::Text {
            hash: TextHash::of(text),
            stands,
        };
        let there = || held(home.folder(), &diff);
        // No such file: it had neither text.
        let absent = InstructionHeld::Absent { stands: Neither };
        assert_eq!(there(), absent);
        for (body, stands) in [(TEXT, Before), (&*after, After), ("# Shop\n", Neither)] {
            std::fs::write(&file, body).expect("a file");
            assert_eq!(there(), text(body, stands));
        }
        // One of the length that is still read, and one byte more.
        let long = format!("{after}{}", "x".repeat(LONGEST - after.len()));
        std::fs::write(&file, &long).expect("a file");
        assert_eq!(there(), text(&long, After));
        std::fs::write(&file, format!("{long}x")).expect("a file");
        assert_eq!(there(), InstructionHeld::Unread {});
        std::fs::write(&file, [0xff, 0xfe]).expect("a file");
        assert_eq!(there(), InstructionHeld::Unread {}, "it is no text");
        std::fs::remove_file(&file).expect("the file goes");
        std::fs::create_dir(&file).expect("a folder");
        assert_eq!(there(), InstructionHeld::Unread {}, "it is no file");
        // A folder that is gone says nothing of its file.
        assert_eq!(
            held(&home.folder().join("gone"), &diff),
            InstructionHeld::Unread {}
        );
    }

    const TEXT: &str = "\
# Shop

- Read `src/list.rs` before you sort.
- Run the tests.
- Say what you ran.
- Ask before you push.

## Names

- Use the words of the shop.
";

    #[test]
    fn a_line_that_was_replaced_is_known_wherever_it_stands_and_whatever_stands_around_it() {
        let (diff, after) = changed(TEXT, 2, 3, "- Read `src/items.rs` before you sort.\n");
        assert_eq!(stands(&diff, TEXT), Before);
        assert_eq!(stands(&diff, &after), After);
        for ends in ["\r\n", "\n"] {
            assert_eq!(stands(&diff, &TEXT.replace('\n', ends)), Before);
            assert_eq!(stands(&diff, &after.replace('\n', ends)), After);
        }
        let edited = |text: &str| {
            let text = text.replace("# Shop\n", "# The shop\n\nIt sells.\n");
            text.replace("- Run the tests.\n", "- Run all tests.\n")
        };
        assert_eq!(stands(&diff, &edited(TEXT)), Before);
        assert_eq!(stands(&diff, &edited(&after)), After);
        // The diff may be of the file with the other ends of its lines.
        let ends = |text: &str| text.replace('\n', "\r\n");
        let line = "- Read `src/items.rs` before you sort.\r\n";
        let (of_ends, _) = changed(&ends(TEXT), 2, 3, line);
        assert_eq!(stands(&of_ends, TEXT), Before);
        assert_eq!(stands(&of_ends, &after), After);
        // Somebody rewrote the line, or wrote both.
        let other = TEXT.replace("src/list.rs", "src/all.rs");
        assert_eq!(stands(&diff, &other), Neither);
        assert_eq!(stands(&diff, &format!("{TEXT}{after}")), Neither);
        assert_eq!(stands(&diff, ""), Neither);
    }

    /// The other of two lines stays, so that the line is there says nothing.
    #[test]
    fn a_line_that_stood_twice_is_known_to_be_gone_by_those_around_it() {
        let text = TEXT.replace("- Say what", "- Run the tests.\n- Say what");
        let twice = text.replace(
            "- Use the words of the shop.\n",
            "- Use the words of the shop.\n- Run the tests.\n",
        );
        for (text, start) in [(&text, 4), (&twice, 4), (&twice, 11)] {
            let (diff, after) = changed(text, start, start + 1, "");
            assert_eq!(stands(&diff, text), Before, "{start}\n{text}");
            assert_eq!(stands(&diff, &after), After, "{start}\n{after}");
            // Lines that come behind it do not matter.
            let more = |text: &str| format!("{text}- Say it.\n");
            assert_eq!(stands(&diff, &more(text)), Before, "{start}");
            assert_eq!(stands(&diff, &more(&after)), After, "{start}");
        }
        // The lines around it were rewritten.
        let (diff, after) = changed(&twice, 11, 12, "");
        for text in [&twice, &after] {
            let text = text.replace("- Use the words of the shop.", "- Use its words.");
            assert_eq!(stands(&diff, &text), Neither, "{text}");
        }
    }

    #[test]
    fn a_change_at_an_end_of_a_file_is_known() {
        for (start, end, with) in [
            (0, 1, ""),
            (9, 10, ""),
            (0, 0, "Read this.\n"),
            (10, 10, "- End.\n"),
        ] {
            let (diff, after) = changed(TEXT, start, end, with);
            assert_eq!(stands(&diff, TEXT), Before, "{start} {end} {with}");
            assert_eq!(stands(&diff, &after), After, "{start} {end} {with}");
        }
        // One more of the same line: what a diff shows of the longer text is in the shorter one as well.
        let same = "- Buy.\n".repeat(5);
        let (diff, after) = changed(&same, 5, 5, "- Buy.\n");
        assert_eq!(stands(&diff, &same), Neither);
        assert_eq!(stands(&diff, &after), Neither);
        // Beside the line that went stands an empty one, which is everywhere.
        let (diff, _) = changed(TEXT, 0, 1, "");
        assert_eq!(stands(&diff, "# Shop\n- Sell.\n\n- Buy.\n"), Neither);
    }

    #[test]
    fn a_part_of_a_change_is_neither() {
        let text: String = (1..=30).map(|line| format!("- Rule {line}.\n")).collect();
        let changes = [
            replaced(4, 5, "- Rule five.\n"),
            replaced(20, 21, "- Rule 21, again.\n"),
        ];
        let diff = Diff::of("AGENTS.md", &text, &changes);
        let after = diff.apply(&text).expect("it applies");
        assert_eq!(
            (stands(&diff, &text), stands(&diff, &after)),
            (Before, After)
        );
        let half = after.replace("- Rule five.", "- Rule 5.");
        assert_eq!(stands(&diff, &half), Neither);
        assert_eq!(
            stands(
                &Diff {
                    hunks: Vec::new(),
                    ..diff
                },
                &text
            ),
            Neither
        );
    }

    proptest! {
        #![proptest_config(config())]

        /// Neither text is ever taken for the other, though their lines are few and stand many times, and
        /// a diff that is turned round says the opposite.
        #[test]
        fn a_text_is_never_taken_for_the_other_one(
            text in proptest::collection::vec("[ab]?\n", 0..12),
            (start, long) in (0usize..12, 0usize..3),
            with in proptest::collection::vec("[abc]?\n", 0..3),
        ) {
            let lines = text.len();
            let (text, with) = (text.concat(), with.concat());
            let start = start.min(lines);
            let (diff, after) = changed(&text, start, (start + long).min(lines), &with);
            let (was, is) = (stands(&diff, &text), stands(&diff, &after));
            prop_assert_ne!(was, After);
            prop_assert_ne!(is, Before);
            let turned = diff.reversed();
            let opposite = |one| match one {
                Before => After,
                After => Before,
                Neither => Neither,
            };
            prop_assert_eq!(stands(&turned, &text), opposite(was));
            prop_assert_eq!(stands(&turned, &after), opposite(is));
        }
    }
}
