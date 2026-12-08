//! Who may check an item, the check with its evidence, and how a script ended.

use core::num::NonZeroU32;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::TaskError;
use crate::actor::Actor;
use crate::body::BodyRef;
use crate::check::checked_by;
use crate::id::{AgentId, ExternalId, WorkspaceId};
use crate::name::RoleName;
use crate::time::{Duration, Timestamp};

/// Who may check an item. A leaf type, part of an item's definition.
///
/// The agent ticking its own box is the weakest of the four, and an item that matters names a
/// script, a verifier or the person (`docs/concepts/task-and-checklist.md`). So the agent's own
/// tick comes from the agent that owns the task, a verifier's from another agent, a script's from
/// the node that ran it and from no actor, and the person's from a person.
///
/// Serialised with its kind: `{"kind":"agent"}`, `{"kind":"script","command":"sha256:..."}`,
/// `{"kind":"verifier","role":"reviewer"}` or `{"kind":"person"}`. A kind without fields is an
/// empty struct variant, so that it refuses an unknown field as the others do.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Checker {
    /// The agent that owns the task.
    Agent {},
    /// A script, whose exit code decides.
    Script {
        /// The command that is run, as a body.
        command: BodyRef,
    },
    /// A verifier agent of a role, in a session of its own.
    Verifier {
        /// The role of the verifier.
        role: RoleName,
    },
    /// The person, through a needs-you item of the kind review.
    Person {},
}

impl Checker {
    /// The check before the decision: whether a check may tick an item that names this checker,
    /// on a task owned by `owner`. The daemon calls it before it writes the event of an item
    /// checked, and refuses the command where it fails.
    ///
    /// The evidence is of the kind the item names. The agent's own tick comes from the owner and
    /// from no other agent. A verifier's tick comes from an agent that is not the owner; whether
    /// that agent has the role the item names is checked by the command, which sees the agent. A
    /// [`Check`] already holds that a script's tick has no actor and that the person's comes from
    /// a person.
    pub fn admits(&self, owner: Option<AgentId>, check: &Check) -> Result<(), TaskError> {
        let agent = match check.by {
            Some(Actor::Agent { agent }) => Some(agent),
            _ => None,
        };
        match (self, &check.evidence) {
            (Self::Agent {}, Evidence::Agent { .. }) if owner.is_none() || agent != owner => {
                Err(TaskError::NotOwner)
            }
            (Self::Verifier { .. }, Evidence::Verifier { .. })
                if owner.is_some() && agent == owner =>
            {
                Err(TaskError::ByOwner)
            }
            (Self::Agent {}, Evidence::Agent { .. })
            | (Self::Verifier { .. }, Evidence::Verifier { .. })
            | (Self::Script { .. }, Evidence::Script { .. })
            | (Self::Person {}, Evidence::Person {}) => Ok(()),
            _ => Err(TaskError::Evidence),
        }
    }

    /// Whether evidence is of the kind this checker gives.
    pub(super) fn gives(&self, evidence: &Evidence) -> bool {
        matches!(
            (self, evidence),
            (Self::Agent {}, Evidence::Agent { .. })
                | (Self::Script { .. }, Evidence::Script { .. })
                | (Self::Verifier { .. }, Evidence::Verifier { .. })
                | (Self::Person {}, Evidence::Person {})
        )
    }
}

checked_by! {
    /// The check of an item: when, by whom, and the evidence. A part of the record: the part of an
    /// item of a [`Task`](super::Task) that the event of an item checked fills in. That event
    /// carries the [`Evidence`], and the check is made from it with the time and the actor of the
    /// event's envelope, so who ticked is said once, by the envelope. An event never carries a
    /// check whole.
    ///
    /// Who checked fits the evidence, as one event says both. A script's tick is an observation of
    /// the node that ran the script, as a limit reading is, and has no actor: none of the four
    /// kinds of actor is Hive itself, so an agent, a rule or a schedule that reports a script's
    /// pass is refused. A script's tick shows the exit code 0. The agent's evidence and a
    /// verifier's come from an agent, and the person's from a person. Serialised as
    /// `{"at":"...","by":{"kind":"person","person":"<id>"},"evidence":{"kind":"person"}}`, or with
    /// `"by":null` for a script.
    Check(CheckFields) = "CheckFields", TaskError
}

