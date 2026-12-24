//! How the person wants their accounts used: the rules beside the order of the accounts
//! (`docs/concepts/account.md`, The order). `hive_router::accounts` decides by them.

use std::collections::BTreeMap;

use hive_core::account::{ProviderName, Share};

/// The person's rules for using their accounts. [`Using::default`] is what holds where the person
/// wrote none.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Using {
    /// How an account is chosen for a new session.
    pub strategy: Strategy,
    /// The share of any window of an account from which on new sessions go to the next account.
    pub new_sessions_until: Share,
    /// The share of any window of an account from which on the agents that run on it are rotated to
    /// the next account.
    pub rotate_at: Share,
    /// What happens before a move from a subscription that is used up to another one of the same
    /// provider, for a provider that [`Self::between_at`] does not name.
    pub between: BetweenSubscriptions,
    /// The same for the providers that the person names.
    pub between_at: BTreeMap<ProviderName, BetweenSubscriptions>,
    /// What happens when the whole order is used up.
    pub when_all_used: WhenAllUsed,
}

impl Using {
    /// What happens before a move between two subscriptions of a provider.
    pub fn between(&self, provider: &ProviderName) -> BetweenSubscriptions {
        self.between_at
            .get(provider)
            .copied()
            .unwrap_or(self.between)
    }
}

impl Default for Using {
    fn default() -> Self {
        Self {
            strategy: Strategy::default(),
            new_sessions_until: Share::at_most_whole(900_000),
            rotate_at: Share::at_most_whole(960_000),
            between: BetweenSubscriptions::default(),
            between_at: BTreeMap::new(),
            when_all_used: WhenAllUsed::default(),
        }
    }
}

/// How an account is chosen for a new session.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Strategy {
    /// The first account of the person's order that has headroom.
    #[default]
    Priority,
    /// The emptiest account, whatever the order.
    MostHeadroom,
}

/// What happens before a move from a subscription that is used up to another one of the same
/// provider.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum BetweenSubscriptions {
    /// The person is asked, once per window, and nothing moves before the answer.
    #[default]
    Ask,
    /// The work goes on there without a question.
    Auto,
    /// The other subscriptions of the provider are skipped.
    Never,
}

/// What happens when the whole order is used up.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum WhenAllUsed {
    /// The work is held until an account has headroom again.
    #[default]
    Wait,
    /// The person is asked.
    Ask,
}
