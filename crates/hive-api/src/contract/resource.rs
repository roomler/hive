//! The resources of the API, by their word in the glossary: those that phase 1 serves, and those of
//! later phases, reserved by name.
//!
//! A reserved resource owns the path `/v1/<name>` and everything under it from the first version.
//! No other resource takes such a path, and the server answers every request there, after the
//! door, with `501` and the error `not_built`. The document lists the reserved names under
//! `x-hive-reserved`, with their phase, and holds no route for them. Building a reserved resource
//! adds its routes and moves its name from the one list to the other.
//!
//! A resource of a later phase whose routes are built ([`Resource::built`]) is reserved no longer.
//! Its routes are in the table and the document, and a server serves them only where the
//! installation turns its phase on. Until then `GET /v1/installation` does not name it under
//! `serves`, and the server answers each of its routes `501 not_built`, as it does for any route
//! of a resource that it does not serve.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A resource of the API. Serialised as its name in the path: `"runs"`, `"inbox"`, ...
///
/// The list is open: a resource that a later revision adds is read as `other` by a client of this
/// one, so that it can read the `installation` of any server of the same major version.
#[derive(
    Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Resource {
    /// The installation: the home, its node, its version, and the resources it serves.
    Installation,
    /// The actor that the credential of a request stands for.
    Actor,
    /// The project tree.
    Projects,
    /// Runs, and the tree of one run.
    Runs,
    /// Agents, and what one agent used.
    Agents,
    /// Sessions.
    Sessions,
    /// Events, and the live stream of events.
    Events,
    /// Placements: what the router decided for a session, beside what it runs with.
    Placements,
    /// Accounts, with their limits.
    Accounts,
    /// Nodes.
    Nodes,
    /// Cost, grouped as a request asks.
    Cost,
    /// The one-time codes that a page of the web UI hands in for a credential.
    Codes,
    /// Where a page of the web UI hands in its one-time code and gets its credential.
    Open,
    /// The router: what it decided for each session, beside what the session cost.
    Router,
    /// The findings of the analyser: what its detectors found about each run, in the words of each
    /// detector.
    Findings,
    /// The tasks of the runs: those that Hive keeps, and those mirrored from a harness's own list.
    Tasks,
    /// The inbox of needs-you items, with answers and standing rules (phase 2): built, and served
    /// behind the switch of phase 2.
    Inbox,
    /// Reserved: schedules (phase 3).
    Schedules,
    /// The proposals of the analyser and the optimizer, with the person's decision (phase 2): built, and
    /// served by a server that makes proposals.
    Proposals,
    /// The handles of the vault, never a value (phase 2): built, and served behind the switch of
    /// phase 2.
    Secrets,
    /// Reserved: the navigator over the knowledge base (phase 5).
    Search,
    /// The conversations of the sessions, read from the transcripts that their harness keeps
    /// (phase 2): built, and served by a server that reads them.
    Transcripts,
    /// The budgets that the person sets by a command (phase 2): built, and served behind the switch of
    /// phase 2.
    Budgets,
    /// The titles of the sessions, read from the same transcripts (phase 2): built, and served by a
    /// server that reads them.
    Titles,
    /// The projects that moved or are gone, until the person says that it is right (phase 2): built, and
    /// served by a server that keeps the places of the projects.
    #[serde(rename = "project-moves")]
    ProjectMoves,
    /// The templates that the definition files declare and those that Hive ships, with the
    /// confirmation of the person (phase 3): built, and served by a server that carries them out.
    Templates,
    /// The person's word on the order of their accounts: a skip and a new order (phase 2). Built, and
    /// served by a server that writes the order into the accounts file.
    #[serde(rename = "account-order")]
    AccountOrder,
    /// The commands of the tasks that Hive keeps, and the words of a task (phase 2): built, and served by a
    /// server that keeps them.
    #[serde(rename = "kept-tasks")]
    KeptTasks,
    /// The messages between agents (phase 2): built, and served by a server that delivers them.
    Messages,
    /// The events of the log that are not known any more, and the person's word that they looked at them
    /// (phase 2): built, and served by a server that counts them.
    #[serde(rename = "unknown-events")]
    UnknownEvents,
    /// What a rotation of an agent would do now (phase 2): built. A server names it while it carries out
    /// at least one of `agents.rotate` and `sessions.continue`, so not while the setting steer is off. Where `on_rotate`
    /// or `on_continue` of the answer is there, the server carries that one out.
    Rotations,
    /// Every cap that stands, with what was spent of it (phase 2): built, and served by a server that
    /// weighs them.
    Caps,
    /// A resource that this build does not know, from a later revision. It has no path, and a
    /// server never names it.
    #[serde(other)]
    Other,
}

