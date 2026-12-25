# Hive

Hive is a control plane for coding agents. It decides where, on which account and at which
model tier each agent runs, records what every agent does, and shows the person the few
places where they are needed. The agents themselves run inside existing harnesses.

Each term has one meaning. The pages under [`docs/concepts/`](docs/concepts/README.md) explain how the terms fit together.

## Language

### Where the work lives

**Project**:
A named body of work that Hive manages: its workspaces, its tracker, its prompts, its policies and its knowledge.
_Avoid_: repo, folder, codebase

**Workspace**:
One checkout of a project's files on one node. An agent always runs in exactly one workspace.
_Avoid_: folder, cwd, worktree, clone

**Tracker**:
An external ticketing system bound to a project.
_Avoid_: ticketing system, board

**Ticket**:
An item in a tracker that a run can be linked to.
_Avoid_: issue, story, card

**Tag**:
A free label on any Hive object, used for filtering, grouping and routing.

**Project tree**:
The hierarchy of projects. A project has at most one parent. Settings pass down the tree and numbers add up along it.
_Avoid_: hierarchy, organisation, workspace

**Sealed project**:
A project whose subtree shares no knowledge, memory, accounts, landscapes or handles with anything outside it.
_Avoid_: private project, tenant

**Installation**:
One Hive: a home daemon, the nodes that report to it, and what is the person's own and belongs to no single project.
_Avoid_: instance, tenant, deployment

**Node**:
A machine Hive knows about. An execution node runs agents; a target node is only acted on.
_Avoid_: machine, host, device, peer, server

**Landscape**:
A named set of nodes together with the routes between them.
_Avoid_: environment, fleet, org, inventory

**Route**:
The way one node reaches another: directly, through a jump node, over a VPN or through a tunnel.
_Avoid_: path, connection

### What runs the work

**Harness**:
An agent program that owns the agent loop and that Hive drives from outside.
_Avoid_: agent, CLI, tool, runtime

**Adapter**:
Hive's translator for one harness. It starts sessions, steers them, observes them and turns what they emit into events.
_Avoid_: plugin, driver, integration

**Capability**:
Something an adapter declares its harness can do, such as resuming a session or reporting which agent made a tool call.

**Model**:
One specific language model that a harness can call.

**Effort**:
The reasoning depth requested from a model for a session or a turn.
_Avoid_: thinking budget, reasoning level

**Tier**:
A named class of capability and price that resolves to a concrete model and effort on each harness.
_Avoid_: model class, level

**Account**:
An identity at a model provider that usage is metered or billed against: a subscription with rolling limits or an API key with a spend ceiling.
_Avoid_: login, subscription, org, key

**Profile**:
One account as it is signed in on one node for one harness.
_Avoid_: config dir, login, credential

**Limit**:
A usage window a provider imposes on an account, observed as a used share and a reset time.
_Avoid_: quota, rate limit

**Account order**:
The person's ranking of their accounts. The first account with headroom is used.
_Avoid_: pool, failover, fallback chain

**Budget**:
A spending cap the person sets on a run, an agent, a swarm, a project, a day or an account.

### Who does the work

**Agent**:
A durable worker identity with a role, a brief and at most one parent. It lives through one or more sessions.
_Avoid_: session, bot, assistant

**Role**:
A reusable description of a kind of agent: its purpose, prompts, skills, tools and default tier.
_Avoid_: persona, agent type, agent definition

**Coordinator**:
The agent at the root of a run that the run itself started. It plans, delegates and integrates, and does little of the work itself. An agent that a step of a workflow started is no coordinator and has no word of its own: it is called by its step, as "the agent of the step `review`". Nor is an agent that Hive started for a template.
_Avoid_: hub, lead, orchestrator, manager, main session

**Worker**:
An agent that another agent started to do a scoped part of the work.
_Avoid_: sub-agent, child, helper, teammate

**Brief**:
The assignment an agent starts from: goal, scope, constraints, definition of done and references.
_Avoid_: prompt, task description, instructions

**Session**:
One conversation of one agent in one harness: one context window and one transcript.
_Avoid_: chat, thread, conversation

**Generation**:
The ordinal of a session within its agent: g1, then g2 after the first rotation.
_Avoid_: sitting, incarnation

**Rotation**:
Ending an agent's session and continuing in a fresh one that starts from a handoff or a pack. The agent keeps its identity, brief, tasks and workspace.
_Avoid_: clear, restart, continuation

