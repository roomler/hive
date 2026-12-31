//! The guard rails of the optimizer (`docs/concepts/optimizer.md`): what a change of an instruction
//! file has to pass, whoever made it.
//!
//! [`passed`] is the one door. It is asked with the text as it stands and the diff, when a change is
//! drafted, again when it is offered to the person, and once more when the person has accepted it
//! ([`passed_through`]). So a diff that was made elsewhere, or read again from the log, passes the same
//! rails, over the file that is changed and not over the one that a finder saw.
//!
//! - **Pinned text stays.** No line that the person pinned goes, none comes among them, and after the
//!   change the same lines are pinned as before it. A diff may show a pinned line
//!   beside a change, as one that stays.
//! - **No secret and no handle**, in a line that goes, that comes or that is shown beside them. The
//!   sanitizer puts the name of a secret where its value stood, and the file needs the value; and the log
//!   holds a diff as it passed the sanitizer, so one that was changed there would not apply.
//! - **One file and a few changes**, [`CHANGES_MOST`] with [`LINES_MOST`] lines at the most, so that
//!   an effect can be traced to its cause.
//! - **Instruction files only**, by their names. Memory is changed by its own block.

use std::fmt;

use hive_store::contract::Sanitizer;

use super::diff::{Diff, Sign, is_plain};
use crate::optimizer::text::Text;
use crate::optimizer::tracked::instructs;
use crate::optimizer::{Layer, LayerSort, Owner};

/// The most changes of one proposal: runs of lines that go or come.
pub const CHANGES_MOST: usize = 5;

/// The most lines that go and come in one proposal.
pub const LINES_MOST: usize = 40;

/// Why a change of a file is no proposal.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refused {
    /// The file is no instruction file.
    NoInstructions,
    /// The path of the file cannot stand in a diff.
    Path,
    /// It changes nothing.
    Nothing,
    /// It has more than [`CHANGES_MOST`] changes or [`LINES_MOST`] lines.
    TooMany,
    /// The changes are not ascending or touch each other, or they name lines that the file does not
    /// have or would join two lines.
    Lines,
    /// It touches what the person pinned.
    Pinned,
    /// It touches or shows what the sanitizer changed.
    Masked,
    /// It writes the name of a secret into the file, or takes one away.
    Handle,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoInstructions => "the file is no instruction file",
            Self::Path => "the path of the file is not plain",
            Self::Nothing => "the change changes nothing",
            Self::TooMany => "the change is too large for one proposal",
            Self::Lines => "the change does not fit the lines of the file",
            Self::Pinned => "the change touches what is pinned",
            Self::Masked => "the change touches what the sanitizer masked",
            Self::Handle => "the change touches a line with the name of a secret",
        })
    }
}

/// The text after a change that passes every rail.
pub fn passed(before: &Text, diff: &Diff) -> Result<String, Refused> {
    if !is_plain(&diff.path) {
        return Err(Refused::Path);
    }
    if !instructs(&diff.path) {
        return Err(Refused::NoInstructions);
    }
    let (mut changes, mut count) = (0, 0);
    for hunk in &diff.hunks {
        let stays = |sign: Sign| sign == Sign::Stays;
        let runs = hunk.lines.chunk_by(|one, two| stays(one.0) == stays(two.0));
        for run in runs.filter(|run| !stays(run[0].0)) {
            changes += 1;
            count += run.len();
        }
    }
    if changes > CHANGES_MOST || count > LINES_MOST {
        return Err(Refused::TooMany);
    }
    let after = diff.apply(before.whole()).map_err(|_| Refused::Lines)?;
    if after == before.whole() {
        return Err(Refused::Nothing);
    }
    let mut lines = diff.hunks.iter().flat_map(|hunk| &hunk.lines);
    let is_handle = |line: &str| line.to_ascii_lowercase().contains("vault:");
    if lines.any(|(sign, line)| *sign != Sign::Stays && is_handle(line)) {
        return Err(Refused::Handle);
    }
    // The pins as they have to stand afterwards.
    let was: Vec<bool> = before.lines().iter().map(|line| line.pinned).collect();
    let mut pins = Vec::with_capacity(was.len());
    let mut at = 0;
    for hunk in &diff.hunks {
        pins.extend_from_slice(&was[at..hunk.old]);
        at = hunk.old;
        for (sign, _) in &hunk.lines {
            match sign {
                Sign::Stays => pins.push(was[at]),
                Sign::Goes if was[at] => return Err(Refused::Pinned),
                Sign::Goes => {}
                Sign::Comes => pins.push(false),
            }
            at += usize::from(*sign != Sign::Comes);
        }
    }
    pins.extend_from_slice(&was[at..]);
    let is = Text::new(after);
    let same = is.lines().iter().map(|line| line.pinned).eq(pins);
    if !same {
        return Err(Refused::Pinned);
    }
    Ok(is.whole().to_owned())
}

