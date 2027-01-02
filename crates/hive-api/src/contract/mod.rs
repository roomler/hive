//! The contract of the HTTP API: its routes, what they take and what they give, the live stream,
//! the door and the document that is generated from all of it.
//!
//! The API is the only door, also for Hive's own surfaces (`docs/later.md`). The daemon (B14) and
//! the mock server of the test kit both serve this contract, and the command line, the terminal
//! cockpit and the web UI are built against it. Phase 1 reads: every route but the two of the
//! door is a `GET`.
//!
//! # The rule of evolution
//!
//! Every path starts with the major version of the API, `/v1`. The document says what the
//! server's build writes and takes, as the exported schema of an event does. Within one major
//! version a later revision only adds: a name in an answer, a value in an open list, a route, an
//! optional parameter. It never removes or renames one, and it raises [`REVISION`].
//!
//! - **An answer takes a name that it does not know.** Every type of an answer that the contract
//!   defines reads a field that it does not have and drops it, so that a client of an older
//!   revision reads the answer of a newer server.
//! - **A request refuses one.** A query refuses a parameter that its route does not take
//!   ([`query`]), and the type of a body refuses a field that it does not have, so that a mistake
//!   of a client is told and never ignored.
//! - **Every list of values of an answer is open.** Each has the value `other`, which a value of a
//!   later revision is read as. A request cannot name `other`.
//! - **The records of `hive-core` inside a view are closed.** They are the stored form of events
//!   and refuse what they do not know. So a client that reads with these types reads the answers of
//!   its own revision, and it asks `GET /v1/installation` first, whose type holds no such record
//!   and no closed list ([`views::Installation`]).
//! - **A number is exact in every reader.** A whole number in a type of the contract is a `u32` or
//!   smaller, or a `Count` or another type of `hive-core` that states its bounds, none above
//!   2^53 - 1. No type of the contract holds a `u64`, a `usize`, a signed whole number or a float,
//!   because a reader in another language holds a whole number exactly only up to 2^53 - 1.
//!
//! Tests hold each rule for every type that a route of [`routes::ROUTES`] reaches, through the
//! schemas that the types generate and again through the schemas of the document
//! ([`document`]), so that a type that is added later is held to them without being named.

// A check says what it found: no `unwrap`, in the code and in its tests alike. The test in
// `hive-testkit` (`mock_api/words.rs`) holds the messages of `assert!` and `expect`.
#![deny(clippy::unwrap_used)]

pub mod account_order;
pub mod budgets;
pub mod caps;
pub mod command;
pub mod cost;
pub mod cursor;
pub mod document;
pub mod door;
pub mod error;
pub mod findings;
pub mod inbox;
pub mod kept_tasks;
pub mod launch;
pub mod live;
pub mod messages;
pub mod project_moves;
pub mod proof;
pub mod proposals;
pub mod query;
pub mod resource;
pub mod rotation;
pub mod router;
pub mod routes;
pub mod secrets;
pub mod tasks;
pub mod templates;
pub mod transcripts;
pub mod unknown_events;
pub mod views;

#[cfg(test)]
mod evolution;

/// The major version of the API, the one in every path.
pub const MAJOR: u32 = 1;

/// The revision within the major version. It is raised by every change that adds to the contract,
/// in the same change, and it is the `info.version` of the document as `1.<revision>.0`.
pub const REVISION: u32 = 56;

/// What every path starts with.
pub const PREFIX: &str = "/v1";
