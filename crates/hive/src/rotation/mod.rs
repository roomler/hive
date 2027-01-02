//! The daemon's part of rotation (block B35, `docs/concepts/rotation.md`): what `hive_orch::rotation`
//! decides is carried out over the sessions, the transcripts and the log of this daemon.
//!
//! The rows of `read.rs` hold the reading of a session that lives ([`hive_orch::rotation::read`]) to what the
//! hooks of a harness give: each goes through the adapter and the hub, so that no row says of a call or of the
//! end of a turn what no hook writes.
//!
//! | Module | What it does |
//! |---|---|
//! | [`carry`] | the carrying of the work: the document, the question to the agent, and the job that records it |
//! | [`join`] | the joining to the daemon, called by the part that holds the launched sessions |
//! | [`part`] | the thread that waits for the handoffs |
//! | [`plan`] | a rotation as it was decided, with what its document says above the text |
//! | [`policy`] | what is done to a session with nobody asking: its rotation, and the handoff of an idle one |
//! | [`scheduled`] | the handoff of an idle session, as a job of the scheduler asks for it |
//! | [`serve`] | the answers to a rotation by hand and to the return to a session |
//! | [`shown`] | what the daemon shows of a session, copied under the lock of the hub |
//! | [`stays`] | why a session is not ended unasked, by its harness and by the keeper of its processes |
//! | [`view`] | what a rotation would do now and what it would cost |
//! | [`wish`] | what a person asks for: a rotation, or that the work of a session that ended goes on |
//! | [`wait`] | the sessions that were asked for their handoff, kept in files |
//! | [`transcript`] | what the transcript of a session gives: its pack, and what the agent answered when it was asked for its handoff |
//! | [`word`] | what the harness says of the rest of a session, and whether the spool holds a hook of it |

pub mod carry;
pub mod join;
pub mod part;
pub mod plan;
pub mod policy;
#[cfg(test)]
mod read;
pub mod scheduled;
pub mod serve;
pub mod shown;
pub mod stays;
pub mod transcript;
pub mod view;
pub mod wait;
pub mod wish;
pub mod word;
