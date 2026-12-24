//! The optimizer: what every session carries from its first request, and what in it is a fault
//! (`docs/concepts/optimizer.md`).
//!
//! The opening block of a session holds layers of text that a person keeps: instruction files and
//! memory. A [`Layer`] is one of them as the sanitizer passed it, with the lines that the person
//! pinned ([`text`]). What in it is a fault is not looked for yet.

pub mod pins;
pub mod text;

use std::ops::Range;

use hive_core::id::{NodeId, ProjectId};
use hive_store::contract::{NotPassed, Passed, Sanitizer};

use text::Text;

/// The longest layer that is read, in bytes. An instruction file is a few thousand.
pub const LONGEST: usize = 1024 * 1024;

/// Whose a layer is.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Owner {
    /// The person's: every session of every project carries it.
    Person,
    /// A project's: the sessions of the project and of those below it carry it.
    Project(ProjectId),
    /// A node's: every session on the node carries it.
    Node(NodeId),
}

/// What a layer is.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum LayerSort {
    /// An instruction file.
    Instructions,
    /// Memory.
    Memory,
}

/// One layer of the opening block that a person keeps, as the sanitizer passed it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Layer {
    /// Whose it is.
    pub owner: Owner,
    /// What it is.
    pub sort: LayerSort,
    /// Its path with `/` between the names: below the root of its repository, or below the folder of
    /// its owner where it lies in none.
    pub path: String,
    /// Its text, each value of a secret in it masked.
    pub text: Text,
    /// The lines that the sanitizer changed, `None` where its answer has other lines than the file,
    /// so that none can be told from the rest.
    masked: Option<Vec<usize>>,
}

/// Why a layer was not read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotRead {
    /// It is longer than [`LONGEST`].
    TooLong,
    /// It is no UTF-8.
    NoText,
    /// The sanitizer did not pass it.
    Sanitizer(NotPassed),
}

impl Layer {
    /// Reads a layer from the bytes of its file, through the sanitizer.
    pub fn read(
        owner: Owner,
        sort: LayerSort,
        path: impl Into<String>,
        bytes: Vec<u8>,
        sanitizer: &dyn Sanitizer,
    ) -> Result<Self, NotRead> {
        if bytes.len() > LONGEST {
            return Err(NotRead::TooLong);
        }
        let came = String::from_utf8(bytes).map_err(|_| NotRead::NoText)?;
        let passed = Passed::through(sanitizer, came.clone().into_bytes());
        let passed = passed.map_err(NotRead::Sanitizer)?.into_body();
        let passed = String::from_utf8(passed).map_err(|_| NotRead::NoText)?;
        let masked = if passed == came {
            Some(Vec::new())
        } else {
            let (was, is): (Vec<&str>, Vec<&str>) = (
                came.split_inclusive('\n').collect(),
                passed.split_inclusive('\n').collect(),
            );
            let changed = was.iter().zip(&is).enumerate();
            let changed = changed.filter(|(_, (was, is))| was != is);
            (was.len() == is.len()).then(|| changed.map(|(at, _)| at).collect())
        };
        Ok(Self {
            owner,
            sort,
            path: path.into(),
            text: Text::through(&came, passed),
            masked,
        })
    }

    /// Whether the sanitizer changed one of the lines, or may have. The diff of a proposal is kept as
    /// it passed the sanitizer, so one that touches such a line could not be applied.
    pub fn masked(&self, lines: Range<usize>) -> bool {
        self.masked
            .as_ref()
            .is_none_or(|masked| masked.iter().any(|line| lines.contains(line)))
    }
}

#[cfg(test)]
mod tests {
    use hive_store::blobs::clean::{Clean, Says};
    use hive_store::contract::Checked;

    use super::*;

    #[test]
    fn a_layer_is_read_through_the_sanitizer_and_knows_its_masked_lines() {
        let read = |says, text: &str| {
            let bytes = text.as_bytes().to_vec();
            Layer::read(
                Owner::Person,
                LayerSort::Instructions,
                "AGENTS.md",
                bytes,
                &Says(says),
            )
        };
        let masks = |body: &[u8]| {
            let text = String::from_utf8_lossy(body).replace("planted", "[..]");
            Checked::Rewritten(text.into_bytes())
        };
        let layer = read(masks, "a\nuse planted\nb\n").expect("it is read");
        assert_eq!(layer.text.whole(), "a\nuse [..]\nb\n");
        assert!(layer.masked(1..2) && layer.masked(0..3));
        assert!(!layer.masked(0..1) && !layer.masked(2..3));

        let shorter = |_: &[u8]| Checked::Rewritten(b"[..]\n".to_vec());
        let layer = read(shorter, "a\nb\n").expect("it is read");
        assert!(layer.masked(0..1), "no line can be told from the rest");

        let held = read(|_| Checked::Held, "a\n");
        assert_eq!(held, Err(NotRead::Sanitizer(NotPassed::Held)));
        let unchecked = read(|_| Checked::Unchecked, "a\n");
        assert_eq!(unchecked, Err(NotRead::Sanitizer(NotPassed::Unchecked)));
        let read = |bytes| {
            Layer::read(
                Owner::Person,
                LayerSort::Instructions,
                "AGENTS.md",
                bytes,
                &Clean,
            )
        };
        assert_eq!(read(vec![0xff, b'\n']), Err(NotRead::NoText));
        assert_eq!(read(vec![b'a'; LONGEST + 1]), Err(NotRead::TooLong));
        assert!(read(vec![b'a'; LONGEST]).is_ok());
    }
}