/// The text after a change of a file as it stands, which passes every rail and shows no line that the
/// sanitizer would change, before or after.
pub fn passed_through(
    before: &str,
    diff: &Diff,
    sanitizer: &dyn Sanitizer,
) -> Result<String, Refused> {
    let after = passed(&Text::new(before.to_owned()), diff)?;
    for (text, other) in [(before, Sign::Comes), (&after, Sign::Goes)] {
        // Whose it is plays no part in what the sanitizer finds.
        let (owner, sort) = (Owner::Person, LayerSort::Instructions);
        let layer = Layer::read(owner, sort, &*diff.path, text.into(), sanitizer);
        let layer = layer.map_err(|_| Refused::Masked)?;
        for hunk in &diff.hunks {
            let start = if other == Sign::Comes {
                hunk.old
            } else {
                hunk.new
            };
            let shown = hunk.lines.iter().filter(|(sign, _)| *sign != other);
            if layer.masked(start..start + shown.count()) {
                return Err(Refused::Masked);
            }
        }
    }
    Ok(after)
}

#[cfg(test)]
mod tests {
    use hive_core::strategy::config;
    use hive_store::blobs::clean::Says;
    use hive_store::contract::Checked;
    use proptest::prelude::*;

    use super::super::diff::Replaced;
    use super::*;

    /// What a change of some lines gives, each by its first line, the line after the last, and what
    /// comes.
    fn change(text: &str, edits: &[(usize, usize, &str)]) -> Result<String, Refused> {
        let edits: Vec<Replaced<'_>> = edits
            .iter()
            .map(|(start, end, with)| Replaced {
                start: *start,
                end: *end,
                with: with.split_inclusive('\n').collect(),
            })
            .collect();
        let diff = Diff::of("AGENTS.md", text, &edits);
        let after = passed(&Text::new(text.to_owned()), &diff)?;
        assert_eq!(diff.reversed().apply(&after).as_deref(), Ok(text));
        Ok(after)
    }

    #[test]
    fn a_change_is_of_an_instruction_file_and_small() {
        let text: String = (0..60).map(|n| format!("- {n}\n")).collect();
        assert!(change(&text, &[(0, 40, "")]).is_ok());
        assert_eq!(change(&text, &[(0, 41, "")]), Err(Refused::TooMany));
        let six: Vec<_> = (0..6).map(|n| (n * 2, n * 2 + 1, "")).collect();
        assert!(change(&text, &six[..5]).is_ok());
        assert_eq!(change(&text, &six), Err(Refused::TooMany));
        assert_eq!(change(&text, &[]), Err(Refused::Nothing));

        let before = Text::new(text.clone());
        let mut diff = Diff::of(
            "web/AGENTS.md",
            &text,
            &[Replaced {
                start: 0,
                end: 1,
                with: Vec::new(),
            }],
        );
        assert!(passed(&before, &diff).is_ok());
        for (path, why) in [
            ("src/cart.rs", Refused::NoInstructions),
            (".git/AGENTS.md", Refused::Path),
            ("../AGENTS.md", Refused::Path),
            ("/AGENTS.md", Refused::Path),
            ("C:/AGENTS.md", Refused::Path),
            ("a\\AGENTS.md", Refused::Path),
            ("", Refused::Path),
        ] {
            diff.path = path.into();
            assert_eq!(passed(&before, &diff), Err(why), "{path}");
        }
        diff.path = "AGENTS.md".into();
        let other = Text::new("- 1\n".to_owned());
        assert_eq!(passed(&other, &diff), Err(Refused::Lines));
    }

