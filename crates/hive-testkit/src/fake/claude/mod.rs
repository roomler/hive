//! The dialect of Claude Code, as far as its hooks and its status line go.
//!
//! It speaks Claude Code in two ways. A script of the kit, which every dialect plays, says its
//! start, the start and the end of a worker, and its end on the four points that the adapter of
//! `hive-claude` read first, through the surfaces of the kit (this file). A case says what one
//! process of Claude Code sends to its hooks and to its status line, from its start to its end:
//! the points that the adapter reads, beside those that it does not, with their keys in the order
//! of release 2.1.346 of the harness, in the orders of arrival that the harness gives
//! ([`case`]). The program plays a case through the hooks and the status line of its own settings
//! file, as the harness runs them ([`play`], [`hooks`], [`settings`]), with no network and no
//! model. Where its variables say so, a case writes its transcripts in the shapes of release
//! 2.1.332, workers and failed calls in those of release 2.1.347 ([`transcript`]), and posts its
//! telemetry as OTLP logs in JSON in the shapes of release 2.1.347 to an endpoint on loopback
//! ([`telemetry`]). The doc of `hive_claude::hooks::HookInput` lists the fields that the adapter reads
//! beside the ones that the page "Hooks reference" of the documentation of Claude Code gives
//! (<https://code.claude.com/docs/en/hooks>).
//!
//! Block B07 wrote the four points of a script from that page and from the fields of a recorded
//! session of release 2.1.332, and the cases from the recording of release 2.1.346 and the design
//! of block B12, which holds the adapter to them.
//!
//! # The points of a script
//!
//! | Step | Point | Said by |
//! |---|---|---|
//! | the start of a session without a parent | `SessionStart`: `source` `startup`, or `resume` for a session taken up again, and the model of the script | the session |
//! | the start of a session with a parent | `SubagentStart`, under the `session_id` of the parent, with its own id as `agent_id` and as `agent_type` | the worker |
//! | the end of a turn of a session with a parent | `SubagentStop`, in the same way | the worker |
//! | the end of the process of a session without a parent | `SessionEnd`, `reason` `prompt_input_exit`, as a person ends a session that they started | the session |
//! | a tool call before it runs, where `--settings` names hooks ([`Asking`]) | `PreToolUse`: the tool, the id of the call and its input | the session, or the worker in it |
//!
//! Every other step of a script says nothing, and so does every surface that is no hook: Claude
//! Code states its status line, its transcript, its stream and its telemetry in forms of their
//! own, which a case writes and a script does not. A session with a parent plays a sub-agent,
//! which Claude Code hosts in the session of its parent. In a live play it runs as a process of its
//! own, and speaks as the sub-agent of that session: under its parent's id. A sub-agent of Claude
//! Code ends its work once, so a script of a worker ends one turn.
//!
//! The id of a sub-agent is the id of its script, since every id of the kit is a name of its
//! scenario, where Claude Code gives `a` and 16 hexadecimal digits, and its type is that id too.
//! The folder of a session (`cwd`) is the workspace of its script, as the scenario names it. The
//! paths, the scratch folder, the id of a prompt and the effort are invented. A sub-agent ends
//! with its last message, and with no task in the background and no schedule of its session.
//!
//! **The id of a prompt is the harness's own.** Claude Code names each turn by an id that it makes, and never by the
//! `uuid` under which its standard input gave it the prompt. So each turn of a script has an id of its own here, no
//! hook has one that came on the input, and no line of the stream names it. A prompt that comes while a turn runs
//! joins that turn and has its id. What a session does behind a turn has the id of that turn, and what it does before
//! any has that of the first. A worker does not know which turn of its parent started it, and names the first.
//!
//! # The replies that it reads
//!
//! A hook's answer is read as Claude Code reads the reply of a hook that waits, in the forms of the
//! page "Hooks reference": an empty answer or an object of JSON reads, and anything else does not.
//! Of an object, the first of these that it holds gives the verdict:
//!
//! | The reply holds | Verdict |
//! |---|---|
//! | `decision` `block`, with its `reason` | refused |
//! | `hookSpecificOutput.permissionDecision` `deny`, with its `permissionDecisionReason` | refused |
//! | `hookSpecificOutput.decision.behavior` `deny`, with its `message` | refused |
//! | `hookSpecificOutput.permissionDecision` `ask`, with its `permissionDecisionReason` | held |
//! | `hookSpecificOutput.updatedInput` or `hookSpecificOutput.updatedToolOutput` | rewritten, to the text where it is a text of JSON and to its JSON otherwise |
//! | `hookSpecificOutput.additionalContext` | context, the one text |
//! | anything else | it goes on |
//!
//! A held prompt (`UserPromptSubmit`) has the reply of a refused one, `decision` `block`, as Claude
//! Code has no hold of a prompt of its own: so it reads as refused, and either keeps the prompt out.
//! A hold of a permission asked for is the empty reply, with which Claude Code asks the person, and
//! it reads as going on. Of the points of a script the engine acts on the answer to `PreToolUse` alone.
//!
//! # Flags and standard input
//!
//! It takes the flags of Claude Code that a start of a session needs: `--version`, `--session-id`,
//! `--resume`, `--fork-session`, `--model` and `-p` (or `--print`), each at most once,
//! `--fork-session` only with `--resume`, and one word that is no flag, the prompt. `-p` makes a
//! case headless, and a script plays alike with it and without it. It takes the flags of the
//! stream as well, each at most once and held to the rules of [`stream::check`]: where the output
//! is the stream, a script plays in the dialect of [`stream`], which writes the lines of Claude
//! Code's stream beside the hooks. A line on the standard input of
//! a script is a line of the kit's own form ([`super::native`]), which a runner writes to every
//! session whatever its dialect. A case reads its standard input for the answer to its question
//! of trust alone.

