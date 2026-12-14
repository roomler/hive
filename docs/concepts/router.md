# Router

> The policy engine that chooses a **placement** for each session: the harness, tier, account, node and workspace, with the reason they were chosen.

Cluster: seeing and steering · Related: [Model, effort and tier](model-and-effort.md), [Account](account.md), [Cache](cache.md), [Cost](cost.md), [Interceptor](interceptor.md), [Agent](agent.md), [Analyser](analyser.md)

## What it is

Today a session's model and effort come from whatever the machine's settings say, and that is usually the most expensive option for everything. The router replaces that default with a decision that is made **per session**, **before it starts**, **from stated rules**, and is **recorded with its reason**.

The original concept list has a "model/effort router" among the agent roles. In this design the router is not an agent. It is a rules engine in the daemon, for three reasons:

- it has to decide before any agent exists;
- the same input must give the same decision, so that results can be compared;
- a model call that decides which model to call costs money on every spawn.

A small model can still help by labelling a free-text prompt as mechanical, standard or hard. That label is one input to the rules. It does not decide.

For a run that Hive launches, the kind and the size of each step come from its [plan](planner.md). The planner names them once, before the first agent of the work starts. The router decides, at every placement, from rules.

## Inputs and output

```mermaid
flowchart LR
    subgraph IN["What the router knows"]
        A["the request:<br/>role, task kind, size hints,<br/>files it will touch"]
        B["policy:<br/>project rules, budgets, pins"]
        C["state:<br/>account limits and headroom,<br/>node load, cache state"]
        D["capabilities:<br/>what each harness can do"]
    end
    IN --> R["Router:<br/>first matching rule,<br/>then constraints"]
    R --> P["Placement:<br/>harness · tier · account · node · workspace<br/>+ the reason"]
    P --> E[("event: placement decided")]
    P --> L["adapter launches or rotates the session"]
```

## Rules

Rules are ordered. The first match gives the tier, and a rule may name the harness. Where no rule names a harness, the default of the router's file gives it, as it gives the tier where no rule matched. Constraints then pick the account and the node.

The reason of a placement says, for each part, what chose it:

| Part | Chosen by |
|---|---|
| harness | a rule that names it, a [template](template.md)'s agent rung, a step of a [workflow](workflow.md), a member of a [swarm](swarm.md), the default of the routes file, the constraint capabilities, the parent of an in-session worker, or the generation before |
| tier | a rule, a role, a template, a step of a workflow, the default, an escalation, or a person |
| account | the order, the most headroom, the generation before, the parent, or a person |
| node | a step of a workflow, the constraint node, the parent, the generation before, or a person |
| workspace | the project's own on the node, one that Hive made for this agent, the parent's, or the generation before |

A part that the router did not choose, because it took the part as it found the session, as for a session the person started by hand, has no source. The account has none where no order of accounts is known, and a placement whose account has no source names no account. A placement may name the source of an account that is not known: a worker shares its parent's account and a rotation keeps its account, also where no harness has reported which account that is. The router names no actor of its decision: a person behind a placement is in the sources of its reason, and who asked for the launch or the rotation is the actor of the launch.

A rule in a reason, whether it gave the harness or the tier or its ladder escalated, is named with the project whose router's file declares it, or none for one of the installation's own, since a pin of a parent holds in its children beside the child's own rules and a rule's name is unique only within the project that declares it.

```toml
# .hive/router.toml   (syntax not final)

# A pin: the requirement, stated once, in a place that enforces it.
[[rule]]
name  = "net-and-media"
pin   = true
match = { paths = ["agents/**/net/**", "crates/media/**"] }
tier  = "max"
why   = "networking and media: field bugs cost a release cycle"

[[rule]]
name  = "coordinators"
match = { role = "coordinator" }
tier  = "deep"

[[rule]]
name  = "reviewers"
match = { role = "reviewer" }
tier  = "deep"
ladder = ["max"]
harness = "other-family"        # not the harness that wrote the change

[[rule]]
name  = "researchers"
match = { role = "researcher" }
tier  = "standard"

[[rule]]
name  = "mechanical"
match = { kind = "mechanical" }  # renames, formatting, file moves, summaries
tier  = "fast"

[[rule]]
name  = "bulk-reads"
match = { kind = "bulk-read" }
tier  = "bulk"

[default]
tier = "standard"
harness = "claude-code"

# What a tier is on a harness, where this project wants it otherwise than the installation.
[tiers.claude-code]
fast = { model = "haiku" }

# A harness that Hive ships no tiers for has its tiers written where a rule names it.
[tiers.other-family]
deep = { model = "other-large", effort = "high" }
max = { model = "other-large", effort = "max" }
```

