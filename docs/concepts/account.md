# Account

> An identity at a model provider that usage is metered or billed against: a subscription with rolling limits or an API key with a spend ceiling.

Cluster: what runs the work · Related: [Router](router.md), [Rotation](rotation.md), [Cache](cache.md), [Vault](vault.md), [Cost](cost.md)

## What it is

Three terms keep this area straight:

- An **account** is the identity that pays. A subscription account has **limits**: usage windows (for example a five-hour window and a weekly one) that the provider enforces. An API account has no window. It has a price per token and whatever ceiling the person sets as a [budget](cost.md).
- A **profile** is one account as it is signed in on one node for one harness. On disk it is usually a configuration directory. The person creates it with the harness's own login.
- A **limit** is observed, never computed. The harness reports the used share and the reset time. Hive records them.

Hive identifies an account by a short fingerprint derived from its provider and its organisation id: the first 8 bytes of a SHA-256 over both, as 16 hexadecimal digits. Every adapter derives it with the one function in hive-core. It never needs the token to tell accounts apart. An event names an account as one of the person's own list, or by its fingerprint alone where that is all that is known of it, as of one that the person has not listed. The list of accounts says which listed account has that fingerprint, once the list holds it.

A source that sees a session and not its account, as a status line does, cannot say whose limits it reads. Its reading is recorded with the session and with the profile that the session ran under, and it is read as the limits of the account of that session or of that profile. An event names a profile by a key and never by where it lies: the first 8 bytes of a SHA-256 over the node, the harness and the configuration directory as the file system of the node resolves it, as 16 hexadecimal digits. Every adapter derives it with the one function in hive-core, and so does the reader of the list of accounts for each profile that the list names, which says which account a key stands for.

## What Hive does with accounts

