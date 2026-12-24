//! Proposals: a change of a file as a diff with what is behind it, which a person accepts.
//!
//! 1. [`plan`](mod@plan) says what code proposes for the faults that the optimizer found.
//!    [`draft::Draft`] is a change of the lines of a file, and [`rails`] what each change has to pass.

pub mod diff;
pub mod draft;
pub mod plan;
pub mod rails;
