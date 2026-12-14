//! The kinds of definition file. Each module named below is a folder that belongs to one block of
//! the build plan, and `plan/owners.toml` says which.
//!
//! [`every`] lists every kind of the build, one line each: the kinds that are built, and for each
//! kind that a later block builds, a [`Later`] with its block and its patterns. A block changes its
//! own line from `.later(...)` to `.with(...)` when it builds its kind, and changes no other line.
//! A comment naming the block stands above each line, so that two blocks that change their lines
//! side by side do not touch one another's.

pub mod accounts;
pub mod connector;
pub mod landscape;
pub mod prices;
pub mod project;
pub mod role;
pub mod router;
pub mod sanitizer;
pub mod schedule;
pub mod swarm;
pub mod template;
pub mod workflow;

use crate::file::Scope::{Installation, Project};
use crate::kind::{Kinds, Later, Pattern};

/// Every kind of this build.
pub fn every() -> Kinds {
    Kinds::new()
        // B11
        .with(project::ProjectKind)
        // B11
        .with(router::RouterKind)
        // B11
        .with(role::RoleKind)
        // B11
        .with(prices::PricesKind)
        // B31
        .later(Later {
            kind: "accounts",
            block: "B31",
            patterns: &[Pattern {
                scope: Installation,
                glob: "accounts.toml",
            }],
            personal: true,
        })
        // B55
        .later(Later {
            kind: "connector",
            block: "B55",
            patterns: &[Pattern {
                scope: Installation,
                glob: "connectors.toml",
            }],
            personal: false,
        })
        // B54
        .later(Later {
            kind: "landscape",
            block: "B54",
            patterns: &[Pattern {
                scope: Installation,
                glob: "landscapes/*.toml",
            }],
            personal: true,
        })
        // B30
        .later(Later {
            kind: "sanitizer",
            block: "B30",
            patterns: &[
                Pattern {
                    scope: Installation,
                    glob: "sanitizer.toml",
                },
                Pattern {
                    scope: Project,
                    glob: "sanitizer.toml",
                },
            ],
            personal: false,
        })
        // B47
        .later(Later {
            kind: "schedule",
            block: "B47",
            patterns: &[
                Pattern {
                    scope: Installation,
                    glob: "schedules.toml",
                },
                Pattern {
                    scope: Project,
                    glob: "schedules.toml",
                },
            ],
            personal: false,
        })
        // B43
        .later(Later {
            kind: "swarm",
            block: "B43",
            patterns: &[
                Pattern {
                    scope: Installation,
                    glob: "swarms/*.yaml",
                },
                Pattern {
                    scope: Project,
                    glob: "swarms/*.yaml",
                },
            ],
            personal: false,
        })
        // B46
        .later(Later {
            kind: "template",
            block: "B46",
            patterns: &[
                Pattern {
                    scope: Installation,
                    glob: "templates/*.yaml",
                },
                Pattern {
                    scope: Project,
                    glob: "templates/*.yaml",
                },
            ],
            personal: false,
        })
        // B44
        .later(Later {
            kind: "workflow",
            block: "B44",
            patterns: &[
                Pattern {
                    scope: Installation,
                    glob: "workflows/*.yaml",
                },
                Pattern {
                    scope: Project,
                    glob: "workflows/*.yaml",
                },
            ],
            personal: false,
        })
}
