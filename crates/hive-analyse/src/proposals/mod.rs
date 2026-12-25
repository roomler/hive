//! Proposals: a change of a file as a diff with what is behind it, which a person accepts.
//!
//! [`diff`] is the change as it is shown, [`draft::Draft`] one that is made of the lines of a layer,
//! and [`rails`] what each change has to pass.

pub mod diff;
pub mod draft;
pub mod rails;
