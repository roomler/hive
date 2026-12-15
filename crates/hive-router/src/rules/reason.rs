//! The reason of a placement: what chose each part, for what the placement is for (the table of
//! the doc of `Router`).

use hive_core::event::placement::Chosen;
use hive_core::placement::{DialSetting, Reason};

use super::constraints::{Budgeted, Harness, Place};
use super::matcher::Tiered;

/// The placement and its reason, from the parts that the steps of the router chose.
///
/// The tier's source is the matcher's, and the budget names the tier it lowered. The harness, the
/// account, the node and the workspace carry the sources that their steps gave, which are none for
/// an observed session. A reason that names no source of the account names no account, so the
/// placement keeps the rules of a chosen `Placement` by construction.
pub fn of(
    tiered: &Tiered<'_>,
    harness: &Harness,
    budgeted: &Budgeted,
    place: &Place,
    dial: (DialSetting, Option<DialSetting>),
) -> Chosen {
    let (model, effort) = dial;
    Chosen {
        harness: harness.name.clone(),
        node: place.node,
        workspace: place.workspace,
        tier: budgeted.tier,
        model,
        effort,
        account: place.account.clone(),
        reason: Reason {
            harness: harness.source.clone(),
            tier: tiered.source.clone(),
            downgraded_from: budgeted.downgraded_from,
            account: place.account_source.clone(),
            node: place.node_source.clone(),
            workspace: place.workspace_source,
        },
    }
}