- **Knows which account every session runs on.** The cockpit shows it on every agent card.
- **Tracks each limit** and estimates when it will be reached at the current burn rate. See [The burn rate](#the-burn-rate).
- **Chooses the account when a session starts or rotates.** This is part of [placement](router.md). The rule is the person's **order**: the first account that still has headroom.
- **Prices a switch before it happens.** A prompt cache belongs to one organization. A session that continues under another account re-reads its whole context at the cache-write price. For a large context a [rotation](rotation.md) with a handoff or a pack is cheaper than a raw resume. Hive shows both numbers.
- **Raises a [needs-you item](needs-you.md)** when the whole order is used up and `when_all_used` is `"ask"`.

## The burn rate

Every reading of a window is kept with its source, and the latest reading stands. Two sources that read one window give two samples, and they may round a share apart, so the rate reads the samples of one source: the source of the latest reading.

- **The samples it reads** are that source's readings of the period of the latest, in the hour before the latest. A reading that names no reset time is of the period of the reading before it, and the reset in force at it is the one that the last reading before it in its period named. Two readings of the source in turn are of one period where they name one reset time, or where the reset in force at the earlier had not come at the time of the later, or where no reset is in force at the earlier at all: a source that moves or jitters the reset time before it comes starts no period.
- **A rate is of recent readings.** Where the latest reading is more than an hour old at the time of the answer, there is no rate: a source writes a reading only on a change, and a rate of readings hours old is no current rate.
- **A rate needs ten minutes.** Where the earliest of those samples is ten minutes or more before the latest, the rate is what was used between the two, per hour, rounded down and at most the whole window. A share that fell is a rate of nothing. With a shorter span there is no rate.
- **When a window runs out** is the time of the latest reading plus the share left at that rate. Hive names such a time only where it is not before the time of the answer and comes before the reset.
- **A window read whole is used up.** That is a fact and no forecast: it was used up at the first of the readings of its period that read it whole without a break up to the latest, whatever the rate and however old the reading.
- **Past the reset** in force at the latest reading there is neither a rate nor a time.

A provider says how much of a window is used, and never what one request took of it. Hive reads the share of each request from two readings of that source in turn: what the window rose by between them is split over the requests on the account between the two, by the money that each is worth at list prices, since that is what a provider meters. Where none of them has a known cost, the rise is split evenly. Two readings are of one period by the rule of the burn rate, and a share that fell within a period is no rise. The first reading of a period covers the requests from the start of its own window: the later of the reset in force at the reading before it and its own reset time less the length of the window, and never before the reading before it. A window that a harness named has no length that Hive knows, so its first reading covers the requests from the reset in force before it, and with neither it covers none. What no request took is shown as not attributed, so that the shares of a period add up to its highest share, which is its latest where no share fell within it.

## The order

The person lists their accounts in the order they should be used. Hive uses the first until it runs out, then the next, and so on down the list. When a window of an earlier account resets, new work goes back to it.

The order stands in the accounts file as `order`, which names every account of the file once. It stands above the first `[[account]]`, since a key below one is a key of that account. Without it the accounts are used in the order in which the file lists them. What `[use]` leaves out has the value shown here, and a file without it has them all. `[use.provider.<name>]` holds what differs for one provider, and is refused where no account of the file is at that provider:

<!-- sketch: not a definition -->
```toml
# the order, in the accounts file, above the accounts that it names
order = ["personal-max", "second-max", "api-work"]

[use]
strategy = "priority"          # the alternative, "most-headroom", spreads the load
new_sessions_until = "90%"     # of any window of the account
rotate_at = "96%"
between_subscriptions = "ask"  # or "auto", "never". See below
when_all_used = "wait"         # or "ask"
```

```mermaid
%%{init: {"flowchart": {"wrappingWidth": 420}}}%%
flowchart TD
    N["A session is about to start,<br/>or an agent is about to rotate"] --> O["Take the next account<br/>in the person's order"]
    O --> Q{"A profile on this node,<br/>and every window<br/>below its threshold?"}
    Q -- yes --> X{"A move from one subscription<br/>account to another<br/>of the same provider?"}
    X -- no --> U["Use it.<br/>The placement records why"]
    X -- yes --> B{"between_subscriptions"}
    B -- auto --> U
    B -- ask --> K["Needs-you item:<br/>continue there, or wait"]
    B -- never --> O
    Q -- "no, and more accounts follow" --> O
    Q -- "no, and the order is used up" --> E{"when_all_used"}
    E -- wait --> W["Hold the work<br/>until the earliest reset"]
    E -- ask --> A["Needs-you item:<br/>wait, or stop"]
```

"Runs out" needs exact rules, because moving a session has a price, and moving it at the wrong moment has a higher one.

| When | Hive | Because |
|---|---|---|
| an account passes `new_sessions_until` | starts new sessions on the next account | a new session has no cache to lose. Starting it elsewhere costs nothing |
| | leaves running sessions where they are | most workers end within minutes. Moving one costs a handoff and a cold start |
| an account passes `rotate_at` | [rotates](rotation.md) the agents still running on it to the next account, cause `account` | a handoff needs one more turn on the old account. At 100 % that turn is gone, and only a pack is possible |
| a window of an earlier account resets | sends new sessions back to it | it is first in the order |
| | leaves sessions on later accounts alone. They return at their next rotation | a reset is no reason to pay for a move |
| an account's weekly window is used up | skips it until that window resets | |
| the whole order is used up | waits for the earliest reset, or asks | an API account placed last in the order, with a [budget](cost.md), turns waiting into paying |

Under `when_all_used = "ask"` the item offers two answers. **Wait** holds the work until the reset that comes first. **Stop** ends the work that has no account, and nothing of it starts again at the reset. Either answer holds until that reset for new work that has no account either, and a session that runs goes on under both. Work that has an account goes on: that of a project that may use another one, and work that waits too once the person adds one. A stop ends no work whose own question is open or was answered with wait. Paying is no option of the item: an API account placed last in the order, with a [budget](cost.md), says it once for every time, and the words of the item name that way.

The gap between the two thresholds is the time short workers have to finish where they are. An account takes no new session past either of them, whichever is the lesser.

Where the next account is another subscription account of the same provider, the first and the third row wait for the rule under [Between subscriptions](#between-subscriptions).

What `hive accounts` shows:

```text
 #  account        5h window              week    state
 1  personal-max   96 %  resets 14:00     61 %    draining: 1 agent left, no new sessions
 2  second-max     12 %  resets 16:40     30 %    in use: 6 sessions
 3  api-work       $18 of $60 today               fallback
```

Five things bound what the order can do:

- **A profile must exist.** An account is skipped on a node where the person has not signed it in. So is one on which no session of a launch can start there: one that pays by [a key that no session gets there](#a-launch-on-an-api-account), one whose folder is not there, and one whose profile `hive setup claude` did not set up. Of two accounts whose profiles lead to one folder, as by a link, the login there counts for the first, so the second takes no session. Nothing is used up there, so nothing is asked. The log of the daemon names the account with the reason, and so does `hive accounts`, behind the table and with `--json` as the value `no_session_on`. What only a launch says is left out there: whether a key reaches its project, whether a budget holds the work on an API account, and a file of the profile that does not read. Once the accounts file lists an account, the list decides: the default profile of the harness takes a session only where an account of the list names it, and the refusal of a launch gives the lines that name it.
- **In-session workers share their parent's account.** Only a worker with a session of its own can be placed elsewhere. See [the two ways to host a worker](agent.md#two-ways-to-host-a-worker). A session the person started by hand therefore changes account as a whole, at its rotation.
- **A reading has an age.** The same account may be in use outside Hive, so headroom can fall without Hive having spent it. That is why the rules are thresholds and not arithmetic. Once the reset in force at the latest reading has passed, the window counts as fresh, with nothing used, until the next reading: the reset that the reading names, or where it names none, the one that the last reading before it in its period named.
- **A project can narrow the list**, by tag: a client's work on the client's account only. A file in a repository never names a person's accounts. It names a tag. See [Project](project.md).
- **A model class with a meter of its own** is one more window on the account. Hive has no name of its own for such a window, and keeps it by the name that the harness reports for it.

`most-headroom` ignores the order and picks the emptiest account, by its fullest window. An API account has no window and would always be the emptiest, so it comes after every subscription. A subscription that nobody has read yet counts as having headroom, and here as the emptiest. It suits someone who wants every window used evenly.

The order chooses among profiles the person signed in. It gives Hive nothing more to touch than before.

### A skip and a new order

The person changes two things of the order while Hive runs, each by a command that is theirs alone. An agent that sends one is refused. That is no wall around the file: a session that writes the accounts file itself changes the order at the next reading of the file, as every program of the person can, and no event says so.

- **A skip** leaves an account out until a time, or until the person takes it back. New sessions start on the next account, and no agent moves to the one that is left out. An item that asks about a step to it goes where nobody answered it, and the work follows the order from there, also to an API account. Sessions that run on it stay. Leaving an account with room by a skip raises no question, since nothing is used up. One that is used up is asked about whether it is skipped or not. The newest one of an account holds, and it is an event of the log.
- **A new order** holds once the daemon read its files again, which it does every two seconds. Until then the list shows the old order, and a launch goes by it. The person sees an order and gives another one, and Hive takes it only where the one that they saw still stands, so of two at once the second is refused.

The order stands in the accounts file and nowhere else, so a new one is written there. It is the one thing that Hive writes into that file: the names in the line `order` change their places, and every other byte stays. A file without that line gets it at its top. Hive writes nothing into a file that is a link, that `hive check` finds a mistake in, or that changed at the same moment, and says why. With a mistake in it the daemon goes on with the last order that it read without one, so a new one would not hold.

### Between subscriptions

One step in the order is not taken silently: leaving a subscription account because it is used up, for another subscription account of the same provider.

| `between_subscriptions` | At that step |
|---|---|
| `ask`, the default | Hive raises a [needs-you item](needs-you.md) of kind limit: continue on the next account, or wait for the reset. The answer holds until the first account's window resets. A [standing rule](needs-you.md#standing-rules) can give it in advance |
| `auto` | Hive continues on the next account without asking |
| `never` | Hive skips the other subscription accounts of that provider. The work waits for the reset, or goes to an API account further down the order |

Until an item is answered, nothing moves. New sessions keep starting on the first account while it has room, which is while it is below `rotate_at`. Where it has none, they start on the next subscription that is reached without such a step, or by one that the person agreed to, and with none of those they wait. The answer to wait holds every step away from that account until its reset, for new sessions and agents alike, also to an account of another provider: only an account that comes before that step and still has room takes a new session. A setting that the person changes afterwards is the later word on each step to another subscription: after the answer to wait, `auto` takes that step, and after a yes, `never` ends the yes. Either of the two also lets work go to an account of another provider after the answer to wait, which still keeps it from an API account until the reset. The work does not go to an API account in silence either, while the question is open or after the answer to wait. An item that nobody answered before it expired holds back that one thing, the work that would be paid for. It is no answer to wait: work that needs no word of the person goes on as if there were no item, and a step that needs one is asked about anew. The API account stays shut until the person answers, or until the reset comes that holds by then. `most-headroom` has no order, so there a start on one subscription passes by every other: once a second one of the provider is used up, new sessions wait for the person, though the first may have room.

The question is asked once per window and next account, and the answer covers every agent that has to move until that window resets. That is why the item names the window and both accounts: the one that is used up, and the one that the work would move to. Asking once for each agent was the alternative. It would let a person keep one long-lived agent where it is, at the price of a question per agent. Once per window was chosen on 2026-12-05. The answer to continue holds for exactly the two accounts that the item named. Where another subscription account comes next, as on a node on which the person has not signed in the named one, that is a question of its own. Where the work passes several used-up accounts of the provider, each of them is asked about before it goes on. Questions about one step come one after the other, and never side by side.

The setting can differ per provider. Two steps are never held by it:

- a move to an API account. That is paying, and the [budget](cost.md) governs it;
- a return to an earlier account after its window has reset, by new sessions or by an agent that rotates for another cause. No used-up account is being left. An agent that leaves its own account at `rotate_at` leaves one, so its step is held also where it leads back to an earlier account.

A budget is no yes to the other subscription. Where the [budget](cost.md) of a subscription account leaves it out of a launch and another subscription account of the provider comes next, the setting holds as it does for a limit: `ask` raises the item, which names the budget and ends with its day, `never` refuses the launch in the words of the budget, and `auto` lets it go. The answer holds for that day, also where a window of the account fills meanwhile. At `advise` a budget that leaves too little and is not reached still lets the work go on there where no other account takes it, so nobody is asked before it is reached. Nobody is asked either where the rest of the budget is held for other work, since that is free again in a while.

Using different accounts for different projects is not such a step either. A project's tags decide that, and nothing is used up.

The default is `ask` because the vendors' terms do not say plainly whether one subscription may be used after another, and they differ from each other. See [What Hive does not do](#what-hive-does-not-do).

## What Hive does not do

- It does not copy, pool, proxy or broker subscription logins. A profile is signed in by the person, on that node, with the vendor's own login flow. Hive only picks which existing profile a new session starts under.
- It does not open a login. No code names the credential file, the keychain entry or the token file of a harness but to refuse it, and a check of the build, `tools/lint/no-credential-reads`, fails where code does.
- It does not change the login under a running session.
- It does not move work from one subscription account to another of the same provider by itself, unless the person set `between_subscriptions = "auto"`.
- It does not hide which account did what. Every session's account is on record once a source has reported it.

The vendors' terms were read on 2026-12-05 for decision D11 in [the architecture](../architecture.md#13-decisions). They change, so they are read again before phase 2.

The texts read agree on two points: a login is never shared with anyone, and the vendor's own command-line tool may run on the person's own subscription. They differ on whether other products may use a subscription login at all. None says plainly whether one person may use one subscription after another once the first is used up. One vendor's terms for applications that offer its sign-in name rotating accounts to get past a usage limit as something such an application must not enable or encourage. For unattended runs both point toward API keys, in their terms or in their documentation.

Hive therefore starts only the vendor's own tool, under a profile the person signed in, and asks before it moves between subscriptions. API accounts have no usage window, so none of this applies to them. Unattended runs, and any installation handed to other people, belong on API accounts. Whether one person may hold several subscriptions, and use one after another, is between that person and the vendor. This page describes a design. It is not legal advice.

## What does not carry across accounts

- The prompt cache.
- The reasoning blocks of earlier turns, on models that tie them to the account that produced them.
- Pairings made in the harness: remote control, a browser extension, connectors signed in under the old account.
- The usage window itself.

## Sketch

The accounts file is personal: Hive reads it in the home, `~/.hive/accounts.toml`, and refuses it inside a repository. It holds each account with its id, its name, its provider, its kind and its tags, and each profile in which it is signed in, by its harness and its configuration directory. A profile is of the node of the home, or of the other node that it names. The `id` stays when the account is renamed, and Hive never writes it into the file: `hive check` gives a fresh id to write for an account without one, as for a project. A configuration directory is a folder written whole, or a folder below the person's folder written as `~/<names>`. One harness and one folder stand once for each node in the file, as the file reads them, so that a profile is of one account; where two spellings of the file resolve to one folder, the first profile stands. A profile has no key where its folder does not resolve, or lies on another share or machine than the home and the person's folder, since [a path in a file](project.md#sketch) makes Hive contact no other machine: the daemon says how many have none.

```toml
# ~/.hive/accounts.toml
[[account]]
id = "0193a5b2-7c00-7abc-8def-0123456789ad"
name = "personal-max"
provider = "anthropic"
kind = "subscription"
tags = ["personal"]

  [[account.profile]]
  harness = "claude-code"
  config_dir = "~/.claude-personal"
```

The reader of the file derives the key of each profile by the one function in hive-core, from the folder as the file system of the node resolves it, as `hive setup claude` does for the key that it writes into the status line. A reading of the status line of a session that the person started by hand names the key of its profile, so it can be read as the limits of the account whose profile has that key. Without the file such a reading reaches no account but the one that a report of its session names.

An API account names the handle of its key and never the key: a value that is no handle is refused, and the message does not repeat it. A subscription names none, since its login stays where the harness put it. `budget_per_day_usd` is the most that a day on the account may cost. A file with the order, the rules and both kinds of account:

```toml
# ~/.hive/accounts.toml
order = ["personal-max", "api-work"]

[use]
new_sessions_until = "85%"

# what differs for one provider
[use.provider.anthropic]
between_subscriptions = "never"

[[account]]
id = "0193a5b2-7c00-7abc-8def-0123456789ad"
name = "personal-max"
provider = "anthropic"
kind = "subscription"
tags = ["personal"]

  [[account.profile]]
  node = "laptop"
  harness = "claude-code"
  config_dir = "~/.claude-personal"

[[account]]
id = "0193a5b2-7c00-7abc-8def-0123456789ae"
name = "api-work"
provider = "anthropic"
kind = "api"
tags = ["work"]
key = "vault:anthropic/work"      # a handle, not a value
budget_per_day_usd = 60           # above the profile, as what stands below it is the profile's

  [[account.profile]]
  harness = "claude-code"
  config_dir = "~/.claude-work"
```

A node may hold several profiles of one harness, each in a configuration directory of its own. When the account signed in to a profile changes, the event names the harness, the account now signed in and the account that the profile held before, which says which account the profile held. It does not tell two profiles of one account apart: Hive knows one profile of an account on a node for a harness.

### A launch on an API account

Each request on an API account costs money, and no window stops it. Where no session gets the key there, or Hive could not count what one costs, the order passes the account over, as one without a profile. The refusal says why where no account is left, and else the log of the daemon does. `hive accounts` says it for what each project lacks: a key that the accounts file does not name or that the vault does not hold for a session, and a cost that Hive could not count. Whether the key reaches the project, and whether a budget holds the work, only the launch says. A launch without a budget of the account is refused, with the line to add, and so is one where the log shows that nothing was counted. Hive starts a session there where all of this stands:

- **The handle.** The account names the handle of its key in the accounts file of the home. A file of a repository names no account.
- **The word of the vault.** The [vault](vault.md) holds that handle with the delivery `environment` and a scope that covers the project. The project is one that the home keeps with its folder, named in full: a path with `~`, a `node` or a link counts for nothing here. A project is kept [in the home or in its repositories](project.md#sketch) and never in both, so work in a checkout with a `.hive/project.toml` of its own gets no key. To give it one, what that file says goes into the one of the home, and the file of the checkout goes. Once that is committed, whoever else uses the file has it no more. The lists of the project files let the handle through. The value begins as a key of the provider does, so the handle of another secret, put there by a slip, is sent to nobody.
- **The budget.** `budget_per_day_usd` stands on that account, or a budget that a command set there. One of the project or of the run holds beside it and does not take its place. The session gets what is left of it as its cap, and [cost](cost.md) says how far that can be passed.
- **The level of the router.** It is `advise` or `enforce`. A home begins in [shadow](router.md#three-levels-of-control), where no budget holds a launch, so nothing starts there under one.
- **The profile.** The account has a profile of Claude Code in the accounts file that `hive setup claude` set up. No settings file of the folder leads the requests of the session through another machine, as a proxy would: that machine would read the key.
- **The count.** Hive counts what such a session costs by the conversation that Claude Code writes in the profile, and a budget holds nothing that is not counted. So nothing starts where Hive does not read that folder, since another user may write into it or into one above it. Nothing starts either where the model answered in a session of that day on the account, a minute ago or longer, and no request of that session is counted. The account takes a launch again once one is, and else on the next day. What the harness asks the model for beside the work, as the title of a session or a compaction, stands [in no conversation](harness.md#what-the-claude-code-adapter-stands-on) and is not in the day, so what is left is less than Hive says.

```text
$ hive secrets add vault:anthropic/work --delivery environment --project 0193a5b2-7c00-7abc-8def-0123456789af
$ hive setup claude --config-dir ~/.claude-work
```

The place of the account in the order and its budget are the person's word that Hive may spend money there. They say it once, so no launch asks for it again. That word hangs on the lines of `accounts.toml`: a process of a session runs as the person and can write that file, so it could raise the budget, or name another handle that the vault lets the project use, for the next launch of the person.

The key goes into the environment of the session, and its use is in the log before that. Every process that the session starts has it there, and can use it or send it away. So can any other process of yours on that node while the session runs, a session of another project among them, since a system lets a person's processes read each other: the scope of the handle says to whom Hive gives the key, and not who can take it there. Hive masks it in what it keeps of the session, and can do no more. A limit at the provider, on a key that Hive alone uses, bounds what such a process can spend.

An API account takes only what the person launches themselves. A key that is changed in the vault reaches the next session, and a session that runs keeps the one that it started with.

## Open questions

- Headless runs of some harnesses are moving toward API keys only. Which runs may spend on an API account, and under which budget?
- Waiting or moving. When the first account resets in a few minutes, waiting keeps the cache and moving loses it. The proposal: before a rotation for cause `account`, compare the wait with the price of the move, and wait when the reset comes before the cache expires.
- The two thresholds are guesses. They should be set from a few weeks of observed limits.
- Is a launcher that only starts the vendor's unmodified command-line tool, under a configuration directory the person chose, a third-party product in the vendors' sense? None of the texts read says.
