//! The cache and the context of a session (`docs/concepts/cache.md`).
//!
//! This folder holds no projection of its own. A cold start is an amount of cost, so the clocks
//! run inside the projection of cost, which takes each request once: [`clock`] is the rule that it
//! applies, request by request. [`view`] reads the cache of a session as its card shows it, and
//! [`context`] its context over time, its compactions and the distribution per role.
//!
//! The clock is kept for each model of a session, since a provider keeps a cache for each model:
//! a request of another model finds the cache of its own model as the last request of that model
//! left it. A session's card shows one clock, the clock that a request of the session moved last,
//! whichever its model ([`view`]): a request that touches no cache, such as a call of another
//! model that the harness makes between turns, leaves the card as it was. Where a session keeps
//! to one model, as every sample does, it has one clock. The page names other
//! causes of a cold cache: an account, a tool set or a prompt layer that changed, a compaction, an
//! effort. The clock counts none of them as a cold start, as the reading of the test kit does not:
//! a request after them pays for what it writes in its own cost, and naming the cause is the
//! analyser's (B20).

pub mod clock;
pub mod context;
pub mod view;
