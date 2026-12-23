# Vault, secret and handle

> A **secret** is a credential value that must not reach a model or a transcript. The **vault** is where secrets are kept and from which they are brokered to tools. A **handle** is the reference that prompts, briefs and configuration carry instead of the value.

Cluster: what agents can use · Related: [Sanitizer](sanitizer.md), [MCP and connector](mcp-and-connector.md), [Account](account.md), [Interceptor](interceptor.md), [Node and landscape](node-and-landscape.md), [Knowledge base](knowledge-base.md)

## What it is

One rule governs this area: **a secret reaches a tool, never a model.** Whatever a model can read ends up in a transcript, in a prompt cache at the provider, possibly in a handoff, and possibly in a ticket comment. A database password does not belong in any of those.

So everything a person or an agent writes carries a handle: `vault:client/reports-db`. The value exists in two places only: the vault's backend, and the process that needs it for the moment it needs it.

The vault is a **broker over existing stores**. It is not a new cryptographic store.

| Backend | For |
|---|---|
| the operating system's keyring | one person on one machine |
| encrypted files (age) | secrets that travel with a private repository |
| an external secret manager, where one exists | teams |

## How a secret is delivered

From weakest to strongest:

| Mode | How | The agent can see the value? |
|---|---|---|
| **environment** | the value is put in the session's environment at start | yes, if it prints its environment |
| **helper** | the harness or tool calls a helper command when it needs the key. This is how an API key for an [account](account.md) is supplied | yes, through the helper, as any process of its session can |
| **brokered connection** | Hive opens an authenticated endpoint (a local port, a tunnel, a signed request) and gives the agent only `host:port` or a ready tool | no |

```mermaid
sequenceDiagram
    participant A as Agent
    participant T as Toolbelt
    participant V as Vault
    participant S as Target system
    A->>T: connect("vault:client/reports-db")
    T->>V: may this agent, role and project use this handle here?
    V-->>T: yes
    T->>S: open an authenticated connection
    T-->>A: localhost:54021, read-only
    Note over A,S: the agent queries through the endpoint and never held the password
    T->>V: audit event: who, which handle, when, from which node
```

Brokered connections are the goal for databases and remote shells. Environment delivery is the pragmatic start, for tools that only read a variable.

