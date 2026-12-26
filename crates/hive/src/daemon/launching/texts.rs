//! The texts that the person sends into a launched session, which are its brief and each prompt: every one
//! is searched for the secrets of the home before it is kept and sent, and is kept as a body
//! (`docs/concepts/sanitizer.md`, the doors).
//!
//! A text in which a value is found is not sent, and neither is one that cannot be searched, since the
//! vault does not open or the text cannot be read to its end. The person reads which secret it is and where
//! it stands, and never its value, and takes it out: Hive changes no word of what the person wrote. The
//! log then holds nothing of the command, and no body is kept.
//!
//! The job that records the command asks this on the thread of the writer. It never waits for the vault
//! there: the listener has it read before the job, and one that is still being read counts as one that does
//! not open.

use std::io;

use hive_core::body::BodyRef;
use hive_core::handle::SecretRef;
use hive_rules::sanitizer::{Masked, Place};
use hive_store::contract::{Blobs, Passed};

use crate::daemon::launched::commands::{Bodies, NotLaunched};
use crate::sanitizer::{Closed, HomeSanitizer};

/// The places of a text that a refusal names at the most.
const PLACES_SAID: usize = 5;

/// The store of bodies of a launch and of a prompt, behind the sanitizer of the home, or behind none where the
/// hub has none.
pub struct Texts(pub Option<HomeSanitizer>);

impl Bodies for Texts {
    fn keep(&self, blobs: &mut dyn Blobs, text: &str) -> io::Result<BodyRef> {
        kept(self.0.as_ref(), blobs, text)
    }
}

/// Keeps `text` as a body in `blobs` where `guard` finds no value in it, and gives its reference.
///
/// # Errors
///
/// A refusal in words for the person ([`NotLaunched`]), or the error of the store.
fn kept(guard: Option<&HomeSanitizer>, blobs: &mut dyn Blobs, text: &str) -> io::Result<BodyRef> {
    let refused = |words: String| Err(NotLaunched::because(words).into());
    let Some(guard) = guard else {
        return refused("This daemon has no sanitizer, and a text that nobody searched for your secrets is not sent.".to_owned());
    };
    match guard.mask(text.as_bytes()) {
        Ok(Masked::Clean) => {}
        Ok(Masked::Rewritten(rewritten)) => {
            return refused(format!(
                "The text holds {}. Nothing of it was sent or kept. Put the handle of the secret in its place, or take it out, and send the text again.",
                found(text, rewritten.places())
            ));
        }
        Ok(Masked::Held(held)) => {
            let of = match held.found() {
                [] => String::new(),
                found => format!(" It holds {}.", names(found)),
            };
            return refused(format!(
                "The text could not be searched for your secrets to its end, as where it holds text in quotes many times over.{of} Nothing of it was sent or kept."
            ));
        }
        Err(Closed(why)) => {
            return refused(format!(
                "The text could not be searched for your secrets: {why}. Nothing of it was sent or kept. Send it again in a moment, and where that stays so, hive secrets check says what is wrong."
            ));
        }
    }
    // The gate of the bodies asks the same sanitizer once more. A value that came into the vault meanwhile
    // is found there, and then no body is kept either.
    let passed = Passed::through(guard, text.as_bytes().to_vec())
        .ok()
        .filter(|passed| passed.body() == text.as_bytes());
    let Some(passed) = passed else {
        return refused("Your secrets changed while the text was searched, so nothing of it was sent or kept. Send it again.".to_owned());
    };
    blobs.put(passed).map_err(io::Error::other)
}

/// What was found and where, in words that hold no value.
fn found(text: &str, places: &[Place]) -> String {
    let mut said: Vec<String> = (places.iter().take(PLACES_SAID))
        .map(|place| {
            let (line, column) = at(text, place.was.start);
            format!(
                "{} in line {line}, from character {column}",
                names(&place.secrets)
            )
        })
        .collect();
    if let Some(more) = places.len().checked_sub(PLACES_SAID).filter(|n| *n > 0) {
        said.push(format!("{more} more"));
    }
    said.join(", ")
}

