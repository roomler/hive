# Skill

> A packaged procedure an agent loads when a task calls for it.

Cluster: what agents can use · Related: [Prompt](prompt.md), [Tool](tool.md), [Agent](agent.md), [Knowledge base](knowledge-base.md)

## What it is

A skill is a folder with a `SKILL.md` and whatever it needs beside it: scripts, boilerplate, reference files. The front matter carries a name and a one-line description. Only that line is in the session's context at first. The body is read when the agent decides the task matches. This is what keeps a hundred installed skills from costing a hundred pages on every request.

The format is an open standard that the harnesses Hive targets already read. Hive does not invent another one.

Skills hold **how** to do something:

| Kind | Examples |
|---|---|
| process | interview the person about a plan before starting it; write a brief for a worker; review a change |
| domain | run the daily import; build an episode's narration; publish a video with its texts and thumbnail |
| tool use | drive a particular CLI safely; fill a particular web form |

A [prompt](prompt.md) says who the agent is and what the rules are. A skill says how one kind of task is done. A [tool](tool.md) is the action itself.

## What Hive does with skills

```mermaid
flowchart LR
    S["skill folders<br/>global · per project"] --> R["registry:<br/>name, version, where it is"]
    R --> A["assignment:<br/>role and project to skills"]
    A --> D["distribution:<br/>put them where each harness<br/>on each node looks"]
    D --> U["use: an agent loads one"]
    U --> E[("event: skill loaded,<br/>by which agent, at what cost")]
    E --> C["cockpit: skills on the agent card;<br/>report: used, unused, expensive"]
```

- **Registry.** Which skills exist, in which version, and where. Today that knowledge is a directory listing on one machine.
- **Assignment.** A role or a project names the skills its agents get. A reviewer does not need the video skills in its list.
- **Distribution.** A worker on another node needs the same skill at the same version. Hive puts the files where that node's harness looks for them.
- **Use.** Loading a skill is an [event](event.md): it names the skill as the harness names it, in the turn in which it was loaded, and the call that loaded it. The card of an agent in the [execution graph](run.md) lists the skills it loaded.
- **Report.** Which skills are never loaded and only cost their description line. Which ones are large and loaded often.

## Portability

Skills written for one machine tend to hard-code its paths and its tools. A skill that Hive distributes takes its paths from the [workspace](project.md) and from variables, and names [connectors](mcp-and-connector.md) for the systems it touches. A skill that cannot be made portable stays local and is marked as bound to its node.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| the skill format and each harness's loader | nothing in the format |
| skill folders per user and per project | a registry across nodes and harnesses |
| a harness deciding when a skill applies | the record of when it did |
| skills that carry their own model and effort setting in some harnesses | the [router](router.md) as the one place such settings come from |

## Open questions

- Should a skill be able to request a [tier](model-and-effort.md)? A skill for mechanical work would say `fast`. The proposal: a skill may hint, and the router decides.
- Versioning. Is a git commit of the skills folder enough, or do skills need their own version numbers so that a run can say which one it used?