**Handoff**:
The carry-over document an agent writes itself before a rotation.
_Avoid_: summary, compact

**Pack**:
A carry-over digest built mechanically from a transcript, with no model call.
_Avoid_: export, dump

**Teleport**:
A rotation to another node that takes the agent's workspace along.
_Avoid_: migration, move, handover

**Turn**:
One prompt to an agent and everything it does until it stops.

**Step**:
One thing that happens inside a turn: a model request, a tool call, a permission decision, a message or a compaction.

**Message**:
A typed note one agent sends another, such as a question, a blocker or a completion.
_Avoid_: mail, notification

### How work is shaped

**Run**:
One execution toward one goal, from its trigger to its outcome. It owns its agents and is the unit the cockpit draws.
_Avoid_: job, session, mission, task

**Empty run**:
A run that Hive opened around a session started by hand and in which nothing was asked: every session of it ended without a turn, a request, a tool call or a task. A list leaves it out where it is asked to, and says how many it left out.
_Avoid_: idle run, blank run; quiet run, which is one whose sessions all ended, whatever they did

**Goal**:
What a run must achieve, stated with its definition of done.

**Trigger**:
What starts a run: a person's prompt, a schedule, a loop, a ticket event or another run.

**Plan**:
What the agents of the work of a run start from: its brief, its shape, its steps, what it will need and an estimate of its cost and time.
_Avoid_: spec, design; proposal, which is a change to a definition

**Planner**:
The part of Hive that prepares the plan of a run before the first agent of the work starts. It asks the person only what it cannot find out.
_Avoid_: architect, intake; coordinator, which plans inside a run

**Swarm**:
A team formation: which roles take part, how many of each, who may delegate to whom and under which limits.
_Avoid_: hive, crew, team, squad

**Workflow**:
A declared graph of steps with fixed control flow. Each step is of one of six kinds: agent, swarm, script, gate, wait or foreach.
_Avoid_: pipeline, playbook, recipe

**Gate**:
A workflow step that waits for a person's decision or for a check to pass.
_Avoid_: approval step, checkpoint

**Template**:
A reusable definition of a unit that Hive places in a run's graph or on an interceptor point. It states what the unit takes in, what it gives back and what carries it out: code, a script or an agent.
_Avoid_: agent template, agent block, plugin, system agent

**Loop**:
A rule that repeats a run or a step until a condition holds or a budget ends.

**Schedule**:
A rule that starts runs or prompts an existing agent at set times.
_Avoid_: cron, routine, timer

**Task**:
A unit of work inside a run with an owner and a status. It may mirror a ticket.
_Avoid_: todo, job, item

**Checklist**:
The ordered, individually checkable items that define when a task is done.
_Avoid_: acceptance criteria, todo list

**Artifact**:
Something a run produced that outlives it: a commit, a pull request, a file, a published video, a report.
_Avoid_: output, deliverable, result

### What agents can use

**Tool**:
An action an agent can invoke, such as reading a file or running a command.

**Tool class**:
A harness-independent category of tools (read, write, execute, network, browser, delegate, and one class per connector) that policies are written against.

**MCP server**:
A process that offers tools to harnesses over the Model Context Protocol.

**Connector**:
A configured link to one external system: how to reach it, which tools it offers and which secret it needs.
_Avoid_: integration, plugin, data source

**Toolbelt**:
The set of Hive's own tools that every agent receives: tasks, messages, questions to the person, knowledge search, secret handles, starting a worker, recording an artifact and writing a handoff.

**Prompt**:
Instruction text layered into a session. A system prompt belongs to a role, a project prompt to a project, a brief to one agent.
_Avoid_: instructions, rules

**Opening block**:
Everything a session sends before any work: base prompt, tool definitions, skill list, instruction files, memory and brief. It is sent again with every request.
_Avoid_: system prompt, base context, overhead

**Skill**:
A packaged procedure an agent loads when a task calls for it.
_Avoid_: playbook, command, macro

**Secret**:
A credential value that must not reach a model or a transcript.
_Avoid_: credential, password, token

**Vault**:
The place secrets are kept and from which they are brokered to tools.
_Avoid_: keystore, secret manager

**Handle**:
A reference to a secret that prompts, briefs and configuration carry instead of the value.
_Avoid_: secret reference, placeholder

