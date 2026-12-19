//! The dialect of the kit's own.
//!
//! It is the smallest harness that has every surface: each thing it says is one JSON object of
//! the type [`Line`], the same on every surface, and each answer it reads is one JSON object of
//! the type [`Reply`]. Its flags are the flags that the pages name for a harness: `--version`,
//! `--session-id`, `--resume`, `--fork`, `--model` and `--prompt`. It imitates no real harness,
//! so nothing of it has to follow a release of one.
//!
//! # Which surface states which step
//!
//! | Surface | States |
//! |---|---|
//! | a hook, HTTP or command | every step but the status and a limit, a tool call twice: before it runs and after it ended, and a prompt that nobody typed twice: before it begins its turn and after |
//! | the status line | the status and a limit |
//! | the stream | every step but the status |
//! | the transcript | the conversation: every step but the status, a limit and the end of the process |
//! | telemetry | a model request, a tool call and a limit |
//!
//! The harness asks its hooks before a prompt that Hive, an agent, a schedule or a replay put in,
//! and takes a prompt that the person typed at once, as it always did.
//!
//! A wait says nothing. The interrupt that ends one is said as that wait, as the end of its turn,
//! and a follow-up as the prompt of the turn that it begins. A hook and the status line wait for
//! their answer, and nothing else does.
//!
//! # Lines on standard input
//!
//! One JSON object per line, with one key: `{"follow_up":"<text>"}`, `{"interrupt":true}`,
//! `{"stop":true}`, `{"workers_ended":true}` and
//! `{"answer":{"id":"<id>","verdict":"allow"}}`, whose verdict is `allow` or `deny`. The
//! fourth is how a process that plays a session learns that the workers it started ended, as the
//! bench tells the engine, and the last is the answer to the permission that the session asked
//! for under that id, which a wait for it takes ([`Awaited::Answer`]).

use serde::{Deserialize, Serialize};

use super::dialect::{Dialect, Moment, Said, Started, Verdict};
use super::engine::{Came, Emitted, Surface, Surfaces};
use super::script::{Awaited, Decision, Step};

/// The name that the native dialect reports where its script names none.
pub const HARNESS: &str = "hive-fake";

/// The version of the form of a line. An adapter of the dialect tests against it.
pub const LINE: u32 = 1;

/// One thing that the native dialect says, on any surface.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
    /// The version of this form, [`LINE`].
    pub fake: u32,
    /// The name of the harness.
    pub harness: String,
    /// The version of the harness, where it reports one.
    pub version: Option<String>,
    /// The harness's own id of the session.
    pub session: String,
    /// The harness's own id of the session that started this one.
    pub parent: Option<String>,
    /// The model of the session, which a model request names where it names no model of its own.
    pub model: String,
    /// The workspace of the session.
    pub workspace: String,
    /// The time of the step, in milliseconds of Unix time.
    pub at_ms: i64,
    /// The place of the step in its script, from 0: the same on every surface and in every
    /// process.
    pub count: u64,
    /// The turn that the step belongs to: the count of the prompt that began it, or `None`
    /// outside a turn.
    pub turn: Option<u64>,
    /// Whether the step is said before it happens or after.
    pub moment: Moment,
    /// The step, as it happened. The time at which a window of a limit resets is stated in
    /// milliseconds of Unix time, as every time of a line is.
    pub step: Step,
}

impl Line {
    /// The line of one step of one session, as the native dialect says it.
    pub fn of(said: &Said<'_>) -> Self {
        let script = said.script;
        let harness = if script.harness.is_empty() {
            HARNESS
        } else {
            &script.harness
        };
        let step = match said.step {
            // The reset is a time of the line, made as the engine makes the time of a step: the
            // start of the scenario and the time after it. A start is a time of an event, so the
            // sum is not before 1970, and a sum that would be is stated as 1970.
            Step::Limit {
                window,
                used_percent,
                resets_at_ms,
            } => Step::Limit {
                window: window.clone(),
                used_percent: *used_percent,
                resets_at_ms: u64::try_from(
                    script
                        .start_ms
                        .saturating_add(i64::try_from(*resets_at_ms).unwrap_or(i64::MAX)),
                )
                .unwrap_or(0),
            },
            step => step.clone(),
        };
        Self {
            fake: LINE,
            harness: harness.to_owned(),
            version: script.version.clone(),
            session: script.session.clone(),
            parent: script.parent.clone(),
            model: script.model.clone(),
            workspace: script.workspace.clone(),
            at_ms: said.at_ms,
            count: said.count,
            turn: said.turn,
            moment: said.moment,
            step,
        }
    }

