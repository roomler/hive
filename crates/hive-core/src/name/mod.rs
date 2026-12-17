//! Names: what the person calls the things that Hive knows, such as a project or a role.
//!
//! A name is 1 to 64 characters: lowercase ASCII letters, digits, `-` and `_`, with a letter or a
//! digit first, and none of the names that Windows reserves for devices, such as `con` or `lpt1`.
//! One spelling per name, so that `Shop` and `shop` cannot be two projects, and a name is safe in a
//! file name on Windows, macOS and Linux. The serialised form is the name.
//!
//! A name of a thing that Hive records is a label and never an id: a project may be renamed, and
//! what refers to such a thing for good uses its id. A definition, such as a role, a swarm, a
//! workflow, a template or a rule of the router, is referred to by its name, because it lives in a
//! file under version control and its name is how that file is found (principle 9 of
//! `docs/architecture.md`).

use core::fmt;

/// The longest name, in characters.
pub const MAX_LEN: usize = 64;

/// Checks a name against the one rule that every name follows.
pub(crate) fn check(text: &str) -> Result<(), NameError> {
    let mut chars = text.chars();
    let first_fits = chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    let rest_fits =
        chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if first_fits && rest_fits && text.len() <= MAX_LEN && !is_reserved(text) {
        Ok(())
    } else {
        Err(NameError)
    }
}

/// The pattern of a name, without what Windows reserves.
pub(crate) const NAME_PATTERN: &str = "[a-z0-9][a-z0-9_-]{0,63}";

/// The pattern of the names that Windows reserves for devices.
pub(crate) const RESERVED_PATTERN: &str = "(?:con|prn|aux|nul|com[0-9]|lpt[0-9])";

/// The schema of every name: 1 to 64 of `a` to `z`, `0` to `9`, `-` and `_`, a letter or a digit
/// first, and none of the names that Windows reserves.
pub(crate) fn name_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    crate::schema::text_except(
        &format!("^{NAME_PATTERN}$"),
        &format!("^{RESERVED_PATTERN}$"),
        1,
        MAX_LEN,
    )
}

/// Whether Windows reserves the name for a device: `con`, `prn`, `aux`, `nul`, and `com` or `lpt`
/// with one digit. Such a name cannot be a file's name there, with any extension.
fn is_reserved(text: &str) -> bool {
    matches!(text, "con" | "prn" | "aux" | "nul")
        || matches!(
            text.as_bytes(),
            [b'c', b'o', b'm', digit] | [b'l', b'p', b't', digit] if digit.is_ascii_digit()
        )
}

/// Defines a name type: a newtype over a checked name with its text and serde.
///
/// A later step that needs a name type of its own names it with `pub(crate) use define_name;`.
macro_rules! define_name {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
        #[serde(try_from = "String", into = "String")]
        #[schemars(schema_with = "crate::name::name_schema")]
        pub struct $name(String);

        impl $name {
            /// The name as text.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl core::fmt::Display for $name {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl core::fmt::Debug for $name {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "{}({:?})", stringify!($name), self.0)
            }
        }

        impl core::str::FromStr for $name {
            type Err = $crate::name::NameError;

            fn from_str(text: &str) -> Result<Self, $crate::name::NameError> {
                $crate::name::check(text).map(|()| Self(text.to_owned()))
            }
        }

        impl TryFrom<String> for $name {
            type Error = $crate::name::NameError;

            fn try_from(text: String) -> Result<Self, $crate::name::NameError> {
                $crate::name::check(&text).map(|()| Self(text))
            }
        }

        impl From<$name> for String {
            fn from(name: $name) -> Self {
                name.0
            }
        }
    };
}
pub(crate) use define_name;

define_name! {
    /// The name of a project within its parent, such as `shop-backend`. The project tree gives its
    /// full path.
    ProjectName
}

define_name! {
    /// The name of a run within its project, such as `export-214`. With the project it is the
    /// run's address, and it is never given to another run of that project.
    RunName
}

define_name! {
    /// The name of a role: a reusable description of a kind of agent, such as `reviewer`.
    RoleName
}

define_name! {
    /// The name of an agent within its run, such as `developer-2`. It stays across rotations.
    AgentName
}

define_name! {
    /// The name of a harness: an agent program that Hive drives from outside, such as
    /// `claude-code`.
    HarnessName
}

define_name! {
    /// The name of a swarm: a team formation that a run can take, such as `feature-delivery`.
    SwarmName
}

define_name! {
    /// The name of a workflow: a declared graph of steps that a run can follow, such as
    /// `daily-import`.
    WorkflowName
}

define_name! {
    /// The name of a step within its workflow, such as `review`. It names a step of the workflow's
    /// graph, and not a step inside a turn, which has a [`StepId`](crate::id::StepId).
    WorkflowStepName
}

define_name! {
    /// The name of a template: a reusable definition of a unit that Hive places in a run's graph or
    /// on an interceptor point, such as `second-opinion`.
    TemplateName
}

