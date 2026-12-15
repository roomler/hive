# Example: a content production run

One episode of an animated cartoon series, taken from an approved script to a finished film, with publication and promotion clips to follow. One person, one coordinator session and 34 worker sessions.

The numbers on this page are measured. They come from the transcripts of that day, 2026-12-04, read while the run was still going, 12 hours 25 minutes after it started. Money is API-equivalent at list prices. The work ran on a subscription and was not billed this way.

## The work

1. Render the shots on rented GPUs.
2. Review the rendered clips and list the ones to redo.
3. Assemble and finish the film.
4. Write the texts for the video page and make the thumbnail.
5. The person watches and listens.
6. Fix rounds: lines voiced again, one shot redone.
7. Publish to the video platform.
8. Cut promotion clips and publish them to three platforms.

The measured day covers stages 1 to 6. No worker session for stages 7 and 8 had started when the numbers were taken.

## The measured day

| Stage | Sessions | Model | Requests | Tool calls | Agent-minutes | Peak context | API-equivalent |
|---|---|---|---|---|---|---|---|
| render on rented GPUs | 4, one after another | Opus 5.5 | 473 | 688 | 164 | 367k | $39.47 |
| review pilot clips | 1 | Opus 5.5 | 119 | 130 | 16 | 315k | $8.42 |
| review rendered clips | 4 readers | Opus 5.5 | 215 | 390 | 85 | 347k | $19.59 |
| finish the film | 10, one worker | Sonnet 5.5 | 626 | 734 | 161 | 358k | $28.14 |
| texts for the video page | 1 | Sonnet 5.5 | 47 | 72 | 14 | 343k | $2.99 |
| thumbnail and dry run | 2, one worker | Sonnet 5.5 | 122 | 152 | 26 | 281k | $4.79 |
| second finishing pass | 3, one worker | Sonnet 5.5 | 170 | 212 | 44 | 287k | $7.90 |
| voice fixes | 6, one worker | Opus 5.5 | 393 | 454 | 142 | 286k | $32.54 |
| one shot redone | 3, one worker | Opus 5.5 | 220 | 246 | 52 | 273k | $14.75 |
| **all workers** | **34** | | **2,385** | **3,078** | **704** | | **$158.57** |
| **coordinator** | 1 | Opus 5.5 | 664 | 664 | 745 wall clock | 367k | $70.42 |
| **the run** | **35** | | **3,049** | **3,742** | | | **$228.99** |

Every one of those requests ran at the highest effort level.

## The tree as it ran

This is the picture Hive's first phase would have drawn live. Every number in it was on disk that day. None of it was on screen.

```mermaid
%%{init: {"flowchart": {"wrappingWidth": 420}}}%%
flowchart TD
    P(["person · 7 prompts"]) --> C["COORDINATOR<br/>Opus 5.5 · effort max · cache lifetime 1 h<br/>664 requests · 12 h 25 m<br/>context peak 367k · 6 compactions<br/>$70.42"]
    C --> M
    C --> A
    C --> E
    subgraph M["10:22 to 13:19 UTC · render and review"]
        direction TB
        S1["RENDER on rented GPUs<br/>4 sessions in a row<br/>Opus 5.5 · effort max<br/>473 requests · 164 min<br/>$39.47"]
        S2["REVIEW pilot clips<br/>1 session<br/>Opus 5.5 · effort max<br/>119 requests · 16 min<br/>$8.42"]
        S3["REVIEW rendered clips<br/>4 readers<br/>Opus 5.5 · effort max<br/>215 requests · 85 min<br/>$19.59"]
        S1 ~~~ S2 ~~~ S3
    end
    subgraph A["14:18 to 18:47 UTC · finish"]
        direction TB
        S4["FINISH the film<br/>one worker, g1 to g10<br/>Sonnet 5.5 · effort max<br/>626 requests · 161 min<br/>$28.14"]
        S5["TEXTS for the video page<br/>1 session<br/>Sonnet 5.5 · effort max<br/>47 requests · 14 min<br/>$2.99"]
        S6["THUMBNAIL and dry run<br/>one worker, g1 to g2<br/>Sonnet 5.5 · effort max<br/>122 requests · 26 min<br/>$4.79"]
        S7["SECOND finishing pass<br/>one worker, g1 to g3<br/>Sonnet 5.5 · effort max<br/>170 requests · 44 min<br/>$7.90"]
        S4 ~~~ S5 ~~~ S6 ~~~ S7
    end
    subgraph E["from 19:37 UTC · fixes"]
        direction TB
        S8["VOICE fixes<br/>one worker, g1 to g6<br/>Opus 5.5 · effort max<br/>393 requests · 142 min<br/>$32.54"]
        S9["ONE SHOT redone<br/>one worker, g1 to g3<br/>Opus 5.5 · effort max<br/>220 requests · 52 min<br/>$14.75"]
        S8 ~~~ S9
    end
```

