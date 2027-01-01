//! The newest decision of the router on each account, as the log holds it ([`Lasts`], a projection of
//! `placement.decided`): why the last placement chose its account, with the accounts that were passed over
//! for it.
//!
//! It holds one decision for each account that the router ever chose, whatever became of the session, so it
//! stays as small as the list of the person's accounts while the runs fold out of memory.

use std::collections::BTreeMap;

use hive_api::contract::views::LastPlacement;
use hive_core::event::{Data, ReadEvent};
use hive_core::id::AccountId;
use hive_core::placement::AccountRef;
use hive_store::contract::{Projection, Reads, Stored};

/// The kinds that [`Lasts`] reads.
pub const KINDS: &[&str] = &["placement.decided"];

/// The newest decision on each account of the person's list.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Lasts(BTreeMap<AccountId, LastPlacement>);

impl Lasts {
    /// The newest decision that chose an account.
    pub fn of(&self, account: AccountId) -> Option<&LastPlacement> {
        self.0.get(&account)
    }
}

impl Projection for Lasts {
    fn name(&self) -> &'static str {
        "accounts_last"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(KINDS)
    }

    fn apply(&mut self, stored: &Stored) {
        let Some((account, last)) = decision(stored) else {
            return;
        };
        let newest = self.0.get(&account);
        if newest.is_none_or(|held| (held.at, held.event) <= (last.at, last.event)) {
            self.0.insert(account, last);
        }
    }

    /// The text that comes again stands for its id. Where it says another thing than a decision that is held
    /// here, an earlier one may be the newest now, which is not known here, and the log is read again.
    fn replace(&mut self, stored: &Stored) -> bool {
        let again = stored.event.id();
        let held = (self.0.iter()).find(|(_, last)| last.event.as_bytes() == again.as_bytes());
        if let Some((account, last)) = held {
            return decision(stored).is_some_and(|(of, now)| of == *account && now == *last);
        }
        self.apply(stored);
        true
    }

    fn reset(&mut self) {
        self.0.clear();
    }
}

/// The account that a decision chose, and the decision.
fn decision(stored: &Stored) -> Option<(AccountId, LastPlacement)> {
    let ReadEvent::Read(event) = &stored.event else {
        return None;
    };
    let Data::PlacementDecided(decided) = &event.data else {
        return None;
    };
    let Some(AccountRef::Listed { account }) = decided.placement.account else {
        return None;
    };
    let last = LastPlacement {
        event: event.id,
        at: event.at,
        session: event.session?,
        decided: decided.clone(),
    };
    Some((account, last))
}
