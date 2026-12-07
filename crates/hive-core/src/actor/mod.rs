//! The actor: who caused a command or an answer.
//!
//! Every command and every answer records its actor (`docs/later.md`, an actor on everything).
//! With one person the actor of a person's command is always that person. The field is there so
//! that the record still reads true when there are several.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::id::{AgentId, PersonId};
use crate::name::{RuleName, ScheduleName};

/// Who caused a command or an answer: a person, an agent, a schedule or a rule.
///
/// Serialised with its kind beside what names it: `{"kind":"person","person":"<id>"}`,
/// `{"kind":"agent","agent":"<id>"}`, `{"kind":"schedule","schedule":"<name>"}` or
/// `{"kind":"rule","rule":"<name>"}`.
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
        /// The schedule.
        schedule: ScheduleName,
    },
    /// A rule that decided without a person, such as a standing rule of the inbox.
    Rule {
        /// The rule.
        rule: RuleName,
    },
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
                },
                r#"{"kind":"schedule","schedule":"nightly-import"}"#.to_owned(),
            ),
            (
                Actor::Rule {
                    rule: "read-only-yes".parse().unwrap(),
                },
                r#"{"kind":"rule","rule":"read-only-yes"}"#.to_owned(),
            ),
        ];
        for (actor, json) in cases {
            assert_eq!(serde_json::to_string(&actor).unwrap(), json);
            assert_eq!(serde_json::from_str::<Actor>(&json).unwrap(), actor);
        }
    }

    #[test]
    fn an_actor_names_who_it_is() {
        for json in [
            r#"{"kind":"person"}"#,
            r#"{"kind":"system"}"#,
            r#"{"kind":"rule","rule":"read-only-yes","note":"x"}"#,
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
