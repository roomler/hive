//! What one fake session plays.
//!
//! A script is JSON, one object. The runner writes it from a scenario and hands it to the program
//! as a file, and a test of one process builds it as a value. It names no clock: each step states
//! its time as milliseconds after the start of its scenario, and the fake harness states that time
//! wherever its harness states one.
//!
//! [`Script::read`] reads the version of a text before anything else and refuses another one, so
//! that a script of a later form is refused for its version and never for a field that this build
//! does not know.

use core::fmt;
use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// The version of the form of a script. A program refuses a script of another version.
pub const SCRIPT: u32 = 1;

/// The steps of one session, with what its harness reports of itself.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Script {
    /// The version of this form, [`SCRIPT`].
    pub script: u32,
    /// The name that the harness reports.
    pub harness: String,
    /// The version that the harness reports, or none where it reports none.
    pub version: Option<String>,
    /// The harness's own id of the session.
    pub session: String,
    /// The harness's own id of the session that started this one, for a worker.
    pub parent: Option<String>,
    /// The model that the session reports.
    pub model: String,
    /// The workspace of the session, as its scenario names it.
    pub workspace: String,
    /// The start of the scenario, in milliseconds of Unix time.
    pub start_ms: i64,
    /// The steps, in the order that the session plays them.
    pub steps: Vec<Timed>,
}

/// One step at its time.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Timed {
    /// Milliseconds after the start of the scenario.
    pub at_ms: u64,
    /// The place of the step in the one order of its scenario, which the conductor grants by.
    pub turn_of: u64,
    /// The step.
    pub step: Step,
}

/// One thing that a session does, or one thing that it waits for.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Step {
    /// The session starts, new or taken up again from an earlier session of the harness.
    Start { resumed_from: Option<String> },
    /// A prompt begins a turn, where the answers to the hooks that the harness asks before it let
    /// it in.
    Prompt {
        text: String,
        /// Whether nobody typed it: Hive, an agent, a schedule or a replay put it in. A script
        /// that leaves it out has a prompt that the person typed, as every script did before.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        nobody: bool,
    },
    /// The session starts a worker, the harness's own way.
    Spawn {
        session: String,
        role: Option<String>,
    },
    /// One model request completes.
    Request(Usage),
    /// One tool call, from its call to its end.
    Tool {
        id: String,
        name: String,
        input: String,
        takes_ms: u64,
        ends: ToolEnd,
    },
    /// The session asks for a permission to make the tool call of this id. The engine goes on at
    /// once, as at any step: where the scenario decides the permission, the plan puts its decision
    /// at a later place, after the person's answer, and the steps that follow after that. Where
    /// the answer comes from outside, as to a session that Hive launched, the step that follows
    /// waits for it ([`Awaited::Answer`]).
    Permission {
        id: String,
        tool: String,
        input: String,
    },
    /// The harness decides the permission that it asked for under this id. Where it allows the
    /// call, the plan has the call run next, as a tool call of the same id.
    Decided {
        id: String,
        tool: String,
        verdict: Decision,
    },
    /// The session asks the person a question. Nothing in a script answers it: the engine goes on
    /// at once, and the answer is an event of Hive alone.
    Question { id: String, text: String },
    /// The harness reports a limit of its account.
    Limit {
        /// The window: `five_hour`, `weekly`, or a name of the harness's own.
        window: String,
        /// How much of the window is used, in percent.
        used_percent: u32,
        /// When the window resets, in milliseconds after the start of the scenario. A line of the
        /// native dialect states it in milliseconds of Unix time.
        resets_at_ms: u64,
    },
    /// The harness compacts its context.
    Compact,
    /// The harness draws its status line.
    Status,
    /// The session waits for something from outside, and says nothing until it came. What came is
    /// said at the time and the count of this step: a follow-up as the prompt of the turn that it
    /// begins, an interrupt as this step itself, which ends its turn, and the answer to a
    /// permission as the harness's decision of it ([`Step::Decided`]). The end of the workers and
    /// a stop are said by nothing.
    ///
    /// The step keeps its place in the one order until what it waits for came. So the plan puts
    /// what answers it before it: the drive that the plan pairs with it, or the last step of the
    /// last of its workers, and gives it the later of the time of that answer and the time at
    /// which the session starts to wait. Whoever plays the plan gives the session the answer as it
    /// comes to this step.
    Await(Awaited),
    /// The turn ends.
    Stop,
    /// The session starts an orphan: a process that leaves it at once and runs on after it, as a
    /// process that a tool call puts in the background does (`crate::fake::orphan`). With
    /// `new_session`, on Linux, the orphan leaves the session and the process group of its harness
    /// as well, through `setsid`. A session that plays in a process starts it. The dialects of
    /// Claude Code write no line for it, as Claude Code says nothing of a process that a tool
    /// call started; the native dialect writes it as it writes every step.
    Orphan {
        #[serde(default)]
        new_session: bool,
    },
    /// A hook for which the session does not wait begins at this point, or ends with the exit code that `exit` names.
    /// The session goes on meanwhile, so the end of its turn can stand between the two, and one that no later step
    /// ends still runs as its process ends. Nothing is started for it and nobody is asked. Claude Code says it on its
    /// stream, where it says hooks, and the native dialect writes it as it writes every step. A script whose hook
    /// begins twice under one id, or ends where it does not run, is none ([`Script::read`]).
    Hook {
        /// The harness's own id of this run of the hook, the same at both steps.
        id: String,
        /// The name of the hook: its point, and behind a colon the tool where it is a hook of a tool call.
        point: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        exit: Option<i32>,
    },
    /// What the tool call of this id left running in the background is over. What the session does then, as the turn
    /// that it begins by itself, is a step of its own. Of a call that left nothing running it says nothing.
    Over { id: String },
    /// The harness says what its session does, also where it said the same before. Without this step it says it where
    /// it changes, and that it is idle behind the end of a turn.
    State(State),
    /// The process ends, with this exit code. The steps after it, where there are any, are played
    /// by the process that takes the session up again.
    End { exit: i32 },
}