    /// The JSON object of the line, without a line feed.
    pub fn text(&self) -> String {
        serde_json::to_string(self)
            .unwrap_or_else(|error| panic!("a line is JSON of strings and numbers: {error}"))
    }
}

/// One answer that the native dialect reads, to a hook.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Reply {
    GoOn,
    Refused {
        why: String,
    },
    Rewritten {
        input: String,
    },
    /// What was asked for waits for the person, who never answers in a fake session.
    Held {
        why: String,
    },
    /// It goes on with these texts for its model.
    Context {
        texts: Vec<String>,
    },
}

impl Reply {
    /// The answer as the bytes that a hook gives back.
    pub fn bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self)
            .unwrap_or_else(|error| panic!("an answer is JSON of strings: {error}"))
    }
}

/// One line on standard input: exactly one of its keys is set.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Steer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    follow_up: Option<String>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    interrupt: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    stop: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    workers_ended: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    answer: Option<Answer>,
}

/// The answer to a permission, on standard input.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    id: String,
    verdict: Decision,
}

/// The line on standard input that the native dialect takes as this, without its line feed.
pub fn input_of(came: &Came) -> String {
    let steer = match came {
        Came::FollowUp(text) => Steer {
            follow_up: Some(text.clone()),
            ..Steer::default()
        },
        Came::Interrupt => Steer {
            interrupt: true,
            ..Steer::default()
        },
        Came::Stop => Steer {
            stop: true,
            ..Steer::default()
        },
        Came::WorkersEnded => Steer {
            workers_ended: true,
            ..Steer::default()
        },
        Came::Answered { id, verdict } => Steer {
            answer: Some(Answer {
                id: id.clone(),
                verdict: *verdict,
            }),
            ..Steer::default()
        },
    };
    serde_json::to_string(&steer)
        .unwrap_or_else(|error| panic!("a line on standard input is JSON of one key: {error}"))
}

/// The flags that start the native harness as `started` says, the program's own flags left out.
pub fn flags(started: &Started) -> Vec<String> {
    if started.version_only {
        return vec!["--version".to_owned()];
    }
    let mut flags = Vec::new();
    for (flag, value) in [
        ("--session-id", &started.session),
        ("--resume", &started.resume),
    ] {
        flags.extend(
            value
                .iter()
                .flat_map(|value| [flag.to_owned(), value.clone()]),
        );
    }
    if started.fork {
        flags.push("--fork".to_owned());
    }
    for (flag, value) in [("--model", &started.model), ("--prompt", &started.prompt)] {
        flags.extend(
            value
                .iter()
                .flat_map(|value| [flag.to_owned(), value.clone()]),
        );
    }
    flags
}

/// Whether the native dialect states a step on a surface, at a moment.
fn states(surface: Surface, moment: Moment, step: &Step) -> bool {
    if matches!(step, Step::Await(awaited) if *awaited != Awaited::Interrupt) {
        return false;
    }
    let own = matches!(step, Step::Status | Step::Limit { .. });
    match (moment, surface) {
        (Moment::Before, Surface::HookHttp | Surface::HookCommand) => {
            matches!(step, Step::Tool { .. } | Step::Prompt { nobody: true, .. })
        }
        (Moment::Before, _) => false,
        (Moment::After, Surface::HookHttp | Surface::HookCommand) => !own,
        (Moment::After, Surface::StatusLine) => own,
        (Moment::After, Surface::Stream) => !matches!(step, Step::Status),
        (Moment::After, Surface::Transcript) => !own && !matches!(step, Step::End { .. }),
        (Moment::After, Surface::Telemetry) => {
            matches!(
                step,
                Step::Request(_) | Step::Tool { .. } | Step::Limit { .. }
            )
        }
    }
}

/// The dialect.
#[derive(Clone, Copy, Debug, Default)]
pub struct Native;

impl Dialect for Native {
    fn harness(&self) -> &str {
        HARNESS
    }

    fn says(&self, said: &Said<'_>, surfaces: &Surfaces) -> Vec<Emitted> {
        let text = Line::of(said).text();
        Surface::ALL
            .iter()
            .copied()
            .filter(|surface| surfaces.0.contains(surface))
            .filter(|surface| states(*surface, said.moment, said.step))
            .map(|surface| {
                let mut bytes = text.clone().into_bytes();
                if matches!(surface, Surface::Stream | Surface::Transcript) {
                    bytes.push(b'\n');
                }
                Emitted {
                    surface,
                    bytes,
                    answered: matches!(
                        surface,
                        Surface::HookHttp | Surface::HookCommand | Surface::StatusLine
                    ),
                }
            })
            .collect()
    }

