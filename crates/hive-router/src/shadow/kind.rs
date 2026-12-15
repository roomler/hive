//! The kind of a session that the person started by hand, from facts alone.
//!
//! A plan names the kind of the task of a session that Hive launches. A session that the person
//! started by hand has no plan, and no model is asked to label it. One fact of its start says what
//! its work is: the name that the harness gives the kind of a worker that it started natively,
//! which `agent.started` keeps as the agent's role `reported`, such as `Explore` or
//! `Code Reviewer` (`docs/concepts/agent.md`). That name, folded by [`label`], is the kind of the
//! request: `explore`, `code-reviewer`. Every other session, the person's own session in a
//! terminal among them, has no fact that decides its kind, and its kind is unknown: the request
//! names none, so no rule on a kind matches it, and the report says `unknown`.
//!
//! The fold is fixed and total: an ASCII capital becomes its small letter and a space becomes
//! `-`; every other character stays, and a name that the result is not (a character outside
//! ASCII, a name that Windows reserves, more than 64 characters) gives no kind.

use hive_core::spine::AgentRole;

use crate::contract::TaskKind;

/// The word the report shows for a session whose kind no fact decides.
pub const UNKNOWN: &str = "unknown";

/// The kind of a session by the role its agent was started in: the folded name of a worker kind
/// that the harness reported, and `None` for a role of Hive or no role.
pub fn of(role: Option<&AgentRole>) -> Option<TaskKind> {
    match role? {
        AgentRole::Reported { name } => label(name.as_str()),
        AgentRole::Role { .. } => None,
    }
}

/// A harness's name of a kind of worker, folded to a kind: ASCII capitals to small letters, a
/// space to `-`, and `None` where the result is no name.
pub fn label(name: &str) -> Option<TaskKind> {
    TaskKind::new(&fold(name))
}

/// The fold of a name: each ASCII capital to its small letter, each space to `-`, and every other
/// character as it is.
fn fold(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c == ' ' {
                '-'
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use hive_core::id::ReportedName;
    use hive_core::spine::AgentRole;
    use hive_core::strategy::{config, name, reported_name, reported_text};
    use proptest::prelude::*;

    use super::{fold, label, of};
    use crate::contract::TaskKind;

    /// The kind of a name of the test.
    fn kind(text: &str) -> TaskKind {
        TaskKind::new(text).expect("a kind of the test")
    }

    /// The role that a harness reported, by a name of the test.
    fn reported(text: &str) -> AgentRole {
        AgentRole::Reported {
            name: ReportedName::from_reported(text).expect("a reported name of the test"),
        }
    }

    #[test]
    fn explore_is_explore() {
        assert_eq!(label("Explore"), Some(kind("explore")));
        assert_eq!(of(Some(&reported("Explore"))), Some(kind("explore")));
        assert_eq!(label("explore"), Some(kind("explore")));
    }

    #[test]
    fn code_reviewer_is_code_reviewer() {
        assert_eq!(label("Code Reviewer"), Some(kind("code-reviewer")));
        assert_eq!(
            of(Some(&reported("Code Reviewer"))),
            Some(kind("code-reviewer"))
        );
        assert_eq!(label("general-purpose"), Some(kind("general-purpose")));
        assert_eq!(label("Bulk_Read 2"), Some(kind("bulk_read-2")));
    }

    #[test]
    fn a_hive_role_gives_no_kind() {
        let role = AgentRole::Role {
            role: "explore".parse().expect("a role of the test"),
        };
        assert_eq!(of(Some(&role)), None, "a role of Hive is no kind");
        assert_eq!(of(None), None, "no role is no kind");
    }

    #[test]
    fn a_name_outside_ascii_gives_no_kind() {
        for text in ["Révision", "Обзор", "Explore 🔍", "Ｅxplore"] {
            assert_eq!(label(text), None, "{text}");
            assert_eq!(of(Some(&reported(text))), None, "{text}");
        }
    }

    #[test]
    fn a_fold_that_is_no_name_gives_no_kind() {
        let long = "A".repeat(65);
        for text in [
            "CON",
            "Lpt1",
            "-Explore",
            "Code.Reviewer",
            "Plan!",
            long.as_str(),
        ] {
            assert_eq!(label(text), None, "{text}");
        }
        assert_eq!(label(&"A".repeat(64)), Some(kind(&"a".repeat(64))));
    }

    /// Names of ASCII letters of both cases, digits, spaces, `-` and `_`, which fold to a kind
    /// more often than any text does.
    fn ascii_name() -> impl Strategy<Value = String> {
        "[A-Za-z0-9 _-]{0,70}"
    }

    proptest! {
        #![proptest_config(config())]

        /// Every text gets an answer, the kind is the fold of the text where the fold is a name,
        /// and the label of a kind is the kind itself.
        #[test]
        fn label_is_total_and_idempotent(
            text in prop_oneof![reported_text(), ascii_name()],
        ) {
            let folded = fold(&text);
            let got = label(&text);
            prop_assert_eq!(&got, &TaskKind::new(&folded));
            if let Some(kind) = got {
                prop_assert_eq!(kind.as_str(), folded.as_str());
                prop_assert_eq!(label(kind.as_str()), Some(kind.clone()));
                prop_assert_eq!(label(&text), Some(kind));
            }
        }

        /// The kind of a reported role is the label of its name, and a role of Hive has none.
        #[test]
        fn of_is_the_label_of_a_reported_name_alone(
            reported in reported_name(),
            role in name(),
        ) {
            let label_of = label(reported.as_str());
            prop_assert_eq!(of(Some(&AgentRole::Reported { name: reported })), label_of);
            prop_assert_eq!(of(Some(&AgentRole::Role { role })), None);
        }
    }
}