    #[test]
    fn no_name_of_a_secret_comes_into_a_file() {
        let text = "- a\n- Use vault:shop/registry.\n- b\n";
        let with = [(0, 1, "- Log in with Vault:shop/registry.\n")];
        assert_eq!(change(text, &with), Err(Refused::Handle));
        assert_eq!(change(text, &[(1, 2, "")]), Err(Refused::Handle));
        assert!(change(text, &[(0, 1, "- c\n")]).is_ok(), "one that stays");
    }

    #[test]
    fn no_line_that_the_sanitizer_would_change_is_shown() {
        let masks = |body: &[u8]| {
            let text = String::from_utf8_lossy(body).replace("planted", "[..]");
            Checked::Rewritten(text.into_bytes())
        };
        let text = "a\nb\nc\nd\ne\nuse planted\n";
        let asked = |line: usize, with: &str| {
            let with = Replaced {
                start: line,
                end: line + 1,
                with: with.split_inclusive('\n').collect(),
            };
            let diff = Diff::of("AGENTS.md", text, &[with]);
            passed_through(text, &diff, &Says(masks))
        };
        assert!(asked(0, "new\n").is_ok());
        for (line, with) in [(5, ""), (2, "new\n"), (0, "a planted one\n")] {
            assert_eq!(asked(line, with), Err(Refused::Masked), "{line}");
        }
    }

    /// A change beside a pin that would have the pin hold less, or more, is one of the pin itself.
    #[test]
    fn a_change_beside_a_pin_leaves_it_as_it_is() {
        let text = "# A\na\n# B <!-- hive:pin -->\nb\n\n# C\nc\n";
        for edit in [
            (3, 4, ""),
            (3, 3, "between\n"),
            (5, 5, "at its end\n"),
            (5, 6, ""),
            (5, 6, "## C\n"),
            (2, 2, "```\n"),
            (7, 7, "<!-- hive:pin -->\n"),
            (0, 7, ""),
        ] {
            assert_eq!(change(text, &[edit]), Err(Refused::Pinned), "{edit:?}");
        }
        for edit in [(0, 2, ""), (1, 1, "new\n"), (6, 7, ""), (5, 6, "# D\n")] {
            assert!(change(text, &[edit]).is_ok(), "{edit:?}");
        }
        assert_eq!(
            change("a\n<!-- hive:pinned -->\nb\n", &[(3, 3, "c\n")]),
            Err(Refused::Pinned),
            "a file that is pinned whole"
        );
    }

    /// A file of blocks as people write them, and some that readers of Markdown take apart. Each
    /// line has a number of its own, and the word `Part` stands in the headings that are ones.
    fn file() -> impl Strategy<Value = Vec<String>> {
        proptest::collection::vec(0usize..16, 1..12).prop_map(|shapes| {
            let mut file = String::new();
            for (n, shape) in shapes.into_iter().enumerate() {
                file += &match shape {
                    0 | 1 => format!("# Part {n}\n\n"),
                    2..=4 => format!("## Part {n}\n\n"),
                    5 => format!("### Part {n}\n"),
                    6 => format!("- one {n}\n  two {n}\n\n  three {n}\n- four {n}\n\n"),
                    7 => format!("| one {n} |\n|---|\n| two {n} |\n\n"),
                    8 => format!("```sh\n# no heading {n}\nrun {n}\n```\n\n"),
                    9 => format!("text {n}\n\n    # no heading {n}\n\n"),
                    10 => format!("1. ```sh\n   run {n}\n   ```\n\n"),
                    11 => format!("````md\n```\n# no heading {n}\n````\n\n"),
                    12 => format!("<div>\n# no heading {n}\n</div>\n\n"),
                    13 => format!("Title {n}\n---\n\n"),
                    _ => format!("one {n}\ntwo {n}\n\n"),
                };
            }
            file.split_inclusive('\n').map(str::to_owned).collect()
        })
    }

