//! Generators of plans, their needs and their estimates.

use core::num::NonZeroU32;

use proptest::prelude::*;

use crate::id::NodeId;
use crate::plan::{Estimate, EstimateRange, NeedKind};
use crate::time::Duration;

use super::{handle, id, money, name};

/// Anything a run may need.
pub fn need_kind() -> impl Strategy<Value = NeedKind> {
    prop_oneof![
        name().prop_map(|connector| NeedKind::Connector { connector }),
        handle().prop_map(|handle| NeedKind::Handle { handle }),
        id(NodeId::new).prop_map(|node| NeedKind::Node { node }),
        (id(NodeId::new), name()).prop_map(|(from, connector)| NeedKind::Route { from, connector }),
    ]
}

/// Any estimate.
pub fn estimate() -> impl Strategy<Value = Estimate> {
    let sorted = |[a, b]: [u64; 2]| if a <= b { [a, b] } else { [b, a] };
    let cost = [money(), money()].prop_map(|[a, b]| {
        let (low, high) = if a <= b { (a, b) } else { (b, a) };
        EstimateRange::new(low, high).unwrap()
    });
    let time = [0..1u64 << 40, 0..1u64 << 40].prop_map(move |millis| {
        let [low, high] = sorted(millis).map(|ms| Duration::from_millis(ms).unwrap());
        EstimateRange::new(low, high).unwrap()
    });
    prop_oneof![
        Just(Estimate::NoHistory {}),
        (1..50u32, cost, time).prop_map(|(runs, cost, time)| Estimate::History {
            runs: NonZeroU32::new(runs).unwrap(),
            cost,
            time,
        }),
    ]
}
