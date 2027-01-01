//! The person's accounts as the hub and a job of its writer look at them (`crate::accounts::known`): a launch takes
//! their order by it (`spawned.rs`), and the tick closes the items of the order that ask nothing any more.
//!
//! An item asks about one period of a window. It goes with its deadline as every other one does
//! (`hive_orch::inbox::due`). What ends it before that stands in no item: the reading that began the window anew, the
//! skip of the account that it would move to, the account that left the file. So the tick asks the projections for
//! it ([`ByOrder::closes`]). An item that stood on would be answered for nothing.

use std::sync::Arc;

use hive_core::event::Event;
use hive_core::time::Timestamp;
use hive_orch::inbox::record::Inbox;
use hive_store::projections::limits::{Known as Listed, Limits};

use super::turn::Apart;
use super::{Followers, World, one_of};
use crate::accounts::known::{Look, over};
use crate::accounts::raise::closed;
use crate::accounts::skips::Skips;
use crate::daemon::inbox::{Around, Unwritten};
use crate::daemon::router::Routing;

/// Looks at the accounts of `world` at `now`, by the rules of `routing` and by what `followers` hold of them.
pub(super) fn looked<T>(
    followers: &Followers,
    (world, routing): (&World, &Routing),
    now: Timestamp,
    asks: impl FnOnce(&Look<'_>) -> T,
) -> T {
    let listed = Listed {
        accounts: &world.accounts,
        profiles: &world.profiles,
    };
    let (limits, skips) = (one_of::<Limits>(followers), one_of::<Skips>(followers));
    asks(&Look::new(now, &routing.using, listed, limits, skips))
}

/// What a job of the writer looks at the accounts by.
pub(super) struct ByOrder {
    pub(super) followers: Apart,
    pub(super) world: Arc<World>,
    pub(super) routing: Arc<Routing>,
}

impl ByOrder {
    /// The events that close each item of `inbox`, the writer's own copy, that asks about the order and is over at
    /// `now` before its deadline.
    pub(super) fn closes(
        &self,
        inbox: &Inbox,
        now: Timestamp,
        words: &Around<'_>,
    ) -> Result<Vec<Event>, Unwritten> {
        let over = looked(
            &self.followers.lock(),
            (&self.world, &self.routing),
            now,
            |look| over(look, inbox),
        );
        over.into_iter().map(|one| closed(one, words)).collect()
    }
}