    /// A hook's answer is a [`Reply`], and anything else does not read. The status line's output
    /// is the line that the harness shows, whatever it says, and it goes on.
    fn reads(&self, surface: Surface, answer: &[u8]) -> Verdict {
        match surface {
            Surface::HookHttp | Surface::HookCommand => {
                match serde_json::from_slice::<Reply>(answer) {
                    Ok(Reply::GoOn) => Verdict::GoOn,
                    Ok(Reply::Refused { why }) => Verdict::Refused(why),
                    Ok(Reply::Rewritten { input }) => Verdict::Rewritten(input),
                    Ok(Reply::Held { why }) => Verdict::Held(why),
                    Ok(Reply::Context { texts }) => Verdict::Context(texts),
                    Err(_) => Verdict::Unread,
                }
            }
            Surface::StatusLine => Verdict::GoOn,
            Surface::Stream | Surface::Transcript | Surface::Telemetry => Verdict::Unread,
        }
    }

    /// Every flag at most once, each value the argument after its flag, whatever it holds, and
    /// `--fork` only with `--resume`. `--version` asks for the version alone, and the flags beside
    /// it are read and play no part.
    fn started(&self, args: &[String]) -> Result<Started, String> {
        let mut started = Started::default();
        let mut seen = Vec::new();
        let mut args = args.iter();
        while let Some(flag) = args.next() {
            if seen.contains(flag) {
                return Err(format!("`{flag}` is given twice"));
            }
            seen.push(flag.clone());
            let value = match flag.as_str() {
                "--version" => {
                    started.version_only = true;
                    continue;
                }
                "--fork" => {
                    started.fork = true;
                    continue;
                }
                "--session-id" => &mut started.session,
                "--resume" => &mut started.resume,
                "--model" => &mut started.model,
                "--prompt" => &mut started.prompt,
                other => {
                    return Err(format!(
                        "`{other}` is no flag of the native harness, which takes --version, \
                         --session-id, --resume, --fork, --model and --prompt"
                    ));
                }
            };
            let Some(given) = args.next() else {
                return Err(format!("`{flag}` needs a value after it"));
            };
            *value = Some(given.clone());
        }
        if started.fork && started.resume.is_none() {
            return Err(
                "`--fork` forks the session that `--resume` names, and none is named".into(),
            );
        }
        Ok(started)
    }