/// The fields of a check, as they are written. [`Check::new`] checks them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckFields {
    /// When the item was checked: the time of the event.
    pub at: Timestamp,
    /// Who checked it, from the actor of the event, or `None` for a script.
    pub by: Option<Actor>,
    /// What shows that it holds.
    pub evidence: Evidence,
}

impl CheckFields {
    /// The rules of a check: who checked fits the evidence, a script passed, and the agent's
    /// evidence names a workspace only with its commit.
    fn check(&self) -> Result<(), TaskError> {
        if let Evidence::Agent {
            commit: None,
            workspace: Some(_),
        } = self.evidence
        {
            return Err(TaskError::Workspace);
        }
        match (&self.evidence, &self.by) {
            (Evidence::Script { exit, .. }, None) if !exit.passed() => Err(TaskError::ScriptFailed),
            (Evidence::Script { .. }, None)
            | (Evidence::Agent { .. } | Evidence::Verifier { .. }, Some(Actor::Agent { .. }))
            | (Evidence::Person {}, Some(Actor::Person { .. })) => Ok(()),
            _ => Err(TaskError::Actor),
        }
    }
}

/// What shows that an item holds, by the kind of check. A leaf type: the facts of the event of an
/// item checked, beside the task and the item. Who checked is not part of it, since the envelope
/// of the event says that.
///
/// Serialised with its kind: `{"kind":"agent","commit":"<sha>","workspace":"<id>"}`,
/// `{"kind":"script","exit":{"kind":"code","code":0},"took":1200,"output":"sha256:..."}`,
/// `{"kind":"verifier","review":"sha256:..."}` or `{"kind":"person"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Evidence {
    /// The agent ticked it, with the commit that did the work where there is one.
    Agent {
        /// The commit, by its hash in the repository, or `None`.
        commit: Option<ExternalId>,
        /// The workspace in whose repository the commit lies, since a project may span several
        /// repositories, or `None` where the source does not know it. Only a commit names one.
        workspace: Option<WorkspaceId>,
    },
    /// The script ran.
    Script {
        /// How it ended. A tick needs the exit code 0.
        exit: ExitStatus,
        /// How long it took.
        took: Duration,
        /// What it printed, as a body, or `None` where nothing was kept. Its tail is the last lines
        /// that a page shows.
        output: Option<BodyRef>,
    },
    /// A verifier found that it holds.
    Verifier {
        /// Its review, as a body.
        review: BodyRef,
    },
    /// The person ticked it, by the answer to a needs-you item of the kind review. The answer is
    /// the decision, and this tick is its effect, for the same task, item and person. An answer
    /// that is overturned later leaves the tick, which a projection reports until a kind takes a
    /// tick back.
    Person {},
}

/// How a process ended: the exit code it returned, or the signal that killed it. A leaf type, for
/// the evidence of a script and for a run of a script that failed.
///
/// An exit code holds what Unix reports, 0 to 255, and what Windows reports, an unsigned 32-bit
/// status such as `3221225477`. A status that an interface reports as a negative 32-bit number is
/// written as the unsigned number of the same bits, so that one status has one spelling. A
/// process that a signal killed has no exit code, and the signal is written in its place.
///
/// Serialised with its kind: `{"kind":"code","code":0}` or `{"kind":"signal","signal":9}`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ExitStatus {
    /// The process returned an exit code.
    Code {
        /// The code.
        code: u32,
    },
    /// A signal killed the process.
    Signal {
        /// The number of the signal, never 0.
        signal: NonZeroU32,
    },
}