/// The tokens and the time of one model request.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Usage {
    pub input: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub output: u64,
    pub takes_ms: u64,
    /// The model of this request where it is not the model of the session.
    pub model: Option<String>,
}

/// How a tool call ends.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ToolEnd {
    /// It gives a result.
    Result { text: String },
    /// It fails.
    Failure { text: String },
    /// It never ran, for this reason. The engine says a call so where an answer to its hook
    /// refused it, and a script may say it of a call that the harness refused by itself.
    Refused { text: String },
}

/// What a harness decides of a permission that it asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    /// The call may run.
    Allow,
    /// The call may not run.
    Deny,
}

/// What a session does, as Claude Code says it on its stream.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Nothing of the turn runs.
    Idle,
    /// It works.
    Running,
    /// It waits for an answer of the person.
    RequiresAction,
}

/// What a session waits for from outside.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Awaited {
    /// A follow-up prompt.
    FollowUp,
    /// An interrupt.
    Interrupt,
    /// The end of the worker sessions that this session started.
    Workers,
    /// A stop from outside.
    Stop,
    /// The answer from outside to the permission that the session asked for last, a yes or a no.
    /// A tool call of the same id that the session makes after a no is said as a call that never
    /// ran.
    Answer,
}

/// Why a text is no script that this build plays.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum NotScript {
    /// The text names a version of the form other than [`SCRIPT`], or none.
    Version {
        /// The version that the text names, or `None` where it names no number.
        found: Option<u64>,
    },
    /// The text names this version and does not read as a script of it, with the reader's words.
    Form(String),
}

impl fmt::Display for NotScript {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Version { found: Some(found) } => write!(
                f,
                "a script of the version {found}, and this build plays the version {SCRIPT} alone"
            ),
            Self::Version { found: None } => write!(
                f,
                "a text that names no version of a script, and this build plays the version {SCRIPT}"
            ),
            Self::Form(why) => write!(
                f,
                "a script of the version {SCRIPT} that does not read: {why}"
            ),
        }
    }
}

impl std::error::Error for NotScript {}

/// The version of a script alone, read before the rest of its text.
#[derive(Deserialize)]
struct VersionOf {
    script: Option<serde_json::Value>,
}

impl Script {
    /// Reads a script from its text: its version first, and the rest only where the version is
    /// [`SCRIPT`].
    pub fn read(text: &[u8]) -> Result<Self, NotScript> {
        let version: VersionOf =
            serde_json::from_slice(text).map_err(|error| NotScript::Form(error.to_string()))?;
        match version.script {
            Some(serde_json::Value::Number(number)) if number.as_u64() == Some(SCRIPT.into()) => {
                let script: Self = serde_json::from_slice(text)
                    .map_err(|error| NotScript::Form(error.to_string()))?;
                script.hooks_pair().map_err(NotScript::Form)?;
                Ok(script)
            }
            Some(serde_json::Value::Number(number)) => Err(NotScript::Version {
                found: number.as_u64(),
            }),
            Some(_) | None => Err(NotScript::Version { found: None }),
        }
    }