define_name! {
    /// The name of a schedule: a rule that starts runs or prompts an existing agent at set times.
    /// It is unique within the project whose files declare the schedule, and among the
    /// installation's own schedules, so an actor that is a schedule names that project beside it,
    /// or none for one of the installation's own ([`Actor`](crate::actor::Actor)). In a run that
    /// project is the run's or an ancestor of it: the types hold no tree, so they admit for a
    /// schedule what holds for a rule.
    ScheduleName
}

define_name! {
    /// The name of a rule that acts without a person: a rule of the router, a loop, a rule of a
    /// workflow, a standing rule of the inbox, an interceptor rule, or a project's rule for ticket
    /// events. It is unique within the project whose files declare the rule, and among the
    /// installation's own rules, so an actor that is a rule names that project beside it, or none
    /// for one of the installation's own ([`Actor`](crate::actor::Actor)). In a run that project is
    /// the run's or an ancestor of it, since a rule of a parent acts in the runs of its children.
    RuleName
}

define_name! {
    /// The name the person gave a thing in a landscape file: a landscape, a node, a VPN or a
    /// tunnel, such as `app-vm` or `corp`. It is never a host name or an address, which stay in
    /// the file (`docs/concepts/node-and-landscape.md`).
    LandscapeName
}

define_name! {
    /// The name of a job of Hive's own, which the scheduler runs at its times, such as `retention`
    /// or `limits` (`docs/concepts/scheduler.md`). It is unique among the jobs of a build, and a
    /// timer names the job that runs when it fires.
    JobName
}

define_name! {
    /// What a job of Hive keys a timer by, past where the timer stands, such as the turn after
    /// which a session is idle: at most one timer of a job is live for one place and one key.
    TimerKey
}

/// Why a text is not a name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NameError;

impl fmt::Display for NameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "a name is 1 to 64 of a-z, 0-9, - and _, with a letter or a digit first, \
             and not a name that Windows reserves, such as con",
        )
    }
}

impl std::error::Error for NameError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{config, name_text};
    use proptest::prelude::*;

    #[test]
    fn a_name_is_written_as_itself() {
        let project: ProjectName = "shop-backend".parse().unwrap();
        assert_eq!(
            serde_json::to_string(&project).unwrap(),
            r#""shop-backend""#
        );
        assert_eq!(
            serde_json::from_str::<ProjectName>(r#""shop-backend""#).unwrap(),
            project
        );
        assert_eq!(format!("{project:?}"), r#"ProjectName("shop-backend")"#);
        for text in ["a", "9", "project-media", "worker_3", &"x".repeat(64)] {
            assert!(check(text).is_ok(), "{text}");
        }
    }

    #[test]
    fn a_name_has_one_spelling() {
        for text in [
            "",
            "Node-a",
            "-a",
            "_a",
            "node a",
            "node.a",
            "node/a",
            "nodé",
            &"x".repeat(65),
        ] {
            assert!(text.parse::<AgentName>().is_err(), "{text:?}");
        }
        assert!(serde_json::from_str::<RoleName>(r#""Reviewer""#).is_err());
    }

    #[test]
    fn a_name_that_windows_reserves_is_refused() {
        let mut reserved = vec!["con".to_owned(), "prn".into(), "aux".into(), "nul".into()];
        for digit in 0..=9 {
            reserved.extend([format!("com{digit}"), format!("lpt{digit}")]);
        }
        for text in &reserved {
            assert!(text.parse::<ProjectName>().is_err(), "{text}");
        }
        assert_eq!(reserved.len(), 24);
        for text in ["cons", "con-1", "com", "com10", "lpt", "nul_", "auxiliary"] {
            assert!(text.parse::<ProjectName>().is_ok(), "{text}");
        }
    }

    /// The name of a rule names every kind of rule that acts without a person, a rule of a
    /// workflow among them, which starts the run of a step as the actor of `run.started`.
    #[test]
    fn the_name_of_a_rule_names_every_rule_that_acts() {
        let schema = crate::schema::event().to_value();
        let described = schema["$defs"]["RuleName"]["description"]
            .as_str()
            .unwrap()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        for rule in [
            "a rule of the router",
            "a loop",
            "a rule of a workflow",
            "a standing rule of the inbox",
            "an interceptor rule",
            "a project's rule for ticket events",
        ] {
            assert!(
                described.contains(rule),
                "the doc of RuleName does not name {rule:?}. Name every rule that can be an actor in the doc of RuleName in src/name/mod.rs"
            );
        }
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn a_name_survives_its_text(text in name_text()) {
            let name: HarnessName = text.parse().unwrap();
            let json = serde_json::to_string(&name).unwrap();
            prop_assert_eq!(serde_json::from_str::<HarnessName>(&json).unwrap(), name);
        }
    }
}

#[cfg(test)]
mod scope;
