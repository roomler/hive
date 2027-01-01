//! The person's accounts in the daemon (block B31, `docs/concepts/account.md`): what is known of them
//! at one time ([`known`]), and the question of their order as an item of the inbox ([`raise`]). Which
//! account the work runs on is decided in `hive_router::accounts`, and nothing here decides it.

pub mod known;
pub mod raise;