    /// Holds each [`Step::Hook`] to one begin and at most one end behind it, in one process.
    fn hooks_pair(&self) -> Result<(), String> {
        let mut began = BTreeSet::new();
        let mut run = BTreeSet::new();
        for timed in &self.steps {
            let (id, wrong) = match &timed.step {
                Step::Hook { id, exit: None, .. } => {
                    run.insert(id);
                    (id, (!began.insert(id)).then_some("begins twice"))
                }
                Step::Hook { id, .. } => (id, (!run.remove(id)).then_some("ends and does not run")),
                Step::End { .. } => {
                    run.clear();
                    continue;
                }
                _ => continue,
            };
            if let Some(wrong) = wrong {
                return Err(format!("the hook `{id}` {wrong}"));
            }
        }
        Ok(())
    }

    /// The text of the script, one JSON object without a line feed, as [`Script::read`] reads it
    /// back.
    pub fn text(&self) -> String {
        serde_json::to_string(self)
            .unwrap_or_else(|error| panic!("a script is JSON of strings and numbers: {error}"))
    }
}

/// Scripts that the tests of the fake harness play.
#[cfg(test)]
pub(crate) mod example {
    use super::*;

    /// The start of the scenarios of the tests, 2030-01-07 08:00 UTC, in milliseconds of Unix
    /// time.
    pub(crate) const START_MS: i64 = 1_894_003_200_000;

    /// A script of these steps, each with its time, and its place from 1 on.
    pub(crate) fn script(steps: Vec<(u64, Step)>) -> Script {
        Script {
            script: SCRIPT,
            harness: "hive-fake".into(),
            version: Some("1.0.0".into()),
            session: "coordinator".into(),
            parent: None,
            model: "model-a".into(),
            workspace: "shop-backend".into(),
            start_ms: START_MS,
            steps: steps
                .into_iter()
                .zip(1..)
                .map(|((at_ms, step), turn_of)| Timed {
                    at_ms,
                    turn_of,
                    step,
                })
                .collect(),
        }
    }

    /// One tool call that gives a result.
    pub(crate) fn tool(id: &str, input: &str) -> Step {
        Step::Tool {
            id: id.into(),
            name: "Bash".into(),
            input: input.into(),
            takes_ms: 40_000,
            ends: ToolEnd::Result { text: "ok".into() },
        }
    }

