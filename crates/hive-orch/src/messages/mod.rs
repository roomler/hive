//! Messages between agents: who may send which type to whom, the text that the receiver is given,
//! and the delivery of each message once, across every rotation of the receiver
//! (`docs/concepts/agent.md`, messages).
//!
//! This module decides and the daemon acts. It reads events and facts and gives decisions: it
//! reads no clock, does no input or output and calls no model.
//!
//! A message is addressed to an agent and never to a session, so it stays valid while the agent
//! rotates: [`address`] finds the agent by its name, and [`mod@send`] says whether the message may
//! be sent, within the bounds of [`exchange`]. The daemon then writes `agent.message_sent`, and the
//! message is in the log before anybody is given it. It follows the log with [`Messages`], which
//! gives the next message that is due to an idle agent ([`Messages::due`]) and those that will not
//! arrive, with who is told ([`Messages::lost`]). Wherever a message is given up for good or a pair of
//! agents is closed, somebody is told once with what helps, and the log says that they were
//! ([`Messages::lost`], [`Messages::closed`], [`Messages::stuck`]). The daemon writes
//! `session.prompted` for it, in the job of the writer that asked what is due, and gives the agent's
//! session the text of [`mod@text`] as a prompt, by the way of every prompt that Hive sends. It passes
//! the interceptor as every prompt that nobody typed does, the cache guard among its rules.
//!
//! What a message says was written by an agent. It is text and never a word of the person: the
//! event of the prompt names no actor, as Hive hands it over, so no reader takes the turn for one
//! that the person prompted, and the text says which agent sent it and marks each line that the
//! sender wrote. An answer of the person to an item of the inbox goes to the agent that asked by
//! the inbox, and never as a message.

pub mod address;
pub mod exchange;
pub mod record;
pub mod send;
pub mod text;

#[cfg(test)]
mod tests;

pub use address::Address;
pub use exchange::{Bounds, CEILING, EXCHANGED, Exchange};
pub use record::{Due, Handing, Lost, Messages, Receiver, Stands, State, Stuck, Tells, Why};
pub use send::{Refusal, To, send};
pub use text::{Words, text};
