//! Bodies: large texts and files, written once, addressed by the hash of their content, behind a
//! gate that only the sanitizer's pass opens.

use core::fmt;

use hive_core::body::BodyRef;
use hive_core::event::secret::Door;

use super::events::StoreError;

/// What checks a body before it is stored. The sanitizer implements it (B30). A store never calls
/// it: the gate does, when a [`Passed`] is made.
///
/// The type does not hold who implements it: a pass is as good as the implementation that made
/// it, and that only the sanitizer's implementations exist is held outside the type.
pub trait Sanitizer: Send + Sync {
    /// Checks a body at a door, and says what became of it.
    fn check(&self, door: Door, body: &[u8]) -> Checked;
}

/// What the sanitizer made of a body.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum Checked {
    /// Nothing in it matched.
    Clean,
    /// What matched was replaced or masked; the body is the rewritten one.
    Rewritten(Vec<u8>),
    /// What matched cannot be rewritten, so the body is held.
    Held,
    /// The sanitizer could not check it. Unchecked means unsent, and unstored.
    Unchecked,
}

/// A body that a sanitizer passed at the door `stored`, the only thing a store takes as a body.
///
/// It can be made only by [`Passed::through`], which asks an implementation of [`Sanitizer`]. So a
/// body reaches a store only through an implementation of `Sanitizer`. Which implementations
/// exist is not held by this type: any crate can implement the trait, and one that answers
/// [`Checked::Clean`] for every body passes every body. That only the sanitizer implements it is
/// held outside the type, by review, until the pass and its implementations have one home.
///
/// A pass is made by `Passed::through`:
///
/// ```
/// use hive_store::contract::{NotPassed, Passed, Sanitizer};
///
/// fn pass(sanitizer: &dyn Sanitizer, body: Vec<u8>) -> Result<Passed, NotPassed> {
///     let pass = Passed::through(sanitizer, body)?;
///     Ok(pass)
/// }
/// ```
///
/// and by nothing else outside this crate (E0451, a private field):
///
/// ```compile_fail
/// use hive_store::contract::{NotPassed, Passed, Sanitizer};
///
/// fn pass(sanitizer: &dyn Sanitizer, body: Vec<u8>) -> Result<Passed, NotPassed> {
///     let pass = Passed { body };
///     Ok(pass)
/// }
/// ```
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Passed {
    body: Vec<u8>,
}

impl Passed {
    /// Has the sanitizer check a body at the door `stored`. A clean body passes as it is, a
    /// rewritten one passes as rewritten, and a held or unchecked one does not pass.
    pub fn through(sanitizer: &dyn Sanitizer, body: Vec<u8>) -> Result<Self, NotPassed> {
        match sanitizer.check(Door::Stored {}, &body) {
            Checked::Clean => {
                // The line that the doc of Passed shows refused outside this crate: keep the two
                // alike.
                let pass = Passed { body };
                Ok(pass)
            }
            Checked::Rewritten(body) => Ok(Self { body }),
            Checked::Held => Err(NotPassed::Held),
            Checked::Unchecked => Err(NotPassed::Unchecked),
        }
    }

    /// The body as it passed.
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// The body, for the store that keeps it.
    pub fn into_body(self) -> Vec<u8> {
        self.body
    }
}

/// Why a body did not pass.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotPassed {
    /// What matched cannot be rewritten.
    Held,
    /// The sanitizer could not check it.
    Unchecked,
}

impl fmt::Display for NotPassed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Held => "the sanitizer held the body",
            Self::Unchecked => "the body is unchecked, and an unchecked body is not stored",
        })
    }
}

impl std::error::Error for NotPassed {}

/// The sanitizer of phase 1, in which no sanitizer exists: it checks nothing, so it passes
/// nothing, and no body is stored.
#[derive(Clone, Copy, Default, Debug)]
pub struct NoSanitizer;

impl Sanitizer for NoSanitizer {
    fn check(&self, _door: Door, _body: &[u8]) -> Checked {
        Checked::Unchecked
    }
}

/// The bodies of a store.
///
/// A body is addressed by the hash of its content: the reference is `sha256:` and the 64
/// lowercase hexadecimal digits of the SHA-256 of the body as it passed. Only a store makes a
/// reference, and only a store resolves one. Putting one body twice gives one reference and keeps
/// it once.
pub trait Blobs: Send {
    /// Stores a body that passed, and gives its reference.
    ///
    /// A put whose [group](super::Store::reader) does not last is not kept: where no put of the
    /// body was kept before, its reference is unknown in the store as it stands, and its file goes
    /// by the next opening of the store, or by the first opening after it at which the system lets
    /// the store remove it. A put after a removal
    /// ([`BlobError::Removed`]) holds the body again.
    fn put(&mut self, body: Passed) -> Result<BodyRef, BlobError>;

    /// The body of a reference.
    fn get(&self, body: &BodyRef) -> Result<Vec<u8>, BlobError>;
}

/// Why a body cannot be given.
#[derive(Debug)]
#[non_exhaustive]
pub enum BlobError {
    /// No body of this store has the reference.
    Unknown,
    /// The body was removed after its time; the reference stays in the events that name it.
    ///
    /// The store in memory never removes a body, so the suite cannot show this: a store that
    /// first removes bodies holds it with tests of its own.
    Removed,
    /// The store cannot be read or written.
    Store(StoreError),
}

impl fmt::Display for BlobError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown => f.write_str("no body has the reference"),
            Self::Removed => f.write_str("the body was removed after its time"),
            Self::Store(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for BlobError {
    /// The cause, where the store failed.
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Store(error) => Some(error),
            Self::Unknown | Self::Removed => None,
        }
    }
}
