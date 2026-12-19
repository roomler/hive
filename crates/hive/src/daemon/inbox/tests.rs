//! The words of an item: what reaches the store with a sanitizer and without one.

use std::collections::BTreeMap;

use hive_core::body::BodyRef;
use hive_core::clock::SeededEntropy;
use hive_store::blobs::clean::Clean;
use hive_store::contract::{BlobError, Blobs, NoSanitizer, Passed};

use super::{WITHHELD, Words, withheld};

/// Bodies in memory, which keep every byte that they were given, as a store does.
#[derive(Default)]
struct Kept(BTreeMap<String, Vec<u8>>);

impl Blobs for Kept {
    fn put(&mut self, body: Passed) -> Result<BodyRef, BlobError> {
        let at = format!("sha256:{:064x}", self.0.len());
        self.0.insert(at.clone(), body.into_body());
        Ok(BodyRef::try_from(at).expect("a reference"))
    }

    fn get(&self, body: &BodyRef) -> Result<Vec<u8>, BlobError> {
        self.0.get(body.as_str()).cloned().ok_or(BlobError::Unknown)
    }
}

const WORDS: &str = "A session asks for the permission to use the tool Bash.";

#[test]
fn words_that_no_sanitizer_passed_reach_no_store() {
    let mut kept = Kept::default();
    let entropy = SeededEntropy::new(3);
    let words = Words::of(&NoSanitizer, WORDS);
    assert!(matches!(words, Words::Withheld), "nothing passed them");
    let body = words.body(&mut kept, &entropy).expect("a reference");
    assert!(kept.0.is_empty(), "no body was stored: {:?}", kept.0);
    let digest = body
        .as_str()
        .strip_prefix(&format!("{WITHHELD}:"))
        .expect("the reference names no content");
    assert_eq!(digest.len(), 40, "{body:?}");
    assert!(matches!(kept.get(&body), Err(BlobError::Unknown)));
}

#[test]
fn words_that_the_sanitizer_passed_are_stored_under_the_stores_reference() {
    let mut kept = Kept::default();
    let entropy = SeededEntropy::new(3);
    let body = Words::of(&Clean, WORDS)
        .body(&mut kept, &entropy)
        .expect("a reference");
    assert_eq!(kept.get(&body).expect("the body"), WORDS.as_bytes());
}

#[test]
fn two_withheld_references_differ_and_follow_the_entropy() {
    let first = withheld(&SeededEntropy::new(5)).expect("a reference");
    let again = withheld(&SeededEntropy::new(5)).expect("a reference");
    assert_eq!(first, again, "a job that is taken again draws the same");
    let entropy = SeededEntropy::new(5);
    let (one, two) = (
        withheld(&entropy).expect("a reference"),
        withheld(&entropy).expect("a reference"),
    );
    assert_ne!(one, two);
}
