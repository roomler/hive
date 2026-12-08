//! Generators of plans, their needs and their estimates.

use core::num::NonZeroU32;

use proptest::option::of;
use proptest::prelude::*;

use crate::event::plan;
use crate::id::{ExternalId, NodeId};
use crate::needs::NeedsYouOption;
use crate::plan::{
    BriefLine, DefinitionVersion, Estimate, EstimateRange, Input, Need, NeedKind,
    PlanDecisionFields, ProposedPlan, ProposedPlanFields, ShapeSource,
};
use crate::time::Duration;

use super::event::{Generator, kind};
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
        name().prop_map(|role| NeedKind::Role { role }),
        Just(NeedKind::Account {}),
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
/// inputs out of order or twice. Its lines and inputs come from anywhere.
pub fn any_proposed_plan_fields() -> impl Strategy<Value = ProposedPlanFields> {
    let line = (every(), every(), body_ref()).prop_map(|(part, origin, text)| BriefLine {
        part,
        origin,
        text,
    });
    let input = (
        prop::sample::select(vec!["episode", "publish_at", "season"]),
        every(),
        body_ref(),
    )
        .prop_map(|(name, origin, value)| Input {
            name: name.parse().unwrap(),
            origin,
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
        any::<bool>(),
    );
    (head, rest).prop_map(
        |((brief, shape, source), (inputs, needs, estimate, over_budget, over_threshold))| {
            ProposedPlanFields {
                brief,
                shape,
                source,
                inputs,
                needs,
                estimate,
                over_budget,
                over_threshold,
            }
        },
    )
}

/// Anything a question of the interview may be about: a heading of the brief or an input.
pub fn question_about() -> impl Strategy<Value = plan::QuestionAbout> {
    prop_oneof![
        every().prop_map(|part| plan::QuestionAbout::Brief { part }),
        prop::sample::select(vec!["episode", "publish_at", "season"]).prop_map(|name| {
            plan::QuestionAbout::Input {
                name: name.parse().unwrap(),
            }
        }),
    ]
}

/// The generators of the data of the plan family. A matched shape names its version where it
/// has one, and a question recommends one of its options.
pub(super) fn plan_kinds() -> Vec<Generator> {
    let matched = (shape(), shape_source())
        .prop_map(|(shape, source)| plan::Matched { shape, source })
        .prop_filter("a version that does not fit the shape", |matched| {
            !matches!(&matched.source, crate::plan::ShapeSource::Matched { version }
                if version.is_some() == matches!(matched.shape, crate::spine::Shape::OneAgent {}))
        });
    let checked = any_proposed_plan_fields().prop_filter_map("a plan breaks a rule", |fields| {
        ProposedPlan::new(fields).ok()
    });
    let option = (body_ref(), body_ref()).prop_map(|(text, then)| NeedsYouOption { text, then });
    let asked = (
        (1..8_u32, question_about(), body_ref()),
        proptest::collection::vec(option, 1..4),
        0..4_u32,
    )
        .prop_filter("a recommendation past the options", |(_, options, at)| {
            (*at as usize) < options.len()
        })
        .prop_map(
            |((number, about, question), options, recommended)| plan::QuestionAsked {
                number: number.try_into().unwrap(),
                about,
                question,
                options,
                recommended,
            },
        );
    let answered = (
        1..8_u32,
        proptest::option::of(0..4_u32),
        proptest::option::of(body_ref()),
    )
        .prop_filter("an answer says nothing", |(_, choice, text)| {
            choice.is_some() || text.is_some()
        })
        .prop_map(|(number, choice, text)| plan::QuestionAnswered {
            number: number.try_into().unwrap(),
            choice,
            text,
        });
    let approved = any::<bool>().prop_map(|edited| plan::Approved { edited });
    vec![
        kind(matched),
        kind(checked),
        kind(asked),
        kind(answered),
        kind(approved),
        kind(Just(plan::Rejected {})),
    ]
}

/// The fields of a decision on a plan, which may be a rule's edit.
pub fn any_plan_decision_fields() -> impl Strategy<Value = PlanDecisionFields> {
    (decider(), timestamp(), every()).prop_map(|(by, at, verdict)| PlanDecisionFields {
        by,
        at,
        verdict,
    })
}