    /// Marks that a person may write: the forms of the page, and what looks like one.
    const MARKS: [&str; 6] = [
        "<!-- hive:pin -->",
        "<!-- hive:pin -->",
        "<!---HIVE:PIN -->",
        "<!-- hive: pin -->",
        "<!-- hive:pin this -->",
        "<!-- hive:pin start -->",
    ];

    /// The text that a mark at a line has to hold, by a second reading: from the last line above it
    /// that is known for a heading to the next one of the same or a higher level.
    fn section(lines: &[String], mark: usize) -> String {
        let level = |line: &String| {
            let signs = line.bytes().take_while(|byte| *byte == b'#').count();
            (signs > 0 && line.contains("Part")).then_some(signs)
        };
        let start = (0..=mark).rev().find(|at| level(&lines[*at]).is_some());
        let own = start.and_then(|at| level(&lines[at])).unwrap_or(0);
        let start = start.unwrap_or(0);
        let end =
            (start + 1..lines.len()).find(|at| level(&lines[*at]).is_some_and(|it| it <= own));
        lines[start..end.unwrap_or(lines.len())].concat()
    }

    proptest! {
        #![proptest_config(config())]

        /// Whatever is asked for, and wherever a mark stands: no proposal changes or removes a byte of
        /// the section that holds it, and none changes a file whose mark is not one of the forms.
        #[test]
        fn a_pinned_section_is_in_no_proposal(
            mut lines in file(),
            place in any::<proptest::sample::Index>(),
            mark in 0..MARKS.len(),
            alone in any::<bool>(),
            wants in proptest::collection::vec(
                (0usize..12, 0usize..4, "(|new\n|\n|```\n|# new\n|---\n|<!--\n)"),
                1..4,
            ),
        ) {
            let at = place.index(lines.len());
            if alone {
                lines.insert(at, format!("{}\n", MARKS[mark]));
            } else {
                let line = lines[at].trim_end().to_owned();
                lines[at] = format!("{line} {}\n", MARKS[mark]);
            }
            let text = lines.concat();
            let mut from = 0;
            let mut edits = Vec::new();
            for (skip, goes, comes) in &wants {
                let (start, end) = (from + skip, (from + skip + goes).min(lines.len()));
                if start > end {
                    break;
                }
                edits.push((start, end, comes.as_str()));
                from = end + 1;
            }
            if let Ok(after) = change(&text, &edits) {
                prop_assert!(mark < 3, "{:?} left the file open:\n{}", MARKS[mark], text);
                let pinned = section(&lines, at);
                prop_assert!(after.contains(&pinned), "{}\n---\n{}", text, after);
            }
        }
    }

    proptest! {
        #![proptest_config(config())]

        /// The same for a start and an end, each on a line of its own, and what stands between them.
        #[test]
        fn what_stands_between_a_start_and_an_end_is_in_no_proposal(
            lines in file(),
            place in any::<proptest::sample::Index>(),
            long in 0usize..6,
            start in 0usize..12,
            goes in 0usize..6,
            comes in "(|new\n|\n|# new\n)",
        ) {
            let first = place.index(lines.len());
            let end = (first + long).min(lines.len());
            let mut pinned = vec!["<!-- hive:pin start -->\n".to_owned()];
            pinned.extend_from_slice(&lines[first..end]);
            pinned.push("<!-- hive:pin end -->\n".to_owned());
            let all = [&lines[..first], &pinned[..], &lines[end..]].concat();
            let start = start.min(all.len());
            let edit = (start, (start + goes).min(all.len()), comes.as_str());
            if let Ok(after) = change(&all.concat(), &[edit]) {
                prop_assert!(after.contains(&pinned.concat()), "{}\n---\n{}", all.concat(), after);
            }
        }
    }

    /// The property above says something: the same requests are proposals where nothing is pinned.
    #[test]
    fn without_a_pin_the_same_change_is_a_proposal() {
        let text = "# A\n<!-- hive:pin -->\n- one\n";
        assert_eq!(change(text, &[(2, 3, "")]), Err(Refused::Pinned));
        let free = text.replace("hive:pin", "a comment");
        assert_eq!(
            change(&free, &[(2, 3, "")]).as_deref(),
            Ok("# A\n<!-- a comment -->\n")
        );
    }
}