pub mod case;
pub mod hooks;
mod json;
pub mod play;
#[cfg(test)]
mod played;
pub mod settings;
pub mod stream;
pub mod telemetry;
pub mod transcript;

use serde_json::{Map, Value, json};

use super::dialect::{Dialect, Moment, Said, Started, Verdict};
use super::engine::{Came, Emitted, Surface, Surfaces};
use super::native::Native;
use super::script::{Awaited, Script, Step};

/// The verdict of the reply of a hook, as the module doc lists the forms that Claude Code reads.
fn verdict_of(reply: &Map<String, Value>) -> Verdict {
    let text = |value: Option<&Value>| value.and_then(Value::as_str).unwrap_or_default().to_owned();
    let specific = reply.get("hookSpecificOutput");
    let at = |key: &str| specific.and_then(|specific| specific.get(key));
    let decision = at("permissionDecision").and_then(Value::as_str);
    let reason = || text(at("permissionDecisionReason"));
    let behavior = at("decision").and_then(|decision| decision.get("behavior"));
    if reply.get("decision").and_then(Value::as_str) == Some("block") {
        Verdict::Refused(text(reply.get("reason")))
    } else if decision == Some("deny") {
        Verdict::Refused(reason())
    } else if behavior.and_then(Value::as_str) == Some("deny") {
        Verdict::Refused(text(
            at("decision").and_then(|decision| decision.get("message")),
        ))
    } else if decision == Some("ask") {
        Verdict::Held(reason())
    } else if let Some(rewritten) = at("updatedInput").or_else(|| at("updatedToolOutput")) {
        Verdict::Rewritten(
            rewritten
                .as_str()
                .map_or_else(|| rewritten.to_string(), str::to_owned),
        )
    } else if let Some(context) = at("additionalContext") {
        Verdict::Context(vec![text(Some(context))])
    } else {
        Verdict::GoOn
    }
}

/// The name of the harness, which its adapter declares.
pub const HARNESS: &str = "claude-code";

/// The last message of a sub-agent, as `SubagentStop` states it: invented.
const LAST_MESSAGE: &str = "The work is done.";

/// The dialect of Claude Code.
#[derive(Clone, Copy, Debug, Default)]
pub struct Claude;

/// The transcript of a session in the form of the page: invented, under the workspace.
fn transcript(script: &Script, session: &str) -> String {
    format!("~/.claude/projects/{}/{session}.jsonl", script.workspace)
}

