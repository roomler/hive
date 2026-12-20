//! The double of a sanitizer that the tests of this block use: it passes every body, so that a
//! test can put one and then remove it, or end a process in the middle of a put.
//!
//! It is the one double of its kind in the workspace. The tests of another crate that need a
//! sanitizer which passes every body use it, through the feature `suite`, which a crate names under
//! `[dev-dependencies]` alone, and implement no sanitizer of their own: a guard of the blob store
//! refuses an implementation outside the files that it names. No code outside a test uses it, and
//! a build without the feature holds no such double.

use hive_core::event::secret::Door;

use crate::contract::{Checked, Passed, Sanitizer};

/// A sanitizer that finds every body clean.
pub struct Clean;

impl Sanitizer for Clean {
    fn check(&self, _door: Door, _body: &[u8]) -> Checked {
        Checked::Clean
    }
}

/// A body that passed the double.
pub fn passed(body: &[u8]) -> Passed {
    Passed::through(&Clean, body.to_vec()).expect("the double passes every body")
}
