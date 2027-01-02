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
//! | [`plan`] | a rotation as it was decided, with what its document says above the text |
//! | [`shown`] | what the daemon shows of a session, copied under the lock of the hub |
//! | [`stays`] | why a session is not ended unasked, by its harness and by the keeper of its processes |
//! | [`wait`] | the sessions that were asked for their handoff, kept in files |
//! | [`transcript`] | what the transcript of a session gives: its pack, and what the agent answered when it was asked for its handoff |
//! | [`word`] | what the harness says of the rest of a session, and whether the spool holds a hook of it |

pub mod carry;
pub mod plan;
#[cfg(test)]
mod read;
pub mod shown;
pub mod stays;
pub mod transcript;
pub mod wait;
pub mod word;