**Knowledge base**:
The indexed, searchable record of what was done and decided: documents, decisions, handoffs, transcripts and tickets. Each entry belongs to a project, a node, a landscape or the person.
_Avoid_: brain, RAG, wiki

**Navigator**:
The search interface over the knowledge base, for people and for agents.
_Avoid_: search, retriever

**Memory**:
The small, curated part of the knowledge base that is loaded into every session it applies to: the person's, a project's, a node's.
_Avoid_: brain, context, notes

**Relation**:
A typed link from a knowledge-base entry to another entry or to a thing Hive knows, such as a node, a connector, a handle or a run. It is recorded, never inferred.
_Avoid_: edge, link, association

**Knowledge graph**:
The knowledge base viewed as things and the relations between them.
_Avoid_: ontology, brain, mind map

### Seeing and steering

**Event**:
An immutable record of one thing that happened, in a shape that is the same for every harness.
_Avoid_: log line, message, record

**Actor**:
Who caused a command or an answer: a person, an agent, a schedule or a rule. A schedule or a rule is named with the project that declares it, or with none where it is one of the installation's own.
_Avoid_: user, principal

**Interceptor**:
A point on an agent's path where Hive can observe, allow, deny or rewrite what passes.
_Avoid_: hook, proxy, middleware

**Sanitizer**:
The interceptor rules that keep secret values out of what a model reads and out of what Hive stores.
_Avoid_: redactor, filter, guardrail; scrubber, which makes fixtures of recordings

**Router**:
The policy engine that chooses a placement for each session.
_Avoid_: model picker, dispatcher, scheduler

**Placement**:
The harness, tier, account, node and workspace chosen for a session, with the reason they were chosen.
_Avoid_: assignment, route

**Pin**:
A person's mark that fixes something against automatic change: a tier for a kind of work, a line in an instruction file.
_Avoid_: lock, override

**Cache state**:
Whether a session's prompt cache is warm or cold, and when it expires.

**Needs-you item**:
A point where work cannot go on without the person: a permission, a question, a plan to settle, a gate, a finished turn that awaits the person, an exhausted limit, a reached budget, a failure, a review, an exposed secret, a held firing or a credential that waits for the person's yes.
_Avoid_: approval, notification, alert, prompt

**Inbox**:
The list of open needs-you items across all runs, ordered by what waiting costs.
_Avoid_: notifications, queue

**Cost**:
What a step, session, agent or run consumed, stated as API-equivalent money and as a share of an account's limits.
_Avoid_: spend, price, usage

**Cockpit**:
The overview of runs, the inbox, limits and cost, in the terminal and in the browser.
_Avoid_: dashboard, board, monitor

**Attach**:
To open the terminal of a running session from somewhere else, to read it and to type into it.
_Avoid_: remote control, which names three different things; takeover

**Analyser**:
The part of Hive that examines a finished or failed run and proposes changes to how such runs are defined.
_Avoid_: analyst, which is a role inside a run; retrospective, critic

**Optimizer**:
The part of the analyser that examines the opening block and proposes how to make it smaller and more current.
_Avoid_: compressor, linter, pruner

**Finding**:
A fact established by an examination, with its evidence. A reviewer reports findings about a change. The analyser reports findings about a run.
_Avoid_: insight, issue, alert

**Proposal**:
A suggested change to a definition, an instruction file or memory, written as a diff with its evidence. It takes effect only when a person accepts it.
_Avoid_: recommendation, suggestion, auto-fix

### How Hive is tested

**Scrubber**:
The door of the test kit through which a recording of a real session of a harness enters the repository as a fixture. It keeps the structure, the keys that its rules name and the words of the harness that they keep, replaces every other key and every name, path and text with invented ones and every secret with a mark, and fails where its output still holds a planted value, a name that the computer that runs it gives of itself, or a name that the person lists. A recording is scrubbed on the computer that made it, so that the names it looks for are those of the computer of the recording. It is no part of Hive at run time.
_Avoid_: sanitizer, which keeps secrets out of what a model reads and Hive stores; redactor, anonymiser

**Performance budget**:
A bound or a trend that a measure of speed, size or use is held to, such as the round trip of a hook, the latency of the API or the memory of the daemon over a simulated week. A measure that leaves its bound, or is worse than its trend, fails the night.
_Avoid_: budget alone, which is a cap on spending
