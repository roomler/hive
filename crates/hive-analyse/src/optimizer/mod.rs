//! The optimizer: what every session carries from its first request, and what in it is a fault
//! (`docs/concepts/optimizer.md`).
//!
//! The opening block of a session holds layers of text that a person keeps: instruction files and
//! memory. [`find()`] looks for faults that need no model, each kind in a module of its own, and
//! gives each [`Fault`] with the evidence it rests on. It reads no file, no clock and no
//! environment: the layers come as values ([`Layer::read`]) and the projects as the core holds
//! them. So the same input gives the same faults in the same order.

pub mod breaker;
pub mod pins;
pub mod text;
pub mod unused;

use std::ops::Range;

use hive_core::id::{NodeId, ProjectId};
use hive_core::spine::Project;
use hive_store::contract::{NotPassed, Passed, Sanitizer};

use text::Text;
use unused::Carried;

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

/// The kinds of fault, in the order of the page.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Kind {
    /// It names something that is gone.
    Stale,
    /// The same rule stands in two layers.
    Repeated,
    /// It may change by itself in an early layer, and then the cache behind it is written again.
    Breaker,
    /// It is given to every session and never used.
    Unused,
    /// It is kept by the wrong owner.
    WrongOwner,
    /// Two layers contradict each other.
    Contradiction,
    /// Steps for one kind of task, loaded for every task.
    Procedure,
    /// A rule for a few paths, loaded everywhere.
    Scoped,
    /// History told as instruction.
    History,
    /// Wording made for older models.
    Dated,
}

impl Kind {
    /// Every kind.
    pub const ALL: [Self; 10] = [
        Self::Stale,
        Self::Repeated,
        Self::Breaker,
        Self::Unused,
        Self::WrongOwner,
        Self::Contradiction,
        Self::Procedure,
        Self::Scoped,
        Self::History,
        Self::Dated,
    ];

    /// The name of the rule that finds it, the actor of its findings.
    pub fn name(self) -> &'static str {
        match self {
            Self::Stale => "stale-reference",
            Self::Repeated => "repeated-rule",
            Self::Breaker => "cache-breaker",
            Self::Unused => "never-used",
            Self::WrongOwner => "wrong-owner",
            Self::Contradiction => "contradiction",
            Self::Procedure => "misplaced-procedure",
            Self::Scoped => "unscoped-rule",
            Self::History => "history-as-instruction",
            Self::Dated => "dated-wording",
        }
    }

    /// Whether code alone finds it. The others are asked of a model, on request or at an interval.
    pub fn by_code(self) -> bool {
        self <= Self::WrongOwner
    }
}

/// Lines of a layer.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Place {
    /// The layer, by its place in [`Opening::layers`].
    pub layer: usize,
    /// The first of the lines, from 0.
    pub first: usize,
    /// The line after the last.
    pub end: usize,
}

impl Place {
    /// Lines of a layer.
    pub fn new(layer: usize, lines: Range<usize>) -> Self {
        Self {
            layer,
            first: lines.start,
            end: lines.end,
        }
    }

    /// The lines.
    pub fn lines(&self) -> Range<usize> {
        self.first..self.end
    }
}

/// What a fault rests on.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Evidence {
    /// The line holds a value that may change by itself.
    Varies(breaker::Varying),
    /// It was given to so many sessions, and none used it.
    Unused {
        /// What it is.
        gift: crate::detectors::facts::Gift,
        /// The sessions that were given it.
        sessions: u64,
    },
}

/// One fault: what is wrong, whose it is, where it stands and what shows it.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Fault {
    /// Its kind.
    pub kind: Kind,
    /// Whose it is: the owner of the layer in which it stands.
    pub owner: Owner,
    /// Where it stands, `None` for what stands in no file, as a server that is never used.
    pub place: Option<Place>,
    /// What shows it.
    pub evidence: Evidence,
}

/// What the finders read.
#[derive(Default)]
pub struct Opening<'a> {
    /// The layers, in the order in which sessions load them: the person's, those of a node, and of
    /// the projects from the root down.
    pub layers: &'a [Layer],
    /// The projects.
    pub projects: &'a [Project],
    /// What the sessions of each project were given and used.
    pub carried: &'a [Carried],
}

/// Every fault that code finds, in the order of their kinds and then of their places, each once.
pub fn find(opening: &Opening<'_>) -> Vec<Fault> {
    let mut faults = breaker::find(opening);
    faults.extend(unused::find(opening));
    faults.sort_unstable();
    faults.dedup();
    faults
}

#[cfg(test)]
pub(crate) mod tests {
    use hive_core::name::RuleName;
    use hive_store::blobs::clean::{Clean, Says};
    use hive_store::contract::Checked;

    use super::*;

    /// An id by its number.
    pub fn id<T: std::str::FromStr<Err: std::fmt::Debug>>(n: usize) -> T {
        let text = format!("019af463-8f9b-7001-8203-{n:012x}");
        text.parse().expect("an id")
    }

    /// An instruction file `AGENTS.md` of an owner.
    pub fn layer(owner: Owner, text: &str) -> Layer {
        let bytes = text.as_bytes().to_vec();
        Layer::read(owner, LayerSort::Instructions, "AGENTS.md", bytes, &Clean).expect("a layer")
    }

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

    #[test]
    fn each_kind_is_named_as_a_rule_is_and_five_need_no_model() {
        let mut names: Vec<&str> = Kind::ALL.iter().map(|kind| kind.name()).collect();
        for name in &names {
            name.parse::<RuleName>().expect("a name of a rule");
        }
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 10);
        assert_eq!(Kind::ALL.iter().filter(|kind| kind.by_code()).count(), 5);
        assert!(Kind::ALL.is_sorted());
    }
}
