//! The closed lists of the pages are the values of their types. Where a page or the glossary
//! names every value of a type, as the kinds of a needs-you item, the classes of a tool or the
//! outcomes of a run, it names each value once and in the order in which the type declares it, so
//! that a value added to the type shows on the page in its place.
//!
//! Each list says where it is on its page and the words the page uses for each value. The test
//! holds the values of those words equal to the values of the type, in their order, and holds the
//! page to the words: a table names exactly them in its first column, and a text holds them in its
//! own words, in their order. So a value added to the type fails here until the page names it, and
//! a word changed on the page fails here until the list is changed with it.
//!
//! Every other type whose values are words has its values said in prose, and each value is held to
//! the page and the words that say it, so that no value passes without a place on a page.
//!
//! The pages also say where something is of a kind that a later block adds, in fixed words, and
//! `docs/concepts/event.md` lists each such thing with the pages that say so. The test of that list
//! holds it to the pages both ways: every page and block in those words is on the list, and every
//! page of a line holds the words that say the thing of the line beside its block.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde::de::DeserializeOwned;

use crate::event::placement::Level;
use crate::event::schedule::{
    ConditionCheck, FiringCondition, FiringOutcome, StopRule, WorkflowStepKind,
};
use crate::event::tool::ToolClass;
use crate::needs::NeedsYouKind;
use crate::placement::{AccountSource, HarnessSource, NodeSource, TierSource, WorkspaceSource};
use crate::plan::{NeedKind, Origin};
use crate::spine::{Prompter, RotationCause, RunOutcome, Trigger};
use crate::strategy::variant_order;