/// What was found, by the names of the secrets: a handle, or the pattern that a value of no handle has.
fn names(secrets: &[SecretRef]) -> String {
    let named: Vec<String> = (secrets.iter())
        .map(|secret| match secret {
            SecretRef::Handle { handle } => format!("the value of {}", handle.as_str()),
            SecretRef::Pattern { pattern, .. } => format!("what looks like {}", pattern.as_str()),
        })
        .collect();
    named.join(" and ")
}

/// The line and the character of the byte `byte` of `text`, each counted from 1.
fn at(text: &str, byte: usize) -> (usize, usize) {
    let before = &text.as_bytes()[..byte.min(text.len())];
    let start = before
        .iter()
        .rposition(|one| *one == b'\n')
        .map_or(0, |end| end + 1);
    let line = 1 + before[..start].iter().filter(|one| **one == b'\n').count();
    let characters = String::from_utf8_lossy(&before[start..]).chars().count();
    (line, characters + 1)
}

#[cfg(test)]
mod tests {
    use hive_core::clock::Draw;
    use hive_core::id::RANDOM_BYTES;
    use hive_core::time::Timestamp;
    use hive_store::contract::{MemoryStore, StoreId};

    use super::*;
    use crate::sanitizer::tests::{HANDLE, VALUE, guarding};

    /// A store in memory.
    fn store() -> MemoryStore {
        MemoryStore::new(StoreId::new(Draw::given(Timestamp::MIN, [7; RANDOM_BYTES])))
    }

    /// The words of a refusal.
    fn words(refused: io::Result<BodyRef>) -> String {
        let error = refused.expect_err("a refusal");
        let not = error
            .get_ref()
            .and_then(|error| error.downcast_ref::<NotLaunched>());
        not.expect("words for the person").to_string()
    }

    /// A text without a value is kept as it is. One with a value is refused by the name of the secret and
    /// its place, and neither the value nor a body stays anywhere.
    #[test]
    fn a_text_is_kept_as_it_came_and_one_with_a_value_is_refused_by_its_name_and_place() {
        let (guard, ..) = guarding();
        guard.ready();
        let mut store = store();
        let text = "Mend the total.\nThen say so.";
        let body = kept(Some(&guard), &mut store, text).expect("it is kept");
        assert_eq!(store.get(&body).expect("the body"), text.as_bytes());
        let with = format!("Mend the total.\nUse \u{e9} {VALUE} for it.");
        let refused = words(kept(Some(&guard), &mut store, &with));
        assert!(refused.contains(HANDLE), "{refused}");
        assert!(refused.contains("in line 2, from character 7"), "{refused}");
        assert!(!refused.contains("planted"), "{refused} holds the value");
    }

    /// A text that is written in quotes more times over than anybody searches is not kept, and what was found
    /// before the search ended is named.
    #[test]
    fn a_text_that_is_not_searched_to_its_end_is_not_kept() {
        let (guard, ..) = guarding();
        guard.ready();
        let deep = format!("\\{}", "x5c".repeat(20));
        for (text, names) in [
            (format!("Mend this: {deep}"), false),
            (format!("Use {VALUE} and mend this: {deep}"), true),
        ] {
            let refused = words(kept(Some(&guard), &mut store(), &text));
            assert!(
                refused.contains("could not be searched for your secrets to its end"),
                "{refused}"
            );
            assert_eq!(refused.contains(HANDLE), names, "{refused}");
            assert!(!refused.contains("planted"), "{refused} holds the value");
        }
    }

    /// While the vault does not open, and where the daemon has no sanitizer, nothing is kept or sent.
    #[test]
    fn a_text_that_nobody_can_search_is_not_kept() {
        let (guard, told, _) = guarding();
        told.closes(Some("the vault is locked"));
        guard.ready();
        let refused = words(kept(Some(&guard), &mut store(), "Go on."));
        assert!(
            refused.contains("could not be searched for your secrets"),
            "{refused}"
        );
        assert!(refused.contains("hive secrets check"), "{refused}");
        let none = words(kept(None, &mut store(), "Go on."));
        assert!(none.contains("has no sanitizer"), "{none}");
    }
}
