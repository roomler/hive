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
//! - A way that has no tier or no dial for the request does not answer, and is passed over, as is one below
//!   a parent that no file declares. Where none answers the launch waits, and so does a retry that one of
//!   the ways has no further rung for.
//!
//! **A router file that never loaded** is a stricter matter. It may hold a pin, and a session can write
//! one into its own checkout. So the launch waits while such a file is in reach on any of the ways: the
//! pins above it are not taken in its place, and no other way answers for its own.
//!
//! To wait is an answer of its own, [`Answer::Waits`], and it says why ([`Why`]), so that no caller takes
//! it for work without routes, which starts as it was asked for.

use core::fmt;

use hive_core::placement::{DialSetting, Tier};
use hive_registry::kinds::project::ProjectPath;
use hive_registry::problem::printable;

use super::matcher;
use super::order::Levels;
use super::stood::Now;
use crate::contract::{Dial, For, Policy, Request};

/// The most ways that are asked. Files that give a project more are taken as files of which none
/// answers.
pub const MOST: usize = 64;

/// The levels of each way up from a project, those of two ways that say the same once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ways {
    /// The levels: one where the files agree.
    pub levels: Vec<Levels>,
    /// Why a launch waits whatever the levels give it, or `None` where they may place it. There are
    /// levels then.
    pub waits: Option<Why>,
}

/// Why a launch waits. Its words write each hidden character of a path as its escape, as a problem does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// A router file in reach never loaded, so nobody knows whether a pin stands in it.
    NeverLoaded {
        /// The file, as the problems of the registry name it.
        file: String,
    },
    /// The session's own checkout leaves its project unknown, and so the pins above it
    /// ([`super::files`]): it has no project file that loaded, or that file declares another project and no
    /// other file declares this one.
    Unknown {
        /// The project file of the checkout, also where none stands there.
        file: String,
    },
    /// No loaded file declares a parent of the project, so nobody knows which pins stand above it.
    Undeclared {
        /// The path of that parent.
        parent: ProjectPath,
    },
    /// The project files disagree about the project, and no way of theirs can be taken.
    Disagree,
    /// No loaded file gives the project the place that it had ([`super::stood`]), so the pins above it
    /// would hold no more. The person says that it moved or is gone, or the files say again what they said.
    Moved {
        /// The path that the project had.
        project: ProjectPath,
        /// Where it stands now.
        now: Now,
    },
    /// The file by which whoever starts work keeps the places of the projects cannot be read, so nobody knows
    /// whether a project has the place that it had.
    Forgotten {
        /// That file.
        file: String,
    },
}

/// The names of a path, joined.
fn joined(path: &ProjectPath) -> String {
    let names: Vec<_> = path.names().iter().map(ToString::to_string).collect();
    printable(&names.join("/"))
}

impl Why {
    /// The file to mend, as the problems of the registry name it, or `None` where no single file is at
    /// fault.
    pub fn file(&self) -> Option<&str> {
        match self {
            Self::NeverLoaded { file } | Self::Unknown { file } | Self::Forgotten { file } => {
                Some(file)
            }
            Self::Undeclared { .. } | Self::Disagree | Self::Moved { .. } => None,
        }
    }
}

impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NeverLoaded { file } => {
                write!(f, "the router file {} never loaded", printable(file))
            }
            Self::Unknown { file } => write!(
                f,
                "Hive reads no declaration of the project of this work in {}",
                printable(file)
            ),
            Self::Forgotten { file } => write!(
                f,
                "Hive cannot read {}, which keeps where the projects stood",
                printable(file)
            ),
            Self::Undeclared { parent } => {
                write!(f, "no project file declares the parent {}", joined(parent))
            }
            Self::Disagree => {
                f.write_str("the project files disagree about where the project stands")
            }
            Self::Moved { project, now } => {
                let project = joined(project);
                match now {
                    Now::At(path) => write!(
                        f,
                        "the project {project} has other projects above it than it had, as {} now",
                        joined(path)
                    )?,
                    Now::Gone => {
                        write!(f, "no project file declares the project {project} any more")?
                    }
                    Now::Open => write!(
                        f,
                        "no project file gives the project {project} the place that it had, and the files do not agree on another"
                    )?,
                }
                f.write_str(
                    ": hive project moves shows it, and the person says there whether it is right",
                )
            }
        }
    }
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
    /// The launch waits until the files change.
    Waits(Why),
}

impl Ways {
    /// The levels where every way gives the same, and `None` where the ways differ or a launch waits.
    pub fn agreed(self) -> Option<Levels> {
        let mut ways = self.levels.into_iter();
        (ways.next()).filter(|_| ways.next().is_none() && self.waits.is_none())
    }

    /// The way by which a request is placed (the module doc), each dial costed by `cost`. Where there is
    /// one alone, it holds, whatever the router makes of the request.
    pub fn of(&self, request: &Request, cost: &dyn Fn(&DialSetting) -> u64) -> Answer<'_> {
        if let Some(why) = &self.waits {
            return Answer::Waits(why.clone());
        }
        let mut policies: Vec<Policy> = (self.levels.iter())
            .map(|levels| levels.policy(cost))
            .collect();
        let held = match policies.len() {
            1 => Some(0),
            _ => lowest(&policies, request),
        };
        let Some(at) = held else {
            return Answer::Waits(Why::Disagree);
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