    /// A script that holds every step and every end of a tool call once, in an order that a
    /// session plays.
    pub(crate) fn every_step() -> Script {
        let usage = |model: Option<&str>| Usage {
            input: 1200,
            cache_read: 48_000,
            cache_write: 0,
            output: 900,
            takes_ms: 4000,
            model: model.map(str::to_owned),
        };
        script(vec![
            (0, Step::Start { resumed_from: None }),
            (
                0,
                Step::Prompt {
                    text: "Deliver the ticket.".into(),
                    nobody: false,
                },
            ),
            (
                1000,
                Step::Spawn {
                    session: "developer".into(),
                    role: Some("developer".into()),
                },
            ),
            (2000, Step::Request(usage(None))),
            (6000, tool("coordinator.t1", "cargo test")),
            (
                46_000,
                Step::Tool {
                    id: "coordinator.t2".into(),
                    name: "Read".into(),
                    input: "notes.md".into(),
                    takes_ms: 100,
                    ends: ToolEnd::Failure {
                        text: "no such file".into(),
                    },
                },
            ),
            (
                46_100,
                Step::Tool {
                    id: "coordinator.t3".into(),
                    name: "Bash".into(),
                    input: "rm -r target".into(),
                    takes_ms: 0,
                    ends: ToolEnd::Refused {
                        text: "not in this workspace".into(),
                    },
                },
            ),
            (
                46_200,
                Step::Permission {
                    id: "coordinator.p1".into(),
                    tool: "Bash".into(),
                    input: "git push".into(),
                },
            ),
            (
                46_500,
                Step::Decided {
                    id: "coordinator.p1".into(),
                    tool: "Bash".into(),
                    verdict: Decision::Deny,
                },
            ),
            (
                47_000,
                Step::Question {
                    id: "coordinator.q1".into(),
                    text: "Which branch?".into(),
                },
            ),
            (
                48_000,
                Step::Limit {
                    window: "five_hour".into(),
                    used_percent: 40,
                    resets_at_ms: 18_000_000,
                },
            ),
            (49_000, Step::Compact),
            (50_000, Step::Status),
            (60_000, Step::Await(Awaited::Workers)),
            (61_000, Step::Stop),
            (120_000, Step::Await(Awaited::FollowUp)),
            (121_000, Step::Request(usage(Some("model-b")))),
            (130_000, Step::Await(Awaited::Interrupt)),
            (140_000, Step::Await(Awaited::Stop)),
            (140_000, Step::End { exit: 0 }),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::example::every_step;
    use super::*;

    /// The state is the harness's own word.
    #[test]
    fn the_steps_of_a_state_and_of_an_end_in_the_background_read_as_they_are_written() {
        for (text, step) in [
            (r#"{"state":"idle"}"#, Step::State(State::Idle)),
            (
                r#"{"state":"requires_action"}"#,
                Step::State(State::RequiresAction),
            ),
            (
                r#"{"over":{"id":"call-1"}}"#,
                Step::Over {
                    id: "call-1".into(),
                },
            ),
        ] {
            assert_eq!(serde_json::to_string(&step).expect("a text"), text);
            assert_eq!(serde_json::from_str::<Step>(text).expect("a step"), step);
        }
    }

    /// A hook begins once and ends at most once behind that, in the process in which it began.
    #[test]
    fn a_script_whose_hooks_do_not_pair_is_none() {
        let hook = |id: &str, exit| Step::Hook {
            id: id.into(),
            point: "Stop".into(),
            exit,
        };
        let (begins, ends) = (|| hook("h1", None), || hook("h1", Some(0)));
        let end = || Step::End { exit: 0 };
        for (steps, why) in [
            (vec![begins(), ends(), hook("h2", None)], None),
            (vec![begins(), begins()], Some("begins twice")),
            (vec![begins(), ends(), begins()], Some("begins twice")),
            (vec![ends()], Some("ends and does not run")),
            (
                vec![begins(), ends(), ends()],
                Some("ends and does not run"),
            ),
            (
                vec![begins(), hook("h2", Some(0))],
                Some("ends and does not run"),
            ),
            (vec![begins(), end(), ends()], Some("ends and does not run")),
        ] {
            let script = example::script(steps.into_iter().map(|step| (0, step)).collect());
            let read = Script::read(script.text().as_bytes());
            let wrong = match &read {
                Err(NotScript::Form(wrong)) => Some(wrong.as_str()),
                _ => None,
            };
            assert!(
                match why {
                    Some(why) => wrong.is_some_and(|wrong| wrong.contains(why)),
                    None => read == Ok(script),
                },
                "{read:?}, and not {why:?}"
            );
        }
    }

    /// A hook for which the session does not wait begins where its step names no exit code, and ends where it does.
    #[test]
    fn a_hook_without_an_exit_code_is_one_that_begins() {
        for (text, exit) in [
            (r#"{"hook":{"id":"h1","point":"Stop"}}"#, None),
            (r#"{"hook":{"id":"h1","point":"Stop","exit":2}}"#, Some(2)),
        ] {
            let step = Step::Hook {
                id: "h1".into(),
                point: "Stop".into(),
                exit,
            };
            assert_eq!(serde_json::to_string(&step).expect("a text"), text);
            assert_eq!(serde_json::from_str::<Step>(text).expect("a step"), step);
        }
    }

    /// A script is written as one JSON object and read back as the same script, every step and
    /// every end of a tool call in it.
    #[test]
    fn a_script_reads_back_as_it_was_written() {
        let script = every_step();
        let text = script.text();
        assert!(
            !text.contains('\n'),
            "a script is one JSON object on one line: look at Script::text in crates/hive-testkit/src/fake/script.rs"
        );
        assert_eq!(
            Script::read(text.as_bytes()),
            Ok(script),
            "a script does not read back as it was written: look at Script::read and Script::text in crates/hive-testkit/src/fake/script.rs"
        );
    }

    /// A text of another version is refused for its version, before any field of it is read, and
    /// a text of this version that holds a field this build does not know is refused for its
    /// form.
    #[test]
    fn a_script_of_another_version_is_refused() {
        let text = every_step().text();
        let versioned = |version: &str| text.replacen("\"script\":1", version, 1);
        let later = versioned("\"script\":2,\"later\":true");
        for (given, found) in [
            (later.clone(), Some(2)),
            (versioned("\"script\":0"), Some(0)),
            (versioned("\"script\":\"1\""), None),
            (versioned("\"script\":null"), None),
            (versioned("\"script\":-1"), None),
            (text.replacen("\"script\":1,", "", 1), None),
        ] {
            assert_eq!(
                Script::read(given.as_bytes()),
                Err(NotScript::Version { found }),
                "a text of another version is not refused for its version: look at Script::read in crates/hive-testkit/src/fake/script.rs: {given}"
            );
        }
        assert_eq!(
            Script::read(later.as_bytes())
                .map_err(|error| error.to_string())
                .err()
                .as_deref(),
            Some("a script of the version 2, and this build plays the version 1 alone"),
        );
        let unknown = text.replacen("\"script\":1", "\"script\":1,\"later\":true", 1);
        assert!(
            matches!(Script::read(unknown.as_bytes()), Err(NotScript::Form(_))),
            "a script of this version with a field this build does not know is read: look at the serde attributes of Script in crates/hive-testkit/src/fake/script.rs"
        );
    }
}
