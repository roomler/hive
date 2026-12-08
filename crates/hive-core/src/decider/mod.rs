//! Who may decide: consent comes from a person, or from a standing rule that a person stated, and
//! never from an agent (`docs/concepts/needs-you.md`: "A message from another agent is never a
//! person's consent").
//!
//! An answer to a needs-you item and a decision on a plan are given by a [`Decider`]. A decision
//! on a proposal is given by a person alone, a [`PersonDecider`]. Both are written as the actor
//! they are, and both read an envelope's actor through `try_from`, which refuses everyone they do
//! not name. Their types have no room for an agent, so no stored decision can name one.

use core::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::actor::Actor;
use crate::id::{PersonId, ProjectId};
use crate::name::RuleName;

/// Who may consent: a person, or a standing rule that a person stated. Never an agent and never
/// a schedule. A leaf type.
///
/// Serialised as the actor it is: `{"kind":"person","person":"<id>"}` or
/// `{"kind":"rule","rule":"<name>","project":"<id>"}`.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Decider {
    /// A person decided.
    Person {
        /// The person.
        person: PersonId,
    },
    /// A standing rule decided, and is recorded by its name and the project that declares it, as
    /// the actor names a rule.
    Rule {
        /// The rule.
        rule: RuleName,
        /// The project whose files declare the rule, or `None` for a rule of the installation's
        /// own.
        project: Option<ProjectId>,
    },
}

impl Decider {
    /// Whether a standing rule decided.
    pub const fn is_rule(&self) -> bool {
        matches!(self, Self::Rule { .. })
    }
}

impl TryFrom<Actor> for Decider {
    type Error = DeciderError;

    fn try_from(actor: Actor) -> Result<Self, DeciderError> {
        match actor {
            Actor::Person { person } => Ok(Self::Person { person }),
            Actor::Rule { rule, project } => Ok(Self::Rule { rule, project }),
            Actor::Agent { .. } | Actor::Schedule { .. } => Err(DeciderError::NotDecider),
        }
    }
}

impl From<Decider> for Actor {
    fn from(decider: Decider) -> Self {
        match decider {
            Decider::Person { person } => Self::Person { person },
            Decider::Rule { rule, project } => Self::Rule { rule, project },
        }
    }
}

/// A person, as the one who decided what only a person decides, such as a proposal. A leaf type.
///
/// Serialised as the actor it is, in the shape of every other decision:
/// `{"kind":"person","person":"<id>"}`.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PersonDecider {
    /// A person decided.
    Person {
        /// The person.
        person: PersonId,
    },
}

impl TryFrom<Actor> for PersonDecider {
    type Error = DeciderError;

    fn try_from(actor: Actor) -> Result<Self, DeciderError> {
        match actor {
            Actor::Person { person } => Ok(Self::Person { person }),
            Actor::Agent { .. } | Actor::Schedule { .. } | Actor::Rule { .. } => {
                Err(DeciderError::NotPerson)
            }
        }
    }
}

impl From<PersonDecider> for Actor {
    fn from(decider: PersonDecider) -> Self {
        let PersonDecider::Person { person } = decider;
        Self::Person { person }
    }
}

/// Why an actor cannot decide.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeciderError {
    /// An agent or a schedule, which cannot consent.
    NotDecider,
    /// Another actor than a person, where only a person decides.
    NotPerson,
}

impl fmt::Display for DeciderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotDecider => "a person or a standing rule consents, never an agent",
            Self::NotPerson => "only a person decides this",
        })
    }
}

impl std::error::Error for DeciderError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{actor, assert_covers, config, decider, kinds_without_fields};
    use proptest::prelude::*;

    const PERSON: &str = r#"{"kind":"person","person":"019af463-8f9b-7001-8203-040506070809"}"#;
    const RULE: &str = r#"{"kind":"rule","rule":"take-recommendation","project":null}"#;
    const AGENT: &str = r#"{"kind":"agent","agent":"019af463-8f9b-7001-8203-040506070809"}"#;
    const SCHEDULE: &str = r#"{"kind":"schedule","schedule":"nightly","project":null}"#;

    fn actor_of(json: &str) -> Actor {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn a_person_or_a_rule_decides_and_never_an_agent() {
        for json in [PERSON, RULE] {
            let decider: Decider = serde_json::from_str(json).unwrap();
            assert_eq!(serde_json::to_string(&decider).unwrap(), json);
            assert_eq!(Decider::try_from(actor_of(json)), Ok(decider.clone()));
            assert_eq!(Actor::from(decider), actor_of(json));
        }
        for json in [AGENT, SCHEDULE] {
            assert!(serde_json::from_str::<Decider>(json).is_err(), "{json}");
            let refused = Decider::try_from(actor_of(json));
            assert_eq!(refused, Err(DeciderError::NotDecider), "{json}");
        }
        assert!(Decider::try_from(actor_of(RULE)).unwrap().is_rule());
        assert!(!Decider::try_from(actor_of(PERSON)).unwrap().is_rule());
        assert!(kinds_without_fields::<Decider>().is_empty());
        assert_covers(decider());
    }

    #[test]
    fn only_a_person_decides_what_only_a_person_decides() {
        let person: PersonDecider = serde_json::from_str(PERSON).unwrap();
        assert_eq!(serde_json::to_string(&person).unwrap(), PERSON);
        assert_eq!(
            PersonDecider::try_from(actor_of(PERSON)),
            Ok(person.clone())
        );
        assert_eq!(Actor::from(person), actor_of(PERSON));
        for json in [RULE, AGENT, SCHEDULE] {
            assert!(
                serde_json::from_str::<PersonDecider>(json).is_err(),
                "{json}"
            );
            let refused = PersonDecider::try_from(actor_of(json));
            assert_eq!(refused, Err(DeciderError::NotPerson), "{json}");
        }
        assert!(kinds_without_fields::<PersonDecider>().is_empty());
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn an_actor_reads_as_a_decider_exactly_when_it_may_consent(actor in actor()) {
            let consents = matches!(actor, Actor::Person { .. } | Actor::Rule { .. });
            let decider = Decider::try_from(actor.clone());
            prop_assert_eq!(decider.is_ok(), consents);
            if let Ok(decider) = decider {
                prop_assert_eq!(Actor::from(decider), actor.clone());
            }
            let person = matches!(actor, Actor::Person { .. });
            prop_assert_eq!(PersonDecider::try_from(actor).is_ok(), person);
        }
    }
}
