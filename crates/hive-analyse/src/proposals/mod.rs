//! Proposals: a change of a file as a diff with what is behind it, which a person accepts.
//!
//! 1. [`plan`](mod@plan) says what code proposes for the faults that the optimizer found.
//!    [`draft::Draft`] is a change of the lines of a file, and [`rails`] what each change has to pass.
//! 2. [`accept::offer`] makes the diff that is shown, and [`record`] the events that keep it, with
//!    the [`words`] of the faults behind it. [`kept`] is the projection of them.
//! 3. [`accept::accept`] makes the one commit of a proposal that a person accepted, and [`own`]
//!    writes a file that lies in no repository. They alone change a file.
//! 4. [`stands`](mod@stands) says of a file whether it stands as before a change or as after it, and
//!    [`watched`] whether more of the sessions with the new text failed.

pub mod accept;
pub mod diff;
pub mod draft;
pub mod kept;
pub mod own;
pub mod plan;
pub mod rails;
pub mod record;
pub mod stands;
pub mod watched;
pub mod words;