    fn takes(&self, line: &[u8]) -> Option<Came> {
        let Steer {
            follow_up,
            interrupt,
            stop,
            workers_ended,
            answer,
        } = serde_json::from_slice(line.trim_ascii()).ok()?;
        let mut came = follow_up
            .map(Came::FollowUp)
            .into_iter()
            .chain(interrupt.then_some(Came::Interrupt))
            .chain(stop.then_some(Came::Stop))
            .chain(workers_ended.then_some(Came::WorkersEnded))
            .chain(answer.map(|Answer { id, verdict }| Came::Answered { id, verdict }));
        match (came.next(), came.next()) {
            (Some(one), None) => Some(one),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use proptest::test_runner::TestRunner;

    use super::*;
    use crate::fake::script::example;

    /// A limit states the time that it resets at as a time of the line, in milliseconds of Unix
    /// time: the start of the scenario and the time after it that the script gives, summed as the
    /// engine sums the time of a step, and 1970 where the sum is before it.
    #[test]
    fn a_limit_states_its_reset_as_a_time_of_the_line() {
        let limit = |resets_at_ms| Step::Limit {
            window: "five_hour".into(),
            used_percent: 40,
            resets_at_ms,
        };
        for (start_ms, after, stated) in [
            (example::START_MS, 18_000_000, 1_894_021_200_000),
            (-1000, 5000, 4000),
            (-5000, 1000, 0),
            (1, u64::MAX, i64::MAX.unsigned_abs()),
        ] {
            let step = limit(after);
            let mut script = example::script(vec![(0, step.clone())]);
            script.start_ms = start_ms;
            let line = Line::of(&Said {
                script: &script,
                at_ms: start_ms,
                count: 0,
                turn: None,
                moment: Moment::After,
                step: &step,
            });
            assert_eq!(
                line.step,
                limit(stated),
                "a limit {after} ms after a start at {start_ms} does not reset at {stated}: look at Line::of in crates/hive-testkit/src/fake/native.rs"
            );
        }
    }

    /// A start, written as flags and read back, is the start that it was written from: every
    /// value whatever it holds, `--fork` with `--resume`, and `--version` alone.
    #[test]
    fn the_flags_read_back_as_the_start_they_were_written_from() {
        let value = || proptest::option::of(any::<String>());
        let mut runner = TestRunner::new(hive_core::strategy::config());
        runner
            .run(
                &(value(), value(), any::<bool>(), value(), value(), any::<bool>()),
                |(session, resume, fork, model, prompt, version_only)| {
                    let started = if version_only {
                        Started {
                            version_only,
                            ..Started::default()
                        }
                    } else {
                        Started {
                            fork: fork && resume.is_some(),
                            session,
                            resume,
                            model,
                            prompt,
                            version_only,
                            ..Started::default()
                        }
                    };
                    prop_assert_eq!(Native.started(&flags(&started)), Ok(started));
                    Ok(())
                },
            )
            .unwrap_or_else(|error| {
                panic!("a start written as flags does not read back as itself: look at `flags` and Native::started in crates/hive-testkit/src/fake/native.rs: {error}")
            });
    }

    /// A flag that the native harness does not have, a flag without its value, a flag given twice
    /// and `--fork` without `--resume` are refused, each with its reason.
    #[test]
    fn a_command_line_the_harness_does_not_take_is_refused() {
        for (args, why) in [
            (
                &["--colour"][..],
                "`--colour` is no flag of the native harness",
            ),
            (&["--model"][..], "`--model` needs a value after it"),
            (
                &["--model", "a", "--model", "b"][..],
                "`--model` is given twice",
            ),
            (
                &["--fork"][..],
                "`--fork` forks the session that `--resume` names",
            ),
            (
                &["--resume", "s", "--fork", "--fork"][..],
                "`--fork` is given twice",
            ),
        ] {
            let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
            let refused = Native.started(&args);
            assert!(
                refused
                    .as_ref()
                    .is_err_and(|refused| refused.starts_with(why)),
                "{args:?} was not refused for its reason: look at Native::started in crates/hive-testkit/src/fake/native.rs: {refused:?}"
            );
        }
    }

    /// What comes to a session is one line on standard input that the dialect takes back as what
    /// came, and a line of none or of two keys is not taken.
    #[test]
    fn a_line_on_standard_input_reads_back_as_what_came() {
        for came in [
            Came::FollowUp("Go on.".into()),
            Came::FollowUp(String::new()),
            Came::Interrupt,
            Came::Stop,
            Came::WorkersEnded,
            Came::Answered {
                id: "toolu_01".into(),
                verdict: Decision::Allow,
            },
            Came::Answered {
                id: String::new(),
                verdict: Decision::Deny,
            },
        ] {
            let line = input_of(&came);
            assert!(
                !line.contains('\n'),
                "a line on standard input holds a line feed: {line}"
            );
            for written in [line.clone(), format!("{line}\n"), format!("{line}\r\n")] {
                assert_eq!(
                    Native.takes(written.as_bytes()),
                    Some(came.clone()),
                    "a line on standard input does not read back as what came: look at `input_of` and Native::takes in crates/hive-testkit/src/fake/native.rs: {written:?}"
                );
            }
        }
        assert_eq!(input_of(&Came::Interrupt), r#"{"interrupt":true}"#);
        assert_eq!(
            input_of(&Came::Answered {
                id: "toolu_01".into(),
                verdict: Decision::Deny,
            }),
            r#"{"answer":{"id":"toolu_01","verdict":"deny"}}"#
        );
        for line in [
            "",
            "{}",
            "interrupt",
            r#"{"interrupt":false}"#,
            r#"{"follow_up":null}"#,
            r#"{"interrupt":true,"stop":true}"#,
            r#"{"follow_up":"a","stop":true}"#,
            r#"{"pause":true}"#,
            r#"{"answer":null}"#,
            r#"{"answer":{"id":"toolu_01"}}"#,
            r#"{"answer":{"id":"toolu_01","verdict":"maybe"}}"#,
            r#"{"answer":{"id":"toolu_01","verdict":"allow","why":"ok"}}"#,
            r#"{"answer":{"id":"toolu_01","verdict":"allow"},"stop":true}"#,
        ] {
            assert_eq!(
                Native.takes(line.as_bytes()),
                None,
                "a line that says no one thing was taken: look at Native::takes: {line}"
            );
        }
    }
}
