# Cockpit

> The overview of runs, the inbox, limits and cost, in the terminal and in the browser.

Cluster: seeing and steering · Related: [Run](run.md), [Needs you](needs-you.md), [Cost](cost.md), [Cache](cache.md), [Account](account.md), [Observability](observability.md), [Project](project.md), [Node and landscape](node-and-landscape.md), [Knowledge base](knowledge-base.md), [Template](template.md)

## What it is

The cockpit is the first screen. It answers four questions, in this order:

1. **Where am I needed?** The [inbox](needs-you.md).
2. **What is running, and how is it going?** The runs, as trees.
3. **How much room is left?** Limits per account and budgets.
4. **Where did the money and the time go?** Cost by run, project, tier and role.

It is a view. All of it is computed from [events](event.md). Nothing in it is a second source of truth.

## One model, three renderings

| Surface | For | Built with |
|---|---|---|
| terminal UI (`hive tui`) | a pane beside the editor's terminal | a terminal UI library |
| web UI | the full picture, the interactive graph, history | a single-page app served by the daemon |
| CLI (`hive status`, `hive inbox`, `hive tree`, `hive cost`) | scripts, quick looks, other agents | plain text and JSON |

All three read the same API. A run can also publish its tree as Mermaid text into its ticket, which makes a fourth, static rendering.

Every figure of the execution graph is the API's at the time of its answer. While a run is live, the graph asks for its tree again at each whole minute of the daemon's time and on the marks of the live stream, and it moves no figure by a clock of its own.

## The terminal layout

