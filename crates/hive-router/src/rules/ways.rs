//! The ways up that the loaded files give a project, and the one by which a request is placed.
//!
//! Where the files of the projects agree there is one way: the project, and the projects above it.
//! Where two files give a project two places, or two projects stand at one place, there are more, and
//! [`super::files::ways`] makes the levels of each from the router's files that belong to it alone. A
//! session can write such a file, so nobody knows which way is the right one, and a disagreement never
//! gives a request more than the right way does:
//!
//! - The request is routed by each way, and the way of the lowest tier holds. The right way is one of
//!   them, so no wrong one lifts the tier.
//! - The launch waits where nobody can say what that tier runs on: two ways of that tier name different
//!   harnesses, or another way has another dial of that tier, or none, on a harness that the request may
//!   run on. A dial says which model a tier is, so a file could give the lowest tier the dearest model.
//! - A dial that the ways do not all give is left out, so that no budget lowers the work to one.
//! - A way that has no tier or no dial for the request does not answer, and is passed over. Where none
//!   answers the launch waits, and so does a retry that one of the ways has no further rung for.
//!
//! To wait is an answer of its own, [`Answer::Waits`], beside that there are no routes
//! ([`Answer::NoRoutes`]), so that no caller takes the one for the other: work without routes starts as it
//! was asked for.

use hive_core::placement::{DialSetting, Tier};

use super::matcher;
use super::order::Levels;
use crate::contract::{Dial, For, Policy, Request};

/// The most ways that are asked. Files that give a project more are taken as files of which none
/// answers.
pub const MOST: usize = 64;

/// The levels of each way up from a project, those of two ways that say the same once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ways {
    /// The levels: one where the files agree, and none where no way has all its files.
    pub levels: Vec<Levels>,
    /// Whether the files disagree: they give the project more than one way, or another project the place
    /// of this one.
    pub disagree: bool,
}

/// What the ways of a project give a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer<'a> {
    /// The way by which the request is placed.
    By {
        /// Its levels, whose pins are the pins in force.
        levels: &'a Levels,
        /// Its policy.
        policy: Policy,
    },
    /// The files do not disagree about the project, and there is no policy ([`super::files::ways`]).
    NoRoutes,
    /// The files disagree about it, and the launch waits until they agree.
    Waits,
}

impl Ways {
    /// The levels where every way gives the same, and `None` where there are none or the ways differ.
    pub fn agreed(self) -> Option<Levels> {
        let mut ways = self.levels.into_iter();
        ways.next().filter(|_| ways.next().is_none())
    }

    /// The way by which a request is placed (the module doc), each dial costed by `cost`. Where there is
    /// one alone, it holds, whatever the router makes of the request.
    pub fn of(&self, request: &Request, cost: &dyn Fn(&DialSetting) -> u64) -> Answer<'_> {
        let mut policies: Vec<Policy> = (self.levels.iter())
            .map(|levels| levels.policy(cost))
            .collect();
        let held = match policies.len() {
            0 if !self.disagree => return Answer::NoRoutes,
            1 => Some(0),
            _ => lowest(&policies, request),
        };
        let Some(at) = held else {
            return Answer::Waits;
        };
        let known = |dial: &Dial| known(&policies, dial);
        let dials = policies[at].dials.iter().filter(|dial| known(dial));
        let dials = dials.cloned().collect();
        let mut policy = policies.swap_remove(at);
        policy.dials = dials;
        Answer::By {
            levels: &self.levels[at],
            policy,
        }
    }
}

/// Whether every way gives this dial.
fn known(ways: &[Policy], dial: &Dial) -> bool {
    ways.iter()
        .all(|way| way.dial(&dial.harness, dial.tier) == Some(dial))
}

/// The first way of the lowest tier, or `None` where the launch waits.
fn lowest(ways: &[Policy], request: &Request) -> Option<usize> {
    let mut answers = Vec::new();
    for (at, way) in ways.iter().enumerate() {
        let tiered = matcher::tier(way, request).ok()?;
        if on(way, request, tiered.tier).next().is_some() {
            let harness = tiered.route.and_then(|route| route.harness.as_ref());
            let named = (request.for_ == For::Launch).then_some((harness, way.harness.as_ref()));
            answers.push((tiered.tier, named, at));
        }
    }
    let (tier, named, at) = *answers.iter().min_by_key(|(tier, ..)| rank(*tier))?;
    let one_harness = (answers.iter()).all(|other| other.0 != tier || other.1 == named);
    let one_dial = on(&ways[at], request, tier).all(|dial| known(ways, dial));
    (one_harness && one_dial).then_some(at)
}

/// The dials of a tier on the harnesses that a request may run on: any for a launch, and the one that
/// the work runs on already for any other.
fn on<'a>(policy: &'a Policy, request: &'a Request, tier: Tier) -> impl Iterator<Item = &'a Dial> {
    let runs_on = match &request.for_ {
        For::Launch => None,
        For::Worker { placement, .. }
        | For::Rotation { placement, .. }
        | For::Observed { placement } => Some(placement.harness()),
    };
    (policy.dials.iter()).filter(move |dial| {
        dial.tier == tier && runs_on.is_none_or(|harness| dial.harness == *harness)
    })
}

/// Where a tier stands from the least work to the most, by the meaning of the names. What a tier costs
/// is another matter ([`crate::tiers`]).
fn rank(tier: Tier) -> u8 {
    match tier {
        Tier::Bulk => 0,
        Tier::Fast => 1,
        Tier::Standard => 2,
        Tier::Deep => 3,
        Tier::Max => 4,
    }
}
