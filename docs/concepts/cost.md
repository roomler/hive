# Cost

> What a step, session, agent or run consumed, stated as API-equivalent money and as a share of an account's limits.

Cluster: seeing and steering · Related: [Router](router.md), [Cache](cache.md), [Model, effort and tier](model-and-effort.md), [Account](account.md), [Observability](observability.md)

## What it is

Cost in Hive has two currencies, because accounts come in two kinds:

| Currency | What it is | Where it comes from |
|---|---|---|
| **API-equivalent money** | tokens of each class times a list price | computed, from the price table. Always available, and always an estimate |
| **limit share** | how much of an account's five-hour or weekly window was used | observed, from the harness. Only for subscriptions |

Money lets a run on a subscription be compared with one on an API key. Limit share is what actually stops work on a subscription. The cockpit shows both.

A **budget** is a cap the person sets. It can sit on a run, an agent, a swarm, a project, a day or an account. A soft budget raises a [needs-you item](needs-you.md). A hard budget stops new spawns, and lets a running step finish. It does not yet stop the next turn of a session: one that starts no worker goes on past it until the person stops it. That a budget was reached is an [event](event.md#kinds), `budget.reached`, with the place of the budget, its cap, its unit, the spend and the count of the requests of unknown cost beside it. Work that it refused is one more, `budget.refused`, and so is each change of a budget by the person, `budget.set`. The event of refused work names the tier that the rules gave it. So where nobody knows the routes of the project of a worker, a reached budget refuses it all the same, and the log holds the event `budget.reached` and no `budget.refused`.

A budget is set by a command, or it stands in the `[limits]` of a [project](project.md)'s file, for each run and for each day, or in the person's [accounts file](account.md), for each day on one account. The command is the person's alone: one that a process of a session sends, or a process below it, is refused, as an [answer to an item](needs-you.md#whose-an-answer-is) is. A cap of a file holds the project and every project below it, across a seal as well, since totals add up there. The budgets of the commands and of the files stand beside each other, and none replaces another. So a command that raises a cap, or takes one away, frees nothing that another cap still holds. Its answer names every other cap that holds all the work of the place, whatever is left of it at that moment, with where it stands: a command, a project's file or the accounts file. A cap that holds a part of that work alone is not named, and may still refuse that part: the one of an account for a run, or for a project the one that its file sets for each run. Where a file never read, where the files leave open which projects stand above one, or where a run above is not known, the answer says so, since it may then leave out a cap that holds all the work. The budget waits for no reading of these files. It is set while Hive has yet to ask the folder of a session for them, and where that folder does not answer, as on a drive that is away. The answer then names a run whose folder was not asked, and the caps of those files hold all the same once they are read. It does so as well where nobody can ask the folder, as one that the [vault](vault.md) hides, and where the rules that hold do not ask the router, so that no folder is asked. Of several such runs it names one, the run of the budget first and then those above it. It names a project that neither a file nor the project tree gives any longer, and the file of a checkout of the project that has not answered since the daemon started, which may set a cap as well. But a session that starts in a folder that never answers still stops the daemon from writing the log, and no command is taken until the folder answers. A cap of 0 holds all new work. Of two commands for one place the last one holds, and one that takes a budget away where none was set changes nothing. A run that has ended may be given a budget as well, since it may be resumed. A run that is taken into another one, since a session of it continues a session there, keeps the budget that a command gave it, and that budget holds the other run from then on. On an account by subscription a cap in money counts what the work costs at list prices, which nobody is billed. Where a project has several checkouts, the cap of each of their files holds, whichever of them the work runs in, and the least binds: the file of one checkout [tightens and never loosens](project.md#sketch). A refusal names the file whose cap refused. Where a project's file does not read, the last one that read holds. Where it never read, Hive launches no new work, at any level of the router, that runs in its checkout, that is of the project which it declared last or of one below that, or whose project no other file declares, until the file is mended or the checkout is removed. A checkout that has given no answer since Hive started, as on a drive that is away, stops the work that runs in it, and no work elsewhere while [another file declares the project](router.md#rules-across-the-tree) and its parent. A worker of a running session is placed there still, held to the caps that are known, those of the projects above the file among them.

The person sets one on the command line: `hive steer budget set 250usd --project media/ep-7`, or with `--run` or `--account`. The same command gives a budget that stands another cap, `hive steer budget remove` takes one away, and `hive steer budget` alone lists them with what was spent. What is left is what the router has for new work, less what it holds and what it estimates, and no answer of the daemon says that yet. So the command calls no amount left: it says what was spent, and that what running sessions still hold is not in it. Once the spend alone reaches the cap, it says that nothing is left. An amount names its currency and has at most six places after the point. Any other is refused and none is rounded, and a bare number is refused since a shell makes `50` of `$250`. Of an amount with a dollar sign and its currency a shell may eat the first digits too, which nobody can see afterwards. So the command says the cap back first, and no help shows one with a dollar sign. It says what was spent and what a budget does and does not do, and asks once more. Where somebody else changed the budget while the question waited, or where that does not read, it sends nothing. What a budget does goes by its place and by the level of the [router](router.md#three-levels-of-control), which the command reads from the list of the rules in force and from the file of rules. It says so before it asks, once the cap is set, and over the list. In shadow Hive starts nothing of its own under a budget of a run or a project, however much is left of it, until the budget is taken away or the file of rules switches the router on. The command names the file and its two lines. A budget of an account holds the sessions that the [order of the accounts](account.md#the-order) puts there, and their workers, as one of a project does. Once it is used up the next account of the order takes the sessions, and another subscription of the same provider only as `between_subscriptions` says. Where a daemon started over a file of rules that does not read, it launches nothing at all, and the command says that `hive rules` names what is wrong. Where the file stops reading later, the daemon goes by what it said before, and the command says that too. The list is made of the events `budget.set` and `budget.reached`, so it holds the caps that commands set and not those of files, and it says so. It cuts no name and no id, and a place that is gone stands there by its id, with the command that takes its cap away. Each budget is a hard one: one that only raises an item cannot be set yet, and neither can one of an agent, of a swarm, or of a day over all projects.

A budget of a run holds the runs started inside it as well, and a budget of a project the projects below it. Where a request of its place has an unknown cost, what was spent is said as "at least" so much, with the count of those requests, and an item for the person names the models and the count.

A session that Hive launches under a budget is held by its harness as well, since no budget of Hive reaches into a turn that runs. The launch gives the harness what the tightest budget has left at that moment, less what is held for other work, and the harness stops the session there, its sub-agents with it. It counts by its own estimate and stops after the request that reaches the amount, so a session may spend a little more. Where nothing is left, or nobody knows how much, nothing is launched. A session that has spent its amount runs on and does nothing more, so it is given no prompt, and that is no failure of it. The amount stays what it was at the launch: a cap that the person raises later, or a new day, gives a session that runs nothing more. So a session that was launched before midnight may spend what is left of its amount on the next day, beside the whole cap of that day. Two sessions launched one after the other are each given all that is left then. Of the first one only the price of its model is held, so the second is given nearly the same amount again. The sessions that run at one time may therefore spend more than the budget has together: at most as many times what it had left as there are of them, and a request more of each.

A new model comes before its price, and a cap that took its requests for nothing would hold nothing. So for the comparison with a cap, and for nothing else, a request of a model with no price is **estimated** by its tokens: each class of token at the price of one model, the one whose output costs the most of those that the harness starts today for the family of the model, and where nobody knows the family the dearest of the whole table. An old model of the family that stands in the table for the requests of the past counts only where no current one has a price. That holds for the requests of a coordinator as for those of its workers. The estimate is never added to the cost that is shown or recorded. A refusal that rests on one says how much of it is estimated, of how many requests, of which models and at whose price, and that a price for them takes its place, also for the requests that were counted before. Where the model that a tier starts on has no price itself, the refusal names the model at whose price it was weighed as well. A request whose tokens nobody knows cannot be estimated and stands in the count alone. The price is the one of the usual speed and of the shortest prompt. So three things are estimated too low until their own price is in the table: a model that is dearer than the dearest of its family, a request of a new model in a faster mode that costs more, and one with a long prompt where the price goes by the length. Where other requests of the same model have a price, what they cost is taken off what the tokens of all of them weigh. Where such a request may have cost more than it weighs, as in a faster mode, the others are estimated at no less than their share by number.

Work that was placed and has not spent yet **holds** the price of its model in each budget that it stands in. So of ten workers that start at the same time with money for one, the first starts at its tier, and each of the others starts at a lower tier that still fits, or is asked for again. What is held is no spend and reaches no budget. A hold ends with the first request that is counted, also one of unknown cost, with the end of the work, and with a start that did not come. The end of the turn that called a worker gives its hold back as well, where the harness has said nothing of the call by then: it may have refused it. Where the clock of the node was set back between the call and that end, the end is the older one by its time and gives nothing back. The result of the call takes the hold again, with the time that it had, and a hook of the call that comes later takes one anew. A worker that is placed in between is weighed without it. A hold counts for ten minutes by the clock of the node, so an end that nobody saw stops no other work for longer. A clock that is set back keeps it for as much longer, and a jump that leaves it ten minutes or more away, as a sleep of the machine does, ends it at once. Work that waits longer than that for a person's yes is asked for again once the yes is there. A refusal says what is held of its budget, also where the work would be refused with nothing held. The holds are on no record: a daemon that starts again holds nothing, and counts what was spent from the log. A place may still spend more than its cap, by at most what the work that runs already and the work that was placed before the cap was reached may still spend, and by what its requests of unknown cost cost more than they were weighed at.

## Where money goes: one measured day

A real run on 2026-12-04, measured from its transcripts while it was still going: one coordinator and 34 worker sessions over 12 hours 25 minutes, producing a cartoon episode. Prices are list prices for the API. The work ran on a subscription and was not billed this way.

| | Requests | Output tokens | Cache reads | Cache writes | API-equivalent |
|---|---|---|---|---|---|
| coordinator, Opus 5.5 | 664 | 0.94 M | 171 M | 2.2 M | $70 |
| 18 worker sessions, Opus 5.5 | 1,420 | 1.77 M | 264 M | 5.3 M | $115 |
| 16 worker sessions, Sonnet 5.5 | 965 | 1.59 M | 175 M | 4.1 M | $44 |
| **total** | **3,049** | **4.3 M** | **610 M** | **11.6 M** | **$229** |

The coordinator's $70 breaks down as follows:

| Part | Share |
|---|---|
| reading its own context from the cache, 664 times | 49 % |
| output, including thinking | 27 % |
| writing to the cache | 24 % |
| fresh input | under 0.1 % |

What a cockpit would have shown that day and no terminal did:

- **Every one of 3,049 requests ran at the highest effort level**, the coordinator's and the workers' alike. A machine-wide setting overrode everything else.
- **The coordinator's context peaked at 367,000 tokens** and was compacted six times. Half of its cost was re-reading that context.
- **The 34 worker sessions were 15 agents.** Nineteen were continuations: a fresh worker picking up where an earlier one stopped. One worker took ten sessions.
- **Every worker's context peaked between 169,000 and 367,000 tokens.** At that size, a worker described as short-lived is a long session.
- **One pause of 5 minutes 11 seconds cost a rewrite of 256,000 tokens.** The worker's cache had a five-minute lifetime.
- **The person typed seven prompts.** Before the six follow-ups, the whole tree sat idle for two hours in total, waiting for the next one.

None of this says the day was run badly. It says nobody could see it.

## The levers, in order

The order below follows the model vendor's own guidance. Hive's job is to make each lever measurable.

| # | Lever | Hive's part |
|---|---|---|
| 1 | **Keep the cache working** | [cache state](cache.md) everywhere; guards against cold resumes; stable prompt layers and tool sets |
| 2 | **Keep contexts small** | a lean coordinator; workers that return summaries; rotation before a context is huge; fewer tools offered; short project prompts |
| 3 | **Lower effort where it does not pay** | [tiers](model-and-effort.md) per role and task kind; effort set in one place |
| 4 | **Choose the model per task** | the [router](router.md); cheaper tiers for mechanical and bulk work, with a check behind them |
| 5 | **Do not wake models needlessly** | [loops](loop.md) that poll outside the model; schedules instead of sessions kept open; checks, lookups and routine steps done by code or a script wherever one can decide. See [Template](template.md#the-ladder-code-before-models) |

The first two are free in quality terms. The last three trade something and need measuring.

The [analyser](analyser.md) reads these measurements after every run and turns them into proposals. The [optimizer](optimizer.md) does the same for the largest fixed part of lever 2: what every session carries from its first request.

## What to measure

| Metric | Why |
|---|---|
| **cost per completed task** | the only number that settles whether a cheaper tier was cheaper |
| cache hit ratio, cold starts and what each cost | lever 1 |
| context size distribution per role | lever 2 |
| effort and tier mix | levers 3 and 4 |
| escalation rate per route | whether a cheap rule is too cheap |
| coordinator share of a run | a coordinator that costs more than its workers is doing their reading |
| generations per agent | rotations are a cost and a signal |
| idle time waiting for the person | money is not the only thing wasted |
| share of template uses that needed a model | lever 5: how much of the routine around a run is done without one |
| estimate against outcome, per workflow | whether a [plan](planner.md)'s numbers can be trusted before the first agent of the work starts |

## Prices

Hive ships a price table, dated. A vendor prices one model by more than the class of a token: by speed, by batch, by where the inference ran, and by the length of the prompt of the one request. So a row holds for a model, a token class, the conditions it is priced under (such as fast mode) and, where the price changes with the length of the prompt, the number of prompt tokens above which it holds. Another kind of row prices a use that is no token, such as a web search, per million uses. Each request records what it was billed under beside its token counts, and its cost is computed on its own: the cost of a run is the sum of the costs of its requests. A source that sees a request but not its uses says so in what it was billed under, by the member `uses_unreported`, as the telemetry of a harness does for a side request whose fee, such as that of a web search, stands on no line that it reads, and as the importer of transcripts does for a request whose count of a use the harness gave as null, a use that nobody counted. Such a request has an unknown cost, whatever the table prices and whatever uses it lists: never a known cost from uses that nobody counted. Without the member the uses are reported, as in every request written before it. A condition of a request that the table neither prices nor lists as changing no price makes the cost unknown. Of the rows that fit a request, the price is that of the row which names every condition that each other fitting row names, with a threshold at least as high. Where no fitting row is that specific, such as a row for fast mode and a row for a long prompt without a row for both, the cost is unknown. The table multiplies nothing, so a combination without a row is never guessed. A request whose event this build cannot read, written by a later version of Hive or breaking a rule of its kind, counts as a request of unknown cost: never as nothing, and never left out. It can be overridden. Cost is always computed from the table, so the same token counts priced a month apart can be compared. A harness's own cost figure is kept beside it for reference.

A session that has no requests of its own, as one started by hand that no source reports a request of, is the one exception. Its cost is the harness's own figure from the latest reading of its status that states one: an estimate by the harness's prices, labelled API-equivalent like every cost, which counts no request. It falls on the day of that reading. Once a request of the session is known, from the telemetry or an import of its transcript, the requests make its cost alone, and the figure adds nothing to them.

A request counts on the day of its time, a calendar day in the zone of the installation. The zone is an IANA name, such as `Europe/Vienna`, read from the database of zones that the build of Hive carries and from no other: neither the environment nor the zone files of the system. So the same requests fall on the same days on every node and after every rebuild, and a name is a zone, or is refused, on every node alike. The rules of the zones are those of the build: a change of a zone's rules reaches Hive with a release.

The table is the file `prices.toml`. The one that Hive ships holds the vendors' list prices with the day they were read, and names each model by every spelling that a harness writes for it. A file of the same name in the home is laid over it: for each model, token class and conditions that the person prices, the person's rows hold from their first day on, and the shipped rows before it. `neutral` names each condition that changes no price with its setting, or with a list of its settings where a harness writes one setting in more than one word: Claude Code writes the standard speed as `standard` in a transcript and as `normal` in what its telemetry writes, so the shipped table names `speed = ["standard", "normal"]`. A list names one setting at least and each setting once, or the table is refused at that line. The neutral settings of the person's table join those of the shipped one. Amounts are US dollars per million tokens, or per million uses:

```toml
# ~/.hive/prices.toml
as_of = 2026-12-01
neutral = { speed = ["standard", "normal"] }

[[model]]
names = ["example-model-2", "example-model-2-20261101"]
window = 200000

[[model.price]]
from = 2026-11-01
input = "3"
output = "15"
cache_read = "0.30"
cache_write = { "5m" = "3.75", "1h" = "6" }

# Fast mode is priced in a row of its own.
[[model.price]]
from = 2026-11-01
when = { speed = "fast" }
input = "6"
output = "30"

# A long prompt is priced above its threshold.
[[model.price]]
from = 2026-11-01
prompt_above = 100000
input = "6"
output = "22.50"

[[use]]
unit = "web_search_requests"
from = 2026-11-01
per_million = "10000"
```

## Predicted cost

In [shadow mode](router.md#shadow-mode) the router decides a tier for every session at its start and changes nothing. The predicted cost of a session is the cost of its own requests, each priced at the model that the router decided instead of the model that answered: by the same table and the same calculation as its measured cost, at the time of the request, with its own token counts by class, its cache reads and writes and what it was billed under. The decision binds at the start of a session, so the whole session would have run on that model, and its cache is taken as it was. A worker that the harness started inside the session has a decision of its own, taken at its start, and its requests are priced at the model of that decision. The requests of a worker that has no decision are priced at no model decided and counted apart, as below.

A request whose cost is unknown as it ran, or at the model decided, such as a request whose event this build cannot read or one of a model that the table does not price, is counted apart on that side and never as nothing. A saving is stated only over the requests that are priced on both sides, and the requests that it leaves out are counted beside it. A row of the report that compares no request shows no predicted cost and no saving, which is no prediction of nothing, and a row that compares some requests and leaves others out marks its saving, since its measured and predicted cost stand over other requests.

A prediction says what those requests would have cost, and not what the work would have cost. A cheaper tier may need more turns, and a failed check one more attempt. A model of another family counts the same text in other tokens, and another effort writes more or less output and thinking. None of these is in the counts of the session, so none is in the prediction, and every figure of it is shown with that said beside it.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| token counts from every harness; a cost estimate from some | one price table and one calculation for all of them |
| usage tools that total a day or a session | attribution down the tree, and budgets that act |
| a vendor's limit display per account | limits beside the runs that are using them |

## Open questions

- A "what would this have cost under other rules" replay is the router's shadow mode. How far back should it be able to replay?
- Budgets in limit share ("this run may use 10 % of the weekly window") as well as in money?
- Spend outside models. A run can rent GPUs or call paid APIs. Should a connector report that spend into the run's cost?
