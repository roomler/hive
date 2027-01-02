//! What each place of the data of the kinds names where its type is no id: a name, an external id,
//! a fingerprint, the key of a profile, a handle, a body, a class of tools, the setting of a dial,
//! a point of the interceptor, a path in a workspace or a folder of a node. An id of a UUID type
//! joins one thing of the record by its type alone, and the file of the references names it so. A
//! place of one of these types may join an event as well, name a definition, or only label, and
//! its type does not say which, so [`NAMED`] says it for each place once. The file of the
//! references, `crates/hive-core/golden/references.txt`, writes it beside the place, and
//! `every_place_that_names_by_no_id_says_what_it_names` in `src/event/golden.rs` holds the table
//! to the exported schema both ways.

/// What a place that names something by no id names.
pub(in crate::event) enum What {
    /// A join to an event: a reader pairs this event with an event of each kind named here by the
    /// value at its place, which holds a value of the same type. A step instance joins by its
    /// step, its visit and its item, and the place named is the step's.
    Join(&'static [(&'static str, &'static str)]),
    /// The name of a definition of the project's files or the installation's own, such as a
    /// workflow or a role, with what is defined.
    Definition(&'static str),
    /// A label: the value stands for itself and joins no event of the record and no definition.
    /// It is a body, a name for a reader, or the id or name that a harness or another outside
    /// system gave a thing of its own.
    Label,
}

/// Whether a type of the exported schema names something by no id: a name, an external id, a
/// fingerprint, the key of a profile, a handle, a body, a class of tools with the connector it may
/// name, the setting of a dial, a point of the interceptor, a path in a workspace or a folder of a
/// node. Every other text type of the schema stands in [`LEFT_OUT`] with the reason why it names
/// nothing.
pub(in crate::event) fn names_by_no_id(name: &str) -> bool {
    name.ends_with("Name")
        || [
            "ExternalId",
            "AccountFingerprint",
            "ProfileKey",
            "Handle",
            "BodyRef",
            "ToolClass",
            "DialSetting",
            "Point",
            "WorkspacePath",
            "Folder",
        ]
        .contains(&name)
}

/// The text types of the exported schema that name nothing, each with the reason: a text that is
/// no UUID and no word of a closed list, and that [`names_by_no_id`] does not count.
pub(in crate::event) const LEFT_OUT: &[(&str, &str)] = &[
    (
        "Source",
        "how Hive learned of an event, a word of Hive's own whose list later builds extend, and no name of a thing",
    ),
    ("Timestamp", "a point in time, which names nothing"),
    (
        "TimerKey",
        "what a job keys a timer by, opaque to all but the job that set it, which names nothing",
    ),
    (
        "Resume",
        "where an import goes on from in a transcript, opaque to all but the adapter that gave it, which names nothing",
    ),
    (
        "Head",
        "a digest of the first line of a transcript, by which an importer tells a file that was replaced, which names nothing",
    ),
    (
        "HomeMark",
        "a digest of an event, a machine and the place of a home, by which a daemon tells its own home from a copy, which names nothing",
    ),
    (
        "LossMark",
        "a digest of a store and of what is left of a damaged row, by which a daemon knows the row again, which names nothing",
    ),
    (
        "TextHash",
        "a digest of a text, by which two versions of it are told apart, which names nothing that Hive holds",
    ),
];

use What::{Definition, Join, Label};

/// The step instance of a workflow, which `workflow.step_started` opens.
const STEP: What = Join(&[("workflow.step_started", "/step")]);
/// The call of a tool, by the harness's id of it.
const CALL: What = Join(&[("tool.called", "/harness_id")]);
/// The tool of a call, as the harness names it.
const CALL_TOOL: What = Join(&[("tool.called", "/tool")]);
const WORKFLOW: What = Definition("a workflow");
const WORKFLOW_STEP: What = Definition("a step of a workflow");
const SWARM: What = Definition("a swarm");
const TEMPLATE: What = Definition("a template");
const ROLE: What = Definition("a role");
const RULE: What = Definition("a rule");
const HARNESS: What = Definition("a harness, as the installation's adapters name it");
/// The harness that the router is asked for, in the word of a definition.
const HARNESS_ASKED: What =
    Definition("a harness, as the installation's adapters name it, or `other-family`");
const CONNECTOR: What = Definition("a connector");
const SECRET: What = Definition("a secret of the vault");
const PATTERN: What = Definition("a pattern of the sanitizer");
const TOOL_CLASS: What = Definition("a class of tools of Hive's own, or the tools of a connector");
const POINT: What = Definition("a point of the interceptor");
const SKILL: What = Definition("a skill, by the name under which its harness knows it");
const JOB: What = Definition("a job of Hive's own, which the build defines");

/// Every place of the data of every kind whose type names something by no id
/// ([`names_by_no_id`]), by the kind's stored name and the path of the place as the file of the
/// references writes it, with what it names.
pub(in crate::event) const NAMED: &[(&str, &str, What)] = &[
    ("run.started", "/name", Label),
    ("run.started", "/shape(swarm)/swarm", SWARM),
    ("run.started", "/shape(workflow)/workflow", WORKFLOW),
    ("run.started", "/step/step", STEP),
    ("run.started", "/ticket", Label),
    ("agent.started", "/brief", Label),
    ("agent.started", "/name", Label),
    ("agent.started", "/role(reported)/name", Label),
    ("agent.started", "/role(role)/role", ROLE),
    ("agent.started", "/step/step", STEP),
    (
        "agent.started",
        "/worker/harness_id",
        Join(&[("agent.finished", "/worker/harness_id")]),
    ),
    (
        "agent.started",
        "/template",
        Join(&[("template.ran", "/template")]),
    ),
    (
        "agent.finished",
        "/worker/harness_id",
        Join(&[("agent.started", "/worker/harness_id")]),
    ),
    ("session.started", "/harness", HARNESS),
    (
        "session.started",
        "/harness_id",
        Join(&[("session.reported", "/on(started)/derived_from/#/session")]),
    ),
    // A session that Hive met names its harness, and the harness's id of it, which its start names
    // as well.
    ("session.met", "/harness", HARNESS),
    (
        "session.met",
        "/harness_id",
        Join(&[("session.started", "/harness_id")]),
    ),
    ("session.launched", "/carry/body", Label),
    (
        "session.reported",
        "/on(started)/account(fingerprint)/fingerprint",
        Label,
    ),
    (
        "session.reported",
        "/on(started)/derived_from/#/session",
        Join(&[("session.started", "/harness_id")]),
    ),
    // The id that an end names tells it from the other ends of its session: the harness's id of
    // the prompt at which the session ended. An end at no prompt names none and has a made id.
    // The session of an end is the envelope's, so a reader pairs nothing by it.
    ("session.ended", "/harness_id", Label),
    (
        "session.resumed",
        "/placement(chosen)/account(fingerprint)/fingerprint",
        Label,
    ),
    ("session.resumed", "/placement(chosen)/harness", HARNESS),
    (
        "session.resumed",
        "/placement(chosen)/reason/harness(rule)/rule",
        RULE,
    ),
    (
        "session.resumed",
        "/placement(chosen)/reason/harness(swarm)/swarm",
        SWARM,
    ),
    (
        "session.resumed",
        "/placement(chosen)/reason/harness(template)/template",
        TEMPLATE,
    ),
    (
        "session.resumed",
        "/placement(chosen)/reason/harness(workflow)/step",
        WORKFLOW_STEP,
    ),
    (
        "session.resumed",
        "/placement(chosen)/reason/harness(workflow)/workflow",
        WORKFLOW,
    ),
    (
        "session.resumed",
        "/placement(chosen)/reason/node(workflow)/step",
        WORKFLOW_STEP,
    ),
    (
        "session.resumed",
        "/placement(chosen)/reason/node(workflow)/workflow",
        WORKFLOW,
    ),
    (
        "session.resumed",
        "/placement(chosen)/reason/tier(escalation)/rule",
        RULE,
    ),
    (
        "session.resumed",
        "/placement(chosen)/reason/tier(role)/role",
        ROLE,
    ),
    (
        "session.resumed",
        "/placement(chosen)/reason/tier(rule)/rule",
        RULE,
    ),
    (
        "session.resumed",
        "/placement(chosen)/reason/tier(template)/template",
        TEMPLATE,
    ),
    (
        "session.resumed",
        "/placement(chosen)/reason/tier(workflow)/step",
        WORKFLOW_STEP,
    ),
    (
        "session.resumed",
        "/placement(chosen)/reason/tier(workflow)/workflow",
        WORKFLOW,
    ),
    (
        "session.resumed",
        "/placement(observed)/account(fingerprint)/fingerprint",
        Label,
    ),
    ("session.resumed", "/placement(observed)/harness", HARNESS),
    ("turn.started", "/harness_id", Label),
    (
        "tool.called",
        "/harness_id",
        Join(&[("tool.finished", "/harness_id")]),
    ),
    ("tool.called", "/tool", Join(&[("tool.finished", "/tool")])),
    ("tool.finished", "/harness_id", CALL),
    ("tool.finished", "/tool", CALL_TOOL),
    (
        "permission.requested",
        "/harness_id",
        Join(&[
            ("permission.decided", "/harness_id"),
            ("tool.called", "/harness_id"),
        ]),
    ),
    (
        "permission.requested",
        "/tool",
        Join(&[("permission.decided", "/tool"), ("tool.called", "/tool")]),
    ),
    (
        "permission.decided",
        "/harness_id",
        Join(&[("permission.requested", "/harness_id")]),
    ),
    (
        "permission.decided",
        "/tool",
        Join(&[("permission.requested", "/tool")]),
    ),
    ("permission.reported", "/on(decided)/scope", Label),
    ("permission.reported", "/on(requested)/asked", Label),
    ("permission.mode_set", "/mode", Label),
    (
        "placement.decided",
        "/placement/account(fingerprint)/fingerprint",
        Label,
    ),
    (
        "placement.decided",
        "/limits/left_out/#/account(fingerprint)/fingerprint",
        Label,
    ),
    (
        "placement.decided",
        "/limits/left_out/#/why(budget)/bound/pin/rule",
        RULE,
    ),
    (
        "placement.decided",
        "/limits/left_out/#/why(budget)/bound/place(account)/account(fingerprint)/fingerprint",
        Label,
    ),
    ("placement.decided", "/limits/lost/pin/rule", RULE),
    (
        "placement.decided",
        "/limits/lost/place(account)/account(fingerprint)/fingerprint",
        Label,
    ),
    ("placement.decided", "/limits/lowered/#/pin/rule", RULE),
    (
        "placement.decided",
        "/limits/lowered/#/place(account)/account(fingerprint)/fingerprint",
        Label,
    ),
    ("placement.decided", "/placement/harness", HARNESS),
    (
        "placement.decided",
        "/placement/reason/harness(rule)/rule",
        RULE,
    ),
    (
        "placement.decided",
        "/placement/reason/harness(swarm)/swarm",
        SWARM,
    ),
    (
        "placement.decided",
        "/placement/reason/harness(template)/template",
        TEMPLATE,
    ),
    (
        "placement.decided",
        "/placement/reason/harness(workflow)/step",
        WORKFLOW_STEP,
    ),
    (
        "placement.decided",
        "/placement/reason/harness(workflow)/workflow",
        WORKFLOW,
    ),
    (
        "placement.decided",
        "/placement/reason/node(workflow)/step",
        WORKFLOW_STEP,
    ),
    (
        "placement.decided",
        "/placement/reason/node(workflow)/workflow",
        WORKFLOW,
    ),
    (
        "placement.decided",
        "/placement/reason/tier(escalation)/rule",
        RULE,
    ),
    (
        "placement.decided",
        "/placement/reason/tier(role)/role",
        ROLE,
    ),
    (
        "placement.decided",
        "/placement/reason/tier(rule)/rule",
        RULE,
    ),
    (
        "placement.decided",
        "/placement/reason/tier(template)/template",
        TEMPLATE,
    ),
    (
        "placement.decided",
        "/placement/reason/tier(workflow)/step",
        WORKFLOW_STEP,
    ),
    (
        "placement.decided",
        "/placement/reason/tier(workflow)/workflow",
        WORKFLOW,
    ),
    (
        "workflow.step_started",
        "/step",
        Join(&[("workflow.step_finished", "/step")]),
    ),
    ("route.checked", "/landscape", Definition("a landscape")),
    (
        "route.checked",
        "/parts/#/name",
        Definition("a part of a route of the landscape"),
    ),
    (
        "route.checked",
        "/to",
        Definition("a node of the landscape"),
    ),
    (
        "model_request.completed",
        "/billing/conditions/#/name",
        Label,
    ),
    (
        "model_request.completed",
        "/billing/conditions/#/setting",
        Label,
    ),
    ("model_request.completed", "/billing/uses/#/unit", Label),
    (
        "model_request.completed",
        "/harness_id",
        Join(&[
            ("model_request.refused", "/harness_id"),
            ("model_request.fell_back", "/harness_id"),
        ]),
    ),
    ("model_request.failed", "/error", Label),
    (
        "model_request.failed",
        "/harness_id",
        Join(&[("model_request.retried", "/harness_id")]),
    ),
    (
        "model_request.retried",
        "/harness_id",
        Join(&[("model_request.failed", "/harness_id")]),
    ),
    (
        "model_request.refused",
        "/harness_id",
        Join(&[("model_request.completed", "/harness_id")]),
    ),
    (
        "model_request.fell_back",
        "/harness_id",
        Join(&[("model_request.completed", "/harness_id")]),
    ),
    ("model_request.reported", "/on(fell_back)/cause", Label),
    (
        "account.limit_observed",
        "/account(fingerprint)/fingerprint",
        Label,
    ),
    ("account.limit_observed", "/window(reported)/name", Label),
    (
        "account.profile_changed",
        "/account(fingerprint)/fingerprint",
        Label,
    ),
    ("account.profile_changed", "/harness", HARNESS),
    (
        "account.profile_changed",
        "/was(fingerprint)/fingerprint",
        Join(&[(
            "account.profile_changed",
            "/account(fingerprint)/fingerprint",
        )]),
    ),
    (
        "secret.used",
        "/handle",
        Join(&[("needs_you.raised", "/kind(handle)/handle")]),
    ),
    (
        "secret.denied",
        "/handle",
        Join(&[("needs_you.raised", "/kind(handle)/handle")]),
    ),
    ("secret.caught", "/door(connector_result)/harness_id", CALL),
    ("secret.caught", "/door(connector_result)/tool", CALL_TOOL),
    ("secret.caught", "/door(harness_result)/harness_id", CALL),
    ("secret.caught", "/door(harness_result)/tool", CALL_TOOL),
    ("secret.caught", "/door(tool_call)/harness_id", CALL),
    ("secret.caught", "/door(tool_call)/tool", CALL_TOOL),
    ("secret.caught", "/secret(handle)/handle", SECRET),
    ("secret.caught", "/secret(pattern)/pattern", PATTERN),
    ("secret.exposed", "/harness_id", CALL),
    ("secret.exposed", "/secret(handle)/handle", SECRET),
    ("secret.stored", "/handle", SECRET),
    ("secret.stored", "/scope/roles(only)/only/#", ROLE),
    (
        "secret.rotated",
        "/handle",
        Join(&[("secret.stored", "/handle")]),
    ),
    (
        "secret.scoped",
        "/handle",
        Join(&[("secret.stored", "/handle")]),
    ),
    ("secret.scoped", "/scope/roles(only)/only/#", ROLE),
    (
        "secret.removed",
        "/handle",
        Join(&[("secret.stored", "/handle")]),
    ),
    ("secret.exposed", "/secret(pattern)/pattern", PATTERN),
    ("secret.exposed", "/tool", CALL_TOOL),
    ("secret.passed", "/secret(handle)/handle", SECRET),
    ("secret.passed", "/secret(pattern)/pattern", PATTERN),
    ("secret.allowed", "/pattern", PATTERN),
    ("rule.decided", "/call/harness_id", CALL),
    ("rule.decided", "/call/tool", CALL_TOOL),
    ("rule.decided", "/point", POINT),
    ("rule.decided", "/rule", RULE),
    ("needs_you.raised", "/kind(gate)/step/step", STEP),
    (
        "needs_you.raised",
        "/kind(handle)/handle",
        Join(&[("secret.used", "/handle"), ("secret.denied", "/handle")]),
    ),
    (
        "needs_you.raised",
        "/kind(limit)/move_to(fingerprint)/fingerprint",
        Label,
    ),
    (
        "needs_you.raised",
        "/kind(limit)/used_up(fingerprint)/fingerprint",
        Label,
    ),
    (
        "needs_you.raised",
        "/kind(limit)/window(reported)/name",
        Label,
    ),
    (
        "needs_you.raised",
        "/kind(secret)/secret(handle)/handle",
        Join(&[
            ("secret.exposed", "/secret(handle)/handle"),
            ("secret.passed", "/secret(handle)/handle"),
        ]),
    ),
    (
        "needs_you.raised",
        "/kind(secret)/secret(pattern)/pattern",
        Join(&[
            ("secret.exposed", "/secret(pattern)/pattern"),
            ("secret.passed", "/secret(pattern)/pattern"),
        ]),
    ),
    ("needs_you.raised", "/options/#/text", Label),
    ("needs_you.raised", "/options/#/then", Label),
    ("needs_you.raised", "/question", Label),
    ("needs_you.answered", "/text", Label),
    ("needs_you.rules_confirmed", "/rules", Label),
    (
        "needs_you.rules_lapsed",
        "/because(asking_rule_went)/rule",
        RULE,
    ),
    ("needs_you.rules_lapsed", "/rules/#", RULE),
    ("task.created", "/checklist/#/by(script)/command", Label),
    ("task.created", "/checklist/#/by(verifier)/role", ROLE),
    ("task.created", "/checklist/#/text", Label),
    ("task.created", "/description", Label),
    ("task.created", "/harness_id", Label),
    ("task.created", "/ticket", Label),
    ("task.created", "/title", Label),
    ("task.updated", "/checklist/#/by(script)/command", Label),
    ("task.updated", "/checklist/#/by(verifier)/role", ROLE),
    ("task.updated", "/checklist/#/text", Label),
    ("task.item_checked", "/evidence(agent)/commit", Label),
    ("task.item_checked", "/evidence(script)/output", Label),
    ("task.item_checked", "/evidence(verifier)/review", Label),
    ("task.check_failed", "/output", Label),
    ("task.retitled", "/title", Label),
    ("plan.matched", "/shape(swarm)/swarm", SWARM),
    ("plan.matched", "/shape(workflow)/workflow", WORKFLOW),
    ("plan.matched", "/source(drafted)/draft", Label),
    ("plan.matched", "/source(matched)/version", Label),
    ("plan.checked", "/brief/#/text", Label),
    (
        "plan.checked",
        "/inputs/#/name",
        Definition("an input of the run's shape"),
    ),
    ("plan.checked", "/inputs/#/value", Label),
    (
        "plan.checked",
        "/needs/#/need(connector)/connector",
        CONNECTOR,
    ),
    ("plan.checked", "/needs/#/need(handle)/handle", SECRET),
    ("plan.checked", "/needs/#/need(role)/role", ROLE),
    ("plan.checked", "/needs/#/need(route)/connector", CONNECTOR),
    ("plan.checked", "/shape(swarm)/swarm", SWARM),
    ("plan.checked", "/shape(workflow)/workflow", WORKFLOW),
    ("plan.checked", "/source(drafted)/draft", Label),
    ("plan.checked", "/source(matched)/version", Label),
    (
        "plan.question_asked",
        "/about(input)/name",
        Join(&[("plan.checked", "/inputs/#/name")]),
    ),
    ("plan.question_asked", "/options/#/text", Label),
    ("plan.question_asked", "/options/#/then", Label),
    ("plan.question_asked", "/question", Label),
    ("plan.question_answered", "/text", Label),
    ("analysis.finding_recorded", "/evidence", Label),
    // The name of a measure says what the number is to a reader and to the words of its detector.
    ("analysis.finding_recorded", "/numbers/#/name", Label),
    ("analysis.finding_recorded", "/role(reported)/name", Label),
    ("analysis.finding_recorded", "/role(role)/role", ROLE),
    ("analysis.finding_recorded", "/statement", Label),
    ("analysis.finding_recorded", "/step/step", WORKFLOW_STEP),
    ("analysis.finding_recorded", "/step/workflow", WORKFLOW),
    // A tool or the spelling of a model, as the harness named it.
    ("analysis.finding_recorded", "/subject", Label),
    ("analysis.proposal_made", "/diff", Label),
    ("analysis.proposal_made", "/effect", Label),
    // The first commit of the repository, by which two checkouts of it are one.
    ("analysis.proposal_made", "/repository", Label),
    (
        "analysis.proposal_made",
        "/target(step)/step",
        WORKFLOW_STEP,
    ),
    ("analysis.proposal_made", "/target(step)/workflow", WORKFLOW),
    ("analysis.proposal_made", "/target(swarm)/swarm", SWARM),
    (
        "analysis.proposal_made",
        "/target(workflow)/workflow",
        WORKFLOW,
    ),
    ("analysis.proposal_decided", "/commit", Label),
    ("loop.iteration", "/checked(script)/output", Label),
    ("loop.iteration", "/checked(verifier)/review", Label),
    ("loop.iteration", "/diff", Label),
    ("workflow.step_finished", "/output", Label),
    ("workflow.step_finished", "/outputs/#/body", Label),
    (
        "workflow.step_finished",
        "/outputs/#/name",
        Definition("an output of the step"),
    ),
    ("workflow.step_finished", "/step", STEP),
    ("template.confirmed", "/templates", Label),
    ("template.ran", "/at(step)/step/step", STEP),
    ("template.ran", "/outputs/#/body", Label),
    (
        "template.ran",
        "/outputs/#/name",
        Definition("an output of the template's contract"),
    ),
    (
        "template.ran",
        "/template",
        Join(&[("agent.started", "/template")]),
    ),
    ("template.ran", "/version", Label),
    ("agent.message_sent", "/body", Label),
    ("artifact.produced", "/body", Label),
    ("artifact.produced", "/kind(commit)/at", Label),
    ("artifact.produced", "/kind(pull_request)/at", Label),
    ("artifact.produced", "/kind(reported)/at", Label),
    ("artifact.produced", "/kind(reported)/name", Label),
    // The settings of the dials are the harness's spelling of a model or an effort, and a path is
    // a file inside a workspace: labels, which join nothing.
    ("session.reported", "/on(started)/model", Label),
    ("session.reported", "/on(started)/effort", Label),
    ("session.resumed", "/placement(chosen)/model", Label),
    ("session.resumed", "/placement(chosen)/effort", Label),
    ("session.resumed", "/placement(observed)/model", Label),
    ("session.resumed", "/placement(observed)/effort", Label),
    ("tool.called", "/class", TOOL_CLASS),
    ("permission.requested", "/class", TOOL_CLASS),
    ("placement.decided", "/placement/model", Label),
    ("placement.decided", "/placement/effort", Label),
    ("model_request.completed", "/model", Label),
    ("model_request.fell_back", "/from", Label),
    ("model_request.fell_back", "/to", Label),
    ("model_request.reported", "/on(completed)/asked", Label),
    ("model_request.reported", "/on(completed)/effort", Label),
    ("model_request.reported", "/on(failed)/asked", Label),
    ("template.ran", "/at(point)/point", POINT),
    ("artifact.produced", "/kind(file)/path", Label),
    // The folders of a record of a workspace are its node's own, and label it. The records of one
    // source of a mount, or of one repository, pair by it.
    ("workspace.recorded", "/folder", Label),
    ("workspace.recorded", "/resolved", Label),
    (
        "workspace.recorded",
        "/source",
        Join(&[("workspace.recorded", "/source")]),
    ),
    ("workspace.recorded", "/checkout", Label),
    (
        "workspace.recorded",
        "/repository",
        Join(&[("workspace.recorded", "/repository")]),
    ),
    // What a reading of a status holds is the harness's own word, and labels it. The readings of
    // one profile pair by its key: they are of the limits of the account that is signed in to it.
    ("session.status_read", "/effort", Label),
    ("session.status_read", "/harness_version", Label),
    (
        "session.status_read",
        "/limits/#/window(reported)/name",
        Label,
    ),
    ("session.status_read", "/model", Label),
    (
        "session.status_read",
        "/profile",
        Join(&[("session.status_read", "/profile")]),
    ),
    // A prompt names the id that Hive gave the harness for it, which the sign that it reached its
    // session names and the turn that it starts may name, and its text as a body. What a session was given names tools, skills, servers and a mode
    // as the harness names them.
    (
        "session.prompted",
        "/prompt",
        Join(&[
            ("turn.started", "/harness_id"),
            ("session.prompt_reached", "/harness_id"),
        ]),
    ),
    (
        "session.prompt_reached",
        "/harness_id",
        Join(&[("session.prompted", "/prompt")]),
    ),
    ("session.prompted", "/body", Label),
    // The body of a handoff is the one that the launch of the next generation names, where one
    // starts from it. A launch from a pack names a body that no handoff has.
    ("session.handed_off", "/body", Label),
    ("session.given", "/on(started)/tools/#", CALL_TOOL),
    ("session.given", "/on(started)/servers/#", Label),
    ("session.given", "/on(started)/skills/#", SKILL),
    ("session.given", "/on(started)/permission_mode", Label),
    ("skill.loaded", "/harness_id", CALL),
    ("skill.loaded", "/skill", SKILL),
    // The progress of an import names its harness, and the transcript by the ids of its harness,
    // by which the progress of one transcript pairs with its earlier progress.
    ("import.progressed", "/harness", HARNESS),
    (
        "import.progressed",
        "/transcript",
        Join(&[("import.progressed", "/transcript")]),
    ),
    // A timer names the job of Hive's own that runs when it fires, which the build defines.
    ("timer.set", "/job", JOB),
    ("timer.fired", "/job", JOB),
    ("timer.cancelled", "/job", JOB),
    // The definitions of a run name a role by its name, and each file by an opaque version that
    // joins no event.
    ("run.defined", "/definitions/#(project)/version", Label),
    ("run.defined", "/definitions/#(router)/version", Label),
    ("run.defined", "/definitions/#(role)/role", ROLE),
    ("run.defined", "/definitions/#(role)/version", Label),
    ("run.defined", "/definitions/#(prices)/version", Label),
    // A budget names an account as the readings of its limits do, and the pin that it did not lower.
    (
        "budget.set",
        "/budget(account)/account(fingerprint)/fingerprint",
        Label,
    ),
    (
        "budget.reached",
        "/budget(account)/account(fingerprint)/fingerprint",
        Label,
    ),
    ("budget.refused", "/bound/cure/asked_price/model", Label),
    ("budget.refused", "/bound/pin/rule", RULE),
    (
        "budget.refused",
        "/bound/place(account)/account(fingerprint)/fingerprint",
        Label,
    ),
    (
        "budget.refused",
        "/left_out/#/account(fingerprint)/fingerprint",
        Label,
    ),
    (
        "budget.refused",
        "/left_out/#/why(budget)/bound/pin/rule",
        RULE,
    ),
    (
        "budget.refused",
        "/left_out/#/why(budget)/bound/place(account)/account(fingerprint)/fingerprint",
        Label,
    ),
    ("run.bounded", "/swarm/swarm", SWARM),
    ("run.bounded", "/swarm/version", Label),
    ("run.bounded", "/roles/#/role", ROLE),
    ("run.bounded", "/verify/#/by", ROLE),
    ("run.bounded", "/verify/#/on", ROLE),
    ("run.bounded", "/verify/#/harness", HARNESS_ASKED),
    ("agent.worker_allowed", "/harness_id", CALL),
    ("agent.worker_allowed", "/role", ROLE),
    ("agent.worker_refused", "/harness_id", CALL),
    ("agent.worker_refused", "/role(reported)/name", Label),
    ("agent.worker_refused", "/role(role)/role", ROLE),
    ("agent.worker_messaged", "/harness_id", CALL),
    ("agent.review_started", "/role", ROLE),
];

/// What a place names, as the file of the references writes it after the place and its type.
pub(in crate::event) fn said(what: &What) -> String {
    match what {
        Join(places) => {
            let places: Vec<String> = places
                .iter()
                .map(|(kind, path)| format!("{kind} {path}"))
                .collect();
            format!("join {}", places.join(", "))
        }
        Definition(defined) => format!("definition of {defined}"),
        Label => "label".to_owned(),
    }
}
