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

use std::collections::BTreeSet;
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
            "outside its scope for the `project`, the `role` or the `node`, `unknown`, or the `person`",
        ),
        words: &[
            ("`project`", "project"),
            ("`role`", "role"),
            ("`node`", "node"),
            ("`unknown`", "unknown"),
            ("`person`", "person"),
        ],
        of: "DenyReason",
        values: values::<crate::event::secret::DenyReason>,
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

/// The lists of words of the exported schema that no page names in full, each with the reason. A
/// list of words is a type whose values are texts or tagged kinds, and every one of them is in
/// [`LISTS`] or here, so that a new list cannot be forgotten.
const UNNAMED: &[(&str, &str)] = &[
    (
        "AccountRef",
        "how an account is named, as listed or by its fingerprint: a form of a reference, which no page lists as values",
    ),
    (
        "AgentRole",
        "how a role is named, one of Hive or one that a harness reported: a form of a reference",
    ),
    (
        "ArtifactKind",
        "the event.md row of artifact names its kinds in a sentence with their places, and task-and-checklist.md names commits, pull requests and files as links without the kind a recorder reported",
    ),
    (
        "ConditionResult",
        "whether a condition held: two values that no page names as a list",
    ),
    (
        "DerivedHow",
        "how a harness derived a session, named in the prose of session.md and not as one list",
    ),
    (
        "EndCause",
        "the causes of a session's end; session.md gives them across the arrows of its state diagram, not as one list",
    ),
    (
        "Estimate",
        "whether an estimate rests on earlier runs: a form of a value, which no page lists",
    ),
    (
        "ExitStatus",
        "how a process ended, by a code or a signal: a form of a value, which no page lists",
    ),
    (
        "LimitWindow",
        "the windows of a limit; account.md names the five-hour and weekly windows as examples, and reported ones are open",
    ),
    (
        "ModelRequestReportOn",
        "the kinds that a report of a model request is about, named in the event.md row as kinds, not as one list",
    ),
    (
        "PartAnswer",
        "what a part of a route answered, which route pages name in prose",
    ),
    (
        "PermissionReportOn",
        "the kinds that a report of a permission is about, named in the event.md row as kinds",
    ),
    (
        "PermissionVerdict",
        "what a harness did with a permission request: two values that no page lists",
    ),
    (
        "Placement",
        "whether a placement was chosen or observed: a form of a value, which no page lists",
    ),
    (
        "Position",
        "where a template acted, at a point or a step: a form of a value",
    ),
    (
        "ProposalVerdict",
        "how a proposal was decided; analyser.md gives accepting and editing first in the arrows of its diagram and rejecting in the paragraph after it, not as one list",
    ),
    (
        "SecretRef",
        "how a secret is named, by a handle or a pattern: a form of a reference",
    ),
    (
        "ShapeSource",
        "whether a shape was matched or drafted: a form of a value, which planner.md says in prose",
    ),
    (
        "StepOutcome",
        "how a step ended; workflow.md says it in prose per kind of step",
    ),
    (
        "Target",
        "what a proposal changes; analyser.md names the targets in the rows of a table that holds more than them",
    ),
];

/// Every list of words of the exported schema, by the name of its type: a type whose values are
/// fixed texts, or tagged kinds that each name their `kind`.
fn word_lists() -> BTreeSet<String> {
    let schema = crate::schema::event().to_value();
    let constant = |branch: &serde_json::Value| {
        branch
            .get("const")
            .is_some_and(serde_json::Value::is_string)
            || branch.pointer("/properties/kind/const").is_some()
    };
    schema["$defs"]
        .as_object()
        .expect("the schema defines its types")
        .iter()
        .filter(|(_, def)| {
            let words = def["enum"]
                .as_array()
                .is_some_and(|values| values.iter().all(serde_json::Value::is_string));
            let kinds = ["oneOf", "anyOf"].iter().any(|keyword| {
                def[keyword]
                    .as_array()
                    .is_some_and(|branches| branches.len() > 1 && branches.iter().all(constant))
            });
            words || kinds
        })
        .map(|(name, _)| name.clone())
        .collect()
}

/// Every list of words of the exported schema is a list of a page in [`LISTS`], or stands in
/// [`UNNAMED`] with the reason why no page names it, and no line of [`UNNAMED`] is stale. So a
/// list added to the types fails here until a page names it or the reason is given.
#[test]
fn every_list_of_words_of_the_schema_is_held_to_a_page_or_said_unnamed() {
    let lists = word_lists();
    let named: BTreeSet<&str> = LISTS.iter().map(|list| list.of).collect();
    let mut breaches = Vec::new();
    for list in &lists {
        let unnamed = UNNAMED.iter().any(|(name, _)| name == list);
        if !named.contains(list.as_str()) && !unnamed {
            breaches.push(format!(
                "{list}: a list of words of the exported schema that no list holds. Add the page that names its values to LISTS in crates/hive-core/src/event/tests/pages.rs, or, where no page names them all, the type to UNNAMED there with the reason"
            ));
        }
    }
    for (name, _) in UNNAMED {
        if !lists.contains(*name) || named.contains(name) {
            breaches.push(format!(
                "{name}: in UNNAMED in crates/hive-core/src/event/tests/pages.rs, and no list of words of the schema that no page names. Take the line out"
            ));
        }
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
}
