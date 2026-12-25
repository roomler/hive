//! What a session goes on from: the document that it was launched with.
//!
//! A pack is Hive's own, so its labels name who said each part of it, and each part goes on as it stood: a
//! foreign text stands there behind `| ` or as one line of a list, and nothing else in it was written by
//! anybody but Hive. A handoff was written by an agent, so each section goes on as a quotation of that agent,
//! whatever its lines claim. The caller says which of the two it is, from the log.

use std::collections::BTreeMap;

use hive_adapter::Raw;

use super::prompts::{Prompts, labelled, of_a_pack};
use super::show::{ASKED, EARLIER_PROMPTS, HANDED, LABELS, Words};
use crate::handoff::format::{Section, Sections};

/// The document, but for its prompts.
#[derive(Clone, Default)]
pub(super) struct Before {
    /// What an agent wrote in its handoff.
    handed: BTreeMap<Section, Words>,
    /// The entries of the lists by their label, each without its sign.
    lists: BTreeMap<&'static str, Vec<String>>,
    /// The quotations by their label.
    quotes: BTreeMap<&'static str, Vec<Words>>,
    /// What stood under a label that this build does not know, as in a pack of another version of Hive: its
    /// lines and its quotations.
    others: BTreeMap<Section, Vec<Words>>,
}

/// A piece of a section of a pack.
enum Piece<'a> {
    /// A line of Hive's.
    Label(&'a str),
    /// An entry of a list, without its sign.
    Entry(&'a str),
    /// A quotation as it stands.
    Quote(String),
}

impl Before {
    /// What an agent wrote.
    pub(super) fn of_an_agent(sections: &Sections) -> Self {
        let handed = Section::ALL.into_iter().filter_map(|section| {
            let text = sections.get(section)?;
            Some((section, Words::Raw(Raw::new(text))))
        });
        Self {
            handed: handed.collect(),
            ..Self::default()
        }
    }

    /// A pack of Hive's, and the prompts in it.
    pub(super) fn of_pack(sections: &Sections) -> (Self, Prompts) {
        let mut before = Self::default();
        let mut prompts = Prompts::default();
        for section in Section::ALL {
            let mut under = "";
            for piece in pieces(sections.get(section).unwrap_or_default()) {
                match piece {
                    Piece::Label(label) => {
                        under = label;
                        if known(label).is_none() && labelled(label).is_none() {
                            before.other(section, Words::Line(label.to_owned()));
                        }
                    }
                    Piece::Entry(entry) if under == EARLIER_PROMPTS => {
                        if let Some((giver, state, words)) = labelled(entry) {
                            let words = Words::Line(words.to_owned());
                            prompts.later.push(of_a_pack(giver, state, words));
                        } else {
                            prompts.more += more(entry).unwrap_or(0);
                        }
                    }
                    Piece::Entry(entry) => match known(under) {
                        Some(label) if more(entry).is_none() => {
                            let list = before.lists.entry(label).or_default();
                            list.push(entry.to_owned());
                        }
                        Some(_) => {}
                        None => before.other(section, Words::Line(format!("- {entry}"))),
                    },
                    Piece::Quote(quote) => {
                        let prompt = labelled(under).map(|(giver, state, _)| (giver, state));
                        match (prompt, known(under)) {
                            (Some((giver, state)), _) => {
                                let asked = of_a_pack(giver, state, Words::Quote(quote));
                                if section == Section::Goal {
                                    prompts.goal = Some(asked);
                                } else {
                                    prompts.later.push(asked);
                                }
                            }
                            (None, Some(HANDED)) => {
                                before.handed.insert(section, Words::Quote(quote));
                            }
                            (None, Some(label)) => {
                                let quotes = before.quotes.entry(label).or_default();
                                quotes.push(Words::Quote(quote));
                            }
                            (None, None) => before.other(section, Words::Quote(quote)),
                        }
                    }
                }
            }
        }
        // The pack has the latest first.
        prompts.later.reverse();
        (before, prompts)
    }

    fn other(&mut self, section: Section, words: Words) {
        self.others.entry(section).or_default().push(words);
    }

    /// Whether an agent wrote what the work is for.
    pub(super) fn has_goal(&self) -> bool {
        self.handed.contains_key(&Section::Goal)
    }

    /// What an agent wrote in a section.
    pub(super) fn handed(&self, section: Section) -> Option<&Words> {
        self.handed.get(&section)
    }

    /// What this build does not know of a section.
    pub(super) fn others(&self, section: Section) -> &[Words] {
        self.others.get(&section).map_or(&[], Vec::as_slice)
    }

    /// The entries of a list.
    pub(super) fn list(&self, label: &str) -> &[String] {
        self.lists.get(label).map_or(&[], Vec::as_slice)
    }

    /// The quotations under a label.
    pub(super) fn quotes(&self, label: &str) -> &[Words] {
        self.quotes.get(label).map_or(&[], Vec::as_slice)
    }

    /// The question that nobody had answered.
    pub(super) fn asking(&self) -> Option<Words> {
        self.quotes(ASKED).first().cloned()
    }
}

/// The label of a list or of a quotation, where this build knows it.
fn known(label: &str) -> Option<&'static str> {
    LABELS.into_iter().find(|known| *known == label)
}

/// How many more there are, where an entry says that.
fn more(entry: &str) -> Option<u64> {
    entry
        .strip_prefix("and ")?
        .strip_suffix(" more")?
        .parse()
        .ok()
}

/// The pieces of a section of a pack, in their order.
fn pieces(text: &str) -> Vec<Piece<'_>> {
    let mut pieces = Vec::new();
    let mut quote = String::new();
    for line in text.lines() {
        // The line that says how much was cut ends a quotation.
        let cut = !quote.is_empty() && line.starts_with('[') && line.ends_with(" bytes cut]");
        if line.starts_with('|') || cut {
            if !quote.is_empty() {
                quote.push('\n');
            }
            quote.push_str(line);
            continue;
        }
        if !quote.is_empty() {
            pieces.push(Piece::Quote(core::mem::take(&mut quote)));
        }
        if let Some(entry) = line.strip_prefix("- ") {
            pieces.push(Piece::Entry(entry));
        } else if !line.trim().is_empty() {
            pieces.push(Piece::Label(line));
        }
    }
    if !quote.is_empty() {
        pieces.push(Piece::Quote(quote));
    }
    pieces
}
