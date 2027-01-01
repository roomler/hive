//! The person's accounts in the daemon (block B31, `docs/concepts/account.md`): what is known of them
//! at one time ([`known`]), and the question of their order as an item of the inbox ([`raise`]), the
//! person's skips and the newest decision on each account as the log holds them ([`skips`], [`last`]),
//! a new order in the accounts file ([`file`](mod@file)), and the two commands of the person on the order
//! ([`command`]) with their routes ([`serve`]), and the order as a launch takes it ([`launch`]). Which account the work runs on is decided in
//! `hive_router::accounts`, and nothing here decides it.

pub mod command;
pub mod file;
pub mod known;
pub mod last;
pub mod launch;
pub mod raise;
pub mod serve;
pub mod skips;