impl ExitStatus {
    /// Whether the process passed: it returned the exit code 0.
    pub const fn passed(self) -> bool {
        matches!(self, Self::Code { code: 0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{
        any_check_fields, assert_covers, checker, config, evidence, exit_status,
        kinds_without_fields,
    };
    use proptest::prelude::*;

    const OWNER: &str = "019af463-8f9b-7002-8203-040506070809";
    const OTHER: &str = "019af463-8f9b-7004-8203-040506070809";
    const BODY: &str = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

    fn check(by: &str, evidence: &str) -> Result<Check, serde_json::Error> {
        serde_json::from_str(&format!(
            r#"{{"at":"2026-12-06T15:25:00.000Z","by":{by},"evidence":{evidence}}}"#
        ))
    }

    fn agent(id: &str) -> String {
        format!(r#"{{"kind":"agent","agent":"{id}"}}"#)
    }

    const BY_PERSON: &str = r#"{"kind":"person","person":"019af463-8f9b-7005-8203-040506070809"}"#;
    const BY_RULE: &str = r#"{"kind":"rule","rule":"take-recommendation","project":null}"#;
    const BY_SCHEDULE: &str = r#"{"kind":"schedule","schedule":"nightly","project":null}"#;
    const PASSED: &str =
        r#"{"kind":"script","exit":{"kind":"code","code":0},"took":1200,"output":null}"#;
    const COMMIT: &str = r#"{"kind":"agent","commit":"3f9a0c1","workspace":null}"#;
    const PERSON_TICK: &str = r#"{"kind":"person"}"#;

    fn review() -> String {
        format!(r#"{{"kind":"verifier","review":"{BODY}"}}"#)
    }

    #[test]
    fn an_exit_status_holds_a_unix_code_a_windows_status_or_a_signal() {
        for json in [
            r#"{"kind":"code","code":0}"#,
            r#"{"kind":"code","code":255}"#,
            r#"{"kind":"code","code":3221225477}"#,
            r#"{"kind":"code","code":4294967295}"#,
            r#"{"kind":"signal","signal":9}"#,
        ] {
            let status: ExitStatus = serde_json::from_str(json).unwrap();
            assert_eq!(serde_json::to_string(&status).unwrap(), json);
            assert_eq!(status.passed(), json == r#"{"kind":"code","code":0}"#);
        }
        for json in [
            r#"{"kind":"code","code":-1}"#,
            r#"{"kind":"code","code":4294967296}"#,
            r#"{"kind":"code","code":1.5}"#,
            r#"{"kind":"signal","signal":0}"#,
            r#"{"kind":"signal"}"#,
            r#"{"kind":"code","code":0,"signal":9}"#,
        ] {
            assert!(serde_json::from_str::<ExitStatus>(json).is_err(), "{json}");
        }
        assert!(kinds_without_fields::<ExitStatus>().is_empty());
        assert_covers(exit_status());
    }

    #[test]
    fn who_checked_fits_the_evidence() {
        let ok = [
            ("null".to_owned(), PASSED.to_owned()),
            (agent(OWNER), COMMIT.to_owned()),
            (agent(OTHER), review()),
            (BY_PERSON.to_owned(), PERSON_TICK.to_owned()),
        ];
        for (by, evidence) in &ok {
            let read = check(by, evidence).unwrap();
            assert_eq!(
                serde_json::to_string(&read).unwrap(),
                format!(r#"{{"at":"2026-12-06T15:25:00.000Z","by":{by},"evidence":{evidence}}}"#)
            );
        }
        let refused = [
            (agent(OWNER), PASSED.to_owned()),
            (BY_RULE.to_owned(), PASSED.to_owned()),
            (BY_SCHEDULE.to_owned(), PASSED.to_owned()),
            (BY_PERSON.to_owned(), PASSED.to_owned()),
            ("null".to_owned(), COMMIT.to_owned()),
            (BY_PERSON.to_owned(), COMMIT.to_owned()),
            (BY_RULE.to_owned(), review()),
            (agent(OWNER), PERSON_TICK.to_owned()),
            (BY_RULE.to_owned(), PERSON_TICK.to_owned()),
            ("null".to_owned(), PERSON_TICK.to_owned()),
        ];
        let fields = check("null", PASSED).unwrap().into_fields();
        for (by, evidence) in refused {
            assert!(check(&by, &evidence).is_err(), "{by} {evidence}");
            let broken = CheckFields {
                by: serde_json::from_str(&by).unwrap(),
                evidence: serde_json::from_str(&evidence).unwrap(),
                ..fields.clone()
            };
            assert_eq!(Check::new(broken), Err(TaskError::Actor), "{by} {evidence}");
        }
        for exit in [
            r#"{"kind":"code","code":1}"#,
            r#"{"kind":"code","code":3221225477}"#,
            r#"{"kind":"signal","signal":9}"#,
        ] {
            let failed = PASSED.replace(r#"{"kind":"code","code":0}"#, exit);
            assert!(check("null", &failed).is_err(), "{exit}");
            let broken = CheckFields {
                evidence: serde_json::from_str(&failed).unwrap(),
                ..fields.clone()
            };
            assert_eq!(Check::new(broken), Err(TaskError::ScriptFailed), "{exit}");
        }
    }

    #[test]
    fn the_agent_s_evidence_names_a_workspace_only_with_its_commit() {
        let in_workspace =
            format!(r#"{{"kind":"agent","commit":"3f9a0c1","workspace":"{OTHER}"}}"#);
        let read = check(&agent(OWNER), &in_workspace).unwrap();
        assert_eq!(
            serde_json::to_string(&read).unwrap(),
            format!(
                r#"{{"at":"2026-12-06T15:25:00.000Z","by":{},"evidence":{in_workspace}}}"#,
                agent(OWNER)
            )
        );
        assert!(
            check(
                &agent(OWNER),
                r#"{"kind":"agent","commit":null,"workspace":null}"#
            )
            .is_ok()
        );
        let alone = format!(r#"{{"kind":"agent","commit":null,"workspace":"{OTHER}"}}"#);
        let fields = CheckFields {
            evidence: serde_json::from_str(&alone).unwrap(),
            ..check(&agent(OWNER), COMMIT).unwrap().into_fields()
        };
        assert_eq!(
            Check::new(fields),
            Err(TaskError::Workspace),
            "a check whose agent's evidence names a workspace and no commit is made. A workspace says in which repository the commit lies, so only a commit names one: hold that in CheckFields::check in src/task/check.rs and refuse a breach with TaskError::Workspace"
        );
        assert!(check(&agent(OWNER), &alone).is_err());
        let untimed = r#"{"kind":"script","exit":{"kind":"code","code":0},"output":null}"#;
        assert!(check("null", untimed).is_err());
    }

    #[test]
    fn who_may_tick_follows_the_item_and_the_owner() {
        let owner = Some(OWNER.parse().unwrap());
        let script = Checker::Script {
            command: BODY.to_owned().try_into().unwrap(),
        };
        let verifier = Checker::Verifier {
            role: "reviewer".parse().unwrap(),
        };
        let admits = |checker: &Checker, owner, by: &str, evidence: &str| {
            checker.admits(owner, &check(by, evidence).unwrap())
        };
        // The owner ticks its own box, and no other agent does.
        assert_eq!(
            admits(&Checker::Agent {}, owner, &agent(OWNER), COMMIT),
            Ok(())
        );
        let other = admits(&Checker::Agent {}, owner, &agent(OTHER), COMMIT);
        assert_eq!(other, Err(TaskError::NotOwner));
        let unowned = admits(&Checker::Agent {}, None, &agent(OTHER), COMMIT);
        assert_eq!(unowned, Err(TaskError::NotOwner));
        // A verifier is another agent than the owner.
        assert_eq!(admits(&verifier, owner, &agent(OTHER), &review()), Ok(()));
        assert_eq!(admits(&verifier, None, &agent(OTHER), &review()), Ok(()));
        let own = admits(&verifier, owner, &agent(OWNER), &review());
        assert_eq!(own, Err(TaskError::ByOwner));
        // A script's pass has no actor, and the person's tick is a person's.
        assert_eq!(admits(&script, owner, "null", PASSED), Ok(()));
        assert_eq!(
            admits(&Checker::Person {}, owner, BY_PERSON, PERSON_TICK),
            Ok(())
        );
        // Evidence of another kind than the item names is refused, whoever gives it.
        for (checker, by, evidence) in [
            (&script, agent(OWNER), COMMIT.to_owned()),
            (&verifier, agent(OWNER), COMMIT.to_owned()),
            (&Checker::Person {}, agent(OTHER), review()),
            (&Checker::Agent {}, "null".to_owned(), PASSED.to_owned()),
            (
                &Checker::Agent {},
                BY_PERSON.to_owned(),
                PERSON_TICK.to_owned(),
            ),
        ] {
            let refused = admits(checker, owner, &by, &evidence);
            assert_eq!(refused, Err(TaskError::Evidence), "{checker:?} {evidence}");
        }
    }

    #[test]
    fn a_kind_without_fields_refuses_an_unknown_field() {
        assert_eq!(
            kinds_without_fields::<Checker>(),
            ["agent", "person"].into()
        );
        // The agent's evidence also reads without its commit, which is optional, as null.
        let bare = ["agent", "person"].into();
        assert_eq!(kinds_without_fields::<Evidence>(), bare);
        assert_covers(checker());
        assert_covers(evidence());
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn reading_a_check_keeps_its_rules(fields in any_check_fields()) {
            let read = serde_json::from_str::<Check>(&serde_json::to_string(&fields).unwrap());
            match Check::new(fields) {
                Ok(check) => prop_assert_eq!(read.unwrap(), check),
                Err(_) => prop_assert!(read.is_err()),
            }
        }
    }
}
