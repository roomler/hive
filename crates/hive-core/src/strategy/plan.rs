//! Generators of plans, their needs and their estimates.

use core::num::NonZeroU32;

use proptest::option::of;
use proptest::prelude::*;

use crate::id::{ExternalId, NodeId};
use crate::plan::{
    BriefLine, DefinitionVersion, Estimate, EstimateRange, Input, Need, NeedKind,
    PlanDecisionFields, ProposedPlanFields, ShapeSource,
};
use crate::time::Duration;

use super::{body_ref, decider, every, external_id, handle, id, money, name, shape, timestamp};

/// Any source of a shape.
pub fn shape_source() -> impl Strategy<Value = ShapeSource> {
    let version = prop_oneof![
        (1..20u32).prop_map(|n| ExternalId::try_from(n.to_string()).unwrap()),
        external_id(),
    ]
    .prop_map(DefinitionVersion::new);
    prop_oneof![
        of(version).prop_map(|version| ShapeSource::Matched { version }),
        body_ref().prop_map(|draft| ShapeSource::Drafted { draft }),
    ]
}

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

/// The fields of a proposed plan, which may break its rules: a version where it does not fit, and
/// inputs out of order or twice.
pub fn any_proposed_plan_fields() -> impl Strategy<Value = ProposedPlanFields> {
    let line = (every(), every(), body_ref()).prop_map(|(part, origin, text)| BriefLine {
        part,
        origin,
        text,
    });
    let input = (
        prop::sample::select(vec!["episode", "publish_at", "season"]),
        body_ref(),
    )
        .prop_map(|(name, value)| Input {
            name: name.parse().unwrap(),
            value,
        });
    let inputs =
        (proptest::collection::vec(input, 0..3), any::<bool>()).prop_map(|(mut inputs, sort)| {
            if sort {
                inputs.sort_by(|a, b| a.name.cmp(&b.name));
                inputs.dedup_by(|a, b| a.name == b.name);
            }
            inputs
        });
    let need = (need_kind(), any::<bool>()).prop_map(|(need, ready)| Need { need, ready });
    let head = (
        proptest::collection::vec(line, 0..3),
        shape(),
        shape_source(),
    );
    let rest = (
        inputs,
        proptest::collection::vec(need, 0..3),
        estimate(),
        any::<bool>(),
    );
    (head, rest).prop_map(
        |((brief, shape, source), (inputs, needs, estimate, over_budget))| ProposedPlanFields {
            brief,
            shape,
            source,
            inputs,
            needs,
            estimate,
            over_budget,
        },
    )
}

/// The fields of a decision on a plan, which may be a rule's edit.
pub fn any_plan_decision_fields() -> impl Strategy<Value = PlanDecisionFields> {
    (decider(), timestamp(), every()).prop_map(|(by, at, verdict)| PlanDecisionFields {
        by,
        at,
        verdict,
    })
}
