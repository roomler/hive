//! Swarms: who may start a worker in a run that Hive leads, and within which bounds
//! (`docs/concepts/swarm.md`).
//!
//! The coordinator decides what happens in its run, and the bounds decide what may. A worker is asked for
//! in one of two ways, through Hive's own tool or by the native spawn of the harness, and both ways ask
//! [`admit`], which answers over the [`Bounds`] of the run and its [`Team`].
//!
//! This module decides and the daemon acts. It reads no clock, does no input or output and calls no model.
//!
//! # When a place is taken
//!
//! A place is taken by what the log says and by nothing else. The daemon asks [`admit`] on the thread of
//! the writer and appends the start of the agent in the same step, so two requests at once never take one
//! place, and a daemon that starts again counts as the one before it did. A native spawn that was let
//! through is an event as well ([`Fact::SpawnLet`]). It takes its place at once, by its call, and holds it
//! until its worker shows, which then holds it, or until its call ends without one. A call that went well gives
//! nothing back by itself: a worker in the background shows after the end of its call.
//!
//! What a harness does not tell of a worker or of a call, it tells of the session. A turn of the session's agent
//! that ends with no worker running on frees every place that was held in it until then
//! ([`Fact::NothingRuns`]), and so does the end of the session. Nothing that is told late from before that
//! moment takes a place again: a team is given the time of each fact.
//!
//! # What the log does not tell
//!
//! What is not known counts against the bound, and a [`Refusal`] says so.
//!
//! A harness has its own word for the type of a native worker, which is no role of Hive. Its role is that of
//! the spawn that it came of, and no event says which one that is. So workers are held against the spawns
//! of their session by count, by the role that the word names ([`Bounds::named`]). A worker whose word names
//! none takes the place of a spawn that waits where every spawn that it can have come of has one role. Any other
//! counts for each role that it could have, and so does one that came of no spawn.
//!
//! A harness names the agent of the session as the parent of each worker in it, also of one that a worker
//! started. So the agent that asked counts, and where it may have been one of several, the deepest of them.
//!
//! In four cases a place stays held of which nobody can say that it is free, until a turn of the session ends
//! with no worker running on or the session is over:
//!
//! - a turn is interrupted. The harness ends every worker of the session with it, and its hooks say nothing of
//!   that, nor does the end of the call that waited for one;
//! - two calls for one role are open, one worker showed and one call failed. It is not known whose worker it
//!   was, so the place of the other call stays held;
//! - spawns of two roles wait, and a worker shows for which the harness has no word. It takes the place of
//!   neither;
//! - a worker within the session asks for one, Hive lets it through, and the harness refuses the call. The end
//!   of a call that a worker made is not told.
//!
//! The other way round, a worker for which nobody asked Hive passes for that of a spawn that waits, and the
//! place of that spawn is free until its own worker shows. Hive lets each spawn through or not, so there is such
//! a worker only where the harness started one beside its hook.
//!
//! # Work under review
//!
//! A worker that says it is done waits for its reviewer, and its reviewer works in the place that the
//! worker holds. So a run whose places are all taken can still have its work reviewed. Where the reviewer
//! found something the worker goes on, in the same place. Work that came back with findings
//! [`REVIEWS_MOST`](bounds::REVIEWS_MOST) times is the person's to decide, and the count begins anew where
//! the person asks for one more review.
//!
//! # What a refusal is
//!
//! A [`Refusal`] is an answer with its reason. Nothing here asks again, and [`Refusal::lasts`] says whether
//! it helps to ask later. No agent is told to wait for itself: where it and those above it hold every place,
//! it is told to do the work.

pub mod ask;
pub mod bounds;
mod native;
pub mod team;

#[cfg(test)]
mod tests;

pub use ask::{
    Ask, AskedBy, Full, Granted, NoReview, Phase, Refusal, Review, Then, Way, admit, goes_on,
    review,
};
pub use bounds::{Bounds, BoundsError, BoundsFields, RoleBound, Verify};
pub use team::{Call, Depth, Fact, Member, OfRole, Part, Reviews, Stands, Team};
