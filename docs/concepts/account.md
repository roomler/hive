# Account

> An identity at a model provider that usage is metered or billed against: a subscription with rolling limits or an API key with a spend ceiling.

Cluster: what runs the work · Related: [Router](router.md), [Rotation](rotation.md), [Cache](cache.md), [Vault](vault.md), [Cost](cost.md)

## What it is

Three terms keep this area straight:

- An **account** is the identity that pays. A subscription account has **limits**: usage windows (for example a five-hour window and a weekly one) that the provider enforces. An API account has no window. It has a price per token and whatever ceiling the person sets as a [budget](cost.md).
- A **profile** is one account as it is signed in on one node for one harness. On disk it is usually a configuration directory. The person creates it with the harness's own login.
- A **limit** is observed, never computed. The harness reports the used share and the reset time. Hive records them.

Hive identifies an account by a short fingerprint derived from its provider and its organisation id: the first 8 bytes of a SHA-256 over both, as 16 hexadecimal digits. Every adapter derives it with the one function in hive-core. It never needs the token to tell accounts apart. An event names an account as one of the person's own list, or by its fingerprint alone where that is all that is known of it, as of one that the person has not listed. The list of accounts says which listed account has that fingerprint, once the list holds it.

## What Hive does with accounts

- **Knows which account every session runs on.** The cockpit shows it on every agent card.
- **Tracks each limit** and estimates when it will be reached at the current burn rate.
- **Chooses the account when a session starts or rotates.** This is part of [placement](router.md). The rule is the person's **order**: the first account that still has headroom.
- **Prices a switch before it happens.** A prompt cache belongs to one organization. A session that continues under another account re-reads its whole context at the cache-write price. For a large context a [rotation](rotation.md) with a handoff or a pack is cheaper than a raw resume. Hive shows both numbers.
- **Raises a [needs-you item](needs-you.md)** when the whole order is used up and no rule says whether to wait or to pay.

## The order

The person lists their accounts in the order they should be used. Hive uses the first until it runs out, then the next, and so on down the list. When a window of an earlier account resets, new work goes back to it.

```toml
# ~/.hive/accounts.toml   (syntax not final)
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
    E -- ask --> A["Needs-you item:<br/>wait, pay or stop"]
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

The gap between the two thresholds is the time short workers have to finish where they are.

Where the next account is another subscription account of the same provider, the first and the third row wait for the rule under [Between subscriptions](#between-subscriptions).

What `hive accounts` shows:

```text
 #  account        5h window              week    state
 1  personal-max   96 %  resets 14:00     61 %    draining: 1 agent left, no new sessions
 2  second-max     12 %  resets 16:40     30 %    in use: 6 sessions
 3  api-work       $18 of $60 today               fallback
```

Five things bound what the order can do:

- **A profile must exist.** An account is skipped on a node where the person has not signed it in.
- **In-session workers share their parent's account.** Only a worker with a session of its own can be placed elsewhere. See [the two ways to host a worker](agent.md#two-ways-to-host-a-worker). A session the person started by hand therefore changes account as a whole, at its rotation.
- **A reading has an age.** The same account may be in use outside Hive, so headroom can fall without Hive having spent it. That is why the rules are thresholds and not arithmetic. Once a reading's reset time has passed, the window counts as fresh until the next reading.
- **A project can narrow the list**, by tag: a client's work on the client's account only. A file in a repository never names a person's accounts. It names a tag. See [Project](project.md).
- **A model class with a meter of its own** is one more window on the account. Hive has no name of its own for such a window, and keeps it by the name that the harness reports for it.

`most-headroom` ignores the order and picks the emptiest account. It suits someone who wants every window used evenly.

The order chooses among profiles the person signed in. It gives Hive nothing more to touch than before.

### Between subscriptions

One step in the order is not taken silently: leaving a subscription account because it is used up, for another subscription account of the same provider.

| `between_subscriptions` | At that step |
|---|---|
| `ask`, the default | Hive raises a [needs-you item](needs-you.md) of kind limit: continue on the next account, or wait for the reset. The answer holds until the first account's window resets. A [standing rule](needs-you.md#standing-rules) can give it in advance |
| `auto` | Hive continues on the next account without asking |
| `never` | Hive skips the other subscription accounts of that provider. The work waits for the reset, or goes to an API account further down the order |

Until an item is answered, nothing moves. New sessions keep starting on the first account while it has room, and wait when it has none.

The question is asked once per window, and the answer covers every agent that has to move until that window resets. That is why the item names the window and both accounts: the one that is used up, and the one that the work would move to. Asking once for each agent was the alternative. It would let a person keep one long-lived agent where it is, at the price of a question per agent. Once per window was chosen on 2026-12-05.

The setting can differ per provider. Two steps are never held by it:

- a move to an API account. That is paying, and the [budget](cost.md) governs it;
- a return to an earlier account after its window has reset, by new sessions or by an agent that rotates for another cause. No used-up account is being left.

Using different accounts for different projects is not such a step either. A project's tags decide that, and nothing is used up.

The default is `ask` because the vendors' terms do not say plainly whether one subscription may be used after another, and they differ from each other. See [What Hive does not do](#what-hive-does-not-do).

## What Hive does not do

- It does not copy, pool, proxy or broker subscription logins. A profile is signed in by the person, on that node, with the vendor's own login flow. Hive only picks which existing profile a new session starts under.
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

```toml
# ~/.hive/accounts.toml   (syntax not final)
[[account]]
name = "personal-max"
provider = "anthropic"
kind = "subscription"
tags = ["personal"]

  [[account.profile]]
  node = "laptop"
  harness = "claude-code"
  config_dir = "~/.claude-personal"

[[account]]
name = "api-work"
provider = "anthropic"
kind = "api"
tags = ["work"]
key = "vault:anthropic/work"      # a handle, not a value
budget_per_day_usd = 60
```

A node may hold several profiles of one harness, each in a configuration directory of its own. When the account signed in to a profile changes, the event names the harness, the account now signed in and the account that the profile held before, which says which account the profile held. It does not tell two profiles of one account apart: Hive knows one profile of an account on a node for a harness.

## Open questions

- Headless runs of some harnesses are moving toward API keys only. Which runs may spend on an API account, and under which budget?
- Waiting or moving. When the first account resets in a few minutes, waiting keeps the cache and moving loses it. The proposal: before a rotation for cause `account`, compare the wait with the price of the move, and wait when the reset comes before the cache expires.
- The two thresholds are guesses. They should be set from a few weeks of observed limits.
- Is a launcher that only starts the vendor's unmodified command-line tool, under a configuration directory the person chose, a third-party product in the vendors' sense? None of the texts read says.
