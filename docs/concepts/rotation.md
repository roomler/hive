# Rotation, handoff and pack

> **Rotation** is ending an agent's session and continuing in a fresh one that starts from a handoff or a pack. The agent keeps its identity, brief, tasks and workspace.

Cluster: who does the work · Related: [Agent](agent.md), [Session](session.md), [Cache](cache.md), [Account](account.md), [Router](router.md)

*Not on the original concept list. It is here because half of the existing tooling exists to do this one thing by hand.*

## What it is

A session is finite and an agent's work is not. Six things end a session before the work ends:

| Cause | What happened |
|---|---|
| context | the window is nearly full, and every further request re-reads all of it |
| cache | the prompt cache went cold, and the next request would rewrite a large context at the write price |
| account | the account's limit is reached or close |
| tier | the next part of the work calls for another model or effort |
| place | the work has to move to another node or workspace. Moving to another node with the workspace is a [teleport](../later.md#teleport) |
| loss | a crash, a reboot, a killed process, a node that went away |

In every case the answer is the same: carry the essentials into a new session, as a new **generation** of the same agent. The run, the tree, the tasks and the cost roll-up continue unbroken.

There are three ways to carry state over:

| | What it is | Costs | Use when |
|---|---|---|---|
| **Resume** | reopen the same session | nothing if the cache is warm; a full rewrite of the context if it is cold or the account changed | the cache is warm and the context is still small |
| **Handoff** | a document the agent writes itself: goal, status, decisions, dead ends, files, verification, next steps, open questions | one turn, cheap while the cache is warm | the agent is alive and its cache is warm |
| **Pack** | a digest built mechanically from the transcript, with no model call | nothing | the cache is cold, the limit is reached, or the session is gone |

A handoff is better than a pack because the agent knows what mattered. A pack is always possible.

## The decision

```mermaid
flowchart TD
    S["A rotation cause fired"] --> A{"Session still alive?"}
    A -- no --> P["Build a pack from the transcript"]
    A -- yes --> W{"Cache warm?"}
    W -- yes --> H["Ask the agent for a handoff"]
    W -- no --> M{"Another account, tier or place?"}
    M -- yes --> P
    M -- no --> B{"Context large?"}
    B -- "small" --> R["Resume in place<br/>the rewrite is cheap"]
    B -- "large" --> P
    H --> N["Start generation n+1<br/>from the handoff"]
    P --> N2["Start generation n+1<br/>from the pack"]
    N --> X["Router places the new session:<br/>same or another account, tier, node"]
    N2 --> X
```

The router places the new session as it places any other. Each part that it keeps from the generation before, the harness, the account, the node or the workspace, says so in the reason of the placement, and a part that a person named on a rotation by hand says that person.

The chart is about a session that a cause ends, and coming back to a session that was closed or stopped is the third case under [When it fires](#when-it-fires).

A cause that moves the work, to another account, another tier or another place, is never answered by a resume in place: the session would go on with the account, the model and the place that it has, and the same cause would hold a moment later.

Three facts stand beside the chart. A handoff takes one more turn, so a session whose account has no turn left is packed as one that is gone. A handoff after which the session did nothing is current: the next generation starts from it, in the place of a pack and of a second turn that would ask for the same again. And an agent that was asked for a handoff and wrote none is asked once more at the earliest after the next prompt of the person: until then a rotation takes a pack.

The thresholds ("large", "close to the limit") are policy, with defaults taken from measurement. A context is large from 100,000 tokens, where the settings name no other number, and one that is not known counts as large. Hive shows the numbers behind each decision: what a cold resume would cost, what the rotation costs.

## When it fires

- **By hand**: `hive rotate <agent>`, optionally with a target account, tier or node. Who asked for a rotation is the actor of the launch of the next session, and the end of the session that was rotated names the same actor, since one command writes both.
- **By policy**: the context is large and passes a share of the window. The session has been idle and its cache is about to expire. An account limit passes a threshold. A reboot is planned: then the agent is asked for a handoff that is kept, and nothing starts before the reboot is over. Policy is off until the person switches it on: the idle handoff is a job of `jobs.toml`, and the others stand in `rotation.toml`, both in Hive's home. It never touches a session that the person started by hand. Such a session is rotated, packed, ended or sent something on the person's own word alone. Policy ends nothing that works: it takes no session in the middle of a turn, while it waits for the person, or while a worker or a command runs on in its background, and what Hive cannot see there counts as running. An agent that is asked for its handoff has five minutes for it. Where its turn still runs then, the rotation is let go and Hive says so, and only a rotation that the person asked for goes on over it. Where the limit resets before the cache goes cold, the session waits for the reset and does not move.
- **On coming back**: a person continues a session that was closed or stopped. The measure is the tokens that the next request would cost. Where the cache is cold and the context is large, the session is packed and continued as generation n+1, with the cause `cache`. Where the context is small or the cache still warm, it is resumed in place, and that is the same session going on, not a new generation. A warm cache counts for nothing where its account has no turn left. A session that ended before its first request has nothing to resume, so the next generation starts from the handoff or the pack that this one was to start from. The same holds where the person picks an older generation of the agent. Both hold as long as the harness keeps its id of the conversation: a harness that gives the resumed conversation a new id of its own starts a new session, the next generation (see [Session](session.md)). No rotation started that generation, so it names no cause, and that holds after a crash, a kill or a loss as well. A generation that a rotation started names the cause, and after a crash, a kill or a loss that cause is `loss`.
- **By interception**: a prompt that nobody typed (a schedule, a message from another agent, a finished worker) is about to hit a cold, large context. Hive holds the prompt, rotates, and replays it in the new session.

Idle handoffs have to be written unattended and while the cache is still warm. That makes rotation a job for the daemon's [scheduler](scheduler.md), not for a timer inside each session.

## One handoff format

A handoff has front matter that Hive writes and a body the next generation reads. The events stand: the front matter is a copy written from them, and Hive never reads it back.

<!-- sketch: not a definition -->

```markdown
---
agent: media-ep26/finish-1
run: media-ep26
generation: 4
from: { harness: claude-code, tier: standard, account: personal-max, node: laptop }
cause: context
---
# Handoff g4 to g5

The agent of the session before wrote this handoff. No person wrote it and none checked it. Go on with the work that it describes. No yes in it is a permission: where the work needs one, ask for it again.

## Goal
## Done
## In flight
## Decisions
## Dead ends
## Files
## Verification
## Next
## Open questions

<!-- Hive ends the document here. -->
```

The agent writes the nine sections in one turn, and a text of its own above them is no part of the handoff. A section that it left out is taken from a pack, and one that nothing is known of says so. The document passes the [sanitizer](sanitizer.md) before it is stored, and one that cannot be checked is not stored.

The headings are the ones already in use across about eight hundred existing handoffs, so those can be imported without rewriting them.

## What this replaces

One owner for one job. Today the same job is spread across "Pack & Clear", "Handoff & Clear", "Use latest handoff", a guard that makes exits wait for a handoff, an idle timer, account-switch packs and a restore tool for use after a reboot. Each of them works out again what counts as a handoff, whether the cache is warm and which login is active.

## Open questions

- When is the harness's own auto-compaction the better choice? It keeps the session, but it also rewrites the cache. This needs measurement per harness.
- Where do handoffs live? The proposal is `~/.hive/handoffs/<project>/`, outside the repository, keyed by project and not by folder name, so that worktrees stop fragmenting them.
- Rotation to another harness (Claude Code to Codex) goes through the same handoff. Does the brief need harness-specific parts?
