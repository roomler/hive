# Sanitizer

> The interceptor rules that keep secret values out of what a model reads and out of what Hive stores.

Cluster: seeing and steering · Related: [Vault, secret and handle](vault.md), [Interceptor](interceptor.md), [Prompt](prompt.md), [MCP and connector](mcp-and-connector.md), [Harness](harness.md), [Template](template.md)

*Not on the original concept list. It was asked for in the second review of this design: something that makes sure no secret ever reaches a prompt.*

## What it is

The [vault](vault.md) keeps secrets away from models by construction. Prompts carry handles, and values go to tools. That holds for the secrets Hive hands out. It does not cover the ones that arrive some other way: a connection string pasted into a prompt, a `.env` file an agent reads, a token in a log, a password quoted in an old handoff.

The sanitizer covers those. It stands at every door through which text can reach a model, and at the door to Hive's own store. It is code. No model takes part, because a model that checks a text for secrets has read them.

## The doors

What the sanitizer can do differs from door to door. That difference is the exact extent of the promise.

**A session that Hive launched is held at every door. One that a person starts by hand is observed.** Hive holds no prompt and refuses no call of a session by hand, as the [interceptor](interceptor.md) says. There a typed prompt goes in, a call runs, and the model reads what it gives. The sanitizer finds a value in them afterwards: it keeps it out of everything that Hive stores, records what it found, and raises an item that names the handle to rotate. So of the table below, the typed prompt, the call about to run and the result of the harness's own tool are held, refused and rewritten in a launched session alone.

| Door | Example | What the sanitizer does |
|---|---|---|
| **text Hive puts together**: a brief, a handoff or a pack, memory, a knowledge-base hit, a message between agents, an answer from the inbox, the text of a ticket | a handoff that quotes a connection string | checks it before it is sent, and rewrites it. Nothing leaves unchecked |
| **a prompt the person types into a harness** | a pasted line from a `.env` file | holds the prompt and says why. A hook can stop a typed prompt. It cannot rewrite one |
| **a tool call about to run** | reading a key file, printing the environment | refuses the call, by rules on paths and commands. The value never leaves the disk |
| **a result from a connector's tool** | a database row that holds a token | rewrites it in the [tool gateway](interceptor.md), before the harness receives it |
| **a result from a tool that the harness runs itself**: its own, or an MCP server's that the gateway does not front | a log file with a bearer token in it | rewrites it where the harness lets a hook change a result. Elsewhere it can only notice afterwards |
| **what Hive stores and publishes**: event bodies, transcript copies, the index, ticket comments, exported telemetry | a transcript copy that holds what a tool printed | checks it before it is written |

```mermaid
%%{init: {"flowchart": {"wrappingWidth": 420}}}%%
flowchart LR
    PE(["person"]) -- "a typed prompt:<br/>held on a match" --> HA
    HI["HIVE<br/>brief · handoff · memory ·<br/>search hit · message · answer"] -- "checked and rewritten<br/>before it is sent" --> HA
    HA["HARNESS<br/>what the model reads"]
    HA -- "a tool call: refused<br/>by path and command" --> TO["files and shell<br/>on the node"]
    TO -- "a result: rewritten where<br/>the harness allows it" --> HA
    HA -- "a connector's tool" --> GW["tool gateway:<br/>results rewritten here"]
    GW --> CO["external system"]
    HA -. "events and bodies" .-> ST[("Hive's store:<br/>checked before writing")]
```

The fifth door is where the promise ends. Where a harness runs its own tool and gives the result to the model before any hook can change it, the secret has been read by the time Hive sees it. The sanitizer then does three things. It records the exposure, with the call whose result held the value. It keeps the value out of everything Hive stores. And it raises a [needs-you item](needs-you.md) that names the handle to rotate. The third door exists to keep this rare: a file that is never read exposes nothing.