impl Resource {
    /// Every resource that this build knows, served and reserved. [`Resource::Other`] is none of
    /// them.
    pub const ALL: [Self; 32] = [
        Self::Installation,
        Self::Actor,
        Self::Projects,
        Self::Runs,
        Self::Agents,
        Self::Sessions,
        Self::Events,
        Self::Placements,
        Self::Accounts,
        Self::Nodes,
        Self::Cost,
        Self::Codes,
        Self::Open,
        Self::Router,
        Self::Findings,
        Self::Tasks,
        Self::Inbox,
        Self::Schedules,
        Self::Proposals,
        Self::Secrets,
        Self::Search,
        Self::Transcripts,
        Self::Budgets,
        Self::Titles,
        Self::ProjectMoves,
        Self::Templates,
        Self::AccountOrder,
        Self::KeptTasks,
        Self::Messages,
        Self::UnknownEvents,
        Self::Rotations,
        Self::Caps,
    ];

    /// The name of the resource in the path, which is also its name on the wire.
    pub fn name(self) -> &'static str {
        match self {
            Self::Installation => "installation",
            Self::Actor => "actor",
            Self::Projects => "projects",
            Self::Runs => "runs",
            Self::Agents => "agents",
            Self::Sessions => "sessions",
            Self::Events => "events",
            Self::Placements => "placements",
            Self::Accounts => "accounts",
            Self::Nodes => "nodes",
            Self::Cost => "cost",
            Self::Codes => "codes",
            Self::Open => "open",
            Self::Router => "router",
            Self::Findings => "findings",
            Self::Tasks => "tasks",
            Self::Inbox => "inbox",
            Self::Schedules => "schedules",
            Self::Proposals => "proposals",
            Self::Secrets => "secrets",
            Self::Search => "search",
            Self::Transcripts => "transcripts",
            Self::Budgets => "budgets",
            Self::Titles => "titles",
            Self::ProjectMoves => "project-moves",
            Self::Templates => "templates",
            Self::AccountOrder => "account-order",
            Self::KeptTasks => "kept-tasks",
            Self::Messages => "messages",
            Self::UnknownEvents => "unknown-events",
            Self::Rotations => "rotations",
            Self::Caps => "caps",
            Self::Other => "other",
        }
    }

    /// The phase that serves the resource first, or `None` for one this build does not know.
    pub fn phase(self) -> Option<u8> {
        match self {
            Self::Inbox
            | Self::Proposals
            | Self::Secrets
            | Self::Transcripts
            | Self::Budgets
            | Self::Titles
            | Self::ProjectMoves
            | Self::AccountOrder
            | Self::KeptTasks
            | Self::Messages
            | Self::UnknownEvents
            | Self::Rotations
            | Self::Caps => Some(2),
            Self::Schedules | Self::Templates => Some(3),
            Self::Search => Some(5),
            Self::Other => None,
            _ => Some(1),
        }
    }

    /// Whether this build holds the routes of the resource: every resource of phase 1, and those of
    /// later phases that are built, `inbox`, `secrets`, `transcripts`, `budgets`,
    /// `titles`, `project-moves`, `account-order`, `kept-tasks`, `messages`,
    /// `unknown-events`, `proposals`, `rotations` and `caps` of phase 2, and `templates` of phase 3.
    pub fn built(self) -> bool {
        self.phase() == Some(1)
            || matches!(
                self,
                Self::Inbox
                    | Self::Secrets
                    | Self::Transcripts
                    | Self::Budgets
                    | Self::Titles
                    | Self::ProjectMoves
                    | Self::Templates
                    | Self::AccountOrder
                    | Self::KeptTasks
                    | Self::Messages
                    | Self::UnknownEvents
                    | Self::Proposals
                    | Self::Rotations
                    | Self::Caps
            )
    }

    /// Whether the resource is reserved: named now, served by a later phase, and with no route in
    /// this build.
    pub fn reserved(self) -> bool {
        self.phase().is_some_and(|phase| phase > 1) && !self.built()
    }

    /// The resource of this build whose name is `name`, as the first segment of a path after
    /// `/v1` names it. `other` names none.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|resource| resource.name() == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every variant once, through a match that the compiler holds complete, so that a resource
    /// added to the enum and forgotten in [`Resource::ALL`] fails here.
    fn known(resource: Resource) -> bool {
        match resource {
            Resource::Installation
            | Resource::Actor
            | Resource::Projects
            | Resource::Runs
            | Resource::Agents
            | Resource::Sessions
            | Resource::Events
            | Resource::Placements
            | Resource::Accounts
            | Resource::Nodes
            | Resource::Cost
            | Resource::Codes
            | Resource::Open
            | Resource::Router
            | Resource::Findings
            | Resource::Tasks
            | Resource::Inbox
            | Resource::Schedules
            | Resource::Proposals
            | Resource::Secrets
            | Resource::Search
            | Resource::Transcripts
            | Resource::Budgets
            | Resource::Titles
            | Resource::ProjectMoves
            | Resource::Templates
            | Resource::AccountOrder
            | Resource::KeptTasks
            | Resource::Messages
            | Resource::UnknownEvents
            | Resource::Rotations
            | Resource::Caps => true,
            Resource::Other => false,
        }
    }

    #[test]
    fn every_resource_is_written_as_its_name_and_read_back() {
        for resource in Resource::ALL {
            assert!(
                known(resource),
                "{resource:?} is in Resource::ALL but is no resource of this build"
            );
            let text =
                serde_json::to_string(&resource).expect("a value of the test writes as JSON");
            assert_eq!(
                text,
                format!("\"{}\"", resource.name()),
                "Resource::{resource:?} is written otherwise than its name in the path: make the two agree in resource.rs"
            );
            assert_eq!(
                serde_json::from_str::<Resource>(&text)
                    .expect("the JSON of the test reads as its type"),
                resource
            );
            assert_eq!(Resource::named(resource.name()), Some(resource));
        }
        let names: std::collections::BTreeSet<_> = Resource::ALL.iter().map(|r| r.name()).collect();
        assert_eq!(
            names.len(),
            Resource::ALL.len(),
            "two resources share a name in resource.rs, or one is twice in Resource::ALL"
        );
    }

    #[test]
    fn a_resource_of_a_later_revision_is_read_as_other() {
        let read: Resource =
            serde_json::from_str("\"timelines\"").expect("the JSON of the test reads as its type");
        assert_eq!(read, Resource::Other);
        assert_eq!(Resource::named("other"), None);
        assert_eq!(Resource::Other.phase(), None);
        assert!(
            !Resource::Other.reserved(),
            "the name other is no reserved name"
        );
        assert!(
            !Resource::ALL.contains(&Resource::Other),
            "the name other is no name of the list"
        );
    }

    #[test]
    fn the_reserved_resources_are_those_of_later_phases_with_no_route() {
        let reserved: Vec<&str> = Resource::ALL
            .iter()
            .filter(|r| r.reserved())
            .map(|r| r.name())
            .collect();
        assert_eq!(reserved, ["schedules", "search"]);
        let later_and_built: Vec<&str> = Resource::ALL
            .iter()
            .filter(|r| r.built() && r.phase().is_some_and(|phase| phase > 1))
            .map(|r| r.name())
            .collect();
        assert_eq!(
            later_and_built,
            [
                "inbox",
                "proposals",
                "secrets",
                "transcripts",
                "budgets",
                "titles",
                "project-moves",
                "templates",
                "account-order",
                "kept-tasks",
                "messages",
                "unknown-events",
                "rotations",
                "caps"
            ]
        );
        for resource in Resource::ALL.into_iter().filter(|r| r.built()) {
            // The templates have their routes ahead of their phase.
            assert!(
                resource.phase() <= Some(2) || resource == Resource::Templates,
                "{resource:?} has routes in this build, which is of phase 2"
            );
        }
        assert!(
            !Resource::Other.built(),
            "the name other is built by no build"
        );
        for resource in Resource::ALL {
            assert!(
                resource
                    .phase()
                    .is_some_and(|phase| (1..=5).contains(&phase)),
                "{resource:?} names a phase from 1 to 5"
            );
        }
    }
}