/// The fields that every input has, for a session of this id.
fn common(script: &Script, session: &str, point: &str) -> Map<String, Value> {
    let mut input = Map::new();
    input.insert("session_id".into(), json!(session));
    input.insert("transcript_path".into(), json!(transcript(script, session)));
    input.insert("cwd".into(), json!(script.workspace));
    input.insert(
        "scratchpad_dir".into(),
        json!(format!("~/.claude/scratchpad/{session}")),
    );
    input.insert("hook_event_name".into(), json!(point));
    input
}

/// The fields of a hook that fires inside the turn `nth` of a session of this id: the id of its
/// prompt, and of the sub-agent where the script plays one.
fn in_turn(script: &Script, session: &str, point: &str, nth: usize) -> Map<String, Value> {
    let mut input = common(script, session, point);
    let prompt = if nth <= 1 {
        format!("{session}.prompt")
    } else {
        format!("{session}.prompt-{nth}")
    };
    input.insert("prompt_id".into(), json!(prompt));
    if script.parent.is_some() {
        input.insert("agent_id".into(), json!(script.session));
        input.insert("agent_type".into(), json!(script.session));
    }
    input
}

/// How many turns the session has begun as it says the step of this count. For a worker it is the one turn of its
/// parent that it names.
fn turns(script: &Script, count: u64) -> usize {
    if script.parent.is_some() {
        1
    } else {
        begun(script, count).len()
    }
}

/// The counts of the prompts that began a turn, up to the step of this count. One that comes while a turn runs begins
/// none.
fn begun(script: &Script, count: u64) -> Vec<u64> {
    let (mut begun, mut open) = (Vec::new(), false);
    for (at, timed) in (0..=count).zip(&script.steps) {
        match timed.step {
            Step::Prompt { .. } | Step::Await(Awaited::FollowUp) if !open => {
                begun.push(at);
                open = true;
            }
            Step::Stop | Step::Await(Awaited::Interrupt) | Step::End { .. } => open = false,
            _ => {}
        }
    }
    begun
}

/// The dialect `0` of Claude Code in a session whose start names hooks with `--settings`: it asks the
/// command hooks before each tool call as well, and acts on their answers. A session without the
/// flag asks nothing there, since its dialect says no `PreToolUse`.
pub struct Asking(pub Box<dyn Dialect>);

impl Dialect for Asking {
    fn harness(&self) -> &str {
        self.0.harness()
    }

    fn says(&self, said: &Said<'_>, surfaces: &Surfaces) -> Vec<Emitted> {
        let mut emitted = self.0.says(said, surfaces);
        if said.moment == Moment::Before
            && surfaces.0.contains(&Surface::HookCommand)
            && let Step::Tool {
                id, name, input, ..
            } = said.step
        {
            let session = said.script.parent.as_ref().unwrap_or(&said.script.session);
            let mut asked = in_turn(
                said.script,
                session,
                "PreToolUse",
                turns(said.script, said.count),
            );
            asked.insert("permission_mode".into(), json!("default"));
            asked.insert("tool_name".into(), json!(name));
            asked.insert("tool_input".into(), stream::input_of(input));
            asked.insert("tool_use_id".into(), json!(id));
            emitted.push(Emitted {
                surface: Surface::HookCommand,
                bytes: Value::Object(asked).to_string().into_bytes(),
                answered: true,
            });
        }
        emitted
    }

    fn reads(&self, surface: Surface, answer: &[u8]) -> Verdict {
        self.0.reads(surface, answer)
    }

    fn started(&self, args: &[String]) -> Result<Started, String> {
        self.0.started(args)
    }

    fn takes(&self, line: &[u8]) -> Option<Came> {
        self.0.takes(line)
    }

    fn refuses(&self, line: &[u8]) -> Option<String> {
        self.0.refuses(line)
    }

    fn replies(&self, line: &[u8]) -> Option<Vec<u8>> {
        self.0.replies(line)
    }
}