Every rule has a name, unique in its file, since a placement names the rule that chose it. A rule that an earlier rule of the file covers can never match, and `hive check` says so. Whether the router tries the pins of a file before its other rules is still open, so a pin is said to be so only where an earlier pin covers it. Every tier that a rule or the default names, a rung of a ladder among them, has a dial on the harness it runs on, in the project's own file, in a file of a project above it, in the installation's or in the shipped one, and `hive check` says where one has none. `[tiers.<harness>]` says what each [tier](model-and-effort.md) is on that harness: a model and an effort. The file that Hive ships holds the default tier and the tiers of every harness that Hive ships an adapter for, so a file of the installation or of a project names a tier only to change it. A project's file comes before the installation's, and the installation's before the shipped one.

Which accounts a project may use is a limit of its [project](project.md) file, and the router's file names no account. Which of the allowed accounts comes first is the person's own [order](account.md#the-order). It is kept under `~/.hive/`, because a repository file should not name anyone's accounts.

The first rule deserves a note. A sentence such as "work on this subsystem always runs on the top tier" usually lives in a project's instruction file. There it states the requirement and enforces nothing. As a rule it is enforced, and it shows up in the reason on every placement it caused.

## Constraints the rules cannot override

| Constraint | Effect |
|---|---|
| **cache affinity** | a warm session is not moved to another model or account unless the gain outweighs the rewrite. The tier binds at start and at [rotation](rotation.md). A part that a rotation keeps from the generation before says so in the reason |
| **account order** | the first account in the person's [order](account.md#the-order) that has headroom and a profile on the node. A move between two subscription accounts of one provider is [asked first](account.md#between-subscriptions), unless the person set otherwise. If the order is used up, the run waits for a reset or raises a [needs-you item](needs-you.md) |
| **capabilities** | a role that needs a capability (a blocking hook, a permission callback) is placed only on a harness that has it. Where only one harness has what the role needs, this constraint chose the harness |
| **node** | the workspace, the harness, the profile and any [route](node-and-landscape.md) the work needs must exist on the node. Of the nodes where they do, the one that runs the fewest sessions is taken, and of two with the same load the one whose id comes first, so the choice does not depend on the order in which the nodes are listed. This constraint then chose the node |
| **budget** | a placement that would exceed the run's [budget](cost.md) is refused or downgraded, according to policy |

## Escalation

Cheaper first is safe only with a check behind it. A rule can name a ladder:

1. run at the routed tier;
2. verify: tests, a script, a reviewer;
3. on failure, retry once at the next tier up, with the failure attached;
4. on a second failure, raise a needs-you item.

What is judged is the cost per **completed** task. A cheap attempt that fails and is redone at full price costs more than starting at full price. Hive measures the escalation rate per rule so that rules can be corrected. The [analyser](analyser.md) turns that rate into proposals for the router's file.

## Three levels of control

| Level | What Hive does | Needs |
|---|---|---|
| **shadow** | computes what it would have chosen for every session it sees, and reports the difference in cost | observing only. This is the first phase |
| **advise** | shows the placement to the person or the coordinator, who applies it | nothing more |
| **enforce** | sets the model and effort at launch, generates each worker's definition with its tier, and rewrites a native spawn through an [interceptor](interceptor.md) | an adapter with launch or blocking hooks |

A session's record holds the chosen placement where the level is enforce, and else what its start and the reports on it observed. A resumed session that names a placement replaces it. A decision at shadow or advise never enters the record.

Shadow mode comes first on purpose. It shows whether the rules are right before they change anything.

## Where enforcement actually happens

- **A session Hive launches**: flags and environment at start. Hive sets effort in one place and removes any machine-wide setting that would override it.
- **An in-session worker**: the worker's definition file is generated from the [role](agent.md) with the routed tier. Where the coordinator names a model itself, a hook rewrites the spawn.
- **A session the person started by hand**: nothing is changed. The router reports.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| per-session and per-worker model and effort settings in each harness | one policy that sets them, with reasons |
| a harness's plan-on-a-big-model mode, advisor pairings, vendor guidance | rules that apply them where they fit, and the measurement to check |
| routing proxies that choose a model per request | routing per session by placement, which keeps the cache |
| provider-side fallback | drift detection when the answering model differs from the one asked for |

## Open questions

- How does the router learn a task's kind and size for a prompt a person typed? Hints in the prompt, the role, the files named, an optional cheap classifier. The proposal: start with role and paths only.
- Should the router ever lower the tier of a running agent? The proposal: only at rotation, and never without a rule.