/// Where a page gives a closed list.
enum Form {
    /// The first column of the first table after the line that holds this text, each cell
    /// without its emphasis, its code marks and its links.
    Table(&'static str),
    /// This text, word for word, which holds the words of the list in their order. It begins with
    /// the words before the list, so that a value written before the first is not in it. It ends
    /// with its last word, so that what follows it on the page shows whether the list goes on, or
    /// it goes on with the words after the list, so that a value written after the last is not in
    /// it.
    Text(&'static str),
}

/// A closed list of a page: the page, the place on it in words, where it is, the words of the page
/// with the value each names, the type and its values in the order of its declaration.
struct List {
    page: &'static str,
    place: &'static str,
    form: Form,
    words: &'static [(&'static str, &'static str)],
    of: &'static str,
    values: fn() -> Vec<String>,
}

/// The values of an enum that serde reads by name, in the order of its declaration.
fn values<T: DeserializeOwned>() -> Vec<String> {
    variant_order::<T>()
        .into_iter()
        .map(str::to_owned)
        .collect()
}

/// The classes of a tool, in the order of the exported schema's pattern, which is the order of
/// their declaration: each word, and `connector:<name>` for the tools of one connector. A tool
/// class is read from a text, so serde names no variant of it.
fn tool_classes() -> Vec<String> {
    let schema = crate::schema::event().to_value();
    let pattern = schema["$defs"]["ToolClass"]["pattern"]
        .as_str()
        .expect("the pattern of a tool class");
    let classes = pattern
        .strip_prefix("^(?:")
        .and_then(|rest| rest.strip_suffix(")$"))
        .expect("a pattern of alternatives");
    classes
        .split('|')
        .map(|class| match class.split_once(':') {
            Some((prefix, _)) => format!("{prefix}:<name>"),
            None => class.to_owned(),
        })
        .inspect(|class| {
            let text = class.replace("<name>", "github");
            assert!(ToolClass::try_from(text).is_ok(), "{class} is a tool class");
        })
        .collect()
}

/// Every closed list of the pages that names the values of a type.
const LISTS: &[List] = &[
    List {
        page: "docs/concepts/needs-you.md",
        place: "the table of kinds under What it is",
        form: Form::Table("A needs-you item gives every such moment the same form"),
        words: &[
            ("permission", "permission"),
            ("question", "question"),
            ("plan", "plan"),
            ("gate", "gate"),
            ("done, awaiting you", "done"),
            ("limit", "limit"),
            ("budget", "budget"),
            ("failure", "failure"),
            ("review", "review"),
            ("secret", "secret"),
            ("firing", "firing"),
            ("handle", "handle"),
        ],
        of: "NeedsYouKind",
        values: values::<NeedsYouKind>,
    },
    List {
        page: "GLOSSARY.md",
        place: "the entry Needs-you item",
        form: Form::Text(
            "without the person: a permission, a question, a plan to settle, a gate, a finished turn that awaits the person, an exhausted limit, a reached budget, a failure, a review, an exposed secret, a held firing or a credential that waits for the person's yes",
        ),
        words: &[
            ("a permission", "permission"),
            ("a question", "question"),
            ("a plan to settle", "plan"),
            ("a gate", "gate"),
            ("a finished turn that awaits the person", "done"),
            ("an exhausted limit", "limit"),
            ("a reached budget", "budget"),
            ("a failure", "failure"),
            ("a review", "review"),
            ("an exposed secret", "secret"),
            ("a held firing", "firing"),
            ("a credential that waits for the person's yes", "handle"),
        ],
        of: "NeedsYouKind",
        values: values::<NeedsYouKind>,
    },
    List {
        page: "docs/concepts/tool.md",
        place: "the table under Tool classes",
        form: Form::Table("## Tool classes"),
        words: &[
            ("read", "read"),
            ("write", "write"),
            ("execute", "execute"),
            ("network", "network"),
            ("browser", "browser"),
            ("delegate", "delegate"),
            ("connector:<name>", "connector:<name>"),
        ],
        of: "ToolClass",
        values: tool_classes,
    },
    List {
        page: "GLOSSARY.md",
        place: "the entry Tool class",
        form: Form::Text(
            "(read, write, execute, network, browser, delegate, and one class per connector)",
        ),
        words: &[
            ("read", "read"),
            ("write", "write"),
            ("execute", "execute"),
            ("network", "network"),
            ("browser", "browser"),
            ("delegate", "delegate"),
            ("one class per connector", "connector:<name>"),
        ],
        of: "ToolClass",
        values: tool_classes,
    },
    List {
        page: "docs/concepts/workflow.md",
        place: "the table of step kinds under What it is",
        form: Form::Table("Step kinds:"),
        words: &[
            ("agent", "agent"),
            ("swarm", "swarm"),
            ("script", "script"),
            ("gate", "gate"),
            ("wait", "wait"),
            ("foreach", "foreach"),
        ],
        of: "WorkflowStepKind",
        values: values::<WorkflowStepKind>,
    },
    List {
        page: "docs/concepts/workflow.md",
        place: "the summary at the top",
        form: Form::Text(
            "Each step is of one of six kinds: agent, swarm, script, gate, wait or foreach.",
        ),
        words: SIX_STEPS,
        of: "WorkflowStepKind",
        values: values::<WorkflowStepKind>,
    },
    List {
        page: "GLOSSARY.md",
        place: "the entry Workflow",
        form: Form::Text(
            "Each step is of one of six kinds: agent, swarm, script, gate, wait or foreach.",
        ),
        words: SIX_STEPS,
        of: "WorkflowStepKind",
        values: values::<WorkflowStepKind>,
    },
    List {
        page: "docs/concepts/scheduler.md",
        place: "what came of a firing, under What it is",
        form: Form::Text(
            "Every firing is an [event](event.md) that says what came of it: started, queued, skipped, deferred, held or missed.",
        ),
        words: &[
            ("started", "started"),
            ("queued", "queued"),
            ("skipped", "skipped"),
            ("deferred", "deferred"),
            ("held", "held"),
            ("missed", "missed"),
        ],
        of: "FiringOutcome",
        values: values::<FiringOutcome>,
    },
    List {
        page: "docs/concepts/scheduler.md",
        place: "the row conditions of the table of a schedule",
        form: Form::Text(
            "| **conditions** | the node is online, the account has headroom, the budget allows it |",
        ),
        words: &[
            ("the node", "node"),
            ("the account", "account"),
            ("the budget", "budget"),
        ],
        of: "FiringCondition",
        values: values::<FiringCondition>,
    },
    List {
        page: "docs/concepts/loop.md",
        place: "the row condition of the table of the parts of a loop",
        form: Form::Text(
            "| **condition** | a script's exit code, a complete [checklist](task-and-checklist.md), a verifier agent's verdict, a person's answer |",
        ),
        words: &[
            ("a script's exit code", "script"),
            ("checklist", "checklist"),
            ("a verifier agent's verdict", "verifier"),
            ("a person's answer", "person"),
        ],
        of: "ConditionCheck",
        values: values::<ConditionCheck>,
    },
    List {
        page: "docs/concepts/loop.md",
        place: "the row stop rules of the table of the parts of a loop",
        form: Form::Text(
            "| **stop rules** | maximum iterations, a [budget](cost.md) of its own, wall-clock time, no progress across N iterations |",
        ),
        words: &[
            ("maximum iterations", "max_iterations"),
            ("budget", "budget"),
            ("wall-clock time", "wall_clock"),
            ("no progress", "no_progress"),
        ],
        of: "StopRule",
        values: values::<StopRule>,
    },
    List {
        page: "docs/concepts/session.md",
        place: "where the prompt of a turn comes from, under Inside a session",
        form: Form::Text(
            "The prompt comes from the person, from another agent, from a schedule, from a rule or from the system",
        ),
        words: &[
            ("the person", "person"),
            ("another agent", "agent"),
            ("a schedule", "schedule"),
            ("a rule", "rule"),
            ("the system", "system"),
        ],
        of: "Prompter",
        values: values::<Prompter>,
    },
    List {
        page: "docs/concepts/planner.md",
        place: "the row brief of the table of what a plan holds",
        form: Form::Text(
            "Each line says where it came from: the request, a file, the knowledge base, an answer or an assumption.",
        ),
        words: &[
            ("the request", "request"),
            ("a file", "file"),
            ("the knowledge base", "knowledge_base"),
            ("an answer", "answer"),
            ("an assumption", "assumption"),
        ],
        of: "Origin",
        values: values::<Origin>,
    },
    List {
        page: "docs/concepts/planner.md",
        place: "the row needs of the table of what a plan holds",
        form: Form::Text(
            "| **needs** | the connectors and roles the run will use, an account with headroom, and the handles, nodes and routes it will use, each one checked |",
        ),
        words: &[
            ("connectors", "connector"),
            ("roles", "role"),
            ("an account", "account"),
            ("handles", "handle"),
            ("nodes", "node"),
            ("routes", "route"),
        ],
        of: "NeedKind",
        values: values::<NeedKind>,
    },
    List {
        page: "docs/concepts/router.md",
        place: "the table under Three levels of control",
        form: Form::Table("## Three levels of control"),
        words: &[
            ("shadow", "shadow"),
            ("advise", "advise"),
            ("enforce", "enforce"),
        ],
        of: "Level",
        values: values::<Level>,
    },
    List {
        page: "docs/concepts/router.md",
        place: "the row harness of the table of what chose each part of a placement",
        form: Form::Text(
            "| harness | a rule that names it, a [template](template.md)'s agent rung, a step of a [workflow](workflow.md), a member of a [swarm](swarm.md), the default of the routes file, the constraint capabilities, the parent of an in-session worker, or the generation before |",
        ),
        words: &[
            ("a rule that names it", "rule"),
            ("[template](template.md)'s agent rung", "template"),
            ("a step of a [workflow]", "workflow"),
            ("a member of a [swarm]", "swarm"),
            ("the default of the routes file", "default"),
            ("the constraint capabilities", "fit"),
            ("the parent of an in-session worker", "parent"),
            ("the generation before", "kept"),
        ],
        of: "HarnessSource",
        values: values::<HarnessSource>,
    },
    List {
        page: "docs/concepts/router.md",
        place: "the row tier of the table of what chose each part of a placement",
        form: Form::Text(
            "| tier | a rule, a role, a template, a step of a workflow, the default, an escalation, or a person |",
        ),
        words: &[
            ("a rule", "rule"),
            ("a role", "role"),
            ("a template", "template"),
            ("a step of a workflow", "workflow"),
            ("the default", "default"),
            ("an escalation", "escalation"),
            ("a person", "person"),
        ],
        of: "TierSource",
        values: values::<TierSource>,
    },
    List {
        page: "docs/concepts/router.md",
        place: "the row account of the table of what chose each part of a placement",
        form: Form::Text(
            "| account | the order, the most headroom, the generation before, the parent, or a person |",
        ),
        words: &[
            ("the order", "priority"),
            ("the most headroom", "most_headroom"),
            ("the generation before", "kept"),
            ("the parent", "parent"),
            ("a person", "person"),
        ],
        of: "AccountSource",
        values: values::<AccountSource>,
    },
    List {
        page: "docs/concepts/router.md",
        place: "the row node of the table of what chose each part of a placement",
        form: Form::Text(
            "| node | a step of a workflow, the constraint node, the parent, the generation before, or a person |",
        ),
        words: &[
            ("a step of a workflow", "workflow"),
            ("the constraint node", "fit"),
            ("the parent", "parent"),
            ("the generation before", "kept"),
            ("a person", "person"),
        ],
        of: "NodeSource",
        values: values::<NodeSource>,
    },
    List {
        page: "docs/concepts/router.md",
        place: "the row workspace of the table of what chose each part of a placement",
        form: Form::Text(
            "| workspace | the project's own on the node, one that Hive made for this agent, the parent's, or the generation before |",
        ),
        words: &[
            ("the project's own on the node", "project"),
            ("one that Hive made for this agent", "made"),
            ("the parent's", "parent"),
            ("the generation before", "kept"),
        ],
        of: "WorkspaceSource",
        values: values::<WorkspaceSource>,
    },
    List {
        page: "docs/concepts/rotation.md",
        place: "the table of causes under What it is",
        form: Form::Table("Six things end a session before the work ends:"),
        words: &[
            ("context", "context"),
            ("cache", "cache"),
            ("account", "account"),
            ("tier", "tier"),
            ("place", "place"),
            ("loss", "loss"),
        ],
        of: "RotationCause",
        values: values::<RotationCause>,
    },
    List {
        page: "docs/concepts/run.md",
        place: "how a run ends, under What it is",
        form: Form::Text(
            "ends when the **goal** is met, given up, failed or stopped, when the run is closed because nothing happened on it for a set time and nobody said what became of its goal, or when it is not started",
        ),
        words: &[
            ("met", "met"),
            ("given up", "given_up"),
            ("failed", "failed"),
            ("stopped", "stopped"),
            ("closed", "closed"),
            ("not started", "not_started"),
        ],
        of: "RunOutcome",
        values: values::<RunOutcome>,
    },
    List {
        page: "docs/concepts/run.md",
        place: "the trigger of a run, under What it is",
        form: Form::Text(
            "a **trigger**: a person's prompt, a [schedule](scheduler.md), a [loop](loop.md), a ticket event or another run",
        ),
        words: &[
            ("a person's prompt", "person"),
            ("[schedule]", "schedule"),
            ("[loop]", "loop"),
            ("a ticket event", "ticket"),
            ("another run", "run"),
        ],
        of: "Trigger",
        values: values::<Trigger>,
    },
    List {
        page: "GLOSSARY.md",
        place: "the entry Actor",
        form: Form::Text(
            "Who caused a command or an answer: a person, an agent, a schedule or a rule",
        ),
        words: &[
            ("a person", "person"),
            ("an agent", "agent"),
            ("a schedule", "schedule"),
            ("a rule", "rule"),
        ],
        of: "Actor",
        values: values::<crate::actor::Actor>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of agent, column Carries",
        form: Form::Text(
            "how it ended, its `outcome`: `done`, `stopped` or `closed`, and who stopped it",
        ),
        words: &[
            ("`done`", "done"),
            ("`stopped`", "stopped"),
            ("`closed`", "closed"),
        ],
        of: "AgentOutcome",
        values: values::<crate::spine::AgentOutcome>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of agent, column Carries",
        form: Form::Text(
            "A harness may say that its worker was stopped and not by whom: then `stopped_by` is `unknown` and the end names no actor",
        ),
        words: &[("`unknown`", "unknown")],
        of: "StoppedBy",
        values: values::<crate::event::agent::StoppedBy>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of turn, column Carries",
        form: Form::Text(
            "why it ended, its `cause`: `finished`, `interrupted`, or its session ended under it, `session_ended`",
        ),
        words: &[
            ("`finished`", "finished"),
            ("`interrupted`", "interrupted"),
            ("`session_ended`", "session_ended"),
        ],
        of: "TurnEndCause",
        values: values::<crate::spine::TurnEndCause>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of turn, column Carries",
        form: Form::Text(
            "how much work goes on in the `background` of the session by its kind, a `command`, a `worker`, a `monitor`, a `workflow`, a `teammate`, a `cloud_session`, a `tool_task` or an `other`, and how many `timed_prompts` wait in it",
        ),
        words: &[
            ("`command`", "command"),
            ("`worker`", "worker"),
            ("`monitor`", "monitor"),
            ("`workflow`", "workflow"),
            ("`teammate`", "teammate"),
            ("`cloud_session`", "cloud_session"),
            ("`tool_task`", "tool_task"),
            ("`other`", "other"),
        ],
        of: "BackgroundKind",
        values: values::<crate::event::turn::BackgroundKind>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of rule, column Carries",
        form: Form::Text(
            "what the rule `asked`: `allow`, `deny`, `hold`, `rewrite`, `raise`, `add_context` or `template`",
        ),
        words: &[
            ("`allow`", "allow"),
            ("`deny`", "deny"),
            ("`hold`", "hold"),
            ("`rewrite`", "rewrite"),
            ("`raise`", "raise"),
            ("`add_context`", "add_context"),
            ("`template`", "template"),
        ],
        of: "Asked",
        values: values::<crate::event::rule::Asked>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of rule, column Carries",
        form: Form::Text("what was `done`: `applied`, `unable` or `unreached`"),
        words: &[
            ("`applied`", "applied"),
            ("`unable`", "unable"),
            ("`unreached`", "unreached"),
        ],
        of: "Done",
        values: values::<crate::event::rule::Done>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of secret, column Carries",
        form: Form::Text("and the `action` taken there: `replaced`, `masked`, `held` or `refused`"),
        words: &[
            ("`replaced`", "replaced"),
            ("`masked`", "masked"),
            ("`held`", "held"),
            ("`refused`", "refused"),
        ],
        of: "Action",
        values: values::<crate::event::secret::Action>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of secret, column Carries",
        form: Form::Text(
            "outside its scope for the `project`, the `role` or the `node`, `unknown`, the `person` said no on an item, or the use named a grant that was revoked, `grant_revoked`, or that does not name the handle, `grant_unnamed`",
        ),
        words: &[
            ("`project`", "project"),
            ("`role`", "role"),
            ("`node`", "node"),
            ("`unknown`", "unknown"),
            ("`person`", "person"),
            ("`grant_revoked`", "grant_revoked"),
            ("`grant_unnamed`", "grant_unnamed"),
        ],
        of: "DenyReason",
        values: values::<crate::event::secret::DenyReason>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of secret, column Carries",
        form: Form::Text(
            "where the value is kept, its `backend` (in stored): `system` or `file`, who may use it",
        ),
        words: &[("`system`", "system"), ("`file`", "file")],
        of: "Backend",
        values: values::<crate::handle::Backend>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of secret, column Carries",
        form: Form::Text(
            "whether the sanitizer finds it, its `guard` (in stored and rotated): `guarded` or `too_short`",
        ),
        words: &[("`guarded`", "guarded"), ("`too_short`", "too_short")],
        of: "Guard",
        values: values::<crate::event::secret::Guard>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of analysis, column Carries",
        form: Form::Text(
            "with its `value` in `money`, a `duration`, `tokens`, a `count` or a `share` in parts per million",
        ),
        words: &[
            ("`money`", "money"),
            ("a `duration`", "duration"),
            ("`tokens`", "tokens"),
            ("a `count`", "count"),
            ("a `share`", "share"),
        ],
        of: "Measure",
        values: values::<crate::finding::Measure>,
    },
    List {
        page: "docs/concepts/sanitizer.md",
        place: "the table under The doors",
        form: Form::Table("## The doors"),
        words: &[
            (
                "text Hive puts together: a brief, a handoff or a pack, memory, a knowledge-base hit, a message between agents, an answer from the inbox, the text of a ticket",
                "composed",
            ),
            ("a prompt the person types into a harness", "typed_prompt"),
            ("a tool call about to run", "tool_call"),
            ("a result from a connector's tool", "connector_result"),
            (
                "a result from a tool that the harness runs itself: its own, or an MCP server's that the gateway does not front",
                "harness_result",
            ),
            (
                "what Hive stores and publishes: event bodies, transcript copies, the index, ticket comments, exported telemetry",
                "stored",
            ),
        ],
        of: "Door",
        values: values::<crate::event::secret::Door>,
    },
    List {
        page: "docs/concepts/vault.md",
        place: "the table of a handle, its row delivery",
        form: Form::Text("| delivery | environment, helper or brokered connection"),
        words: &[
            ("environment", "environment"),
            ("helper", "helper"),
            ("brokered", "brokered"),
        ],
        of: "Delivery",
        values: values::<crate::event::secret::Delivery>,
    },
    List {
        page: "docs/concepts/template.md",
        place: "the row limits of the table under What it is",
        form: Form::Text(
            "A use ends answered, failed, timed out, out of budget or stopped, and a use that fails",
        ),
        words: &[
            ("answered", "answered"),
            ("failed", "failed"),
            ("timed out", "timed_out"),
            ("out of budget", "out_of_budget"),
            ("stopped", "stopped"),
        ],
        of: "UseOutcome",
        values: values::<crate::event::template::UseOutcome>,
    },
    List {
        page: "docs/concepts/needs-you.md",
        place: "the row failure of the table of kinds",
        form: Form::Text(
            "| **failure** | a session crashed, a stop rule ended a [loop](loop.md), a check failed twice, or a use of a [template](template.md) failed",
        ),
        words: &[
            ("a session crashed", "crashed"),
            ("a stop rule ended", "loop_stopped"),
            ("a check failed twice", "check_failed_twice"),
            (
                "a use of a [template](template.md) failed",
                "template_failed",
            ),
        ],
        of: "FailureCause",
        values: values::<crate::needs::FailureCause>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row needs_you.* of the table of families",
        form: Form::Text(
            "why, as `because`: `taken_out` of their file, `changed` in it, `project_left` where a project in which they were confirmed left its place in the tree, or `asking_rule_went` where",
        ),
        words: &[
            ("`taken_out`", "taken_out"),
            ("`changed`", "changed"),
            ("`project_left`", "project_left"),
            ("`asking_rule_went`", "asking_rule_went"),
        ],
        of: "LapseCause",
        values: values::<crate::needs::LapseCause>,
    },
    List {
        page: "docs/concepts/planner.md",
        place: "the rule Code decides what is open",
        form: Form::Text("a question is about a heading of the brief or about an input"),
        words: &[("a heading of the brief", "brief"), ("an input", "input")],
        of: "QuestionAbout",
        values: values::<crate::event::plan::QuestionAbout>,
    },
    List {
        page: "docs/concepts/analyser.md",
        place: "the table under Reading a failure",
        form: Form::Table("## Reading a failure"),
        words: &[
            ("the work", "work"),
            ("the environment", "environment"),
            ("the definition", "definition"),
        ],
        of: "FailureClass",
        values: values::<crate::finding::FailureClass>,
    },
    List {
        page: "docs/architecture.md",
        place: "the decision D13",
        form: Form::Text("tier names `deep`, `standard`, `fast`, `bulk`, `max`"),
        words: &[
            ("`deep`", "deep"),
            ("`standard`", "standard"),
            ("`fast`", "fast"),
            ("`bulk`", "bulk"),
            ("`max`", "max"),
        ],
        of: "Tier",
        values: values::<crate::placement::Tier>,
    },
    List {
        page: "docs/concepts/agent.md",
        place: "the paragraph on messages",
        form: Form::Text(
            "Worker to coordinator: `started`, `milestone`, `question`, `blocked`, `done`. Coordinator to worker: `answer`, `nudge`, `pause`, `resume`, `stop`, `rotate`",
        ),
        words: &[
            ("`started`", "started"),
            ("`milestone`", "milestone"),
            ("`question`", "question"),
            ("`blocked`", "blocked"),
            ("`done`", "done"),
            ("`answer`", "answer"),
            ("`nudge`", "nudge"),
            ("`pause`", "pause"),
            ("`resume`", "resume"),
            ("`stop`", "stop"),
            ("`rotate`", "rotate"),
        ],
        of: "MessageType",
        values: values::<crate::event::agent::MessageType>,
    },
    List {
        page: "docs/concepts/task-and-checklist.md",
        place: "the row status",
        form: Form::Text("| status | `todo`, `doing`, `blocked`, `in review`, `done`, `dropped`"),
        words: &[
            ("`todo`", "todo"),
            ("`doing`", "doing"),
            ("`blocked`", "blocked"),
            ("`in review`", "in_review"),
            ("`done`", "done"),
            ("`dropped`", "dropped"),
        ],
        of: "TaskStatus",
        values: values::<crate::task::TaskStatus>,
    },
    List {
        page: "docs/concepts/run.md",
        place: "the list of what a run has",
        form: Form::Text(
            "a **shape**: one agent alone, a [swarm](swarm.md), or a [workflow](workflow.md)",
        ),
        words: &[
            ("one agent alone", "one_agent"),
            ("[swarm]", "swarm"),
            ("[workflow]", "workflow"),
        ],
        of: "Shape",
        values: values::<crate::spine::Shape>,
    },
    List {
        page: "docs/concepts/run.md",
        place: "the table of an agent, its row identity",
        form: Form::Text("hosting (in-session or own session"),
        words: &[("in-session", "in_session"), ("own session", "own_session")],
        of: "Hosting",
        values: values::<crate::spine::Hosting>,
    },
    List {
        page: "GLOSSARY.md",
        place: "the entry Rotation",
        form: Form::Text("starts from a handoff or a pack"),
        words: &[("a handoff", "handoff"), ("a pack", "pack")],
        of: "CarryHow",
        values: values::<crate::event::session::CarryHow>,
    },
    List {
        page: "GLOSSARY.md",
        place: "the entry Brief",
        form: Form::Text(
            "The assignment an agent starts from: goal, scope, constraints, definition of done and references",
        ),
        words: &[
            ("goal", "goal"),
            ("scope", "scope"),
            ("constraints", "constraint"),
            ("definition of done", "done"),
            ("references", "reference"),
        ],
        of: "BriefPart",
        values: values::<crate::plan::BriefPart>,
    },
    List {
        page: "GLOSSARY.md",
        place: "the entry Route",
        form: Form::Text(
            "The way one node reaches another: directly, through a jump node, over a VPN or through a tunnel",
        ),
        words: &[
            ("directly", "direct"),
            ("a jump node", "jump"),
            ("a VPN", "vpn"),
            ("a tunnel", "tunnel"),
        ],
        of: "PartKind",
        values: values::<crate::event::route::PartKind>,
    },
    List {
        page: "docs/concepts/template.md",
        place: "the summary at the top",
        form: Form::Text("what carries it out: code, a script or an agent"),
        words: RUNGS,
        of: "Rung",
        values: values::<crate::event::template::Rung>,
    },
    List {
        page: "GLOSSARY.md",
        place: "the entry Template",
        form: Form::Text("what carries it out: code, a script or an agent"),
        words: RUNGS,
        of: "Rung",
        values: values::<crate::event::template::Rung>,
    },
    List {
        page: "docs/concepts/interceptor.md",
        place: "the action of a rule, under What may stand on a point",
        form: Form::Text("or it can run a [template](template.md): code, a script or an agent"),
        words: RUNGS,
        of: "Rung",
        values: values::<crate::event::template::Rung>,
    },
    List {
        page: "docs/concepts/observability.md",
        place: "what a use of a template records, under What each level shows",
        form: Form::Text("records which rung answered: code, a script or an agent"),
        words: RUNGS,
        of: "Rung",
        values: values::<crate::event::template::Rung>,
    },
    List {
        page: "docs/concepts/README.md",
        place: "the row Template of the table of concepts",
        form: Form::Text("carried out by code, a script or an agent, in that order"),
        words: RUNGS,
        of: "Rung",
        values: values::<crate::event::template::Rung>,
    },
    List {
        page: "docs/concepts/analyser.md",
        place: "the table under What detectors look for",
        form: Form::Table("## What detectors look for"),
        words: &[
            ("cost", "cost"),
            ("time", "time"),
            ("reliability", "reliability"),
            ("structure", "structure"),
            ("work a script could do", "script"),
            ("the plan", "plan"),
            ("what was carried", "carried"),
        ],
        of: "Topic",
        values: values::<crate::finding::Topic>,
    },
    List {
        page: "docs/concepts/tool.md",
        place: "how a call ended, under What Hive observes",
        form: Form::Text(
            "and how the call ended: it returned its result, it reported a failure, it was refused before it ran, or it was cut off",
        ),
        words: &[
            ("it returned its result", "ok"),
            ("it reported a failure", "failed"),
            ("it was refused before it ran", "refused"),
            ("it was cut off", "interrupted"),
        ],
        of: "ToolOutcome",
        values: values::<crate::event::tool::ToolOutcome>,
    },
    List {
        page: "docs/concepts/task-and-checklist.md",
        place: "the table of who may check an item, under What it is",
        form: Form::Table("Each item records **who may check it** and **the evidence**:"),
        words: CHECKERS,
        of: "Checker",
        values: values::<crate::task::Checker>,
    },
    List {
        page: "docs/concepts/task-and-checklist.md",
        place: "the table of who may check an item, under What it is, each row with the evidence of that checker",
        form: Form::Table("Each item records **who may check it** and **the evidence**:"),
        words: CHECKERS,
        of: "Evidence",
        values: values::<crate::task::Evidence>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of session, column Carries",
        form: Form::Text("Reported, each source's report `about` a start, `on` which"),
        words: &[("a start", "started")],
        of: "SessionReportOn",
        values: values::<crate::event::session::ReportOn>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of session, column Carries",
        form: Form::Text(
            "Given is each source's report `about` (in reported, given and instructed) a start, `on` (in reported, given and instructed) which",
        ),
        words: &[("a start", "started")],
        of: "SessionGivenOn",
        values: values::<crate::event::session::GivenOn>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of session, column Carries",
        form: Form::Text("held of its file as the session started"),
        words: &[("started", "started")],
        of: "SessionInstructedOn",
        values: values::<crate::event::session::InstructedOn>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of session, column Carries",
        form: Form::Text(
            "what was `held` there: a text by its `hash`, no file, or a file that nobody could read",
        ),
        words: &[
            ("a text by its `hash`", "text"),
            ("no file", "absent"),
            ("a file that nobody could read", "unread"),
        ],
        of: "InstructionHeld",
        values: values::<crate::event::session::InstructionHeld>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of session, column Carries",
        form: Form::Text(
            "`stands` says whether it is as before the change, as after it, or neither, by the lines of the change alone",
        ),
        words: &[
            ("as before the change", "before"),
            ("as after it", "after"),
            ("neither", "neither"),
        ],
        of: "ChangeStands",
        values: values::<crate::event::session::ChangeStands>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of turn, column Carries",
        form: Form::Text("or by a source's report `about` a start, `on` which"),
        words: &[("a start", "started")],
        of: "TurnReportOn",
        values: values::<crate::event::turn::ReportOn>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of model_request, column Carries",
        form: Form::Text(
            "Reported, each source's report `about` a completion, a failure, a retry or a fallback, `on` which",
        ),
        words: &[
            ("a completion", "completed"),
            ("a failure", "failed"),
            ("a retry", "retried"),
            ("a fallback", "fell_back"),
        ],
        of: "ModelRequestReportOn",
        values: values::<crate::event::model_request::ReportOn>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of tool, column Carries",
        form: Form::Text("Reported, each source's report `about` an end, `on` which"),
        words: &[("an end", "finished")],
        of: "ToolReportOn",
        values: values::<crate::event::tool::ReportOn>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of permission, column Carries",
        form: Form::Text(
            "Reported, each source's report `about` a request or a decision, `on` which",
        ),
        words: &[("a request", "requested"), ("a decision", "decided")],
        of: "PermissionReportOn",
        values: values::<crate::event::permission::ReportOn>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of permission, column Carries",
        form: Form::Text(
            "what the harness then did, its `verdict`: `allow` or `deny`, with the `tool`",
        ),
        words: &[("`allow`", "allow"), ("`deny`", "deny")],
        of: "PermissionVerdict",
        values: values::<crate::event::permission::PermissionVerdict>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of agent, column Carries",
        form: Form::Text(
            "the `role` (in started), which is a role of Hive by its name or the name that a harness reported",
        ),
        words: &[
            ("a role of Hive", "role"),
            ("the name that a harness reported", "reported"),
        ],
        of: "AgentRole",
        values: values::<crate::spine::AgentRole>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of agent, column Carries",
        form: Form::Text(
            "and the `bound` that refused it: `depth`, `concurrent`, `workers`, `role`, `not_named`, `hosting`, `asker`, `until`, `node`, `paused`, `stopping` or `ended`",
        ),
        words: &[
            ("`depth`", "depth"),
            ("`concurrent`", "concurrent"),
            ("`workers`", "workers"),
            ("`role`", "role"),
            ("`not_named`", "not_named"),
            ("`hosting`", "hosting"),
            ("`asker`", "asker"),
            ("`until`", "until"),
            ("`node`", "node"),
            ("`paused`", "paused"),
            ("`stopping`", "stopping"),
            ("`ended`", "ended"),
        ],
        of: "WorkerBound",
        values: values::<crate::event::bounds::WorkerBound>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of artifact, column Carries",
        form: Form::Text(
            "what and where: its `kind`, a `commit` or a `pull_request` with its hash or its id and the `workspace` in whose repository it lies, a `file` with its workspace and its `path` inside it, or a short `name` the recorder gave the kind, with its id in the system that keeps it, `at`",
        ),
        words: &[
            ("`commit`", "commit"),
            ("`pull_request`", "pull_request"),
            ("`file`", "file"),
            ("a short `name` the recorder gave the kind", "reported"),
        ],
        of: "ArtifactKind",
        values: values::<crate::event::artifact::ArtifactKind>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of plan, column Carries",
        form: Form::Text(
            "and its `source` (in matched and checked): the definition and its version or the draft",
        ),
        words: &[
            ("the definition and its version", "matched"),
            ("the draft", "drafted"),
        ],
        of: "ShapeSource",
        values: values::<crate::plan::ShapeSource>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of template, column Carries",
        form: Form::Text("`at` which `point` or workflow `step`, its `outcome`"),
        words: &[("`point`", "point"), ("`step`", "step")],
        of: "Position",
        values: values::<crate::event::template::Position>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of run, column Carries",
        form: Form::Text("each of the kind `project`, `router`, `role` or `prices`, with its"),
        words: &[
            ("`project`", "project"),
            ("`router`", "router"),
            ("`role`", "role"),
            ("`prices`", "prices"),
        ],
        of: "Definition",
        values: values::<crate::event::run::Definition>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of run, column Carries",
        form: Form::Text(
            "with its `origin`: `shipped` with Hive, the `installation`'s own, or a root of a `project`, the run's",
        ),
        words: &[
            ("`shipped`", "shipped"),
            ("`installation`", "installation"),
            ("a root of a `project`", "project"),
        ],
        of: "DefinitionOrigin",
        values: values::<crate::event::run::DefinitionOrigin>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of route, column Carries",
        form: Form::Text(
            "what each of its `parts` answered: `up`, `down`, or `no_answer` where it did not answer in time",
        ),
        words: &[
            ("`up`", "up"),
            ("`down`", "down"),
            ("`no_answer`", "no_answer"),
        ],
        of: "PartAnswer",
        values: values::<crate::event::route::PartAnswer>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of budget, column Carries",
        form: Form::Text(
            "by its place: the `run` of the envelope with every run started inside it, over its whole life, a `project` with those below it on each day, or an `account` on each day",
        ),
        words: &[
            ("`run`", "run"),
            ("`project`", "project"),
            ("`account`", "account"),
        ],
        of: "BudgetPlace",
        values: values::<crate::event::budget::BudgetPlace>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of placement, column Carries",
        form: Form::Text(
            "whether the account could be held to the lists of the `accounts` of its projects: `asked`, `unknown` where the account of the work is not known, or `unread` where a file did not read",
        ),
        words: &[
            ("`asked`", "asked"),
            ("`unknown`", "unknown"),
            ("`unread`", "unread"),
        ],
        of: "ListsAsked",
        values: values::<crate::event::placement::ListsAsked>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of placement, column Carries",
        form: Form::Text("one of the `account`, or one of the `runs` above the work"),
        words: &[("`account`", "account"), ("`runs`", "runs")],
        of: "Unweighed",
        values: values::<crate::event::placement::Unweighed>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of budget, column Carries",
        form: Form::Text("the `work`, a `launch` or a `worker`, the `tier` that the rules gave it"),
        words: &[("`launch`", "launch"), ("`worker`", "worker")],
        of: "BudgetWork",
        values: values::<crate::event::budget::BudgetWork>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of budget, column Carries",
        form: Form::Text(
            "its `place`, a `run` by its id, which may be one above the run of the envelope, a `project` or an `account`, its `day`",
        ),
        words: &[
            ("`run`", "run"),
            ("`project`", "project"),
            ("`account`", "account"),
        ],
        of: "BoundPlace",
        values: values::<crate::event::budget::BoundPlace>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of budget, column Carries",
        form: Form::Text(
            "what would have let the work through: `cap`, a higher cap, `price`, a price for a model that has none, `wait`, that other work spends or ends, which no refusal has, since such work is asked for again, or `asked_price`, in the second version alone",
        ),
        words: &[
            ("`cap`", "cap"),
            ("`price`", "price"),
            ("`wait`", "wait"),
            ("`asked_price`", "asked_price"),
        ],
        of: "BudgetCure",
        values: values::<crate::event::budget::BudgetCure>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of budget, column Carries",
        form: Form::Text(
            "with `why`: `not_allowed` to the project, `used_up` with the time when it `resets`, or none where that is not known, or the `budget` that did it",
        ),
        words: &[
            ("`not_allowed`", "not_allowed"),
            ("`used_up`", "used_up"),
            ("`budget`", "budget"),
        ],
        of: "LeftOutWhy",
        values: values::<crate::event::budget::LeftOutWhy>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of secret, column Carries",
        form: Form::Text(
            "the `secret` (in caught, exposed and passed): a handle or the name of a pattern",
        ),
        words: &[("a handle", "handle"), ("the name of a pattern", "pattern")],
        of: "SecretRef",
        values: values::<crate::handle::SecretRef>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of secret, column Carries",
        form: Form::Text(
            "which only the door of a typed prompt and that of what Hive stores allow",
        ),
        words: &[
            ("a typed prompt", "typed_prompt"),
            ("what Hive stores", "stored"),
        ],
        of: "OpenDoor",
        values: values::<crate::event::secret::OpenDoor>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of workspace, column Carries",
        form: Form::Text(
            "the `system` whose rules spell its folders: `windows`, `macos` or `linux`",
        ),
        words: &[
            ("`windows`", "windows"),
            ("`macos`", "macos"),
            ("`linux`", "linux"),
        ],
        of: "System",
        values: values::<crate::event::workspace::System>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of session, column Carries",
        form: Form::Text(
            "the state of its prompt `cache`: `warm`, with when it goes cold, `expires_at`, and how long an entry lives, its `lifetime`, or `cold`",
        ),
        words: &[("`warm`", "warm"), ("`cold`", "cold")],
        of: "CacheReading",
        values: values::<crate::event::session::CacheReading>,
    },
    List {
        page: "docs/concepts/router.md",
        place: "what a session's record holds, under Three levels of control",
        form: Form::Text(
            "A session's record holds the chosen placement where the level is enforce, and else what its start and the reports on it observed",
        ),
        words: &[
            ("the chosen placement", "chosen"),
            ("what its start and the reports on it observed", "observed"),
        ],
        of: "Placement",
        values: values::<crate::placement::PlacementFields>,
    },
    List {
        page: "docs/concepts/loop.md",
        place: "what an iteration records, under What it is",
        form: Form::Text(
            "Each iteration is an [event](event.md) of that going: whether the condition held or did not hold, how it was checked",
        ),
        words: &[("held", "held"), ("did not hold", "not_held")],
        of: "ConditionResult",
        values: values::<crate::event::schedule::ConditionResult>,
    },
    List {
        page: "docs/concepts/run.md",
        place: "the card of a script, under Cards that are not agents",
        form: Form::Text(
            "the exit status, which is the exit code or the signal that killed the process",
        ),
        words: &[
            ("the exit code", "code"),
            ("the signal that killed", "signal"),
        ],
        of: "ExitStatus",
        values: values::<crate::task::ExitStatus>,
    },
    List {
        page: "docs/concepts/event.md",
        place: "the row of log, column Carries",
        form: Form::Text(
            "each by its name, one of `ids`, `kinds`, `runs` or `sessions`, and by what was",
        ),
        words: &[
            ("`ids`", "ids"),
            ("`kinds`", "kinds"),
            ("`runs`", "runs"),
            ("`sessions`", "sessions"),
        ],
        of: "LogIndex",
        values: values::<crate::event::log::LogIndex>,
    },
];

/// The rungs of the ladder of a template, as the pages name them.
const RUNGS: &[(&str, &str)] = &[
    ("code", "code"),
    ("a script", "script"),
    ("an agent", "agent"),
];

/// Who may check an item of a checklist, as the first column of its table names them. The row of
/// each names the evidence that checker gives, so the same words name the kinds of evidence.
const CHECKERS: &[(&str, &str)] = &[
    ("the agent", "agent"),
    ("a script", "script"),
    ("a verifier agent", "verifier"),
    ("the person", "person"),
];

/// The six kinds of step, as the summary of the workflow and the glossary name them.
const SIX_STEPS: &[(&str, &str)] = &[
    ("agent", "agent"),
    ("swarm", "swarm"),
    ("script", "script"),
    ("gate", "gate"),
    ("wait", "wait"),
    ("foreach", "foreach"),
];

/// The text of a cell without its emphasis, its code marks and its links.
fn plain(cell: &str) -> String {
    let mut text = cell.trim().replace("**", "").replace('`', "");
    while let Some(open) = text.find('[') {
        let Some(close) = text[open..].find("](").map(|at| open + at) else {
            break;
        };
        let Some(end) = text[close..].find(')').map(|at| close + at) else {
            break;
        };
        text = format!(
            "{}{}{}",
            &text[..open],
            &text[open + 1..close],
            &text[end + 1..]
        );
    }
    text
}

/// The first cells of the rows of the first table after the line that holds a text, or why not.
fn first_column(page: &str, after: &str) -> Result<Vec<String>, String> {
    let lines: Vec<&str> = page.lines().collect();
    let at = lines
        .iter()
        .position(|line| line.contains(after))
        .ok_or_else(|| format!("no line holds {after:?}"))?;
    let start = lines[at + 1..]
        .iter()
        .position(|line| line.starts_with('|'))
        .map(|start| at + 1 + start)
        .ok_or_else(|| format!("no table after {after:?}"))?;
    Ok(lines[start..]
        .iter()
        .take_while(|line| line.starts_with('|'))
        .skip(2)
        .map(|row| plain(row.split('|').nth(1).unwrap_or_default()))
        .collect())
}

/// Whether a page goes on with the list after its text, by what follows the text: one more value
/// after `or`, `and` or a comma, `, or` and `, and` among them. A list that a clause follows,
/// as in "`done`, `stopped` or `closed`, and who stopped it", holds the clause in its text, so
/// that a value joined to the list with `, and` is not taken for a clause.
fn goes_on(rest: &str) -> bool {
    [" or ", " and ", ", "]
        .iter()
        .any(|next| rest.starts_with(next))
}

/// Every closed list of [`LISTS`] names the values of its type, each once and in the order of the
/// type, and its page holds it as the list says. A list in a sentence is held at both ends. Its
/// text begins with the words before the list, so a value written before the first breaks the
/// text. Its text ends with its last value, and where the page goes on with the list after it
/// ([`goes_on`]) a value written after it is found, or its text goes on with the words after the
/// list, so a value written after the last breaks the text.
/// The check names every list that breaks the rule, with its page, its place and the next step.
#[test]
fn the_closed_lists_of_the_pages_are_the_values_of_their_types() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut breaches = Vec::new();
    for list in LISTS {
        let at = format!("{}, {}", list.page, list.place);
        let named: Vec<&str> = list.words.iter().map(|(_, value)| *value).collect();
        let values = (list.values)();
        if named != values {
            breaches.push(format!(
                "{at}: the list names the values {named:?} of {}, which has {values:?} in this order. Name every value of the type on the page, once and in the order of the type, and give its word in LISTS in crates/hive-core/src/event/tests/pages.rs",
                list.of
            ));
        }
        let page = std::fs::read_to_string(root.join(list.page)).unwrap();
        let words: Vec<&str> = list.words.iter().map(|(word, _)| *word).collect();
        match list.form {
            Form::Table(after) => match first_column(&page, after) {
                Ok(cells) if cells == words => {}
                Ok(cells) => breaches.push(format!(
                    "{at}: the table names {cells:?}, and the list names {words:?}. Make the table name the values of {} in the order of the type, and the list in crates/hive-core/src/event/tests/pages.rs give the words of the table",
                    list.of
                )),
                Err(why) => breaches.push(format!(
                    "{at}: {why}. Correct the place of the list in crates/hive-core/src/event/tests/pages.rs"
                )),
            },
            Form::Text(text) => {
                if !page.contains(text) {
                    breaches.push(format!(
                        "{at}: the page does not hold {text:?}. Name the values of {} there in the order of the type, and give the text of the page and its words in LISTS in crates/hive-core/src/event/tests/pages.rs",
                        list.of
                    ));
                }
                let mut from = 0;
                for word in &words {
                    match text[from..].find(word) {
                        Some(found) => from += found + word.len(),
                        None => breaches.push(format!(
                            "{at}: the text of the list holds no {word:?} after the word before it. Give the words of the list in crates/hive-core/src/event/tests/pages.rs in the order of the text"
                        )),
                    }
                }
                // The list begins after the words before it: a value written before the first
                // is not in the text.
                let first = words.first().and_then(|word| text.find(word)).unwrap_or(0);
                let before = text[..first].trim_end();
                if before.is_empty() || before.ends_with(',') {
                    breaches.push(format!(
                        "{at}: the text {text:?} begins with the list, so a value written before its first value is not seen. Begin the text in LISTS in crates/hive-core/src/event/tests/pages.rs with the words before the list on the page"
                    ));
                }
                // The list ends where its text ends: a value written after it fails.
                if from == text.len() {
                    for (found, _) in page.match_indices(text) {
                        let rest = &page[found + text.len()..];
                        if goes_on(rest) {
                            breaches.push(format!(
                                "{at}: the page goes on after the list {text:?} with {:?}. Where the type has that value, name it in the list and give its word in LISTS in crates/hive-core/src/event/tests/pages.rs; where it does not, take it from the page; where a clause follows the list, give the clause in the text of the list",
                                rest.chars().take(40).collect::<String>()
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
}

/// The fixed words in which a page says that something is of a kind that a block still has to add,
/// before and after the name of that block, as in "a kind that the block of an adapter adds".
const A_BLOCK_ADDS: (&str, &str) = ("that the block of ", " adds");

/// The page that lists what the pages call an event, or say is recorded, and no kind holds yet.
const EVENT_PAGE: &str = "docs/concepts/event.md";

/// The heading of the section of [`EVENT_PAGE`] that holds that list.
const NOT_YET: &str = "## What no kind holds yet";

/// A thing of the list under [`NOT_YET`] as one page says it: the thing by the words in bold that
/// begin its line of the list, a page that the line links to, and the words of that page that say
/// the thing, which a reader would point at.
struct NotYetSaid {
    thing: &'static str,
    page: &'static str,
    words: &'static str,
}

/// For every line of the list under [`NOT_YET`] and every page that it links to, the words of that
/// page that say the thing of the line. They stand in the paragraph, the item or the row of the
/// page that names the block of the line in the fixed words of [`A_BLOCK_ADDS`].
const NOT_YET_SAID: &[NotYetSaid] = &[
    NotYetSaid {
        thing: "The bodies that an event names",
        page: EVENT_PAGE,
        words: "Prompt text, model output and the input and output of a tool are bodies",
    },
    NotYetSaid {
        thing: "The layers of the opening block of a session",
        page: "docs/concepts/run.md",
        words: "The layers of the opening block of a session with their versions are recorded by an event of a kind",
    },
    NotYetSaid {
        thing: "A hook script that the harness ran",
        page: "docs/concepts/run.md",
        words: "a hook script that the harness ran",
    },
    NotYetSaid {
        thing: "The plan that a harness reports",
        page: "docs/concepts/agent.md",
        words: "what the harness reports as its plan",
    },
    NotYetSaid {
        thing: "The plan that a harness reports",
        page: "docs/concepts/run.md",
        words: "What the harness reports as its plan, such as a plan-mode result or a task list",
    },
    NotYetSaid {
        thing: "The plan that a harness reports",
        page: "docs/concepts/planner.md",
        words: "What the harness reports as its plan, such as a plan-mode result or a task list",
    },
    NotYetSaid {
        thing: "The event that created an entry that an agent or a person files in the knowledge base",
        page: "docs/concepts/knowledge-base.md",
        words: "for an entry that an agent or a person files an event",
    },
];

/// The thing of a line of the list under [`NOT_YET`]: the words in bold that begin the line.
fn thing_of(line: &str) -> Option<&str> {
    line.strip_prefix("- **")?
        .split_once("**")
        .map(|(thing, _)| thing)
}

/// The blocks that a text names in the fixed words of [`A_BLOCK_ADDS`], each with the number of its
/// line, from 1. Where a line holds the first words and not the last, the block is the rest of the
/// line, which no line of the list names.
fn blocks_that_add(text: &str) -> Vec<(usize, String)> {
    let (before, after) = A_BLOCK_ADDS;
    let mut blocks = Vec::new();
    for (index, line) in text.lines().enumerate() {
        for (at, _) in line.match_indices(before) {
            let rest = &line[at + before.len()..];
            let block = rest.find(after).map_or(rest, |end| &rest[..end]);
            blocks.push((index + 1, block.to_owned()));
        }
    }
    blocks
}

/// The pages that a line of a page links to, by their paths from the root of the repository. A
/// link to an anchor alone is to the page that holds the line, and a link to another site names no
/// page.
fn linked_pages(line: &str, page: &str) -> Vec<String> {
    let folder = page.rsplit_once('/').map_or("", |(folder, _)| folder);
    line.match_indices("](")
        .filter_map(|(at, _)| {
            let target = &line[at + 2..];
            let target = &target[..target.find(')')?];
            if target.contains("://") {
                return None;
            }
            let file = target.split('#').next().unwrap_or_default();
            Some(if file.is_empty() {
                page.to_owned()
            } else {
                format!("{folder}/{file}")
            })
        })
        .collect()
}

/// Every Markdown page under a folder, by its path from the root of the repository with `/`
/// between the names, in order.
fn pages_under(root: &std::path::Path, folder: &str) -> Vec<String> {
    let mut pages = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(root.join(&folder)).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = format!("{folder}/{name}");
            if entry.file_type().unwrap().is_dir() {
                folders.push(path);
            } else if name.ends_with(".md") {
                pages.push(path);
            }
        }
    }
    pages.sort();
    pages
}

/// The list of what no kind holds yet and the concept pages agree, both ways. A concept page that
/// says something is of a kind that a block still has to add says it in the fixed words of
/// [`A_BLOCK_ADDS`], and each line of the list under [`NOT_YET`] in [`EVENT_PAGE`] says it in the
/// same words, with the thing in bold at its start and links to the pages that say so. So every
/// page and block that a page names in those words is named by a line of the list with that page
/// and that block. For every line and every page that it links to, [`NOT_YET_SAID`] gives the words
/// of that page that say the thing of the line, and the words stand in a paragraph, an item or a
/// row of the page that names the block of the line in those words. No line of [`NOT_YET_SAID`] is
/// for a thing that no line of the list has, or for a page that its line does not link to.
///
/// So a page that gains such a sentence with a block that no line names for it fails here until the
/// list names it, and a thing that leaves its page fails here until the page is taken from its line
/// or the words that say it now are given. A further thing that joins a page which already names
/// its block is not seen here: the review holds that. The section of the list itself is no page
/// that says so. The check names every page and line that break the rule, with the next step.
#[test]
fn what_no_kind_holds_yet_is_listed_with_the_pages_that_say_so() {
    const HERE: &str = "crates/hive-core/src/event/tests/pages.rs";
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |page: &str| std::fs::read_to_string(root.join(page)).unwrap_or_default();
    let event = read(EVENT_PAGE);
    let lines: Vec<&str> = event.lines().collect();
    let mut breaches = Vec::new();
    let Some(start) = lines.iter().position(|line| *line == NOT_YET) else {
        panic!(
            "{EVENT_PAGE}: no section {NOT_YET:?}. Give the page that section back, with a line for each thing that a page says is of a kind that a block adds"
        );
    };
    let end = lines[start + 1..]
        .iter()
        .position(|line| line.starts_with("## "))
        .map_or(lines.len(), |end| start + 1 + end);
    // The lines of the list, each with its number, its pages, its block and its thing.
    let mut listed = Vec::new();
    for (index, line) in lines.iter().enumerate().take(end).skip(start) {
        if !line.starts_with("- ") {
            continue;
        }
        let at = format!("{EVENT_PAGE}:{}", index + 1);
        let blocks = blocks_that_add(line);
        let pages = linked_pages(line, EVENT_PAGE);
        let [(_, block)] = &blocks[..] else {
            breaches.push(format!(
                "{at}: the line of the list under {NOT_YET:?} names {} blocks in the words \"a kind that the block of <the block> adds\", and names one. Write the line in those words, with the one block that adds its kind",
                blocks.len()
            ));
            continue;
        };
        let Some(thing) = thing_of(line) else {
            breaches.push(format!(
                "{at}: the line of the list under {NOT_YET:?} does not begin with its thing in bold. Begin it with the thing in bold, as the other lines do"
            ));
            continue;
        };
        if pages.is_empty() {
            breaches.push(format!(
                "{at}: the line of the list under {NOT_YET:?} links to no page. Link to each page that says it is of a kind that the block of {block} adds"
            ));
        }
        listed.push((at, pages, block.clone(), thing.to_owned()));
    }
    // The pages, each with its text and the blocks that it names, and the event page without its
    // list.
    let mut said: Vec<(String, usize, String)> = Vec::new();
    let mut texts: BTreeMap<String, String> = BTreeMap::new();
    for page in pages_under(&root, "docs/concepts") {
        let mut text = read(&page);
        if page == EVENT_PAGE {
            text = lines
                .iter()
                .enumerate()
                .map(|(index, line)| {
                    if (start..end).contains(&index) {
                        ""
                    } else {
                        line
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
        }
        for (number, block) in blocks_that_add(&text) {
            said.push((page.clone(), number, block));
        }
        texts.insert(page, text);
    }
    for (page, number, block) in &said {
        let named = listed
            .iter()
            .any(|(_, pages, listed, _)| listed == block && pages.contains(page));
        if !named {
            breaches.push(format!(
                "{page}:{number}: the page says that something is of a kind that the block of {block} adds, and no line of the list under {NOT_YET:?} in {EVENT_PAGE} links to the page with that block. Add a link to the page to the line of what it says, or a line of its own with that block, or write the block on the page as the list names it"
            ));
        }
    }
    for (at, pages, block, thing) in &listed {
        for page in pages {
            let says = said
                .iter()
                .any(|(said, _, named)| said == page && named == block);
            if !says {
                breaches.push(format!(
                    "{at}: the line links to {page}, which does not say that something is of a kind that the block of {block} adds. Take the link from the line, or say it on the page in those words"
                ));
            }
            let worded = NOT_YET_SAID
                .iter()
                .any(|said| said.thing == thing && said.page == page);
            if !worded {
                breaches.push(format!(
                    "{at}: the line of {thing:?} links to {page}, and NOT_YET_SAID in {HERE} gives no words of that page that say it. Add a line there with the thing, the page and the words of the page that say the thing, in the paragraph, the item or the row that names the block of {block}"
                ));
            }
        }
    }
    // Every line of the table is for a line of the list and a page that it links to, and its words
    // stand on that page beside the block of the line.
    for said in NOT_YET_SAID {
        let at = format!("{}, the thing {:?}", said.page, said.thing);
        let Some((_, pages, block, _)) = listed.iter().find(|(_, _, _, thing)| thing == said.thing)
        else {
            breaches.push(format!(
                "{at}: a line of NOT_YET_SAID in {HERE}, and no line of the list under {NOT_YET:?} in {EVENT_PAGE} begins with that thing in bold. Take the line out, or give it the thing of its line of the list as the list now names it"
            ));
            continue;
        };
        if !pages.iter().any(|page| page == said.page) {
            breaches.push(format!(
                "{at}: a line of NOT_YET_SAID in {HERE}, and the line of the thing under {NOT_YET:?} in {EVENT_PAGE} does not link to the page. Take the line out"
            ));
            continue;
        }
        let text = texts
            .get(said.page)
            .cloned()
            .unwrap_or_else(|| read(said.page));
        let beside = !said.words.trim().is_empty()
            && text.lines().any(|line| {
                line.contains(said.words)
                    && blocks_that_add(line)
                        .iter()
                        .any(|(_, named)| named == block)
            });
        if !beside {
            breaches.push(format!(
                "{at}: no paragraph, item or row of the page holds the words {:?} that NOT_YET_SAID in {HERE} gives for the thing, together with \"a kind that the block of {block} adds\". Say the thing on the page again beside its block, or give in NOT_YET_SAID the words of the page that say it now, or take the page from the line of the thing in the list",
                said.words
            ));
        }
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
}

/// A value of a list of words that the pages say in prose and not as one list: the type, the value
/// as it is stored, the page, and the words of that page that say the value, which a reader would
/// point at. The words are the page's own, as in [`LISTS`], and not the stored word where the page
/// does not use it.
struct Said {
    of: &'static str,
    value: &'static str,
    page: &'static str,
    words: &'static str,
}

/// Every value of every list of words of the exported schema that no page names as one list, each
/// held to the page that says it. A type is in [`LISTS`] or here, and here with every one of its
/// values, so that a value that no page says cannot pass with a reason in prose.
const IN_PROSE: &[Said] = &[
    Said {
        of: "BudgetUnit",
        value: "money",
        page: "docs/concepts/event.md",
        words: "and its `unit` (in set and reached), `money`, the API-equivalent money at list prices",
    },
    Said {
        of: "AccountRef",
        value: "listed",
        page: "docs/concepts/account.md",
        words: "An event names an account as one of the person's own list",
    },
    Said {
        of: "AccountRef",
        value: "fingerprint",
        page: "docs/concepts/account.md",
        words: "by its fingerprint alone where that is all that is known of it",
    },
    Said {
        of: "By",
        value: "shim",
        page: "docs/concepts/event.md",
        words: "`by` whom, `shim`, where the hook handler answered since no daemon did in time",
    },
    Said {
        of: "DerivedHow",
        value: "resumed",
        page: "docs/concepts/session.md",
        words: "Where the harness resumed the conversation under the new id",
    },
    Said {
        of: "DerivedHow",
        value: "forked",
        page: "docs/concepts/session.md",
        words: "Where the harness forked it",
    },
    Said {
        of: "EndCause",
        value: "rotated",
        page: "docs/concepts/session.md",
        words: "An end that Hive caused is written as what Hive meant, `rotated` or `stopped`",
    },
    Said {
        of: "EndCause",
        value: "stopped",
        page: "docs/concepts/session.md",
        words: "An end that Hive caused is written as what Hive meant, `rotated` or `stopped`",
    },
    Said {
        of: "EndCause",
        value: "closed",
        page: "docs/concepts/session.md",
        words: "ends the session as `closed` where the harness shut down in order",
    },
    Said {
        of: "EndCause",
        value: "crashed",
        page: "docs/concepts/session.md",
        words: "Running --> Ended: crashed or killed",
    },
    Said {
        of: "EndCause",
        value: "killed",
        page: "docs/concepts/session.md",
        words: "as `killed` where its process was killed",
    },
    Said {
        of: "EndCause",
        value: "lost",
        page: "docs/concepts/session.md",
        words: "A session is **lost** when its node no longer reports it",
    },
    Said {
        of: "Estimate",
        value: "no_history",
        page: "docs/concepts/planner.md",
        words: "\"No history\" where there is none",
    },
    Said {
        of: "Estimate",
        value: "history",
        page: "docs/concepts/planner.md",
        words: "cost and time, from earlier runs of the same definition",
    },
    Said {
        of: "GrantDenyReason",
        value: "grant_revoked",
        page: "docs/concepts/event.md",
        words: "the use named a grant that was revoked, `grant_revoked`",
    },
    Said {
        of: "GrantDenyReason",
        value: "grant_unnamed",
        page: "docs/concepts/event.md",
        words: "or that does not name the handle, `grant_unnamed`",
    },
    Said {
        of: "LimitWindow",
        value: "five_hour",
        page: "docs/concepts/account.md",
        words: "a five-hour window",
    },
    Said {
        of: "LimitWindow",
        value: "weekly",
        page: "docs/concepts/account.md",
        words: "a five-hour window and a weekly one",
    },
    Said {
        of: "LimitWindow",
        value: "reported",
        page: "docs/concepts/account.md",
        words: "keeps it by the name that the harness reports for it",
    },
    Said {
        of: "NodeIdReach",
        value: "every",
        page: "docs/concepts/event.md",
        words: "each `every` one",
    },
    Said {
        of: "NodeIdReach",
        value: "only",
        page: "docs/concepts/event.md",
        words: "or `only` those named",
    },
    Said {
        of: "ProjectIdReach",
        value: "every",
        page: "docs/concepts/event.md",
        words: "each `every` one",
    },
    Said {
        of: "ProjectIdReach",
        value: "only",
        page: "docs/concepts/event.md",
        words: "or `only` those named",
    },
    Said {
        of: "ProposalVerdict",
        value: "accepted",
        page: "docs/concepts/analyser.md",
        words: "A proposal becomes a change when a person accepts it",
    },
    Said {
        of: "ProposalVerdict",
        value: "edited",
        page: "docs/concepts/analyser.md",
        words: "accepts, or<br/>edits first",
    },
    Said {
        of: "ProposalVerdict",
        value: "rejected",
        page: "docs/concepts/analyser.md",
        words: "A proposal the person rejects ends there",
    },
    Said {
        of: "RoleNameReach",
        value: "every",
        page: "docs/concepts/event.md",
        words: "each `every` one",
    },
    Said {
        of: "RoleNameReach",
        value: "only",
        page: "docs/concepts/event.md",
        words: "or `only` those named",
    },
    Said {
        of: "StepOutcome",
        value: "passed",
        page: "docs/concepts/workflow.md",
        words: "a child that met its goal passes the step",
    },
    Said {
        of: "StepOutcome",
        value: "failed",
        page: "docs/concepts/workflow.md",
        words: "any other end fails it",
    },
    Said {
        of: "StepOutcome",
        value: "stopped",
        page: "docs/concepts/workflow.md",
        words: "a child that was stopped stops it with the same actor",
    },
    Said {
        of: "Target",
        value: "step",
        page: "docs/concepts/analyser.md",
        words: "| **one step** |",
    },
    Said {
        of: "Target",
        value: "workflow",
        page: "docs/concepts/analyser.md",
        words: "| **the workflow or swarm** |",
    },
    Said {
        of: "Target",
        value: "swarm",
        page: "docs/concepts/analyser.md",
        words: "| **the workflow or swarm** |",
    },
    Said {
        of: "Target",
        value: "beyond",
        page: "docs/concepts/analyser.md",
        words: "| **beyond one definition** |",
    },
    Said {
        of: "Target",
        value: "carried",
        page: "docs/concepts/analyser.md",
        words: "What every session carries from its first request",
    },
    Said {
        of: "LateCause",
        value: "down",
        page: "docs/concepts/event.md",
        words: "`down` where it came due while no daemon ran",
    },
    Said {
        of: "LateCause",
        value: "away",
        page: "docs/concepts/event.md",
        words: "`away` where the daemon ran and did not look",
    },
    Said {
        of: "TimerOutcome",
        value: "ran",
        page: "docs/concepts/event.md",
        words: "`ran`, `idle` or `failed`",
    },
    Said {
        of: "TimerOutcome",
        value: "idle",
        page: "docs/concepts/event.md",
        words: "`ran`, `idle` or `failed`",
    },
    Said {
        of: "TimerOutcome",
        value: "failed",
        page: "docs/concepts/event.md",
        words: "`ran`, `idle` or `failed`",
    },
    Said {
        of: "CancelWhy",
        value: "replaced",
        page: "docs/concepts/event.md",
        words: "`replaced` by a timer of the same job, place and key",
    },
    Said {
        of: "CancelWhy",
        value: "unwanted",
        page: "docs/concepts/event.md",
        words: "`unwanted` where what the job wished for is gone",
    },
    Said {
        of: "CancelWhy",
        value: "off",
        page: "docs/concepts/event.md",
        words: "`off` where the job is switched off",
    },
];

/// Every list of words of the exported schema, by the name of its type, with its values as they
/// are stored: a type whose values are fixed texts, or tagged kinds that each name their `kind`.
/// A list of one value is a list, as the one kind that a source reports on for a session.
fn word_lists() -> BTreeMap<String, Vec<String>> {
    let schema = crate::schema::event().to_value();
    let word = |branch: &serde_json::Value| {
        branch
            .get("const")
            .and_then(serde_json::Value::as_str)
            .or_else(|| {
                branch
                    .pointer("/properties/kind/const")
                    .and_then(serde_json::Value::as_str)
            })
            .map(str::to_owned)
    };
    let mut lists = BTreeMap::new();
    for (name, def) in schema["$defs"]
        .as_object()
        .expect("the schema defines its types")
    {
        let words: Option<Vec<String>> = def["enum"].as_array().and_then(|values| {
            values
                .iter()
                .map(|value| value.as_str().map(str::to_owned))
                .collect()
        });
        let kinds = ["oneOf", "anyOf"].iter().find_map(|keyword| {
            let branches = def[keyword]
                .as_array()
                .filter(|branches| !branches.is_empty())?;
            branches.iter().map(word).collect::<Option<Vec<String>>>()
        });
        if let Some(values) = words.or(kinds) {
            lists.insert(name.clone(), values);
        }
    }
    lists
}

/// Every value of every list of words of the exported schema is held to a page. A type whose values
/// a page names as one list stands in [`LISTS`], which holds the list. Every other type has each of
/// its values in [`IN_PROSE`], with a page and the words of that page that say the value: the words
/// stand on their page, and no line of [`IN_PROSE`] is for a type of [`LISTS`], a value that the
/// type does not have, or a type that is no list of words. So a list or a value added to the types
/// fails here until a page says it, and a sentence taken from a page fails until its value is said
/// again. The check names every type and value that breaks the rule, with its page and the next
/// step.
#[test]
fn every_value_of_every_list_of_words_is_held_to_a_page() {
    const HERE: &str = "crates/hive-core/src/event/tests/pages.rs";
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let lists = word_lists();
    let in_lists: BTreeSet<&str> = LISTS.iter().map(|list| list.of).collect();
    let mut breaches = Vec::new();
    for (list, values) in &lists {
        if in_lists.contains(list.as_str()) {
            continue;
        }
        for value in values {
            let held = IN_PROSE
                .iter()
                .any(|said| said.of == list && said.value == value);
            if !held {
                breaches.push(format!(
                    "{list}, the value {value}: no page names the values of {list} as one list in LISTS, and no line of IN_PROSE holds this value to a page. Say the value on the page where it belongs and add its line to IN_PROSE in {HERE}, with the page and the page's words for the value, or name every value of {list} as one list on a page and hold that list in LISTS there"
                ));
            }
        }
    }
    for said in IN_PROSE {
        let at = format!("{}, the value {}, {}", said.of, said.value, said.page);
        let stale = match lists.get(said.of) {
            None => Some(format!(
                "{} is no list of words of the exported schema",
                said.of
            )),
            Some(_) if in_lists.contains(said.of) => {
                Some(format!("{} is held as one list in LISTS", said.of))
            }
            Some(values) if !values.iter().any(|value| value == said.value) => {
                Some(format!("{} has no value {}", said.of, said.value))
            }
            Some(_) => None,
        };
        if let Some(why) = stale {
            breaches.push(format!(
                "{at}: a line of IN_PROSE in {HERE}, and {why}. Take the line out"
            ));
            continue;
        }
        let page = std::fs::read_to_string(root.join(said.page)).unwrap_or_default();
        if said.words.trim().is_empty() || !page.contains(said.words) {
            breaches.push(format!(
                "{at}: the page does not hold the words {:?} that IN_PROSE in {HERE} gives for the value. Say the value on the page again, or give in IN_PROSE the words of the page that say it now",
                said.words
            ));
        }
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
}
