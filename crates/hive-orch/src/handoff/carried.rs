//! A handoff or a pack that passed the sanitizer.
//!
//! A handoff or a pack passes the sanitizer before it is stored and before it is sent, and the type
//! holds that: [`Carried`] is made by [`Carried::of`] and by nothing else, which masks the whole
//! document as it will stand. What stores a handoff or starts a session from one takes a
//! [`Carried`] and no text.
//!
//! A document that the sanitizer holds back is not stored and not sent, and [`Held`] says why. It
//! is never cut or thinned until it passes.
//!
//! What an agent writes has no bound of its own, and the next generation reads it with each of its
//! requests. So a section that an agent wrote is cut at [`SECTION`] bytes, once it passed the sanitizer whole,
//! and says so. The parts of a pack were cut where they were gathered, and so were those of a section that
//! was filled from one.

use hive_core::event::session::CarryHow;
use hive_core::handle::SecretRef;
use hive_rules::sanitizer::{Finder, Held, Masked, mask};

use super::format::{Front, Sections, Stands, Title, cut, write};

/// The most bytes of a section that an agent wrote in its handoff.
pub const SECTION: usize = 7_000;

/// A handoff or a pack as it is stored and sent: each value of a secret in it is masked.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Carried {
    how: CarryHow,
    text: String,
    masked: Vec<SecretRef>,
}

impl Carried {
    /// Writes the document of some sections and passes it through the sanitizer.
    pub fn of(
        how: CarryHow,
        front: &Front,
        stands: Stands,
        sections: &Sections,
        finder: &dyn Finder,
    ) -> Result<Self, Held> {
        let title = match how {
            CarryHow::Handoff => Title::Handoff,
            CarryHow::Pack => Title::Pack,
        };
        let mut masked = Vec::new();
        let bounded;
        let sections = match how {
            CarryHow::Pack => sections,
            CarryHow::Handoff => {
                bounded = sections.each(|section, text| {
                    let text = clean(text, finder, &mut masked)?;
                    Ok(if sections.is_filled(section) {
                        text
                    } else {
                        cut(&text, SECTION)
                    })
                })?;
                &bounded
            }
        };
        let text = clean(&write(title, front, stands, sections), finder, &mut masked)?;
        Ok(Self { how, text, masked })
    }

    /// Whether it is a handoff or a pack, as `session.launched` says it.
    pub fn how(&self) -> CarryHow {
        self.how
    }

    /// The document: what is stored as the body, and the brief of the next generation.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The secrets whose values were masked in it, each once, for whoever records what was caught.
    pub fn masked(&self) -> &[SecretRef] {
        &self.masked
    }
}

/// A text with each value in it masked, and in `found` the secrets of those values, each once and
/// beside what it held already.
pub(crate) fn clean(
    text: &str,
    finder: &dyn Finder,
    found: &mut Vec<SecretRef>,
) -> Result<String, Held> {
    let rewritten = match mask(text.as_bytes(), finder) {
        Masked::Clean => return Ok(text.to_owned()),
        Masked::Held(held) => return Err(held),
        Masked::Rewritten(rewritten) => rewritten,
    };
    for secret in rewritten.places().iter().flat_map(|place| &place.secrets) {
        if !found.contains(secret) {
            found.push(secret.clone());
        }
    }
    // A value can end within a character, and what is left of that character is no text.
    Ok(String::from_utf8_lossy(rewritten.text()).into_owned())
}

#[cfg(test)]
mod tests;