```text
 HIVE  laptop · 3 nodes online · projects: all                Fri 4 Dec  22:14
+- NEEDS YOU (4) ------------------------------------------------------------+
| 1  reviewer   shop/export-214    keep the retry?    3 blocked  cold in 9m  |
| 2  finish-1   media/ep-7         listen to take 4              cold in 31m |
| 3  ep-7       media/ep-7         budget $229 of $250: raise it?            |
| 4  planner    media/ep-8         plan: 1 question              not started |
+- RUNS (4 active) ----------------------------------------------------------+
| > export-214   shop-backend   3h12m   $18.40   [#####---] 4/6    needs you |
|    plan          code                     <1s    matched · green     $0.00 |
|    coordinator   deep      A  laptop  g2  3h12m  warm 38m  ctx 41%   $6.10 |
|    |- developer-1  standard  A  w1      g1  47m    done              $3.20 |
|    |- developer-2  standard  B  w2      g3  2h31m  running           $4.75 |
|    |- researcher   fast      A  in-session  6m     done              $0.35 |
|    `- reviewer     deep      C  codex   g1  1h04m  WAITING 12m       $4.00 |
|   ep-7          media          12h25m  $229     [#######-] 7/8   running   |
|   nightly-import  books        00h04m  $0.60    [########] done            |
+- LIMITS -----------------------------+- TODAY -----------------------------+
| A  5h [####----] 46%   wk [######--] | $251   deep 61%  standard 30%       |
| B  5h [########] 96%   wk [#######-] |        fast 6%   bulk 3%            |
| C  5h [#-------] 12%   wk [##------] | cache hit 97%   cold starts 4  $11  |
+--------------------------------------+-------------------------------------+
 j k  l h  enter  g G  ctrl+u ctrl+d  i inbox  p projects  ? keys  x  q quit
```

Every row of a run's tree carries its **duration**, next to its cost: the run from its trigger, an agent from its first session, and the plan, a script or a gate for as long as it took. Cost adds up along the tree. Time does not, because workers run side by side. See [Run](run.md#durations).

NEEDS YOU holds the items of the inbox where the daemon serves it, in the order of the inbox, each with the number that the inbox gave it: those that wait, those that a standing rule answered and the person may still overturn, marked `by a rule`, and those put aside, marked `aside`. A session that waits and that no open item names stands after them with no number, marked `not here`, as it is answered in its own terminal. `i` opens the list whole, with the words of the marked item under its row: the question, its options, the answer in force, where the item stands, and the command that attaches to its terminal where that alone answers it. The words are an agent's, so each line of them stands behind a `|` that only Hive writes, and a row that goes on with the line above it behind a `:`, with every blank as it was written: the blanks at which a row breaks lead the next one, so two commands that differ in a blank or in the end of a line never look the same. A character that a terminal does not show, that moves it, or that terminals draw in different widths, stands as its escape, as `\u{200b}`. The number of an option, `recommended` and `answered` stand before it, and so does the line that says where a text was cut: no words can pass for what Hive says. Where words are missing, or not all of a text is shown, since the API gives its first 2048 bytes and a row takes 40 lines of it, the row says so before the words, and where the whole is read, so nobody allows a command that they were not shown to its end. Where the window does not hold all the words of the marked item, its last row says so. An item of a kind that this build does not know, as a newer daemon may give it, is one row that says so, and an item in a state, or with a way back, that it does not know says that. Where the inbox could not be read, the title says so, and the list never reads as empty. Where the daemon does not serve the inbox, the rows are the sessions that wait, newest first.

A run reads where it stands: `running`, `needs you`, or its outcome. A run that Hive opened around a session started by hand reads `quiet since 14:02, closes 15:02` in the dim ink once every session of it has ended, after the live runs that run, and `closed 15:02` once it closed, an hour after that end ([Run](run.md#adopted-runs)). Its duration stands at the last end of its sessions. RUNS counts the quiet runs apart from the active ones, as `RUNS (2 active, 1 quiet)`, so a run that is done and waits to close never counts as one that works.

A card reads where its agent stands. An agent that has not ended and whose session has ended reads `no session`, in the dim ink: it waits for its next session, or for its end. The word `other` stands only for a state that a later revision of the API adds. A card says nothing of a cache where its session has no clock of one: no request of that session wrote a cache, which does not say that none was read.

A figure that runs to now, a duration, a wait or a countdown, runs by the daemon's time: the time of the answer that gave it and the time since that answer came. The head shows the minute of that time, and the terminal UI draws the page again at each whole minute of it, so the head never stands a minute behind the figures. Where the live stream of events broke, the terminal UI loads again at the first frame of the connection that follows, so that the time of its page is anchored anew: a sleep of the node stops the waits of the terminal UI and breaks the stream. A sleep that leaves the stream alive, as over loopback to the daemon on the same node, shows as a tick of the minute that the wall clock ran ahead of the wait for it by more than a few seconds, and the terminal UI loads again as after a break. A wall clock that is set back moves every wait of the terminal UI away by the length of the step. The terminal UI keeps the latest time that it read, and a time earlier than that by more than a minute, read at a key, an event or a wake alike, is a clock set back: every wait comes at once, one far away by design too, once and never again before its time, and the terminal UI loads again. It waits a minute at most, so that its head stands for a minute at most. Where no clock is set back, a wait far away by design comes at its time.

A figure is never cut for a name. The figures of the first screen are the time and the nodes online in the head; how long an item of NEEDS YOU has waited and when its cache goes cold; the state of a run or a card with its wait, its duration and its cost, the generation, the cache and the share of the context window of a card, and the agents' time and the tasks of a run; the share of each window in LIMITS, when it runs out and when it reset; and the total, the shares and the cache in TODAY. They take their room first, and at 80 columns every one of them stands but in two cases. The agents' time and the tasks of a run, its tail, stand after its own figures on its own row, and where they do not fit there, they give way on that row alone, the tasks first: the tail never pushes a figure out of every row. And the cost of a run shares its column with the costs of the cards, so a large cost of a run, as `$123.45 +12 unpriced`, may still push the generation of the cards off their rows at 80 columns, as the figures give way below. Where the installation names a zone that the terminal UI does not know, the head says so before the projects, with the words `times in UTC`, which always stand whole. The projects chosen keep their least columns in the head where the figures and the words of the note leave them, cut with the mark, and the names before them give way: first the name of the node, which is left out with its comma where it would get fewer than four columns, and then the name of the zone, which is cut from its middle and, where it would get fewer than four columns, is left out, so that the note reads `no zone: times in UTC`. A name, of a node, a zone, an account, a model, a project, an agent or a run, takes what is left and is cut with the mark `~`, and keeps every letter it has room for: the path of a project or a zone from its middle, so that its last name stands, as `client-projects~/payments-service`; the name of a node, an agent, a run, an account or a model with letters of its start and of its end around the mark, the end given at least half the room and its last word, or the run of digits that it ends in, kept whole where that fits, so that two names that differ only at their end read apart, as `re~nts` and `re~nds` of `reviewer-payments` and `reviewer-refunds`, or `ag~-1999` of `agent-1999`; and the branches of a deep tree from their left, so that the name of the card stands. No rule for one name tells every pair of names apart, so the names of one column on one page are cut together: the cards of the tree, folded or not, the runs of RUNS, the tiers and the accounts of the cards, the accounts of LIMITS, and the agents of NEEDS YOU, those that the panel leaves out among them. NEEDS YOU gives its columns the room that every item it holds leaves, shown or not, so a cut there stays as the panel scrolls. In RUNS the room of a column follows the rows that the folds leave open, so a cut may change as the reader folds or opens a row, but never into one that reads as another name of its column. A cut reads as another name of its column where that name starts with the letters before the mark and ends with those after it. Where the cut above reads as another name, the mark moves to the place within the room nearest it that reads apart from every other name of the column, and of two places as near, to the one with more of the start: so `reader`, `researcher` and `reviewer` read `rea~r`, `res~r` and `rev~r` at the least width of the tree, where each alone would read `re~er`. Only where no place within the room reads apart does a name read as another, as few others as it can, and the details of a card name it whole. The cuts of a column are kept with the page for its names and the widths of their cells, and a page made from new answers keeps those of the page before: they are made again only where a name or a width changes, at a new size, at a fold, or where a figure widens its column. A key, and a tick of the minute or a live frame that moves no width, cost no new cuts, so that a frame of a page of a thousand cards whose names share long starts and ends is drawn within the 250 ms between two live frames. In NEEDS YOU and RUNS a name that would get fewer than four columns is left out, but for the name of a run or a card, which keeps eight: a card gives two of them to its indent and cuts its name to the rest. A card whose branch is cut keeps the mark of its branch first, whatever the room, so that a worker never reads as a card at the root of its run: where its name does not fit beside the mark, the branch is cut whole and the name is cut beside it. The node, the harness, the number and the requests of a card stand only where room is left after the names. An account's windows that do not fit beside its name go on the lines under it. Where the figures alone do not fit, they give way, the least needed first: in a card the generation, the cost and the duration, then the share of the context, the cache and, last, the state with its wait; in the row of a run, on that row alone, its tasks and then its agents' time; in NEEDS YOU the number of the item, then its cache, and its wait last.

The terminal UI holds live state and today: the runs that are live, and the runs that ended today in the zone of the installation, which it asks the list of runs for as those that ended since the start of that day, the newest 50 by their trigger. A run that started before the day and ended in it is among them. Where more than 50 ended today, the page is cut, and the last row of RUNS says that more runs ended today than are shown here. Where no run is live and none ended today, the panel says so. These are the words of the web UI. History belongs in the browser.

Nothing is left out unsaid. The terminal UI reads the first page of each list, and where a list has more, the panel says so: the count of NEEDS YOU, of the live runs and of the nodes online gains a `+`, LIMITS and the picker of projects say that more are not read. Where the rows of a panel do not hold all that was read, the last row says how many are left out: `+n more` in NEEDS YOU, in RUNS, in LIMITS and in the details of a card. LIMITS shows an account whose window warns or alarms before one whose windows do neither, so the first is never left out while the second is shown. TODAY folds the tiers that its rows do not hold into one `+n tiers` with the share that they hold, so that the shares on the screen add up to the whole. The key line names the first key of every command of the first screen, and where it does not fit, the words give way and the keys stand, those of the keys that move first and that of `q` last. `?` lists every key that the cockpit binds. Every command has a key that the terminal sends as one byte, so that it reaches the cockpit through a multiplexer and a remote shell alike.

The mark of the terminal UI belongs to an item and not to a row. While the page changes, the mark stays on its item, on the first screen and in the inbox. Where the item leaves, nothing is marked until the person moves the mark, which goes on from the place where the item stood, so no key acts on an item that the person did not mark.

What became of an action has a place of its own above the key line, under the words that name the action: that it waits to be sent, that it is on its way, then what the daemon said to it. An action waits behind no load. A refusal stands there whole at 80 columns, and only an answer of more than six lines is cut, with the mark `~`. An action that got no answer is said to be unknown wherever the daemon may have read it, also where the daemon says that it failed, and "not sent" is said only where nothing of it went out, or where the daemon only answered that it starts, which the words then say, with how far it is. The words stand until the next key that comes after they were on the screen, whatever loads in the meantime. Where more than one action has something to say, what the person has to see to stands first, the frame says how many more there are, those that have no answer yet among them, and each key brings up the next, so no answer takes the words of another from the screen. While a question is open they wait behind it. A person who quits while an action has no answer is told so: the terminal UI leaves once the daemon took it, and the same key once more leaves at once. Then the command says on the terminal which actions had no answer, and what the person had to see to and no key had taken away. A window too small for the page says that a question or such words wait. In a console that it opened for itself it keeps those words until the person presses Enter.

A pasted text is no key. The terminal UI asks the terminal to mark a paste as one, and takes it as text where a field takes text and nowhere else. The console of Windows, and a terminal that does not know the mark, give a paste as keys all the same: there its letters may move the mark or open a question. A question takes no key but the two that leave it, `esc` and `ctrl+c`, until three quarters of a second have passed without a key since the whole of the question was on the screen, by the time at which each key was read. Where a line of it finds no room, as in a small window, it takes no other key until the window is large enough, and each new size begins that time again. It is counted on the clock of the system, so a clock that is set forward while a question is open ends it early. So the letters of a paste or of a typed word that follow the one that opened it do not answer it. Letters that come slower than that are not told from keys that are meant.

The terminal UI acts on the session of the marked row: `s` stops it, and `z` pauses it, which interrupts its turn and leaves it to its next prompt. Neither key sends anything by itself. Each opens a question that names the action, the agent, its run with the path of its project, the session and, where the installation has more than one, the node, and `enter` confirms it. Every other key closes the question and does nothing else, so a key held down or a word typed into the wrong window sends nothing. Where no row is marked, or the marked row has no live session, the key says so. A command is named by its action, the agent, the run, the last eight characters of the session's id and that node.

A panic of any thread ends the terminal UI: it gives the terminal back as it found it, writes the message and ends with the code of a failure, so that no thread draws or reads a key after it.

## The tabs of the web UI

The browser has room for more than the first screen. It has five tabs, and the same [project filter](#narrowing-to-projects) holds across all of them.

| Tab | Shows | Described in |
|---|---|---|
| **Cockpit** | the panels below | this page |
| **Execution graph** | one run as a tree of cards, each card opening into what the agent was given and what it used | [Run](run.md#the-execution-graph) |
| **Landscape** | nodes, the routes between them, the connectors that run on them, and which sessions are where | [Node and landscape](node-and-landscape.md#the-landscape-view) |
| **Knowledge** | a search over the knowledge base, the relations of a hit drawn as a graph, and the secrets view | [Knowledge base](knowledge-base.md#relations-and-the-knowledge-graph), [Vault](vault.md#the-secrets-view) |
| **Templates** | the templates in force, where each stands on a run's path, and how often each needed a model | [Template](template.md) |

In the web UI, Needs you lists the items of the inbox where the daemon serves it, in the order of the inbox, each with the number that the inbox gave it, its words, and where it stands. A session that waits and that no open item names stands after them with no number, as it is answered in its own terminal. The words are an agent's, so each text stands in a box of its own with its white space as it was written, and the number of an option, the mark of the recommended one and the answer in force stand outside every box: no words can pass for what Hive says. Each line of a text has a mark in a gutter beside it, which the text does not reach, and a row that goes on with the line above it has none, so a long command never looks like two. The marks are no part of the text: a copy of it holds none. A character that no browser shows stands as its escape, as `\u{200b}`. For a reader of the screen Hive names each box by what its text is, and says where a new line begins. A part of a text that is out of sight in its box is said under it, at every width of the window, and so is the text that the API cut. Where words of an item are missing or were cut by the API, the row says so in full before the way to answer, and where the whole is read, so nobody allows a command that they were not shown to its end. An option whose words are missing keeps its number. Where the inbox could not be read, the panel says so and never reads as empty.

In the web UI, each item of Needs you has the buttons Answer and Put aside, and each opens the item in a dialog over the page. The dialog stands outside the list, so it stays as it is where the row of its item moves, changes or leaves. The item is read as it opens, so the person decides on what stands now, and the answer names the answer in force that was shown, so one that was written since is refused and never overwritten unread. Where the item is withdrawn, expires or is answered while it is open, the dialog says so and takes no answer, and so it does for a state that the page does not know. A read that fails is tried again and closes nothing. Each option stands with its words, what follows it and a button of its own, which says its number alone. No answer is taken until each line of the item rested in sight for a moment: what only flew past, as where one key scrolls to the end, does not count. The foot of the dialog names what is left and how it comes into sight, and keeps its height as its words change, so it covers no line and bares none by itself. A new size of the window begins the reading again. The refusal of a permission need not wait. A permission of which any part is missing or was cut offers its refusal alone, and its yes is given in the session itself. Where the words of the refusal are missing, it is the last option, as on the command line. A question of another kind that was cut is answered with the cut said first. A permission takes no words of the person's own, which grant nothing. For another item they stand in a field, with their lines, until they were sent and taken, and a number alone is not sent, since it reads as an option: where the person chooses an option instead, the page says that they were not sent, and they still stand there. Put aside offers the times, counted from the daemon's time at the press, and the item stays open at the end of the list until then. What became of either is said as that of a stop is. An answer that was taken makes room for what becomes of the next one, and a refusal stands until the person puts it away. An item that only its own terminal answers says so, with the command that attaches to it.

In the web UI, each session of Needs you, and each agent of Runs with a live session, has the buttons Stop and Pause beside the last eight characters of its id. A pause interrupts the turn and leaves the session to its next prompt, and a stop cannot be undone. Each asks once more before it is sent, in a question over the page that names the agent, the run, the same end of the id and the node, or says that it is the only one. Each name stands behind its label on a line of its own, so that no name given by an agent reads as words of Hive. Until the page knows whether there is more than one node, the question says that it asks, and its answer waits. Where the page does not learn the node, the question says so and can be answered. The focus goes to the words of the question, on which no key does anything. It takes no press in its first half second, as every control that sends a command, and nothing that changes beside it moves its answer. It stands outside the lists, so it stays as it is where the row of its session moves, changes or leaves, until the person answers it or closes it. Where the session ended meanwhile, or the daemon no longer knows it, the question says so and takes no answer. A look at the session that fails changes nothing.

What became of the command stands beside the buttons and, once the row is gone, at the foot of the panel, until the person puts it away or asks another command of that session. It says that the command is recorded and that the daemon now acts on it, the sentence of its refusal, or, where the daemon may have taken it and gave no answer within half a minute, that this is not known. A stop reads as done only once the daemon says that the session ended, and the words of a pause go once the session runs again. The page follows a stop for ten minutes. Where the session has not ended by then, or the daemon gave no answer about it, it says so and that the person should look at it. Where the daemon then fails to stop or to interrupt the session, its log says so.

The address of a run in the execution graph is `/ui/graph/<run>`, and of a run with a card open `/ui/graph/<run>/<card>`, so a run and its open card are kept as a bookmark, and Back closes a card that was opened. Without a run the tab lists the live runs and those that ended, to pick from, and so it does where the address names something that is no id of a run, which it says and does not repeat. The open card of an agent links to the conversation of its last session, or, for an in-session worker, to the worker's own, and each row of its sessions to that of the session, where the daemon serves conversations.

The conversation of a session is a view of the web UI with an address of its own and no tab: `/ui/transcript/<session>`, and `/ui/transcript/<session>/<agent>` for an in-session worker of it. A reload and a link open it again, and the way back leads to the place that it was opened from. The Cockpit links to it beside each session that waits for the person and each agent with a live session. The view and the links are there where `GET /v1/installation` names `transcripts` under `serves`. It opens at the end and follows it: new lines come by themselves while the end is in sight, a person who scrolled up stays where they are and is told how many came below, and older lines are loaded as they near the first that is held. Hive says of each item who said it and when, and draws each text of the conversation as text alone in a box of its own, with a hidden character, an escape of a terminal and a mark of direction written as its escape. What a tool was given stands as its fields, each name beside what it says and a command as its lines, with the field `description` first. A long call or result of a tool shows its first lines and how long it is, and opens. What is not shown is said, with the reason: a text that was cut, a record that the harness keeps for itself, a line that Hive cannot read, a file that was cut or replaced, and a conversation that is not there to read. The foot of the view says which tool runs now and since when, from the log of events and never as a line of the conversation. For an in-session worker it goes by the calls and the end of the worker, which may work on while the turn of its host is done.

**Two conversations can be watched side by side** in the windows of one browser, with the Cockpit beside them. A browser opens six connections to the daemon in all its tabs together, and a conversation in sight holds two: the stream of its lines and the stream of the events. A third one in sight takes the last two, and then no page of any of them loads. So a conversation whose tab or window is hidden gives both back at once, holds none, and goes on after its last line when it is shown: any number may stand in hidden tabs. A page of lines that has not come after ten seconds is given up, and the view says that the browser may have no connection left, and how many conversations it has in sight. Where the daemon refuses the stream of the lines for what it asks, the lines that are held stay, and the foot of the view says the reason.

A run in the execution graph is read with no scrolling sideways. A zoom lays the tree out again at the width of the graph divided by the zoom, so zooming out puts more cards in a row and zooming in fewer, and a narrow screen is offered no zoom above the whole. The zoom is set by its buttons, or by Ctrl and the wheel on the graph, never by a key. A live update, a fold or a zoom keeps the card under the eye where it stood on the screen. The cards form a tree for a reader: the arrow keys move along it and fold, Home and End go to its ends, Enter opens a card and Escape closes it. The card of an agent of more than one generation shows a strip of its generations, one segment for each as wide as its share of the time, the latest twelve of them, and says the same in words, `g10 of 10, 9 rotations`. Find marks the cards whose words hold every word of its text, those in a folded subtree too, and its button goes to the next of them and unfolds the cards above it.

A button of the web UI that sends a command takes a click or a key only where the person meant it for what the button says. A page of another site may open Hive under the pointer of a person who is about to click, an item of a list may leave just before the pointer goes down, so that the next one stands there, and a dialog may close at the first click of a double click. So a press sends nothing in the first half second after the button was drawn or a style made it visible, after its window was shown or came to the front, after what the button is about changed, and after any button took a press. The pointer presses a button only at a place where the button has stood for as long, with nothing over it there, so a page that changes all the time takes a press as long as the button stays under the pointer. Enter and Space wait as long after the page moved the focus, which Tab does not. A reader of the screen, which moves the focus and presses in one moment, waits for neither, but presses of its that follow each other within half a second, on whatever the page shows, are one key that is held. The page says under the button or above it that a press was too soon, in words that move nothing and go after some seconds. A double click sends one command, and so does a key that is held, and the page says that too. One control holds this rule, and no other element of the page sends a command.

The terminal UI keeps to the first screen and the tree. The command line reaches the rest as text: `hive nodes`, `hive search`, `hive secrets`, `hive templates`.

## Narrowing to projects

A person with six projects rarely wants all six on the screen. Every tab and every command can be narrowed to **one or more projects**.

- **A set, not a single choice.** Two projects that share a release can be looked at together.
- **A parent stands for its subtree.** Choosing a project that has children chooses them too, as it does for settings in the [project tree](project.md#the-project-tree).
- **It holds.** The choice stays when the tab changes. It is part of the address in the browser, so a narrowed view can be kept as a bookmark. On the command line it is `--project shop-backend,books`. Each surface remembers its own choice between visits: the terminal UI keeps it in `tui.json` in the home of the installation, and its head always names it, so that a narrowed view is never mistaken for the whole.
- **The browser remembers it.** An opening by `hive open` whose address names no project takes the choice that the page had last, and the head always names the projects shown, so that a narrowed view is never mistaken for the whole. A project in the address that the installation does not hold is left out, and the page says so. It names the project by its id alone: any page may link to an address of the web UI, so a word of the address that has not the form of an id is never repeated.
- **It narrows the view, not the rules.** Routing, limits and seals work as before.

What narrows, tab by tab:

| Tab | With a set of projects chosen |
|---|---|
| Cockpit | the inbox, the runs, the proposals and the spend of those projects. Limits stay whole, because an account serves every project, and the share those projects used is marked |
| Execution graph | the runs of those projects. A run outside them is not drawn: the tab says so, and offers it with every project |
| Landscape | the landscapes those projects may use, with the nodes that carry their sessions marked |
| Knowledge | entries those projects own, and the node, landscape and personal entries related to them. Handles in their scope |
| Templates | the templates in force for those projects, after inheritance |

What belongs to no project, such as the person's own memory or a fact about a node, is listed under the installation and stays visible unless it is switched off.

A [seal](project.md#sealed-projects) binds agents. It does not bind the person's own view: the owner of the installation can look at a sealed project next to an open one.

## Panels

| Panel | Shows | Acts |
|---|---|---|
| **Needs you** | open items by cost of delay, among them a [plan](planner.md) that waits for an answer or an approval | answer, defer, open the session |
| **Runs** | each run's tree with the card numbers and durations; a run started by hand whose sessions all ended counted apart as quiet, after the runs that run, with when it went quiet, when it closes and the time left to its close | stop, pause, rotate an agent, attach to a session |
| **Limits** | each account's windows, burn rate, reset time, and its place in the [order](account.md#the-order) | reorder, or skip an account |
| **Proposals** | what the [analyser](analyser.md) and the [optimizer](optimizer.md) suggest, by expected saving | accept, edit, reject |
| **Spend** | today and the week, by project, tier, role | set or change a budget |
| **Cache** | sessions about to go cold, and what that will cost | keep alive, rotate now |
| **Nodes** | online, load, sessions, harness versions. The Landscape tab draws the same with its routes | drain a node |
| **Schedule** | next firings, last results | run now, pause |
| **Search** | the [navigator](knowledge-base.md). The Knowledge tab adds the relations of each hit | open a run, a handoff, a session |
| **Secrets** | handles, where each is used, and what the [sanitizer](sanitizer.md) caught. Never a value | grant or withdraw a scope, mark a handle as rotated |
| **Templates** | which templates acted on today's runs, how long each took, and the share of uses that needed a model | open a definition |

## Inside the editor

The person works in an editor's integrated terminal. The cockpit meets them there in three ways, from least to most effort:

- `hive tui` in a second terminal pane;
- the web UI in the editor's built-in browser;
- a panel inside the harness's own interface, where the harness allows extensions to add one, showing the tree of the session at hand.

A dedicated editor extension is possible later. Nothing depends on it.

## What the cockpit is not

- Not a terminal multiplexer. It does not host sessions. It shows them and can attach to them.
- Not a chat client. Prompts are sent where the session lives. The cockpit sends the short answers the inbox needs.
- Not a general telemetry dashboard. For arbitrary charts, the same data is exported in a standard format. See [Observability](observability.md).

## Reused, and what Hive adds

| Already exists | Hive adds |
|---|---|
| a harness's own view of its background sessions on one machine | every harness, every node, one tree per run |
| a status line per terminal | the same numbers for all sessions at once |
| usage commands per account | limits next to the work that consumes them |

## Open questions

- The web UI is a Vue single-page app embedded in the binary. That is decided. The library that draws the execution graph is not chosen yet.
- Five tabs is the count the second review arrived at. History and cost reports are views inside the Cockpit tab for now. They may want tabs of their own once there is a month of data.