## What the picture shows

- **The coordinator was the largest single line**: 31 % of the run. Half of its cost was reading its own context back from the cache, 664 times. Its context peaked at 367,000 tokens and was compacted six times.
- **A worker session lasted 16 minutes at the median**, and its context peaked at about 280,000 tokens. The worker that finished the film was replaced nine times in 2 hours 45 minutes. Each replacement was briefed by hand as "sitting 2", "sitting 3" and so on.
- **Every worker session opened with about 62,000 tokens** in its first request, before it had done anything: the base prompt, the tool definitions, the project's instructions and the brief. That block was then sent again with each of the 2,385 worker requests. It adds up to 148 million tokens, a third of everything the workers sent.
- **The effort level was the same everywhere**: maximum, for the session that drafted texts as for the one that directed the renders.
- **The workers' caches lived five minutes.** One worker paused for 5 minutes 11 seconds and then rewrote 256,000 tokens.
- **The person typed seven prompts.** Before the six follow-ups, the whole tree stood idle for two hours in total.

None of this means the day was run badly. The film got made. It means that each of these facts took a script and an afternoon to find. In Hive this list is the first pass of the [analyser](../concepts/analyser.md), and the third item is the subject of the [optimizer](../concepts/optimizer.md).

The last item has two parts. Listening to a take and watching the film are reviews that only the person can do, and they belong in the inbox. Whatever was a question about the episode itself belongs at the start, with the [planner](../concepts/planner.md), before any session is open and any cache can go cold.

## The same work in Hive

```mermaid
flowchart LR
    T(["script approved"]) --> RN["foreach shot:<br/>render on a rented GPU<br/>connector: GPU rental, with a budget"]
    RN --> RV["swarm: readers review the clips,<br/>one reducer lists the redos"]
    RV --> RD{"redos left?"}
    RD -- "yes" --> RN
    RD -- "no" --> FN["agent: assemble and finish"]
    FN --> TX["agent: texts and thumbnail"]
    TX --> G1{"gate: the person<br/>watches the film"}
    G1 -- "notes" --> FX["loop: fix round,<br/>until approved or the budget ends"]
    FX --> G1
    G1 -- "approved" --> W["wait: publication time"]
    W --> PB["agent: publish<br/>connector: video platform"]
    PB --> PR["foreach platform:<br/>cut and publish a promotion clip"]
    PR --> DN(["done: links recorded<br/>as artifacts"])
```

| Today | In Hive |
|---|---|
| the series' folder with scripts, scenes and renders | [project](../concepts/project.md) and workspace |
| a skill per stage: script, voices, scenes, sound, composition, publication | [skills](../concepts/skill.md), assigned to roles |
| the session the person talks to | coordinator |
| workers named after their stage, replaced by "sitting 2" when the context fills | [agents](../concepts/agent.md) with generations. [Rotation](../concepts/rotation.md) carries the tasks as data |
| the order of the stages, kept in the coordinator's head | a [workflow](../concepts/workflow.md) |
| what an episode needs before it starts: its number, the publication time, the platforms, a GPU to rent, a signed-in browser | the workflow's inputs and needs, checked by the [planner](../concepts/planner.md)'s preflight before the first render is paid for. No model is called for it |
| a rented GPU, paid by the hour | a [connector](../concepts/mcp-and-connector.md) with its secret behind a handle and a budget of its own |
| "listen to this take", "look at this frame" | checklist items that only the person may tick, delivered to the [inbox](../concepts/needs-you.md) |
| the video platform and the social platforms | connectors that use a browser profile the person signed in to, on one node |
| publication at a chosen hour | a `wait` step |
| one promotion clip per platform | `foreach` over platforms |
| the film, the thumbnail, the texts, the published links | artifacts |

## Where the cost would move

Unlike [the engineering example](engineering-program.md), nothing pins this work to the top tier. The levers, in the order of the [Cost](../concepts/cost.md) page:

| Lever | Here |
|---|---|
| keep the cache working | workers that wait on a render or on the person get a paced wait or a longer cache lifetime. A stage that waits long ends its session and starts fresh |
| keep contexts small | the coordinator stops holding the day's history, because the workflow holds the order of the stages. Workers return a summary and a path. Each role is offered only the tools and skills of its stage, which shrinks the 62,000-token opening block |
| lower the effort | no stage is at maximum by default. A rule raises it where a failed check shows it is needed |
| choose the model per stage | candidates for a cheaper tier: reviewing clips, drafting texts, the thumbnail. Candidates to stay high: directing the renders, judging a voice take |
| do not wake a model to wait | polling a render queue is a script. The model is called when there is something to judge |

These are candidates, and each has a check behind it. The router's shadow mode prices each rule against a measured day like this one before anything changes. Where a cheaper tier fails its check, the escalation ladder retries one tier up. What is compared is the cost per finished episode.

### What shadow mode shows of this day

The router's shadow mode, run over the measured day, gives the table below: for each rule, the sessions whose tier it gave, what they cost, what the same requests would have cost at the model of that tier, and the difference. The day is the sample run `ep-7` of the test kit, which plays it, and the rules are those of the project's router file in the sketch's terms: a rule for each stage that the levers above name, and the default for the rest. The tiers are those of the kit, `deep` Opus 5.5, `standard` Sonnet 5.5 and `fast` Haiku 5.5, at the list prices of the measured day.

The sessions of that day named no role. So each agent is labelled by its name with the role that a workflow would have started it in, and the saving stands on those labels: the second column names them.

| Rule | Agents, and the role that labels them | Tier | Sessions | Measured | Predicted | Saving |
|---|---|---|---|---|---|---|
| `clip-reviews` | pilot-review and reader-1 to reader-4, `clip-reviewer` | fast | 5 | $28.01 | $5.60 | $22.40 |
| `coordinator` | the coordinator, `coordinator` | deep | 1 | $70.42 | $70.42 | $0.00 |
| the default | finish and second-pass, `finisher`, which no rule names | standard | 13 | $36.04 | $36.04 | $0.00 |
| `renders` | render-1 to render-4 and reshoot, `renderer` | deep | 7 | $54.22 | $54.22 | $0.00 |
| `texts` | texts, `writer` | fast | 1 | $2.99 | $1.00 | $1.99 |
| `thumbnails` | thumbnail, `thumbnailer` | fast | 2 | $4.79 | $1.60 | $3.19 |
| `voice` | voice, `voice` | deep | 6 | $32.54 | $32.54 | $0.00 |
| all | | | 35 | $228.99 | $201.40 | $27.59 |

Three rules move the cost, those of the candidates for a cheaper tier, and the review of the clips is most of it: $27.59 of $228.99. Each figure is its exact sum in micro-dollars, rounded once to the cent. So a saving may be a cent off the difference of the two figures beside it, as that of the review of the clips is, and the savings of the rows add up to a cent less than the total.

A prediction prices each request of the day again at the model of the tier that the rules chose, and changes nothing else of it: its tokens, its billing and its cache stay as they were. So it says what those requests would have cost, and not what the work would have cost. A cheaper tier may need more turns, a model of another family counts tokens otherwise, and effort is not priced. `hive router report` prints this table for the sessions that Hive observed, with that caveat under it.

## Sketch

```yaml
# .hive/workflows/episode.yaml   (syntax not final)
name: episode
inputs: [episode, publish_at]
steps:
  - id: render
    foreach: { over: "{{episode.shots}}", concurrency: 4 }
    agent: { role: renderer, connector: gpu-rental }
  - id: review
    swarm: { use: clip-review, goal: "List the shots that must be redone." }
  - id: finish
    agent: { role: finisher }
  - id: watch
    gate: { ask: "Watch the film. Approve it, or leave notes.", show: [finish.film] }
  - id: publish-time
    wait: { until: "{{publish_at}}" }
  - id: publish
    agent: { role: publisher, connector: video-platform }
  - id: promote
    foreach: { over: "{{episode.platforms}}" }
    agent: { role: publisher }
```

## Open questions

- This run also spent money outside any model: GPU hours. Should a connector report such spend into the run's cost?
- Publishing is hard to undo. Is a gate before every publication the rule, or may a standing rule approve a platform after the first few episodes went well?
- The readers look at frames, and images fill a context fast. Does a `bulk` tier need its own rule for image-heavy work?