Whether a hook may rewrite a tool result is a [capability](harness.md#capabilities) that an adapter declares, and the cockpit shows it for each harness.

## How a secret is recognised

| Way | Finds | Certainty |
|---|---|---|
| **a known value** | every value the vault holds, also in its usual encodings: base64, URL-encoded, hexadecimal | exact |
| **a pattern** | the forms secrets come in: provider key prefixes, private key blocks, signed tokens, connection strings with a password in them | high |
| **a path or a command** | files that hold secrets by convention (`.env`, key files, credential stores), and commands that print the environment | by rule |

**The vault does the matching.** The sanitizer hands the text to the vault's matcher on the same node, and gets back positions and handle names. It never holds a value itself. The check runs on the node where the text is, and it does not need the home daemon. The matcher keeps keyed fingerprints of the values and no value, as the [vault](vault.md#the-net-under-it) page says.

**The patterns ship with Hive**, in `crates/hive-rules/src/sanitizer/patterns/`, and need no vault: they find what they find also while the vault is closed. Only what has a fixed shape is one: the key or the token of a provider that begins with that provider's own signs, as `ghp_` and `sk-ant-` do, a block of a private key, a signed token, the token behind `Bearer`, the name and the password behind `Basic`, a secret key of AWS behind its name, and a connection string with a password in it, as an address or as a list of settings. Of a connection string the password alone is masked, so that the server and the database can still be read. A row of signs that only looks drawn by chance is no pattern: a hash and an id are such rows as well.

What stands in the place of a secret and is none passes, since a held prompt for a word of a manual teaches whoever reads it to pass over the next one: a handle, also with the sign of a sentence behind it, a variable as `$DB_PASSWORD`, a name of a program as `settings.password`, a word as `password` or `changeme`, a password that is the name of its user or has fewer than six signs, a row of one sign, and the keys of the documentation of AWS, which hold the word EXAMPLE. A letter or a digit right before what a pattern of Hive begins with says that it is a part of something longer, as in a row of base64, and it is passed over. The letter that ends the colour of a terminal, or a setting of it as `ESC [ ? 25 h`, is none of these.

What a pattern finds has to be told from ordinary text, so some writings of a secret pass:

- **a password in a list of settings** where commas or the ends of lines part the settings, where none of the two settings beside it names a server, a port, a user or a database, where a list with spaces beside its `=` has words before the name of that setting, as `const host = db;` has, and where it is the value of `SharedAccessKey`;
- **the end of a password without a mark around it** in such a list, from the first `)`, `<`, `>`, `;`, backslash, backtick or quotation mark in it, and from the first space where no `;` parts the settings. Where fewer than six signs stand before that sign, all of it passes;
- **the value of `PWD`** where it begins as a folder does, since a shell keeps its folder under that name;
- **a password that reads as a part of a program**: letters with a point or `::` between them, letters alone behind an `@` or a `:`, one that ends with a comma, one of letters and digits alone between braces, as in `Pwd={...}`, and one between quotation marks that begins and ends with a sign that joins two texts, as `+` does. Where a space stands before the `=`, so do letters alone and each password with a `(` or a `[` in it;
- **a password in an address** whose user is a handle, or that holds a `/`, a `?`, a `#` or a quotation mark, which an address writes as an escape, and in every connection string one that begins as a variable does, with `$` and a name, a `(` or a `<`;
- **a secret key of AWS** that stands in XML, behind the words `Secret Access Key` of a question or a table, or more than nine signs behind its name;
- **a token behind `Bearer`** of fewer than 20 signs or without a digit. Of one with more than 1000 signs the rest stays;
- **a name and a password behind `Basic`** where the password is a word as `password` or has fewer than six signs beside a name of fewer than 20, where their base64 holds a `-` or a `_`, and where they are not written in UTF-8, unless `Authorization` stands before the word and their base64 holds a digit. Of a pair that takes more than 400 signs in base64 the rest stays;
- **what stands behind `BEARER`** in capitals, and behind `Bearer` or `Basic` with two spaces or a tab between them;
- **a signed token** one of whose parts has more than 4096 signs, but for what is found of it behind `Bearer`;
- **a key or a token right behind a sign to a terminal** that is neither a colour nor a setting, as `ESC ( B`;
- **a private key** whose every line stands in a line of a log that is longer than the key's own. Of a key that was cut a short last line stays, one in single quotes takes what follows it on the line with it, and of one with more than 64 KiB the rest stays;
- **a secret whose text was written in base64** as a whole, as the key in the file with which one reaches a cluster.

A pattern holds from the day it ships: an event that was recorded before holds what it held.

**The paths and the commands ship with Hive as well**, in `crates/hive-rules/src/sanitizer/denied/`. A call is refused where it would show what a file of secrets holds: at the harness's own tool that reads, by the paths of its input, and at a command, where its program is known to print a file, as `cat`, `grep`, `sed`, `git show` and `Get-Content` are, and a word of it names one. One table says of each program which of its words are files. What a search looks for is none, wherever it stands, and neither is what it leaves out, as `--exclude=.env` and `-g '!*.pem'`. A command that prints the environment is refused as well, as `env` and `Get-ChildItem Env:` are, and one that prints a variable whose name reads as that of a secret, as `printenv GITHUB_TOKEN`, `echo "$DB_PASSWORD"`, `cat <<< "$DB_PASSWORD"` and `declare -p GITHUB_TOKEN` do. What says only whether one is set, or how long it is, passes: `echo ${GITHUB_TOKEN:+set}`, `echo ${#GITHUB_TOKEN}`, `[ -n "$GITHUB_TOKEN" ]` and `Test-Path env:GITHUB_TOKEN`. The words of a command are read without their quotes, so `echo '$GITHUB_TOKEN'`, which prints the name alone, is refused too. The commands of a call are read as the [rule on the answers](interceptor.md) reads them.

**PowerShell prints each value that nothing takes**, so there the place decides. A variable of a secret is refused where a statement begins with it, with a string that holds it, or with a parenthesis or a `$( )` that does, whatever member or pipe follows: `$env:GITHUB_TOKEN`, `"it is $env:GITHUB_TOKEN"`, `($env:GITHUB_TOKEN).Substring(0, 4)`. It is refused anywhere among the words of a command that prints, as `Write-Host`, `Write-Output` and `echo` do, and `[Environment]::GetEnvironmentVariable('API_KEY')` stands for the variable. It passes where another variable takes the value, where it is the condition of an `if`, a `while` or a `switch`, where an operator or a cast alone says yes or no of it, as in `$env:GITHUB_TOKEN -ne $null` and `"set: $([bool]$env:GITHUB_TOKEN)"`, and where a file or another program is given it, as in `$env:REGISTRY_TOKEN | docker login --password-stdin`. A yes or no passes no more where the line goes on to choose by it, `($env:GITHUB_TOKEN -ne $null) ? $env:GITHUB_TOKEN : 'none'`, nor where it can be asked of a list, of which an operator gives back what it finds: `($passwords -ne $null)` is refused, and `($null -ne $password)` passes. A string is a value there and no command, but behind `&` or `.`: `{ 'set' }` runs nothing. A command is not looked for in every place: not where a variable takes what a string behind `.` runs, `$a = . 'cat' .env`, not behind `return` without a `&`, `return Get-Content .env`, not in a table, `@{ a = & 'cat' .env }`, and not where another command names the program, `$(which cat) .env`. What goes round that is not seen, as an operator before the variable, `'a' + $env:GITHUB_TOKEN` and `"{0}" -f $env:GITHUB_TOKEN`, a cast or a method, `[string]$env:GITHUB_TOKEN` and `[Console]::WriteLine($env:GITHUB_TOKEN)`, a list or a table in which it is not the first, `@{ a = $env:GITHUB_TOKEN }`, a list before an operator with which a statement begins, `$passwords -ne ''`, a word that gives a value back, `return $env:GITHUB_TOKEN` and `throw "a $env:GITHUB_TOKEN"`, a parenthesis among the words of `Write-Host` where a variable takes the statement, or a variable with another name that took the value.

Some of what is refused there shows nothing: how long the value is, `$env:GITHUB_TOKEN.Length`, a choice by it, `$env:GITHUB_TOKEN ? 'set' : 'unset'`, what goes in a pipe to a program without a word that says so, `$env:NPM_TOKEN | gh secret set NPM_TOKEN`, and a variable in a line of its own behind a line that ends in an operator. `Test-Path env:NAME` says whether one is set.

What works with a secret and does not show it passes: `source .env`, `docker run --env-file .env`, a copy, a removal, `sed -i`, a search that says only whether, where or how often something stands in the file, as `grep -q`, `grep -l` and `grep -c`, `git diff --stat` and `git show --name-only`, and a command whose output goes into a file, as `tr -d '\r' < .env > .env.unix` and `sort -o .env .env`. A variable can go in a pipe to a program that is not known to print what it reads: `echo "$REGISTRY_TOKEN" | docker login --password-stdin`. In PowerShell a file can be changed and loaded with `Get-Content`, where the pipe ends in a file or in the environment: `(Get-Content .env) -replace 'a', 'b' | Set-Content .env`, and `Get-Content .env | ForEach-Object { ... [Environment]::SetEnvironmentVariable($name, $value) }`. So do two kinds of files by their names. One says what belongs into a `.env`: `.env.example`, and every other name that begins with `.env.` and ends in `.example`, `.sample`, `.template`, `.dist`, `.defaults`, `.schema` or `.d.ts`. The other holds certificates: `ca.pem`, `cert.pem`, `chain.pem`, `fullchain.pem`, and a `.pem` with `public` in its name or `.pub` before its end. Every other `.pem` and `.key` is refused, since its name does not say whether a key is in it.

The line `export $(grep -v '^#' .env | xargs)` is refused, although it only loads the file: the command within it prints the file, and no list can tell what becomes of that. `set -a; source .env; set +a` does the same and passes. So it is with every other pipe that begins with such a command, also where it ends in a file: `cat .env | sort > .env.sorted`. The words `env` and `set` in a choice of a shell, as in `case "$1" in env|set)`, are taken for commands as well, and the call is refused.

**Some forms no list of words sees.** A script, an alias, a path in a variable, a loop that reads a file line by line and a program that opens the file by its own code are not seen through. Neither are a sign for any file, as in `cat .e*`, a name that comes through a pipe, as in `find . -name .env | xargs cat`, a search through a whole folder in which such a file lies, and a command that runs in a container or on another machine. Nor are a name that another command gives, as in `cat $(find . -name .env)` and `Get-Content (Join-Path . .env)`, a command that a program runs which is not known to run one, as in `find . -name .env -exec cat {} \;`, `watch cat .env` and `busybox cat .env`, and a program that shows a file and is not in the table: `dd`, `iconv`, `openssl`, `Format-Hex`. A variable of a secret is not seen in the text of a here-document, `cat <<EOF`, nor where a loop reads it from a pipe, where a shell of its own or a condition reads the pipe, as `echo "$DB_PASSWORD" | bash -c cat`, where the command line of Windows prints it, as `cmd /c "echo %DB_PASSWORD%"`, or a program by its own code, as `node -p process.env.DB_PASSWORD`. A block of PowerShell that loads a file into the environment is not asked whether it gives a line back as well. The table holds the usual programs, and no list holds all. What such a call gives is searched as every result is. A file that a prompt names with an `@` is put into the prompt by the harness, with no call and no result, so nothing of it is seen before the model reads it.

**No rule searches a text itself.** The rules on a prompt, a call and a result are built, in `crates/hive-rules/src/sanitizer/rules/`, and the daemon takes them into its list with a change of its own. They have a few milliseconds, and an answer that takes longer holds up every other session, so a text is searched as it comes, before they are asked, and what goes on in the place of a result is written then too. What a call shows is judged before the ask as well. A text in which nothing is found passes at any length. Where something was found in the input of a hook, the text of its prompt, its call or its result is searched by itself, which reads 1 MB of it at the most and 1 MB of its layers of escapes. What is longer, what is made to take longer, and what was not searched in time counts as a text in which a value may stand: a prompt is held, a call is refused, and in a result words stand in the place of each string that was not read, the longest first. Of a result that is longer than 1 MB after that, each list ends there, so that what goes on is written before the ask and is short enough for the time of one, and the model is told so beside it. Of a result that nobody searched the name of a member stays where it is a word of letters, of 32 at the most, since a harness asks for it by that name. Where the rules give no answer in time, whoever asked them has what was made before the ask: a prompt in which something was found is held then too, and a result goes on as it was written over. An input of more than 8 MB is not handed to the daemon by the hook program, so no rule is asked and the harness goes on. The shape of a result stays, since a harness can give the result that came on in the place of one of another shape.

A command of more than 16 KiB is not read, and neither is so long an input of a tool that reads, so nobody knows what such a call shows. The person is asked about it, after every other rule, so that what a rule forbids stays refused and is not put to them as a question. Where nobody can be asked it is refused.

**One function masks every text**, whatever the door: `mask` in `crates/hive-rules/src/sanitizer/mask.rs`. It is built, and each door takes it into use with a change of its own. It asks what finds values, the matcher and the patterns, and holds no value.

A value inside a string of JSON, of a program or of an address stands there with escapes, and its bytes are not the bytes of the value. So a text is read as it is, then with its escapes taken out, and again while what comes out still holds one: JSON inside a string of JSON, the `%20` that an address and an id of a harness write for a space, an address inside an address, the `'\''` and `'"'"'` with which a shell writes a quotation mark, and each inside the other. A clean text is not taken apart in any other way, and passes with the very bytes that came.

A value is not found where it was encoded twice, as in base64 of its base64. A value too short to match safely is not guarded by value. A four-digit PIN would match half the numbers in a log. The vault says so when such a secret is stored, and delivers it by brokered connection only.

## What happens on a match

| Matched | Where the text can be rewritten | Where it cannot |
|---|---|---|
| a known value | it is **replaced by its handle**. The model reads `vault:client/reports-db`, which is what the text should have carried from the start | the prompt is held, or the call is refused |
| a pattern | it is **masked**: `[masked: looks like private-key]` | the prompt is held, or the call is refused |

**A handle never reads as that of another secret.** Where a sign that a handle can hold stands right beside the value, a letter, a digit, `-`, `_`, `/` or `:`, the handle stands in square brackets: `<value>-old` becomes `[vault:acme/reports-db]-old`, and `https://host/<value>/hook` becomes `https://host/[vault:acme/reports-db]/hook`. A sign that is written with an escape, as `%2D`, counts too, and so does a backslash or a percent sign behind the value that can begin one, as in `<value>\src`. A line end and a tab count as an end. No name of a secret holds a bracket, and one right beside the value counts as such a sign: `<value>[0]` becomes `[vault:acme/reports-db][0]`. Everywhere else the handle stands by itself, as in `--key=vault:acme/reports-db`. What stood beside the value can begin like a handle itself, and `vault:acme/x<value>` becomes `vault:acme/x[vault:acme/reports-db]`. So whoever reads handles out of a text takes one only where it stands in brackets, or by itself between signs that no handle holds, with no `]` right before it and no `[` right behind it. That goes by the text as it stands: a shell that takes the quotation marks out of `"<value>"-old` puts the two together again.

What takes the place of a value holds no character that JSON escapes, so a JSON text stays one: a value is replaced inside its string, the name of a member too, a number that holds one becomes a string, and every byte beside it stays as it came. Where the text of a handle would itself hold a value, `[masked]` stands there. What was written is searched again, so masking a text twice is masking it once. A text in which a value stays found is held. So is one that is not read to its end: one with escapes of escapes in more than 16 layers, and one whose layers, each different one counted once, hold more than 32 times its bytes together, or more than 2 MB where it is shorter than 64 KB. What is searched once more beside a value that was found counts among them. Source with escapes of two kinds is read to its end six strings of JSON deep. A few signs in a harmless text, as a chain of 17 escapes, can have the whole of it held. That errs to the safe side, and the door says to the person what it held. The time grows with the text: 8 MB of source three strings of JSON deep take about half a second. A text that is made to take long, with values, the beginnings of tokens or settings of a password by the thousand between chains of escapes, takes up to about two seconds for each MB of it, and is held where that is not enough. The bound holds for each search of the text. A text without a value is searched once and nearly every other twice, but one in which what was written makes a value anew is searched up to nine times. So a door that somebody waits at takes no text that is longer than its bound.

Everything that was found gives way to its last byte. Where a known value stands inside what a pattern found, it is replaced by its handle, and the rest of what the pattern found is masked under the name of the pattern. Two names of members of one object that hold the same value become the same name, of which a reader of JSON may keep one. A value in base64 takes up to three characters beside it where they can belong to it, a line end among them: two such values on lines that follow one another can become one place.

An [event](event.md) is never held, since a run without it is told wrong. A name in it, such as a folder, the type of a worker or the tool of a call, takes the handle of what it holds, inside a path as well: `/srv/[vault:acme/reports-db]/src`. Where its field reads no handle, the name takes it in the form of a name, `vault_acme_reports_db`, and where it reads neither, the word `masked`. A name that spells a handle itself never takes the form of a name, which could make the handle of another secret of it. A list that wants an order is put in the order of its reader again, whichever field of an item a value stood in. Where it wants no name twice, the form of a name is given a number, and never the handle, which would name another secret then. The event then still reads as one of its kind. An id, a hash, a time, a number, a handle and a word of a closed list stay: their fields take no word from outside. Where a value is found in one of them all the same, as in the handle of another secret, the event is written with it, and a warning names the field and the secret, which is then to be rotated. The second of two models of a fallback stays and is told as well where neither could be searched to its end, since the reader wants two that differ.

A line that a harness gives, the input of a hook or a line of a transcript, is masked before anything reads it. One that is held is not passed on as it came, and is not dropped without a word: it is read string by string, the shortest first, so that an id or a folder is read however long the message beside it is. The string that is held gives way to words that say why, and that name the handles which were found in it: `[withheld: too many layers of escapes to search it for secrets, and it holds vault:acme/reports-db]`. Where a value stays in the line all the same, the words stand for the whole of it. The words are alike for each string that they stand for, so nothing is told apart by them, nor by a string in which a pattern masked a part: no folder, session or call is known by words of this kind, and two folders that one pattern finds never become one. Whoever knows something by a string reads such a one as empty, which no id and no folder is, and says that it could not be read. Two fields of Claude Code are read otherwise. An empty type of a worker is that of the harness's own agent, so a worker whose type was withheld at its end is shown as running until its session ends. A line of a transcript without a time that reads has the time at which it was read.

Every match is an [event](event.md): the door, the action, the handle or the name of the pattern, the agent and the run. A pattern is named with the project that added it, or none for one of the installation's own, the ones that ship with Hive among them, since a project's patterns are in force together with its ancestors' and a pattern's name is unique only within the project that adds it. At the door of a tool call or of a result, it names the call by the harness's id and the tool. It never holds the value.

A match is a value that a handle or a pattern found. A call that a rule on paths or commands refuses is no match: it is an event of the kind `rule.decided`, which names the call by the harness's id and the tool. A call that is refused, for a match or by such a rule, ends as refused, which is the fact, and the event of what refused it says why. The card of the agent in the [execution graph](run.md#the-execution-graph) shows the count.

A masked value that is not in the vault is a secret nobody manages. It appears in the [secrets view](vault.md#the-secrets-view) as "caught, not in the vault", with an offer to store it.

A held prompt is not lost. The person is told which part matched, by position and not by value, and sends it again with a handle in its place.

## Rules

- **Code only.** Never a model, at any door. A project adds patterns and paths as data. It does not add a script here, because every prompt and every tool call passes these doors and each has to be answered in milliseconds. See the ladder in [Template](template.md#the-ladder-code-before-models).
- **A limit, not a default.** Down the [project tree](project.md#the-project-tree) the sanitizer can only be tightened. A project adds patterns. It cannot remove one, and it cannot switch the sanitizer off.
- **Unchecked means unsent**, for everything Hive puts together. If the matcher cannot run, Hive sends nothing.
- **What Hive stores is checked by the daemon, on the way in.** The input of a hook and a line of an imported transcript are masked before an adapter reads them, so that no event holds a value, whole or cut, and every event passes the check again as it is appended, those that Hive composes among them. That second check goes by the values that the vault guards at that moment, so a value that came into it while the input waited is found as well. What an adapter had cut before is the limit: a name may then hold a part of such a value. A string that could not be searched to its end reads as an empty one, so what is known by it is left out and not taken for something else, and the log of the daemon says how many there were, why, and which secrets were found in them. The rules of the [interceptor](interceptor.md) read the input as it came, also where nothing of it could be read for the log, and a run is filed under the project of its real folder, both in memory. The files that hold a worker are read by the real folder as well, which the daemon keeps in memory from the hooks since its start; where it does not know it, [the router](router.md) says what becomes of the call.
- **While the matcher cannot be asked, what Hive stores is an event without its bodies.** That is so where a vault stands and the system does not give the key without a question, as on macOS after an update, where the store of the system does not answer, and where a file of the vault is missing or cannot be read. A folder that lost the id of its vault counts as a vault for as long as anything is left in it that a vault writes after its id, and not as a home without one. A body is then withheld, and its event says so. The event itself stays, since a run without its events is told wrong. The names in it are checked against the values that the daemon knew last. Where it knew none, as after a start, they are checked by the patterns alone. The daemon says in its log that the sanitizer closed, why, and what is checked meanwhile, and says it when the sanitizer opens again. `hive doctor` says it as well. The daemon asks a store that said no again after some seconds, and one that does not answer after a change of the vault, and takes an answer that comes late. An event `secret.passed` in the log says that from there on texts passed which the values of the vault were not asked for. Until the sanitizer opens, a name that holds a newer value stands in the log. What an agent reads of a call that starts a worker goes by the rule above and not by this one: the words name the files, the models and the types of the call, so they are left out until the vault can be asked, and the agent reads that they are. What was decided of the call stays as it is.
- **A session that Hive launched sends nothing unchecked.** While the vault cannot be read, each of its prompts is held and every call of a tool is refused, whatever stands in it, since nobody can say that no value of the vault does. A result has come already: it goes on, masked by the values that were known last and by the patterns. A vault that changed while a text was searched counts as one that cannot be read, for that text.
- **A hook says what it does when it cannot ask.** In a session that Hive launched nothing goes on because nobody answered: a call is refused, and a result gives way to words that say why. A prompt is held where a daemon took the connection and gave no answer. Where none takes it, the prompt goes on and stands in the spool, and where the spool cannot keep it, it is held as well. In a session that the person started by hand all of them go on. What passed is recorded as unchecked, by the event `secret.passed`. The hook program does its part of this with a change of its own. What is found later in it is such an event too, and names the event that holds it. That it was searched, and how many secrets were found, is the event `secret.searched`.
- **False alarms can be corrected.** A masked text that was no secret, such as a hash or a test fixture, can be allowed by the person, by exact value or by path. The allowance is a line in a file, and the event `secret.allowed`, which names the person and the pattern and holds neither the text nor a hash of it. A handle is never allowed.
- **It is the net, and the vault is the floor.** The sanitizer does not make it acceptable to hand a value to a model. A secret that Hive knows should never be somewhere a pattern has to find it.

## What it does not do

- It does not read the traffic between a harness and its provider. That would take the [model gateway](interceptor.md), which stays off by default.
- It does not judge meaning. "The password is the name of my dog" passes.
- It does not find a part of a value: one that a line break, a harness that shortens a result, or two messages cut in two. Of a private key alone the first lines are found where the last are missing, and never the last without the first.
- It does not find a value in a form that it does not know: compressed, encrypted or hashed, in UTF-16, in base32, or in base64 that has line breaks in it, is made of base64, or is made of a text that writes the value with an escape, as a signed token is of JSON with a quotation mark in a string.
- It does not find a value whose signs are written in a way that it does not read: in an address that writes a space as `+` and another sign otherwise than usual, as `~` as `%7E`, or that leaves a percent sign of the value as it is before two digits; with a quotation mark that is doubled, as SQL and CSV write one, or written as an entity of HTML, as `&#39;`; with an escape that JSON does not have, as `\e`, `\033` or `\u{7}`; with escapes in one part of it and a bare backslash in another, or right before it, as in `C:\token\"`. Nor does it find one with escapes of two kinds that have to be taken out in one order in one part of it and in the other order in another, which no program writes.
- It does not see what a person types into an [open terminal](../later.md#remote-control) on a node.
- It does not clean a transcript the harness has already written. Hive's copy is checked. The harness's own file belongs to the harness.
- It does not check what the person reads of a [conversation](session.md#the-conversation-read-live). Each value of the vault stands there as its handle. A secret that no handle covers is shown, as the harness shows it.
- It does not read images. A screenshot can show a key, and a text matcher will not find it.

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| secret scanners for repositories, and their rule sets | the same rules at the doors of a prompt, before the text is read and not after it is committed |
| a harness's permission rules, which can deny a path or a command | the deny rules for secret files, written once and compiled for each harness |
| redaction in logging and telemetry pipelines | one matcher for prompts, results, storage and export |
| the vault's knowledge of its own values | known values replaced by their handles, exactly |

## Sketch

```toml
# ~/.hive/sanitizer.toml   (syntax not final)
[known_values]
encodings  = ["plain", "base64", "url", "hex"]
min_length = 12

[patterns]
use = ["builtin"]                      # the rule set that ships with Hive

[[patterns.add]]
name  = "internal-api-token"
match = 'itk_[A-Za-z0-9]{32}'

[deny]
read    = ["**/.env", "**/.env.*", "**/*.pem", "**/id_ed25519", "**/credentials.json"]
execute = ["env", "printenv"]

[doors]
typed_prompt = { on_match = "hold",    when_unreachable = "pass-and-record" }
sent_prompt  = { on_match = "rewrite", when_unreachable = "hold" }
tool_result  = { on_match = "rewrite-or-report" }
```

## Open questions

- Should a prompt that nobody typed be held where no daemon takes the connection of its hook? The input of the hook does not say who typed it, so it passes as one of the person does.
- Checks for random-looking strings find unknown secrets, and they also flag hashes, ids and test data. Patterns with a known form are on, and there is no such check. Should a project be able to switch one on?
- Should the same matcher guard the way out for names that are sensitive without being secrets, such as a client's hostnames, before text goes into a public repository or a ticket? It is the same mechanism with another list. The proposal: yes, later, as a second list with doors of its own.
- A secret that was exposed has to be rotated. Should Hive do that through the vault's backend, or only say so? The proposal: only say so.
