//! Tasks and checklists (`docs/concepts/task-and-checklist.md`).
//!
//! A task is a unit of work inside a run, with an owner and a status. Its checklist is the
//! ordered, individually checkable items that define when it is done. Each item records who may
//! check it and, once checked, the evidence.
//!
//! The leaf types here, which the events of the family task carry as facts: [`Checker`], the
//! [`Evidence`] of a tick, and [`ExitStatus`], which a run of a script that failed uses as well.
//! The event of an item checked carries the task, the item and the evidence, and who ticked is
//! its envelope's actor, said there and nowhere else.
//!
//! The check of an item ([`Check`]) is a part of the record of a task, made from the evidence of
//! the event and the time and the actor of its envelope. An event never carries it whole.

use core::fmt;

mod check;

pub use check::{Check, CheckFields, Checker, Evidence, ExitStatus};

/// A rule of a check that a value breaks, or a tick that the check before it refuses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TaskError {
    /// A check whose actor does not fit its evidence: a script's with an actor, the agent's or a
    /// verifier's from another than an agent, the person's from another than a person.
    Actor,
    /// A script's check with another end than the exit code 0.
    ScriptFailed,
    /// Evidence of another kind than the item names.
    Evidence,
    /// The agent's own tick from an agent that does not own the task.
    NotOwner,
    /// A verifier's tick from the agent that owns the task.
    ByOwner,
}

impl fmt::Display for TaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Actor => "a script ticks with no actor, an agent for an agent, a person for one",
            Self::ScriptFailed => "a script checks an item by exiting with 0",
            Self::Evidence => "the evidence is of the kind the item names",
            Self::NotOwner => "the agent's own tick comes from the agent that owns the task",
            Self::ByOwner => "a verifier's tick comes from another agent than the owner",
        })
    }
}

impl std::error::Error for TaskError {}
