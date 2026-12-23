//! The doubles of a sanitizer for tests. [`Clean`] passes every body, so that a test can put one
//! and then remove it, or end a process in the middle of a put. [`Says`] answers for each body what
//! the test says, so that a test can show what becomes of a body that was masked or held back.
//!
//! They are the only doubles of their kind in the workspace. The tests of another crate that need
//! such a sanitizer use them, through the feature `suite`, which a crate names under
//! `[dev-dependencies]` alone, and implement no sanitizer of their own: a guard of the blob store
//! refuses an implementation outside the files that it names. No code outside a test uses them, and
//! a build without the feature holds neither.

use hive_core::event::secret::Door;

use crate::contract::{Checked, Passed, Sanitizer};

/// A sanitizer that finds every body clean.
pub struct Clean;

impl Sanitizer for Clean {
    fn check(&self, _door: Door, _body: &[u8]) -> Checked {
        Checked::Clean
    }
}

/// A sanitizer that answers for each body what its function says, at every door alike.
pub struct Says(pub fn(&[u8]) -> Checked);

impl Sanitizer for Says {
    fn check(&self, _door: Door, body: &[u8]) -> Checked {
        (self.0)(body)
    }
}

/// A body that passed the double.
pub fn passed(body: &[u8]) -> Passed {
    Passed::through(&Clean, body.to_vec()).expect("the double passes every body")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::NotPassed;

    /// The function of the test sees the body itself, and its answer goes through the gate as that
    /// of any sanitizer.
    #[test]
    fn a_body_becomes_what_the_test_says_of_it() {
        let says = Says(|body| match body {
            b"masked" => Checked::Rewritten(b"[..]".to_vec()),
            b"held" => Checked::Held,
            b"unchecked" => Checked::Unchecked,
            _ => Checked::Clean,
        });
        let through = |body: &[u8]| Passed::through(&says, body.to_vec()).map(Passed::into_body);
        assert_eq!(through(b"clean"), Ok(b"clean".to_vec()));
        assert_eq!(through(b"masked"), Ok(b"[..]".to_vec()));
        assert_eq!(through(b"held"), Err(NotPassed::Held));
        assert_eq!(through(b"unchecked"), Err(NotPassed::Unchecked));
    }
}