/// The input of the hook that a step of a script fires, where it fires one, in the first turn of its session.
pub fn input_of(script: &Script, step: &Step) -> Option<Value> {
    input_in(script, step, 1)
}

/// The same in the turn `nth` of the session.
fn input_in(script: &Script, step: &Step, nth: usize) -> Option<Value> {
    let input = match (step, script.parent.as_deref()) {
        (Step::Start { resumed_from }, None) => {
            let mut input = common(script, &script.session, "SessionStart");
            let source = if resumed_from.is_some() {
                "resume"
            } else {
                "startup"
            };
            input.insert("source".into(), json!(source));
            input.insert("model".into(), json!(script.model));
            input
        }
        (Step::Start { .. }, Some(parent)) => in_turn(script, parent, "SubagentStart", nth),
        (Step::Stop, Some(parent)) => {
            let mut input = in_turn(script, parent, "SubagentStop", nth);
            input.insert("permission_mode".into(), json!("default"));
            input.insert("effort".into(), json!("medium"));
            input.insert("stop_hook_active".into(), json!(false));
            input.insert(
                "agent_transcript_path".into(),
                json!(format!(
                    "~/.claude/projects/{}/{parent}/subagents/agent-{}.jsonl",
                    script.workspace, script.session
                )),
            );
            input.insert("last_assistant_message".into(), json!(LAST_MESSAGE));
            input.insert("background_tasks".into(), json!([]));
            input.insert("session_crons".into(), json!([]));
            input
        }
        (Step::End { .. }, None) => {
            let mut input = in_turn(script, &script.session, "SessionEnd", nth);
            input.insert("reason".into(), json!("prompt_input_exit"));
            input
        }
        _ => return None,
    };
    Some(Value::Object(input))
}

impl Dialect for Claude {
    fn harness(&self) -> &str {
        HARNESS
    }

    fn says(&self, said: &Said<'_>, surfaces: &Surfaces) -> Vec<Emitted> {
        if said.moment != Moment::After {
            return Vec::new();
        }
        let Some(input) = input_in(said.script, said.step, turns(said.script, said.count)) else {
            return Vec::new();
        };
        let bytes = input.to_string().into_bytes();
        Surface::ALL
            .iter()
            .copied()
            .filter(|surface| matches!(surface, Surface::HookHttp | Surface::HookCommand))
            .filter(|surface| surfaces.0.contains(surface))
            .map(|surface| Emitted {
                surface,
                bytes: bytes.clone(),
                answered: true,
            })
            .collect()
    }

    fn reads(&self, surface: Surface, answer: &[u8]) -> Verdict {
        if !matches!(surface, Surface::HookHttp | Surface::HookCommand) {
            return Verdict::Unread;
        }
        if answer.trim_ascii().is_empty() {
            return Verdict::GoOn;
        }
        match serde_json::from_slice::<Map<String, Value>>(answer) {
            Ok(reply) => verdict_of(&reply),
            Err(_) => Verdict::Unread,
        }
    }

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
                "--fork-session" => {
                    started.fork = true;
                    continue;
                }
                // Headless, which a case plays (`play.rs`) and a script does not tell apart.
                "-p" | "--print" => {
                    started.print = true;
                    continue;
                }
                "--verbose" => {
                    started.verbose = true;
                    continue;
                }
                "--replay-user-messages" => {
                    started.replay = true;
                    continue;
                }
                "--include-hook-events" => {
                    started.hook_events = true;
                    continue;
                }
                word if !word.starts_with('-') && started.prompt.is_none() => {
                    started.prompt = Some(word.to_owned());
                    continue;
                }
                "--session-id" => &mut started.session,
                "--resume" => &mut started.resume,
                "--model" => &mut started.model,
                "--input-format" => &mut started.input_format,
                "--output-format" => &mut started.output_format,
                "--permission-prompt-tool" => &mut started.prompt_tool,
                "--permission-mode" => &mut started.permission_mode,
                "--effort" => &mut started.effort,
                "--max-budget-usd" => &mut started.max_budget,
                "--agents" => &mut started.agents,
                "--agent" => &mut started.agent,
                "--settings" => &mut started.settings,
                other => {
                    return Err(format!(
                        "`{other}` is no flag that the dialect of Claude Code takes: it takes \
                         --version, --session-id, --resume, --fork-session, --model, -p, the \
                         flags of the stream ({}) and a prompt",
                        stream::FLAGS.join(", ")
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
                "`--fork-session` forks the session that `--resume` names, and none is named"
                    .into(),
            );
        }
        stream::check(&started)?;
        Ok(started)
    }