The helper proves its caller by the token of a grant in the session's environment alone. So a session that holds a grant can read each value that the grant names through the helper, as any process of that session can, the agent's own shell tool among them: a process of the same user cannot be told from another. The boundary is the grant, not the caller. A grant belongs to one session, names its handles, ends with the session, and each use is a `secret.used` event that the person sees. A use that the vault refuses is a `secret.denied` event, and so is a use by a live grant of a handle that the vault does not hold, which the daemon answers `404 not_found` as a handle that names nothing. What keeps such a value out of what Hive keeps is the [sanitizer](sanitizer.md#the-doors): no value that the vault holds reaches what Hive stores, an imported transcript or the words of an event among them, and the canary suite of the vault proves it with a value that a shell of a session prints. One window stays open, the spool, whose files their owner alone can read: where no daemon runs, and where one runs and does not take a hook in time, as a slow or a busy one, the hook shim keeps the hook there as the harness gave it. So such a value can stand in the spool until a daemon drains it, and in a hook that the daemon refuses, which the drain sets aside in the folder of the unread with no end. A later change closes it. An earlier build also kept the input of each hook that ended a turn as the harness gave it, in the folder `taken/ends` of the home. The daemon now keeps there what the end is read from and none of those words, and a file of the earlier build goes at the first tick of the daemon after the end of its session, or once it is a day old.

## How a value is stored

The vault is made by the first `hive secrets add` of the person that stands, and by nothing else. Until then the daemon answers as over a book that holds no record, and looks for the vault again at each request, making and writing nothing. Once the daemon holds a vault, it reads the id of the vault at each request, and looks for the vault again where it is gone or made again with another id, so that a vault taken away and made again is served with no new start of the daemon, and one taken away is answered as no vault. Until the vault is made, `hive secrets` and `hive secrets check` answer as over a book that holds no record; a removal, a rotation and a change of scope say that the vault holds no such handle. An add makes the vault only once its value is read and checked, and an add that the store or the daemon refuses after that takes the vault it made away again, with the key of its matcher, so that a refused add leaves no vault behind. `hive secrets add`, `rotated`, `scope` and `remove` change the vault of the node they run on. A value is typed at a prompt that does not echo it, or given on the standard input, and never as a word of the command. The prompt reads one line, and a value of several lines, as a private key, is given on the standard input, as `hive secrets rotated vault:client/deploy-key < FILE` does. The prompt stores a line only where its line end came and nothing came after it, neither in the same paste nor within the fifth of a second that follows, so a command that is typed that fast after the line refuses it as well. In every other case it stores nothing and says why: more than one line came, a paste came in pieces and not whole, the terminal ended before the line did, the prompt was stopped, or a key came that types no text, as an arrow or a key with Ctrl that takes nothing away. A tab is text. In a paste that the terminal marks every character is text, and where the terminal marks none, nothing tells a control character of the paste from a key: the line is refused, or loses what Backspace, Ctrl-U or Ctrl-W would take away. So a value that holds control characters is given on the standard input as well. Over a slow remote session a mark of a paste can be cut on its way. The prompt refuses the line where one mark of the two came whole, and where both are cut nothing tells it, and what is left of the marks would stand in the value: over such a line a value is given on the standard input too. Where more than one line came, the prompt takes away from the terminal what comes with the first: a paste up to its end, where the terminal marks a paste, and elsewhere all that comes with less than half a second between its pieces. A terminal that marks no paste and gives the next line later than that, as a slow connection may, gives the prompt no sign of it: the first line is then stored, or the paste is refused, and the lines that come later reach the shell. So the prompt is no way to give a value of several lines. A prompt that a shell starts in the background stands still until the person brings it to the front or ends it. Each first asks the daemon of the home for its handles: a daemon that does not answer, or that does not serve them, ends the command before a value is asked for. The command then writes the value into its store and the record into the book of the vault, and sends the command that records the change as an event. The daemon holds the command to the book, and refuses one that does not fit it. Where the daemon took the command, the entry that no record names any more leaves its store; where it did not, the change is taken back, so that the book keeps no change that the log does not hold. There are two exceptions, and the command says each: another command changed the same handle meanwhile, and the book keeps what that command left; or the undo could not run, as another command held the vault or the book did not read or write, and the change stands. A removal that the daemon answers `404`, as its log holds no record of the handle as stored, after a restore of an older copy of the database, stands too, and the command says that nothing records it. So does one that is answered `404` as it is sent a second time, since the first had no answer: a daemon that recorded the removal and was started again before it answered holds the handle as stored no more. In none of these cases is a value left in a store that nothing names: the entry that no record names any more leaves its store, or the command names it. The fingerprints of the value before a rotation and of a removed value stay, since a session that started before the change may still hold that value and print it.

The vault uses the store of the system that is the person's own. A file `vault.toml` in the home with the one line `system = "none"` says that the node has none, and every value then goes into the encrypted file of the vault, under the key in `key.txt` of the vault's folder. On a node that had a store before, a value that is still in that store holds this back: while the book names a guarded one, a check, an add and a rotation are refused, name each handle whose value is in that store, and say what to do. The rotation of a value that is itself in that store is refused in the same words. Take the line out and run the command where the store answers. Or, where that store is gone for good, remove each such handle with `hive secrets remove`, run `hive secrets check`, and add the values again. Each of those removals ends well and names the entry that nothing could remove there, for the case that the store still stands. Where the vault keeps no such value, and only fingerprints whose key went with that store, as those of a removed handle, an add says so, and `hive secrets check` makes another key. The vault reads a file of its own only where no one but its owner may read it, and on Windows SYSTEM and the user of the process that reads it besides, where the owner is another account, as Administrators for a file put in place from an elevated process: a `key.txt`, or a file of a value, that any other user or group may read is refused unread, with words that name the file and how to make it its owner's alone.

## Scope and audit

A handle has a scope: which [projects](project.md), [roles](agent.md) and [nodes](node-and-landscape.md) may use it. A scope that names a project covers the projects below it. A [sealed project](project.md#sealed-projects) inherits no handles and is granted its own by name. Every use is an [event](event.md). Reading a production credential can also require a person's yes, as a [needs-you item](needs-you.md) of the kind `handle`, which only the person answers. The item's answer is the decision: the use or the denial that follows names the item.

## The net under it

Handles keep the secrets Hive hands out away from models. They do nothing about a secret that arrives another way: pasted into a prompt, read from a `.env` file, printed into a log. The [sanitizer](sanitizer.md) stands at the doors for those. It asks the vault to do the matching, because only the vault knows the values. A known value found in a text is replaced by its handle.

The matcher keeps no value. When a value is stored, or `hive secrets check` reads it again, the vault takes each of its usual forms, plain, base64, URL-encoded and hexadecimal, and keeps of each a keyed fingerprint: its length, a tag of 128 bits of the whole form, and the anchor of the value, 24 bits of a keyed mix of its last twelve bytes, which every form holds. Every value has a fingerprint of each of the thirteen forms, and each tag is bound to the place of its form in the table: it is SHA-256 of a fixed text, the place and the HMAC of the form, so two forms of the same bytes have two tags. A hit is the form itself, as exactly as a comparison of bytes, and no store is asked while a text is matched. The anchor lets about one window in 2^24 for each value through to a tag where no value is: with a hundred values, fewer than a hundred HMACs for a megabyte, which a test counts. Without the key, the fingerprints of a value give its length, how many of its bytes a URL encoder escapes and how many spaces it holds, by the lengths of its forms, and none of its bytes; no two of its tags are equal, so which of its forms coincide they do not show. Across values, two tags are equal only at one place, where that form of the two values is the same bytes: the same value stored under two handles, at every place; values that differ only in the bits that a form of base64 leaves off at its ends, such as `abcdefghijkl` and `1bcdefghijkl`; and values shifted by 2 or 4 bits whose bits repeat, so that the shift leaves such a form as it was. Two values have the same anchor where their last twelve bytes differ only in the bits that the window of the anchor leaves off, the 6 highest of the first and the 4 lowest of the last, and any two by a chance of 1 in 2^24. The matcher gives back spans and handles alone: for each handle, one span for each run of its hits that overlap, a hit in base64 widened by 3 characters on each side at whatever offset in a group of three bytes it was found, which takes in the whole groups of four characters that the value covers at any offset, and a character beside the form that holds bits of the value, also where a line break of one or two characters lies between them or where it is escaped, as `%2F` in a URL. The cost is that up to 3 characters of the text on each side of an occurrence in base64, a quote or a colon among them, are hidden with it. The matcher judges one text: where the text ends inside a group of the value, as at the edge of a chunk of a stream, the characters beyond the edge are not in the span, and one of them can hold up to 4 bits of the value. So a caller that matches a stream carries over from each chunk a tail of at least the longest form of any handle and the widening, and matches the tail and the next chunk as one text, which finds a value cut by the edge whole; the stream sanitizer is built that way. It never gives a single hit or the form that hit, which can show how a value repeats, and the sanitizer passes on the spans and their handles, which is all that it gets. Since the widening is the same at every offset, a value whose bits repeat every 2 or 4 bits, such as `UUUUUUUUUUUU`, which is found at more than one offset in one occurrence, gives the span of a value whose bits do not repeat. One difference remains, where the bytes beside an occurrence continue the repeat of its value: the text then holds a form of the value a character further on, and the span reaches that far. No fingerprint can close it, since those characters are the bytes of a form of the value, and only where the groups of the text begin, which a text does not say, would tell that they are no occurrence. With the key, as a reader of the matcher's memory has it, a value comes back only from a search of the whole value: each value has one anchor, which keeps too little of its last bytes to name them, and the anchor is no sum of a part for each byte that could be solved half against half. The key is kept by the store as a value is, in an entry of the store of the values on that node that no handle can name, never in a plain file. Each key is made in an entry of its own, named by its id, and `known.json` records the id once: two commands that each make a key at once never write over the key of the other, and the one that finds the other's recorded removes its own and takes its fingerprints again under the key recorded. A command that ends between making a key and recording it, as a process that is killed does, leaves that key in its entry, which nothing uses and nothing removes; once no command of the vault runs, a person removes an entry `matcher.<key id>` or `file-key.<key id>` whose id `known.json` or `key.json` does not record with the tool of the store. Where the key is missing, the matcher fails closed: the sanitizer holds texts back, as it does whenever the matcher cannot run, until `hive secrets check` has made the fingerprints again under a new key. A key that the store of the system keeps is not missing where no store answers a command, as one that a person runs over `ssh` on a Linux desktop, with no session bus. While a guarded value of the node is in that store, or the vault keeps a fingerprint, also one of a removed handle, a check and an add that do not find the key in the encrypted file make none and change nothing, and so does a rotation. They say that no store answers, name the handles whose values the store keeps, and give both ways on: run the command where the store answers, or, where the store is gone for good, say so with `system = "none"` in `vault.toml`, remove those handles, run `hive secrets check` and add the values again. That check makes the key anew, and the fingerprints of removed handles go with the old one. It fails closed as well where the fingerprints were taken under another key than the store holds, which `known.json` tells by an id of the key, and where a guarded value has none; an add takes the fingerprints of its value before it writes the record, and is refused where it cannot. A rotation takes the fingerprints of the new value the same way and keeps those of the value before beside them until the daemon has taken the change; a removal keeps the fingerprints of its handle until then, and drops them after. A rotation taken back drops the fingerprints of the new value, and where a check took the fingerprints anew in the meantime, the matcher fails closed until the next check. A check that a rotation from another command overtakes writes nothing and says that the vault is busy, so that it is run again. The fingerprints of a handle whose removal the daemon never took stay until a check takes every fingerprint anew under a new key: they hide more than they need, never less. The matcher wipes from memory each form once it is fingerprinted, each HMAC that it takes once it is bound, and its key and its fingerprints when it is dropped. It reads a megabyte with a hundred values planted in every form in one pass, within a budget of ten milliseconds that the vault's load test measures. A value shorter than twelve bytes is not guarded, since it would match too much that is no secret, and is delivered by a brokered connection alone. Nor is a value found where it is split across lines or across the chunks of a stream that the matcher judges one at a time, escaped inside a string of JSON, or URL-encoded by an encoder that keeps `/` or `*!'()` as they are or that encodes `~`.

The daemon opens the vault for the matcher of its [sanitizer](sanitizer.md) without a question on the person's desktop: where the store would have to ask before it gives the key, no matcher is made until `hive secrets check`. A process of Hive that holds no vault, the keeper of a launched session, is handed the matcher: the key and the fingerprints, over the channel that it reads its specification from, and in no argument, no environment and no file. Whoever holds both can test a guess of a whole value, so the bytes are wiped once they are read. An HMAC of the fingerprints under the key goes with them: bytes that did not come whole give no matcher, and the process then stores nothing that it would have searched. A matcher that was handed over is a copy of that moment. A value that is stored or changed later is found by the process once the matcher is handed to it again.

That is a net. It does not make it acceptable to hand a value to a model.

## The secrets view

*Asked for in the second review: a way to view and search secrets, next to the knowledge base.*

The view lists **handles**. No surface of Hive prints a value: not the browser, not the terminal UI, not the command line. A person who needs to read one uses the backend's own tool. A file of the encrypted backend begins with a line that names the id of its key, which the vault records once, as it records the key of the matcher, and age reads the file once that line is taken off. The text that age gives is a line that names the handle and the mark of the entry that the file is made for, and the value after it. The name of such a file ends in `.bound.age`, and `tail -n +2 <file> | age -d -i <identity file> | tail -n +2` prints its value. The vault holds that line against the entry that it asks for, so a file moved or copied onto the name of another is refused, and never read as the value of a handle whose scope is wider, nor the value before a rotation as the new one. A file made before the vault wrote that line has a name that ends in the mark and `.age` alone, and `tail -n +2 <file> | age -d -i <identity file>` prints its value, without the last step, which would drop the first line of the value; the comment in a `key.txt` that an earlier build made gives this shorter command. It is read under that name until its handle is rotated, which makes a bound file. Under the name of a bound file it is refused, and beside one it is not read.

For each handle it shows:

| Column | Content |
|---|---|
| handle | the name, such as `vault:client/reports-db` |
| backend and place | which store holds the value, and on which node |
| delivery | environment, helper or brokered connection |
| scope | the projects, roles and nodes that may use it |
| needed by | the [connectors](mcp-and-connector.md) and accounts that name it |
| last use | who, when, from which node, in which run |
| caught | how often the [sanitizer](sanitizer.md) found its value where it did not belong, and at which door |
| age | when the value was stored, and when it was last marked as rotated |

Below the handles is a second list: **caught, not in the vault**. These are pattern matches the sanitizer masked whose value no handle covers, each with the door, the agent and the run. Such a value is a secret nobody manages. The view offers to store it under a handle.

It can be searched by name, and narrowed by project, node, connector and backend. Each handle opens into its place in the [knowledge graph](knowledge-base.md#relations-and-the-knowledge-graph), which answers the question that matters before a rotation: what uses this.

```text
$ hive secrets --project shop-backend
HANDLE                    BACKEND  DELIVERY  SCOPE                       LAST USE             CAUGHT
vault:client/reports-db   keyring  brokered  shop-backend · corp-laptop  developer-2 · 21:10  1
vault:client/tracker-api  age      helper    shop-backend                coordinator · 20:02  0
vault:shared/registry     keyring  env       installation                developer-1 · 19:31  0

caught, not in the vault (1)
  looks like a private key · tool result · developer-1 · export-214 · masked

$ hive secrets uses vault:client/reports-db
needed by   connector reports-db
runs on     corp-laptop, which reaches the reports database over the VPN route
used by     export-214 (developer-2, 6 queries) · export-198 (last week, 11 queries)
rotate it   and these keep working: the connector reads the handle at each use
```

## What is not in the vault

Subscription logins. They are created by the vendor's own login on each node and stay inside the harness's own storage. Hive never reads, copies or moves them. See [Account](account.md).

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| keyrings, age, external secret managers | handles and scope over them |
| helper commands in harnesses for API keys | the helper wired to the vault |
| SSH agents, database proxies, tunnels | brokered connections bound to a [connector](mcp-and-connector.md) and a [route](node-and-landscape.md) |
| `.env` files that every session can read | nothing. Those are what this page is meant to replace |

## Open questions

- How far to go, and when? An earlier design reached a full policy language, leases and rotation, and that weight helped sink it. The proposal: handles, scope lists and audit first, brokered connections for databases and SSH second, and nothing further until a real need shows up.
- Where does a secret live when the tool that needs it runs on another node? The node agent fetches it for that one use, or the secret is stored on that node. The second keeps values local and is the proposal.
- A value stored straight into a backend, without Hive, is unknown to the matcher until `hive secrets check` reads it, and so is a new value that the person puts in place of a stored one with the backend's own tool: the record stays seen, and the matcher keeps the fingerprints of the value before, until a check. Should `hive secrets` list handles whose value was never seen? The proposal: yes, marked as such.
