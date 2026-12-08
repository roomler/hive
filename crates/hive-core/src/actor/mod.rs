//! The actor: who caused a command or an answer.
//!
//! Every command and every answer records its actor (`docs/later.md`, an actor on everything).
//! With one person the actor of a person's command is always that person. The field is there so
//! that the record still reads true when there are several.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::id::{AgentId, PersonId, ProjectId};
use crate::name::{RuleName, ScheduleName};

/// Who caused a command or an answer: a person, an agent, a schedule or a rule.
///
/// A schedule and a rule are named by their names, which are unique only within the project whose
/// files declare them and among the installation's own. So each names that project beside its
/// name, or none for one of the installation's own, and an event outside any run still says whose
/// schedule or rule acted. Where the event sits in a run, that project is the run's project or an
/// ancestor of it, since a definition goes down the project tree and a rule that a parent declares
/// acts in the runs of its children, or none for one of the installation's own. The types hold no
/// project tree, so no check of an event holds that: the projection, which has the tree, reports
/// an actor whose project is neither the run's nor an ancestor of it.
///
/// Serialised with its kind beside what names it: `{"kind":"person","person":"<id>"}`,
/// `{"kind":"agent","agent":"<id>"}`, `{"kind":"schedule","schedule":"<name>","project":"<id>"}` or
/// `{"kind":"rule","rule":"<name>","project":null}`.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Actor {
    /// A person, through any surface of the API.
    Person {
        /// The person.
        person: PersonId,
    },
    /// An agent, through the toolbelt or a message.
    Agent {
        /// The agent.
        agent: AgentId,
    },
    /// A schedule that fired.
    Schedule {
        /// The schedule, by its name in the project that declares it.
        schedule: ScheduleName,
        /// The project whose files declare the schedule, or `None` for a schedule of the
        /// installation's own. It scopes the schedule's name.
        project: Option<ProjectId>,
    },
    /// A rule that decided without a person, such as a standing rule of the inbox.
    Rule {
        /// The rule, by its name in the project that declares it.
        rule: RuleName,
        /// The project whose files declare the rule, or `None` for a rule of the installation's
        /// own. It scopes the rule's name.
        project: Option<ProjectId>,
    },
}

impl Actor {
    /// The project that declares a schedule or a rule that is the actor, or `None` for a person,
    /// an agent, and a schedule or a rule of the installation's own.
    pub const fn project(&self) -> Option<ProjectId> {
        match self {
            Self::Schedule { project, .. } | Self::Rule { project, .. } => *project,
            Self::Person { .. } | Self::Agent { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{actor, assert_covers, config, kinds_without_fields};
    use proptest::prelude::*;

    const PERSON: &str = "019af463-8f9b-7001-8203-040506070809";

    #[test]
    fn an_actor_is_written_with_its_kind() {
        let cases = [
            (
                Actor::Person {
                    person: PERSON.parse().unwrap(),
                },
                format!(r#"{{"kind":"person","person":"{PERSON}"}}"#),
            ),
            (
                Actor::Agent {
                    agent: PERSON.parse().unwrap(),
                },
                format!(r#"{{"kind":"agent","agent":"{PERSON}"}}"#),
            ),
            (
                Actor::Schedule {
                    schedule: "nightly-import".parse().unwrap(),
                    project: Some(PERSON.parse().unwrap()),
                },
                format!(
                    r#"{{"kind":"schedule","schedule":"nightly-import","project":"{PERSON}"}}"#
                ),
            ),
            (
                Actor::Rule {
                    rule: "read-only-yes".parse().unwrap(),
                    project: None,
                },
                r#"{"kind":"rule","rule":"read-only-yes","project":null}"#.to_owned(),
            ),
        ];
        for (actor, json) in cases {
            assert_eq!(serde_json::to_string(&actor).unwrap(), json);
            assert_eq!(serde_json::from_str::<Actor>(&json).unwrap(), actor);
        }
    }

    /// A schedule and a rule name the project that declares them, and a person and an agent none.
    #[test]
    fn a_schedule_and_a_rule_name_their_project() {
        let project: ProjectId = PERSON.parse().unwrap();
        let rule: RuleName = "read-only-yes".parse().unwrap();
        let schedule: ScheduleName = "nightly-import".parse().unwrap();
        for (actor, expected) in [
            (
                Actor::Rule {
                    rule: rule.clone(),
                    project: Some(project),
                },
                Some(project),
            ),
            (
                Actor::Rule {
                    rule,
                    project: None,
                },
                None,
            ),
            (
                Actor::Schedule {
                    schedule,
                    project: Some(project),
                },
                Some(project),
            ),
            (
                Actor::Person {
                    person: PERSON.parse().unwrap(),
                },
                None,
            ),
            (
                Actor::Agent {
                    agent: PERSON.parse().unwrap(),
                },
                None,
            ),
        ] {
            assert_eq!(actor.project(), expected, "{actor:?}");
        }
    }

    #[test]
    fn an_actor_names_who_it_is() {
        for json in [
            r#"{"kind":"person"}"#,
            r#"{"kind":"system"}"#,
            r#"{"kind":"rule","rule":"read-only-yes","project":null,"note":"x"}"#,
            r#"{"kind":"agent","agent":"019af463-8f9b-7001-8203-040506070809","project":null}"#,
        ] {
            assert!(serde_json::from_str::<Actor>(json).is_err(), "{json}");
        }
        assert!(kinds_without_fields::<Actor>().is_empty());
        assert_covers(actor());
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn an_actor_survives_its_text(actor in actor()) {
            let json = serde_json::to_string(&actor).unwrap();
            prop_assert_eq!(serde_json::from_str::<Actor>(&json).unwrap(), actor);
        }
    }
}