    fn takes(&self, line: &[u8]) -> Option<Came> {
        Native.takes(line)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::fake::engine::{Engine, Next};
    use crate::fake::native;
    use crate::fake::script::example::script;

    /// Every surface.
    fn all() -> Surfaces {
        Surfaces(Surface::ALL.to_vec())
    }

    /// A script of the session `coordinator` of Claude Code, of these steps.
    fn of_claude(steps: Vec<(u64, Step)>) -> Script {
        Script {
            harness: HARNESS.into(),
            version: None,
            ..script(steps)
        }
    }

    /// The coordinator of the examples: it starts, prompts, spawns a worker, waits for it, ends
    /// its turn and ends.
    fn coordinator() -> Script {
        of_claude(vec![
            (0, Step::Start { resumed_from: None }),
            (
                0,
                Step::Prompt {
                    text: "Review the change.".into(),
                    nobody: false,
                },
            ),
            (
                1000,
                Step::Spawn {
                    session: "explore".into(),
                    role: None,
                },
            ),
            (2000, Step::Await(Awaited::Workers)),
            (3000, Step::Stop),
            (4000, Step::End { exit: 0 }),
        ])
    }

    /// A worker of that coordinator: it starts, ends its turn, and its process ends.
    fn worker() -> Script {
        Script {
            session: "explore".into(),
            parent: Some("coordinator".into()),
            ..of_claude(vec![
                (1000, Step::Start { resumed_from: None }),
                (1500, Step::Stop),
                (1500, Step::End { exit: 0 }),
            ])
        }
    }

    /// Plays a script to its end on these surfaces, each wait given what it waits for: the input
    /// of each hook said, as JSON, with its surface.
    fn played(script: Script, surfaces: &Surfaces) -> Vec<(Surface, Value)> {
        let mut engine = Engine::new(script, Box::new(Claude), surfaces.clone());
        let mut said = Vec::new();
        for _ in 0..1000 {
            match engine.step() {
                Next::Say(emitted) => {
                    for one in emitted {
                        assert!(one.answered, "a hook waits for its answer");
                        let input = serde_json::from_slice(&one.bytes)
                            .unwrap_or_else(|error| panic!("the dialect said no JSON: {error}"));
                        said.push((one.surface, input));
                        engine.answered(one.surface, b"");
                    }
                }
                Next::Wait(awaited) => engine.came(match awaited {
                    Awaited::Workers => Came::WorkersEnded,
                    Awaited::Stop => Came::Stop,
                    Awaited::Interrupt => Came::Interrupt,
                    Awaited::FollowUp => Came::FollowUp("Go on.".into()),
                    Awaited::Answer => panic!("the scripts of these plays wait for no answer"),
                }),
                Next::Done(_) => return said,
            }
        }
        panic!("the script did not end within 1000 steps");
    }

    /// The points of what a play said, in their order.
    fn points(said: &[(Surface, Value)]) -> Vec<String> {
        said.iter()
            .map(|(_, input)| input["hook_event_name"].as_str().unwrap_or("").to_owned())
            .collect()
    }

    /// The keys of an input.
    fn keys(input: &Value) -> BTreeSet<&str> {
        input
            .as_object()
            .map(|input| input.keys().map(String::as_str).collect())
            .unwrap_or_default()
    }

    #[test]
    fn a_session_says_its_start_and_its_end_on_its_hooks_alone() {
        let said = played(coordinator(), &all());
        assert_eq!(
            points(&said),
            ["SessionStart", "SessionStart", "SessionEnd", "SessionEnd"]
        );
        let surfaces: Vec<Surface> = said.iter().map(|(surface, _)| *surface).collect();
        assert_eq!(
            surfaces,
            [
                Surface::HookHttp,
                Surface::HookCommand,
                Surface::HookHttp,
                Surface::HookCommand
            ]
        );
        let start = &said[0].1;
        assert_eq!(start["session_id"], "coordinator");
        assert_eq!(start["source"], "startup");
        assert_eq!(start["model"], "model-a");
        assert_eq!(start["cwd"], "shop-backend");
        assert_eq!(said[2].1["reason"], "prompt_input_exit");
        let none = played(
            coordinator(),
            &Surfaces(vec![Surface::StatusLine, Surface::Stream]),
        );
        assert!(
            none.is_empty(),
            "a surface that is no hook states nothing: {none:?}"
        );
    }

    #[test]
    fn a_worker_speaks_as_the_sub_agent_of_its_parent() {
        let said = played(worker(), &Surfaces(vec![Surface::HookCommand]));
        assert_eq!(points(&said), ["SubagentStart", "SubagentStop"]);
        for (_, input) in &said {
            assert_eq!(input["session_id"], "coordinator", "{input}");
            assert_eq!(input["agent_id"], "explore", "{input}");
            assert_eq!(input["agent_type"], "explore", "{input}");
        }
    }

    #[test]
    fn each_point_has_the_fields_of_the_recorded_session() {
        let common = [
            "session_id",
            "transcript_path",
            "cwd",
            "scratchpad_dir",
            "hook_event_name",
        ];
        let with = |more: &[&'static str]| -> BTreeSet<&'static str> {
            common.iter().chain(more).copied().collect()
        };
        let mut said = played(coordinator(), &Surfaces(vec![Surface::HookCommand]));
        said.extend(played(worker(), &Surfaces(vec![Surface::HookCommand])));
        let expected = [
            ("SessionStart", with(&["source", "model"])),
            ("SessionEnd", with(&["prompt_id", "reason"])),
            (
                "SubagentStart",
                with(&["prompt_id", "agent_id", "agent_type"]),
            ),
            (
                "SubagentStop",
                with(&[
                    "prompt_id",
                    "agent_id",
                    "agent_type",
                    "permission_mode",
                    "effort",
                    "stop_hook_active",
                    "agent_transcript_path",
                    "last_assistant_message",
                    "background_tasks",
                    "session_crons",
                ]),
            ),
        ];
        let named: Vec<&str> = expected.iter().map(|(point, _)| *point).collect();
        assert_eq!(points(&said), named);
        for ((_, input), (point, fields)) in said.iter().zip(&expected) {
            assert_eq!(&keys(input), fields, "{point}");
        }
    }

    #[test]
    fn a_session_taken_up_again_starts_as_a_resume() {
        let resumed = of_claude(vec![(
            0,
            Step::Start {
                resumed_from: Some("before".into()),
            },
        )]);
        let said = played(resumed, &Surfaces(vec![Surface::HookCommand]));
        assert_eq!(said[0].1["source"], "resume");
    }

    /// Each form of a reply that Claude Code reads gives its verdict, a refusal before a hold, a
    /// hold before a rewrite, and a rewrite before context.
    #[test]
    fn each_reply_of_a_hook_reads_as_claude_code_reads_it() {
        let cases: [(&str, Verdict); 9] = [
            (
                r#"{"decision":"block","reason":"not here"}"#,
                Verdict::Refused("not here".into()),
            ),
            (
                r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"no push"}}"#,
                Verdict::Refused("no push".into()),
            ),
            (
                r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"deny","message":"no"}}}"#,
                Verdict::Refused("no".into()),
            ),
            (
                r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"ask","permissionDecisionReason":"ask the person"}}"#,
                Verdict::Held("ask the person".into()),
            ),
            (
                r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","updatedInput":"ls -a"}}"#,
                Verdict::Rewritten("ls -a".into()),
            ),
            (
                r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","updatedInput":{"command":"ls"}}}"#,
                Verdict::Rewritten(r#"{"command":"ls"}"#.into()),
            ),
            (
                r#"{"hookSpecificOutput":{"hookEventName":"PostToolUse","updatedToolOutput":"short"}}"#,
                Verdict::Rewritten("short".into()),
            ),
            (
                r#"{"hookSpecificOutput":{"hookEventName":"UserPromptSubmit","additionalContext":"the cache is cold"}}"#,
                Verdict::Context(vec!["the cache is cold".into()]),
            ),
            (
                r#"{"decision":"block","reason":"first","hookSpecificOutput":{"permissionDecision":"ask","additionalContext":"later"}}"#,
                Verdict::Refused("first".into()),
            ),
        ];
        for (reply, verdict) in cases {
            for surface in [Surface::HookCommand, Surface::HookHttp] {
                assert_eq!(Claude.reads(surface, reply.as_bytes()), verdict, "{reply}");
            }
        }
        let held_or_rewritten = r#"{"hookSpecificOutput":{"permissionDecision":"ask","permissionDecisionReason":"wait","updatedInput":"ls"}}"#;
        assert_eq!(
            Claude.reads(Surface::HookHttp, held_or_rewritten.as_bytes()),
            Verdict::Held("wait".into())
        );
        let allowed = r#"{"hookSpecificOutput":{"permissionDecision":"allow"}}"#;
        assert_eq!(
            Claude.reads(Surface::HookHttp, allowed.as_bytes()),
            Verdict::GoOn
        );
    }

    #[test]
    fn every_answer_that_reads_lets_the_harness_go_on() {
        for answer in [&b""[..], b"\n", b"{}", br#"{"continue":true}"#] {
            assert_eq!(Claude.reads(Surface::HookCommand, answer), Verdict::GoOn);
            assert_eq!(Claude.reads(Surface::HookHttp, answer), Verdict::GoOn);
        }
        assert_eq!(
            Claude.reads(Surface::HookCommand, b"go on"),
            Verdict::Unread
        );
        assert_eq!(Claude.reads(Surface::StatusLine, b"{}"), Verdict::Unread);
    }

    #[test]
    fn its_flags_are_those_that_a_start_of_claude_code_needs() {
        let args = |words: &[&str]| -> Vec<String> { words.iter().map(|w| (*w).into()).collect() };
        let started = Claude
            .started(&args(&["--session-id", "s1", "--model", "a-model"]))
            .unwrap_or_else(|why| panic!("a start of a session is taken: {why}"));
        assert_eq!(started.id(), Ok("s1".to_owned()));
        assert_eq!(started.model.as_deref(), Some("a-model"));
        let forked = Claude
            .started(&args(&[
                "--resume",
                "s1",
                "--fork-session",
                "--session-id",
                "s2",
            ]))
            .unwrap_or_else(|why| panic!("a fork is taken: {why}"));
        assert_eq!(forked.id(), Ok("s2".to_owned()));
        assert!(
            Claude
                .started(&args(&["--version"]))
                .is_ok_and(|started| started.version_only)
        );
        let headless = Claude
            .started(&args(&["-p", "--session-id", "s1", "Say hello."]))
            .unwrap_or_else(|why| panic!("a headless start with its prompt is taken: {why}"));
        assert_eq!(headless.prompt.as_deref(), Some("Say hello."));
        assert!(
            Claude
                .started(&args(&["--print", "--session-id", "s1"]))
                .is_ok()
        );
        for refused in [
            &["--prompt", "x"][..],
            &["--session-id", "a", "--session-id", "b"],
            &["--fork-session", "--session-id", "s2"],
            &["--model"],
            &["-p", "-p", "--session-id", "s1"],
            &["--session-id", "s1", "one", "two"],
        ] {
            assert!(
                Claude.started(&args(refused)).is_err(),
                "{refused:?} is taken"
            );
        }
    }

    #[test]
    fn a_line_on_standard_input_is_of_the_kits_own_form() {
        for came in [
            Came::FollowUp("Go on.".into()),
            Came::Interrupt,
            Came::Stop,
            Came::WorkersEnded,
        ] {
            let line = native::input_of(&came);
            assert_eq!(Claude.takes(line.as_bytes()), Some(came));
        }
        assert_eq!(Claude.takes(b"{\"prompt\":\"x\"}"), None);
    }
}
