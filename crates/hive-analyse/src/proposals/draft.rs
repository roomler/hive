//! A proposal as it is drafted: a few changes of one instruction file, past the guard rails
//! ([`super::rails`]).
//!
//! Whoever wants to change a file, a finder by code today and a model behind the same door later, gives
//! the lines that it would replace. A draft is made of the text as the sanitizer passed it, so one more
//! rail stands here: **masked text stays**. No hunk shows a line that the sanitizer changed. The log
//! holds the diff as it passed the sanitizer, and such a one would not apply.

use std::ops::Range;

use super::diff::{Diff, Replaced, Sign};
use super::rails::{Refused, passed};
use crate::optimizer::{Layer, LayerSort, Owner};

/// One change: lines of the file give way to others, or to none.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Edit {
    /// The first of the lines, from 0.
    pub start: usize,
    /// The line after the last. The same as the first where lines come before it and none goes.
    pub end: usize,
    /// What stands there afterwards, each line with its end.
    pub with: String,
}

impl Edit {
    /// Takes lines away.
    pub fn removes(lines: Range<usize>) -> Self {
        Self {
            start: lines.start,
            end: lines.end,
            with: String::new(),
        }
    }
}

/// A proposal as drafted.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Draft {
    owner: Owner,
    diff: Diff,
    after: String,
}

impl Draft {
    /// Drafts the change of a file.
    pub fn new(layer: &Layer, edits: &[Edit]) -> Result<Self, Refused> {
        if layer.sort != LayerSort::Instructions {
            return Err(Refused::NoInstructions);
        }
        let text = &layer.text;
        let lines = text.lines().len();
        let ordered = edits.windows(2).all(|pair| pair[0].end < pair[1].start);
        let within = edits
            .iter()
            .all(|edit| edit.start <= edit.end && edit.end <= lines);
        // Lines that come before another line end, as the line above them does.
        let whole = |edit: &Edit| {
            let last = edit.end == lines;
            let ended = edit.start == 0 || text.slice(edit.start - 1..edit.start).ends_with('\n');
            (edit.with.is_empty() || ended) && (last || is_ended(&edit.with))
        };
        if !ordered || !within || !edits.iter().all(whole) {
            return Err(Refused::Lines);
        }
        let replaced: Vec<Replaced<'_>> = edits
            .iter()
            .map(|edit| Replaced {
                start: edit.start,
                end: edit.end,
                with: edit.with.split_inclusive('\n').collect(),
            })
            .collect();
        let diff = Diff::of(&layer.path, text.whole(), &replaced);
        for hunk in &diff.hunks {
            let shown = hunk.lines.iter().filter(|(sign, _)| *sign != Sign::Comes);
            if layer.masked(hunk.old..hunk.old + shown.count()) {
                return Err(Refused::Masked);
            }
        }
        let after = passed(text, &diff)?;
        Ok(Self {
            owner: layer.owner,
            diff,
            after,
        })
    }

    /// Whose file it changes.
    pub fn owner(&self) -> Owner {
        self.owner
    }

    /// The change.
    pub fn diff(&self) -> &Diff {
        &self.diff
    }

    /// The file afterwards, as the sanitizer passed it.
    pub fn after(&self) -> &str {
        &self.after
    }
}

/// Whether a text has no line without an end.
fn is_ended(text: &str) -> bool {
    text.is_empty() || text.ends_with('\n')
}

#[cfg(test)]
mod tests {
    use hive_store::blobs::clean::{Clean, Says};
    use hive_store::contract::Checked;

    use super::*;

    fn layer(text: &str) -> Layer {
        let bytes = text.as_bytes().to_vec();
        Layer::read(
            Owner::Person,
            LayerSort::Instructions,
            "AGENTS.md",
            bytes,
            &Clean,
        )
        .expect("a layer")
    }

    fn with(start: usize, end: usize, with: &str) -> Edit {
        Edit {
            start,
            end,
            with: with.to_owned(),
        }
    }

    fn drafted(text: &str, edits: &[Edit]) -> Result<String, Refused> {
        Draft::new(&layer(text), edits).map(|draft| {
            assert_eq!(draft.diff().apply(text).as_deref(), Ok(draft.after()));
            draft.after().to_owned()
        })
    }

    #[test]
    fn a_draft_is_a_few_changes_of_one_instruction_file() {
        let text = "a\nb\nc\nd\ne\nf\ng\nh\ni\nj\nk";
        assert_eq!(
            drafted(text, &[Edit::removes(1..2), with(3, 3, "new\n")]).as_deref(),
            Ok("a\nc\nnew\nd\ne\nf\ng\nh\ni\nj\nk")
        );
        for (edits, why) in [
            (vec![], Refused::Nothing),
            (vec![with(0, 1, "a\n")], Refused::Nothing),
            (
                vec![Edit::removes(1..2), Edit::removes(2..3)],
                Refused::Lines,
            ),
            (
                vec![Edit::removes(3..4), Edit::removes(1..2)],
                Refused::Lines,
            ),
            (vec![Edit::removes(10..12)], Refused::Lines),
            (vec![with(0, 1, "x")], Refused::Lines),
            (vec![with(11, 11, "x\n")], Refused::Lines),
            (
                (0..6).map(|at| Edit::removes(at * 2..at * 2 + 1)).collect(),
                Refused::TooMany,
            ),
        ] {
            assert_eq!(drafted(text, &edits), Err(why), "{edits:?}");
        }
        assert!(drafted(text, &[with(10, 11, "x")]).is_ok(), "the last line");
        let mut memory = layer(text);
        memory.sort = LayerSort::Memory;
        let refused = Draft::new(&memory, &[Edit::removes(0..1)]);
        assert_eq!(refused, Err(Refused::NoInstructions));
        let mut other = layer(text);
        other.path = "src/cart.rs".into();
        let refused = Draft::new(&other, &[Edit::removes(0..1)]);
        assert_eq!(refused, Err(Refused::NoInstructions));
    }

    #[test]
    fn a_hunk_that_shows_a_masked_line_is_no_proposal() {
        let masks = |body: &[u8]| {
            let text = String::from_utf8_lossy(body).replace("planted", "[..]");
            Checked::Rewritten(text.into_bytes())
        };
        let bytes = b"a\nb\nc\nd\nuse planted\nf\n".to_vec();
        let sort = LayerSort::Instructions;
        let layer = Layer::read(Owner::Person, sort, "AGENTS.md", bytes, &Says(masks));
        let layer = layer.expect("a layer");
        let refused = |line: usize| Draft::new(&layer, &[Edit::removes(line..line + 1)]).err();
        assert_eq!(refused(0), None, "the masked line is four lines away");
        assert_eq!(refused(1), Some(Refused::Masked), "the diff shows it");
        assert_eq!(refused(4), Some(Refused::Masked));
    }

    #[test]
    fn a_pinned_section_is_in_no_draft() {
        let text = "# A\na\n# B\nb <!-- hive:pin -->\n";
        assert_eq!(drafted(text, &[Edit::removes(2..3)]), Err(Refused::Pinned));
        assert_eq!(
            drafted(text, &[Edit::removes(1..2)]).as_deref(),
            Ok("# A\n# B\nb <!-- hive:pin -->\n")
        );
    }
}
